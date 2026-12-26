use super::*;
use eframe::App;
use egui::{Event, Pos2, Rect, pos2, vec2};

struct Workspace {
    app: DecryptionApp,
    ctx: egui::Context,
    width: f32,
}

impl Workspace {
    fn new() -> Self {
        let mut app = DecryptionApp::default();
        app.session
            .import_texts(
                "cat sat\ndog cat",
                "cat animal",
                "Fixture",
                &tdector_eval::TokenizationRule::default_whitespace(),
            )
            .expect("project");
        Self {
            app,
            ctx: egui::Context::default(),
            width: 1024.0,
        }
    }

    fn open(&mut self, request: PopupRequest) {
        self.app.handle_popup_request(request, &self.ctx);
    }

    fn pane(&self, side: Side) -> &Pane {
        &self.app.docks.panes[side as usize]
    }

    fn frame(&mut self, events: Vec<Event>) -> egui::FullOutput {
        let mut output = self.ctx.run_ui(
            egui::RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(self.width, 768.0))),
                ..Default::default()
            },
            |ui| self.app.ui(ui, &mut eframe::Frame::_new_kittest()),
        );
        output.textures_delta.clear();
        output
    }

    fn position(&mut self, label: &str) -> Pos2 {
        self.frame(vec![]);
        let output = self.frame(vec![]);
        output
            .shapes
            .iter()
            .find_map(|shape| {
                if let egui::Shape::Text(text) = &shape.shape
                    && text.galley.text().trim() == label
                {
                    let bounds = text.visual_bounding_rect();
                    if shape.clip_rect.contains(bounds.center()) {
                        return Some(bounds.center());
                    }
                }
                None
            })
            .unwrap_or_else(|| panic!("missing visible label {label}"))
    }

    fn pointer(&mut self, pos: Pos2, pressed: bool) {
        self.frame(vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
    }

    fn press(&mut self, pos: Pos2, button: egui::PointerButton) {
        for pressed in [true, false] {
            self.frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    pressed,
                    button,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
    }

    fn right_click(&mut self, label: &str) {
        let pos = self.position(label);
        self.press(pos, egui::PointerButton::Secondary);
    }

    fn toolbar_icon(&mut self, side: Side) -> Pos2 {
        self.frame(vec![]);
        let output = self.frame(vec![]);
        let mut icons = Vec::new();
        for shape in output.shapes {
            match shape.shape {
                egui::Shape::Rect(r) if r.rect.top() < 24.0 && r.rect.size() == PANE_ICON_SIZE => {
                    icons.push(r.rect.center());
                }
                egui::Shape::Text(t) if t.pos.y < 24.0 => {
                    assert!(!Side::ALL.iter().any(|s| s.name() == t.galley.text().trim()));
                }
                _ => {}
            }
        }
        icons.sort_by(|a, b| a.x.total_cmp(&b.x));
        assert_eq!(icons.len(), 3);
        icons[side as usize]
    }

    fn arrow(&mut self, side: Side) -> Pos2 {
        self.frame(vec![]);
        let output = self.frame(vec![]);
        output
            .shapes
            .iter()
            .find_map(|s| {
                let egui::Shape::Path(path) = &s.shape else {
                    return None;
                };
                let [a, tip, b] = path.points.as_slice() else {
                    return None;
                };
                let axis = *tip - a.lerp(*b, 0.5);
                let center = *tip - axis * 0.5;
                if (axis.length() - 4.0).abs() > 0.01 {
                    return None;
                }
                let outward = match side {
                    Side::Left if center.x < STRIP && axis.y == 0.0 => -axis.x,
                    Side::Right if center.x > self.width - STRIP && axis.y == 0.0 => axis.x,
                    Side::Bottom if center.x > self.width - STRIP && axis.x == 0.0 => axis.y,
                    _ => return None,
                };
                assert_eq!(outward > 0.0, self.pane(side).visible);
                Some(center)
            })
            .unwrap_or_else(|| panic!("missing arrow for {side:?}"))
    }

    fn click(&mut self, label: &str) {
        let pos = self.position(label);
        self.pointer(pos, true);
        self.pointer(pos, false);
    }

    fn view_checked(&mut self, label: &str) -> bool {
        let row = self.position(label);
        self.frame(vec![]).shapes.iter().any(|shape| {
            let egui::Shape::Path(path) = &shape.shape else {
                return false;
            };
            let [left, low, right] = path.points.as_slice() else {
                return false;
            };
            left.x < low.x
                && low.x < right.x
                && right.x < row.x
                && right.y < left.y
                && left.y < low.y
                && (left.y - row.y).abs() < 4.0
        })
    }
}

#[test]
fn view_opens_every_tool_and_uses_the_next_matching_editor_click_once() {
    for (label, tool, target) in [
        ("Definition", Tool::Definition, "sat"),
        ("Similar tokens", Tool::SimilarTokens, "sat"),
        ("References", Tool::References, "sat"),
        ("Similar segments", Tool::SimilarSegments, "[S2]"),
        ("Formatting chain", Tool::FormationChain, "sat"),
        ("Apply formation rule", Tool::WordFormation, "sat"),
        ("New formation rule", Tool::NewRule, ""),
        ("Word comment", Tool::WordComment, "sat"),
        ("Segment comment", Tool::SegmentComment, "[S2]"),
    ] {
        let mut w = Workspace::new();
        w.click("View");
        w.click(label);
        let side = tool.default_side();
        assert_eq!(w.pane(side).active, Some(tool), "{label}");
        assert!(w.pane(side).visible);
        // Results can also contain "dog". Locate the editor word before loading them.
        let dog = w.position("dog");
        if let Some(hint) = tool.target_hint() {
            w.position(hint);
            w.click(target);
            assert!(w.app.filter_text.is_empty());
        }
        let title = w.app.tool_title(tool).expect("tool opened");
        assert!(title.text().contains(target), "{label}: {title:?}");
        w.press(dog, egui::PointerButton::Primary);
        assert_eq!(w.app.filter_text, "dog", "{label}");
    }
}

#[test]
fn checked_view_entry_leaves_a_moved_hidden_draft_and_active_tab_alone() {
    let mut w = Workspace::new();
    w.click("View");
    assert!(!w.view_checked("New formation rule"));
    w.click("New formation rule");
    w.app
        .new_formation_rule_popup
        .as_mut()
        .expect("new rule")
        .description = "Draft".into();
    w.app.docks.move_tab(Tool::NewRule, Side::Bottom);
    w.open(PopupRequest::Reference("cat".into()));
    w.app.docks.panes[Side::Bottom as usize].toggle();
    w.click("View");
    assert!(w.view_checked("New formation rule"));
    w.click("New formation rule");
    assert!(w.view_checked("New formation rule"));
    assert!(!w.pane(Side::Bottom).visible);
    assert_eq!(w.pane(Side::Bottom).active, Some(Tool::References));
    assert_eq!(w.pane(Side::Bottom).tabs, [Tool::NewRule, Tool::References]);
    assert_eq!(
        w.app
            .new_formation_rule_popup
            .as_ref()
            .expect("draft")
            .description,
        "Draft"
    );
}

#[test]
fn view_checks_a_tool_until_its_last_pin_closes() {
    let mut w = Workspace::new();
    for word in ["cat", "dog"] {
        w.open(PopupRequest::Definition(word.into()));
        w.click("📌 Pin");
    }
    for pin in ["📌 Def. cat", "📌 Def. dog"] {
        w.click("View");
        assert!(w.view_checked("Definition"));
        assert!(!w.view_checked("References"));
        assert!(!w.frame(vec![]).shapes.iter().any(|s| {
            matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == "Pinned results")
        }));
        w.click("Definition");
        assert!(w.view_checked("Definition"));
        assert!(w.app.docks.location(Tool::Definition).is_none());
        w.click("View");
        let pos = w.position(pin);
        w.press(pos, egui::PointerButton::Middle);
    }
    w.click("View");
    assert!(!w.view_checked("Definition"));
    w.click("Definition");
    assert!(w.pane(Side::Left).visible);
    assert_eq!(w.pane(Side::Left).tabs, [Tool::Definition]);
}

