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