#[test]
fn hidden_tools_leave_editor_clicks_alone() {
    let mut w = Workspace::new();
    w.click("View");
    w.click("Definition");
    let collapse = w.arrow(Side::Left);
    w.press(collapse, egui::PointerButton::Primary);
    w.click("sat");
    assert_eq!(w.app.filter_text, "sat");
    assert!(w.app.definition_popup.is_none());
    assert!(!w.pane(Side::Left).visible);
}

#[test]
fn toolbar_icons_outline_hidden_panes_and_fill_only_the_open_edge() {
    for visuals in [egui::Visuals::light(), egui::Visuals::dark()] {
        let mut w = Workspace::new();
        w.ctx.set_visuals(visuals);
        for side in Side::ALL {
            let center = w.toolbar_icon(side);
            let outward = match side {
                Side::Left => -egui::Vec2::X,
                Side::Bottom => egui::Vec2::Y,
                Side::Right => egui::Vec2::X,
            };
            for expanded in [false, true] {
                w.frame(vec![Event::PointerGone]);
                let output = w.frame(vec![]);
                let filled = |point| {
                    output.shapes.iter().any(|shape| {
                        matches!(&shape.shape, egui::Shape::Rect(r)
                            if r.rect.width() < 32.0 && r.rect.contains(point)
                                && r.fill != egui::Color32::TRANSPARENT)
                    })
                };
                assert!(!filled(center), "unexpected button background for {side:?}");
                assert_eq!(filled(center + outward * 4.0), expanded);
                assert!(
                    output.shapes.iter().any(|shape| {
                        matches!(&shape.shape, egui::Shape::LineSegment { points, .. }
                        if points[0].lerp(points[1], 0.5).distance(center + outward * 2.0) < 0.5)
                    }),
                    "missing divider for {side:?}"
                );
                w.press(center, egui::PointerButton::Primary);
            }
        }
    }
}

#[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
#[test]
fn control_commands_open_and_focus_docked_tabs() {
    use serde_json::json;

    let mut w = Workspace::new();
    for args in [
        json!({"kind":"definition", "word":"cat", "pinned":true}),
        json!({"kind":"similar-tokens", "word":"cat"}),
        json!({"kind":"references", "word":"cat", "pinned":true}),
        json!({"kind":"new-formation-rule"}),
    ] {
        w.app
            .control_execute(&w.ctx, "open", args)
            .expect("open tab");
    }
    let docks = &w.app.docks;
    let left = &docks.panes[Side::Left as usize];
    assert!(matches!(
        left.tabs.as_slice(),
        [Tool::Pinned(_), Tool::SimilarTokens]
    ));
    assert_eq!(left.active, Some(Tool::SimilarTokens));
    assert!(matches!(
        docks.panes[Side::Bottom as usize].active,
        Some(Tool::Pinned(_))
    ));
    assert_eq!(
        docks.panes[Side::Right as usize].active,
        Some(Tool::NewRule)
    );
    let pin = left.tabs[0];
    let handle = w
        .app
        .control_windows
        .borrow()
        .windows
        .iter()
        .find(|window| window.tool() == Some(pin))
        .expect("pinned definition")
        .handle
        .clone();
    w.app
        .control_execute(&w.ctx, "focus", json!({"handle": handle}))
        .expect("focus pinned tab");
    assert_eq!(w.pane(Side::Left).active, Some(pin));
    w.app
        .control_execute(&w.ctx, "close", json!({"handle": handle}))
        .expect("close pinned tab");
    assert_eq!(w.pane(Side::Left).tabs, [Tool::SimilarTokens]);
    assert_eq!(w.pane(Side::Left).active, Some(Tool::SimilarTokens));
}

#[test]
fn panes_stay_put_across_repaints() {
    let mut w = Workspace::new();
    w.open(PopupRequest::Definition("cat".into()));
    w.open(PopupRequest::Reference("cat".into()));
    w.open(PopupRequest::FormattingChain(0, 0));
    let before = [
        w.position("Chain"),
        w.position("Definition: cat"),
        w.position("References"),
    ];
    for _ in 0..15 {
        w.frame(vec![]);
    }
    let after = [
        w.position("Chain"),
        w.position("Definition: cat"),
        w.position("References"),
    ];
    assert_eq!(before, after);
}

#[test]
fn tools_surround_the_editor_and_reuse_their_tab() {
    let mut w = Workspace::new();
    w.open(PopupRequest::Definition("cat".into()));
    w.open(PopupRequest::SimilarTokens("cat".into()));
    w.open(PopupRequest::Reference("cat".into()));
    w.open(PopupRequest::FormattingChain(0, 0));
    w.open(PopupRequest::Definition("dog".into()));
    assert_eq!(
        w.pane(Side::Left).tabs,
        [Tool::Definition, Tool::SimilarTokens]
    );
    assert_eq!(w.pane(Side::Left).active, Some(Tool::Definition));
    assert!(w.position("Definition: dog").x < 270.0);
    assert!(w.position("References").y > 490.0);
    assert!(w.position("Chain").x > 675.0);
    assert!(w.frame(vec![]).shapes.iter().any(|s| {
        matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == "[S1]" &&
            (265.0..690.0).contains(&t.pos.x) && t.pos.y < 200.0)
    }));
    w.click("Similar tokens");
    assert_eq!(w.pane(Side::Left).active, Some(Tool::SimilarTokens));
    w.width = 600.0;
    w.frame(vec![]);
    assert!(!w.pane(Side::Right).visible);
    assert_eq!(w.pane(Side::Right).active, Some(Tool::FormationChain));
    assert!(w.position("Chain").x > w.width - STRIP);
    w.click("Chain");
    w.frame(vec![]);
    assert!(w.pane(Side::Right).visible);
    assert!(!w.pane(Side::Left).visible);
}

#[test]
fn pins_can_move_and_close_independently_of_the_next_lookup() {
    let mut w = Workspace::new();
    w.open(PopupRequest::Definition("cat".into()));
    w.click("📌 Pin");
    let id = w.app.pinned_popups[0].id();
    w.open(PopupRequest::Definition("dog".into()));
    assert_eq!(
        w.pane(Side::Left).tabs,
        [Tool::Pinned(id), Tool::Definition]
    );
    let start = w.position("📌 Def. cat");
    let end = w.toolbar_icon(Side::Right);
    w.pointer(start, true);
    w.frame(vec![Event::PointerMoved(start + vec2(15.0, 8.0))]);
    w.frame(vec![Event::PointerMoved(end)]);
    w.pointer(end, false);
    assert_eq!(w.pane(Side::Right).active, Some(Tool::Pinned(id)));
    assert_eq!(w.pane(Side::Left).tabs, [Tool::Definition]);
    let left = w.toolbar_icon(Side::Left);
    w.press(left, egui::PointerButton::Primary);
    assert!(!w.pane(Side::Left).visible);
    let pin = w.position("📌 Def. cat");
    w.press(pin, egui::PointerButton::Middle);
    assert!(w.app.pinned_popups.is_empty());
    assert!(!w.pane(Side::Right).visible);
    assert_eq!(
        w.app.definition_popup.as_ref().expect("next result").word,
        "dog"
    );
    w.open(PopupRequest::Definition("cat".into()));
    assert!(w.pane(Side::Left).visible);
    w.app.clear_popups();
    assert!(
        Side::ALL
            .into_iter()
            .all(|side| w.pane(side).tabs.is_empty() && !w.pane(side).visible)
    );
}

#[test]
fn a_hidden_comment_survives_another_tool_and_saves_to_its_segment() {
    let mut w = Workspace::new();
    w.open(PopupRequest::SentenceMenu(0, pos2(110.0, 130.0)));
    w.click("Update Comments");
    w.app
        .update_sentence_comment_popup
        .as_mut()
        .expect("comment")
        .comment = "Draft".into();
    w.open(PopupRequest::FormattingChain(0, 0));
    let arrow = w.arrow(Side::Right);
    w.press(arrow, egui::PointerButton::Primary);
    assert!(!w.pane(Side::Right).visible);
    w.open(PopupRequest::SentenceMenu(1, pos2(110.0, 130.0)));
    w.click("Update Comments");
    assert_eq!(w.pane(Side::Right).conflict, Some(Tool::SegmentComment));
    assert_eq!(
        w.app
            .update_sentence_comment_popup
            .as_ref()
            .expect("draft")
            .segment_idx,
        0
    );
    w.open(PopupRequest::SentenceMenu(0, pos2(110.0, 130.0)));
    w.click("Update Comments");
    assert_eq!(w.pane(Side::Right).conflict, None);
    assert_eq!(w.pane(Side::Right).active, Some(Tool::SegmentComment));
    assert!(w.app.session.project().segments[0].comment.is_empty());
    w.click("Save");
    assert_eq!(w.app.session.project().segments[0].comment, "Draft");
    assert_eq!(w.pane(Side::Right).active, Some(Tool::FormationChain));
}

#[test]
fn a_word_menu_opens_a_resizable_pane_and_tabs_can_move_by_menu() {
    let mut w = Workspace::new();
    w.right_click("cat");
    w.click("Show Definition");
    assert!(w.app.word_menu_popup.is_none());
    assert_eq!(w.pane(Side::Left).active, Some(Tool::Definition));
    let before = w.position("[S1]");
    let edge = pos2(267.0, 240.0);
    let end = edge + vec2(60.0, 0.0);
    w.pointer(edge, true);
    w.frame(vec![Event::PointerMoved(end)]);
    w.pointer(end, false);
    let after = w.position("[S1]");
    assert!(
        after.x - before.x > 50.0,
        "before={before:?} after={after:?}"
    );
    let collapse = w.arrow(Side::Left);
    w.press(collapse, egui::PointerButton::Primary);
    assert!(w.position("[S1]").x < 80.0);
    let restore = w.arrow(Side::Left);
    w.press(restore, egui::PointerButton::Primary);
    assert_eq!(w.position("[S1]"), after);
    w.right_click("Definition");
    w.click("Move to Bottom");
    assert_eq!(w.pane(Side::Bottom).active, Some(Tool::Definition));
    assert!(!w.pane(Side::Left).visible);
    w.open(PopupRequest::Definition("dog".into()));
    assert!(w.position("Definition: dog").y > 480.0);
}

fn workspace_with_formation() -> Workspace {
    let mut w = Workspace::new();
    w.app
        .session
        .load_json(
            r#"{
        "version": 2, "project_name": "Same spelling",
        "formation": [{"description": "Identity", "type": "inflection",
                       "command": "fn transform(word) { word }"}],
        "vocabulary": {
            "original": [{"word": "cat", "meaning": "animal"}],
            "formatted": [{"word": [0, 0]}]
        },
        "sentences": [{"words": [0, -1], "meaning": ""}]
    }"#,
        )
        .expect("base and derived word");
    w
}

#[test]
fn identical_text_on_a_separate_owner_still_requires_a_choice() {
    use crate::enums::CommentTarget;
    use crate::ui::states::state::WordCommentSave;
    use tdector_app::Command;

    for (token, edit) in [
        (
            0,
            Command::ApplyFormationRule {
                word: "cat".into(),
                base_word: "cat".into(),
                rule: 0,
            },
        ),
        (
            1,
            Command::RemoveFormationRule {
                segment: 0,
                token: 1,
            },
        ),
    ] {
        let mut w = workspace_with_formation();
        for target in [
            CommentTarget::BaseWord("cat".into()),
            CommentTarget::FormattedWord("cat".into()),
        ] {
            assert!(w.app.apply_command(
                Command::SetWordComment {
                    target,
                    comment: "saved".into()
                },
                &w.ctx
            ));
        }
        w.app.open_word_comment(&w.ctx, "cat", 0, token);
        w.app
            .update_comment_popup
            .as_mut()
            .expect("comment")
            .comment = "draft".into();
        assert!(w.app.apply_command(edit, &w.ctx));
        let draft = w
            .app
            .update_comment_popup
            .as_ref()
            .expect("preserved draft");
        assert_eq!(draft.conflicting_comment(), Some("saved"));
        assert!(
            draft
                .save_command(&w.app.session, WordCommentSave::Save)
                .is_err()
        );
        w.click("Keep both");
        assert_eq!(
            w.app.session.token_comment(0, token).expect("comment").1,
            "saved\n\ndraft"
        );
    }
}

#[test]
fn removing_a_rule_keeps_the_chain_tab_and_opens_a_separate_confirmation() {
    let mut w = workspace_with_formation();
    w.open(PopupRequest::FormattingChain(0, 1));
    w.open(PopupRequest::WordMenu(
        "cat".into(),
        0,
        1,
        pos2(120.0, 100.0),
    ));
    w.click("Remove Formation Rule");
    assert!(w.app.remove_formation_rule_popup.is_some());
    assert_eq!(w.pane(Side::Right).tabs, [Tool::FormationChain]);
    assert_eq!(w.pane(Side::Right).active, Some(Tool::FormationChain));
    let remove = w.position("Remove");
    assert_ne!(
        w.ctx
            .layer_id_at(remove)
            .expect("confirmation window")
            .order,
        egui::Order::Background
    );
    w.click("Cancel");
    assert!(w.app.remove_formation_rule_popup.is_none());
    assert_eq!(
        w.app.session.project().segments[0].tokens[1].formation_rule_indices,
        [0]
    );
}

#[test]
fn identical_spellings_use_the_selected_tokens_formation() {
    let mut w = workspace_with_formation();
    for (token, expected) in [(0, None), (1, Some(0))] {
        w.open(PopupRequest::WordMenu(
            "cat".into(),
            0,
            token,
            pos2(120.0, 100.0),
        ));
        w.click("Set Word Formation Rule");
        assert_eq!(w.pane(Side::Right).tabs, [Tool::WordFormation]);
        assert_eq!(
            w.app
                .word_formation_popup
                .as_ref()
                .expect("rule")
                .selected_rule,
            expected
        );
    }
}

#[test]
fn collapsed_panes_keep_their_titles_and_restore_from_the_edge() {
    let mut w = Workspace::new();
    w.open(PopupRequest::Definition("cat".into()));
    w.open(PopupRequest::Reference("cat".into()));
    w.open(PopupRequest::FormattingChain(0, 0));
    for (side, title) in [
        (Side::Left, "Definition"),
        (Side::Right, "Chain"),
        (Side::Bottom, "References"),
    ] {
        let arrow = w.arrow(side);
        w.press(arrow, egui::PointerButton::Primary);
        assert!(!w.pane(side).visible);
        let tab = w.position(title);
        match side {
            Side::Left => assert!(tab.x < STRIP),
            Side::Right => assert!(tab.x > w.width - STRIP),
            Side::Bottom => assert!(tab.y > 700.0),
        }
        let _inward = w.arrow(side);
        w.click(title);
        assert!(w.pane(side).visible);
    }
}

#[test]
fn closing_an_inactive_tab_never_selects_it_or_expands_its_pane() {
    let mut w = Workspace::new();
    w.open(PopupRequest::Reference("cat".into()));
    w.open(PopupRequest::Similar(0));
    let arrow = w.arrow(Side::Bottom);
    w.press(arrow, egui::PointerButton::Primary);
    let x = w.position("×");
    let first = w.position("References");
    let second = w.position("Similar segments");
    assert!(first.x < x.x && x.x < second.x);
    w.press(x, egui::PointerButton::Primary);
    assert!(w.app.reference_popup.is_none());
    assert!(w.app.similar_popup.is_some());
    assert_eq!(w.pane(Side::Bottom).active, Some(Tool::SimilarSegments));
    assert!(!w.pane(Side::Bottom).visible);
    w.click("×");
    assert!(w.pane(Side::Bottom).tabs.is_empty());
    assert!(w.app.similar_popup.is_none());
}

#[test]
fn reopening_an_untouched_comment_after_formation_saves_to_the_displayed_token() {
    use crate::enums::{CommentTarget, FormationType};
    use tdector_app::Command;
    let mut w = Workspace::new();
    w.app
        .session
        .import_texts(
            "cat cats",
            "",
            "Plural",
            &tdector_eval::TokenizationRule::default_whitespace(),
        )
        .expect("project");
    for command in [
        Command::SetGloss {
            word: "cat".into(),
            meaning: "animal".into(),
        },
        Command::CreateFormationRule {
            description: "Plural".into(),
            rule_type: FormationType::Inflection,
            command: r#"fn transform(word) { word + "s" }"#.into(),
        },
        Command::SetWordComment {
            target: CommentTarget::BaseWord("cats".into()),
            comment: "plural".into(),
        },
    ] {
        assert!(w.app.apply_command(command, &w.ctx));
    }
    w.right_click("cats");
    w.click("Update Comment");
    w.app
        .execute_gui_command(
            Command::ApplyFormationRule {
                word: "cats".into(),
                base_word: "cat".into(),
                rule: 0,
            },
            &w.ctx,
        )
        .expect("apply plural");
    w.right_click("cats");
    w.click("Update Comment");
    let draft = w.app.update_comment_popup.as_mut().expect("comment");
    assert!(!draft.edited());
    assert_eq!(draft.target, CommentTarget::FormattedWord("cats".into()));
    draft.comment = "changed".into();
    w.click("Save");
    assert_eq!(
        w.app
            .session
            .token_comment(0, 1)
            .expect("displayed token")
            .1,
        "changed"
    );
    assert!(
        !w.app
            .session
            .project()
            .vocabulary_comments
            .contains_key("cats")
    );
}

#[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
mod control_regressions {
    use super::*;
    use serde_json::{Value, json};

    impl Workspace {
        fn control(&mut self, command: &str, args: Value) -> Value {
            self.app
                .control_execute(&self.ctx, command, args)
                .unwrap_or_else(|err| panic!("{command}: {}", err.message))
        }

        fn outer_size(&mut self, handle: &Value, axis: usize) -> f64 {
            self.frame(vec![]);
            self.control("inspect", json!({"handle":handle}))["geometry"]["outer_size"][axis]
                .as_f64()
                .expect("visible pane")
        }
    }

    #[test]
    fn pinning_a_background_definition_gives_the_left_side_priority() {
        let mut w = Workspace::new();
        w.width = 600.0;
        let first = w.control("open", json!({"kind":"definition","word":"cat"}));
        w.frame(vec![]);
        w.control("open", json!({"kind":"new-formation-rule"}));
        w.frame(vec![]);
        assert!(!w.pane(Side::Left).visible);
        let pinned = w.control(
            "open",
            json!({"kind":"definition","word":"cat","pinned":true}),
        );
        assert_eq!(pinned["handle"], first["handle"]);
        w.frame(vec![]);
        assert!(w.pane(Side::Left).visible);
        assert!(matches!(w.pane(Side::Left).active, Some(Tool::Pinned(_))));
        assert!(!w.pane(Side::Right).visible);
    }

    #[test]
    fn a_pending_resize_belongs_to_the_pane_across_focus_changes() {
        let mut w = Workspace::new();
        let definition = w.control("open", json!({"kind":"definition","word":"cat"}));
        let tokens = w.control("open", json!({"kind":"similar-tokens","word":"cat"}));
        w.frame(vec![]);
        let request = w.control(
            "resize",
            json!({"handle":definition["handle"],"width":396,"height":500}),
        );
        assert_eq!(request["requested_size"][0], 396.0);
        w.control("focus", json!({"handle":tokens["handle"]}));
        assert!((w.outer_size(&tokens["handle"], 0) - 396.0).abs() < 2.0);
        w.control(
            "resize",
            json!({"handle":tokens["handle"],"width":305,"height":500}),
        );
        w.frame(vec![]);
        w.control("focus", json!({"handle":definition["handle"]}));
        assert!((w.outer_size(&definition["handle"], 0) - 305.0).abs() < 2.0);
    }

    #[test]
    fn the_last_chain_result_scrolls_into_a_minimum_height_bottom_pane() {
        let mut w = workspace_with_formation();
        let chain = w.control(
            "open",
            json!({"kind":"formation-chain","segment_id":"S1","token":1}),
        );
        w.app.docks.move_tab(Tool::FormationChain, Side::Bottom);
        let handle = &chain["handle"];
        w.control("resize", json!({"handle":handle,"width":900,"height":128}));
        assert!((w.outer_size(handle, 1) - 128.0).abs() < 2.0);
        w.control(
            "scroll",
            json!({"handle":handle,"area":"content","x":0,"y":1000}),
        );
        // Let egui settle the overscroll from requesting past the end.
        for _ in 0..60 {
            w.frame(vec![]);
        }
        let output = w.frame(vec![]);
        let visible_text = |label: &str| {
            output
                .shapes
                .iter()
                .find_map(|s| {
                    let egui::Shape::Text(t) = &s.shape else {
                        return None;
                    };
                    let rect = t.visual_bounding_rect();
                    (t.galley.text().trim() == label
                        && s.clip_rect.contains_rect(rect)
                        && rect.top() > 640.0)
                        .then_some(rect)
                })
                .unwrap_or_else(|| panic!("{label} should be fully visible in the bottom pane"))
        };
        let result = visible_text("Result:");
        let word = visible_text("cat");
        assert!((result.center().y - word.center().y).abs() < 4.0);
    }

    #[test]
    fn waiting_tabs_advertise_only_available_actions_and_can_be_managed() {
        let mut w = Workspace::new();
        for (label, kind) in [
            ("Definition", "definition"),
            ("References", "references"),
            ("Similar tokens", "similar-tokens"),
            ("Similar segments", "similar-segments"),
            ("Formatting chain", "formation-chain"),
            ("Apply formation rule", "word-formation"),
            ("Word comment", "word-comment"),
            ("Segment comment", "segment-comment"),
        ] {
            w.click("View");
            w.click(label);
            w.frame(vec![]);
            let list = w.control("windows", json!({}));
            let entry = &list["windows"][1];
            assert_eq!(entry["kind"], kind);
            assert_eq!(entry["target"], json!({}));
            let handle = &entry["handle"];
            let info = w.control("inspect", json!({"handle":handle}));
            assert!(info["results"].is_null());
            assert_eq!(info["actions"].as_array().expect("actions").len(), 1);
            assert_eq!(info["actions"][0]["id"], "close");
            assert_eq!(info["controls"], json!([]));
            assert_eq!(info["scroll_areas"], json!([]));
            w.control("focus", json!({"handle":handle}));
            w.control("resize", json!({"handle":handle,"width":320,"height":244}));
            let bottom = matches!(kind, "references" | "similar-segments");
            let size = w.outer_size(handle, usize::from(bottom));
            assert!(
                (size - if bottom { 244.0 } else { 320.0 }).abs() < 2.0,
                "{kind}: {size}"
            );
            w.control("close", json!({"handle":handle}));
            assert!(Side::ALL.iter().all(|s| w.pane(*s).tabs.is_empty()));
            assert_eq!(
                w.control("windows", json!({}))["windows"]
                    .as_array()
                    .expect("windows")
                    .len(),
                1
            );
        }
    }

    #[test]
    fn comment_conflict_can_scroll_to_save_and_cancel_at_minimum_height() {
        let mut w = Workspace::new();
        let tab = w.control("open", json!({"kind":"segment-comment","segment_id":"S1"}));
        let handle = &tab["handle"];
        w.app.docks.move_tab(Tool::SegmentComment, Side::Bottom);
        w.control("resize", json!({"handle":handle,"width":900,"height":128}));
        w.control(
            "set",
            json!({"handle":handle,"control":"comment","value":"first draft"}),
        );
        w.app.open_segment_comment(&w.ctx, 1);
        assert_eq!(w.pane(Side::Bottom).conflict, Some(Tool::SegmentComment));
        assert!((w.outer_size(handle, 1) - 128.0).abs() < 2.0);
        w.frame(vec![Event::PointerMoved(pos2(415.0, 708.0))]);
        w.frame(vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -320.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::NONE,
        }]);
        for _ in 0..60 {
            w.frame(vec![]);
        }
        assert!(w.position("Cancel").y > 670.0);
        w.click("Save");
        assert_eq!(w.app.session.project().segments[0].comment, "first draft");
        assert!(w.app.session.project().segments[1].comment.is_empty());
    }

    #[test]
    fn pinned_open_replaces_the_waiting_tab_in_place() {
        for (label, args, tool, side) in [
            (
                "Definition",
                json!({"kind":"definition","word":"cat","pinned":true}),
                Tool::Definition,
                Side::Bottom,
            ),
            (
                "References",
                json!({"kind":"references","word":"cat","pinned":true}),
                Tool::References,
                Side::Right,
            ),
            (
                "Similar segments",
                json!({"kind":"similar-segments","segment_id":"S1","pinned":true}),
                Tool::SimilarSegments,
                Side::Left,
            ),
        ] {
            let mut w = Workspace::new();
            w.click("View");
            w.click(label);
            w.app.docks.move_tab(tool, side);
            let list = w.control("windows", json!({}));
            let old = &list["windows"][1]["handle"];
            let dog = w.position("dog");
            let result = w.control("open", args);
            assert!(
                matches!(w.pane(side).tabs.as_slice(), [Tool::Pinned(_)]),
                "{label}"
            );
            assert_eq!(w.pane(side).active, Some(w.pane(side).tabs[0]));
            assert_ne!(old, &result["handle"]);
            assert_eq!(
                w.app
                    .control_execute(&w.ctx, "inspect", json!({"handle":old}))
                    .expect_err("replaced tab")
                    .code,
                "stale_handle"
            );
            assert!(!w.app.docks.has_tab(tool));
            w.frame(vec![]);
            w.press(dog, egui::PointerButton::Primary);
            assert_eq!(w.app.filter_text, "dog");
        }
    }

    #[test]
    fn editor_focus_reveals_the_field_once_and_control_scroll_can_move_away() {
        let mut w = Workspace::new();
        let tab = w.control("open", json!({"kind":"new-formation-rule"}));
        let handle = &tab["handle"];
        w.app.docks.move_tab(Tool::NewRule, Side::Bottom);
        w.control("resize", json!({"handle":handle,"width":900,"height":128}));
        w.control(
            "set",
            json!({"handle":handle,"control":"test-word","value":"needle"}),
        );
        w.frame(vec![]);
        w.control("focus", json!({"handle":handle,"control":"test-word"}));
        for _ in 0..30 {
            w.frame(vec![]);
        }
        let id = w
            .ctx
            .memory(|memory| memory.focused())
            .expect("focused field");
        let rect = w.ctx.read_response(id).expect("test-word").rect;
        assert!(
            rect.top() > 670.0 && rect.bottom() < 743.0,
            "offscreen test word {rect:?}"
        );
        let info = w.control("inspect", json!({"handle":handle}));
        assert_eq!(info["scroll_areas"], json!([{"id":"content"}]));
        w.control(
            "scroll",
            json!({"handle":handle,"area":"content","x":0,"y":0}),
        );
        assert!(w.position("Description:").y > 670.0);
        assert!(w.ctx.read_response(id).expect("test-word").rect.top() > 743.0);
    }

    #[test]
    fn opening_a_target_populates_a_waiting_tab_and_retires_the_empty_handle() {
        let mut w = Workspace::new();
        w.click("View");
        w.click("Definition");
        let list = w.control("windows", json!({}));
        let empty = &list["windows"][1]["handle"];
        let populated = w.control("open", json!({"kind":"definition","word":"cat"}));
        assert_ne!(&populated["handle"], empty);
        assert_eq!(w.pane(Side::Left).tabs, [Tool::Definition]);
        assert_eq!(
            w.app
                .control_execute(&w.ctx, "inspect", json!({"handle":empty}))
                .expect_err("target changed")
                .code,
            "stale_handle"
        );
    }
}
