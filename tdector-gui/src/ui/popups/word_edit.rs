//! Explicit identity changes. All three actions start from one occurrence.
use crate::ui::states::state::DecryptionApp;
use eframe::egui;
use tdector_app::{Command, Session, WordId};
use tdector_core::project::{Word, WordTable};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Edit {
    Copy,
    Assign,
    Merge,
}

impl Edit {
    pub(crate) fn kind(self) -> &'static str {
        match self {
            Self::Copy => "copy-word",
            Self::Assign => "assign-word",
            Self::Merge => "merge-words",
        }
    }

    #[cfg(all(feature = "gui-control", not(target_arch = "wasm32")))]
    pub(crate) fn from_kind(kind: &str) -> Option<Self> {
        [Self::Copy, Self::Assign, Self::Merge]
            .into_iter()
            .find(|edit| edit.kind() == kind)
    }
}

pub(crate) struct WordEdit {
    pub segment: usize,
    pub token: usize,
    pub id: WordId,
    pub other: WordId,
    pub edit: Edit,
    pub reverse: bool,
}

pub(crate) fn word_name(words: &WordTable, word: &Word) -> String {
    match words.copy_number(&word.spelling, word.id) {
        Some(number) => format!("{} #{number}", word.spelling),
        None => word.spelling.clone(),
    }
}

pub(crate) fn word_label(words: &WordTable, word: &Word) -> String {
    let mut label = match word.formation {
        Some(link) => {
            let parent = words
                .get(link.parent_id)
                .map(|parent| word_name(words, parent))
                .unwrap_or_default();
            format!("parent {parent}, rule {}", link.rule_id)
        }
        None => "root".into(),
    };
    if let Some(number) = words.copy_number(&word.spelling, word.id) {
        label = format!("#{number}  ·  {label}");
    }
    for annotation in [&word.gloss, &word.comment] {
        let text = annotation.lines().next().unwrap_or_default();
        if !text.is_empty() {
            label.push_str("  \u{b7}  ");
            label.extend(text.chars().take(42));
        }
    }
    label
}

impl DecryptionApp {
    pub(super) fn render_word_edit(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.word_edit.take() else {
            return;
        };
        let Some(selected) = dialog.target(&self.session) else {
            return;
        };
        let mut submit = None;
        let should_close = self.show_popup_modal(ctx, dialog.edit.kind(), |ui| {
            submit = dialog.show(ui, &self.session, selected);
        });
        if let Some(command) = submit {
            self.apply_command(command, ctx);
        } else if !should_close {
            self.word_edit = Some(dialog);
        }
    }
}

impl WordEdit {
    pub(crate) fn new(session: &Session, segment: usize, token: usize, edit: Edit) -> Option<Self> {
        let project = session.project();
        let selected = project.segments.get(segment)?.tokens.get(token)?;
        let id = selected.word_id;
        let other = if edit == Edit::Copy {
            id
        } else {
            project
                .words
                .matching(&selected.original)
                .find(|w| w.id != id)?
                .id
        };
        Some(Self {
            segment,
            token,
            id,
            other,
            edit,
            reverse: false,
        })
    }

    /// A pending confirmation cannot be reused for a replacement at the same position.
    pub(crate) fn target<'a>(&self, session: &'a Session) -> Option<&'a Word> {
        let project = session.project();
        let token = project.segments.get(self.segment)?.tokens.get(self.token)?;
        if token.word_id != self.id {
            return None;
        }
        let selected = project.words.get(self.id)?;
        if self.edit != Edit::Copy
            && (self.other == self.id
                || project.words.get(self.other)?.spelling != selected.spelling)
        {
            return None;
        }
        Some(selected)
    }

    pub(crate) fn merge_ids(&self) -> (WordId, WordId) {
        if self.reverse {
            (self.other, self.id)
        } else {
            (self.id, self.other)
        }
    }

    pub(crate) fn command(&self) -> Command {
        match self.edit {
            Edit::Copy => Command::CopyWord {
                segment: self.segment,
                token: self.token,
            },
            Edit::Assign => Command::AssignWord {
                segment: self.segment,
                token: self.token,
                word_id: self.other,
            },
            Edit::Merge => {
                let (source, destination) = self.merge_ids();
                Command::MergeWords {
                    source,
                    destination,
                }
            }
        }
    }

    fn show(&mut self, ui: &mut egui::Ui, session: &Session, selected: &Word) -> Option<Command> {
        let (title, confirm) = match self.edit {
            Edit::Copy => ("Copy Word", "Create Copy"),
            Edit::Assign => ("Assign to Existing Word", "Assign Occurrence"),
            Edit::Merge => ("Merge Words", "Confirm Merge"),
        };
        ui.set_width(
            380.0_f32
                .min(ui.ctx().content_rect().width() - 40.0)
                .max(180.0),
        );
        let words = &session.project().words;
        ui.heading(title);
        ui.strong(&selected.spelling);
        ui.label(word_label(words, selected))
            .on_hover_text(&selected.comment);
        let segment = self.segment;
        let token = self.token;
        ui.weak(format!(
            "{}  ·  token {}",
            session.project().segment_id(segment),
            token + 1
        ));
        ui.separator();
        if self.edit != Edit::Copy {
            ui.label("Choose another word with this spelling");
            crate::ui::managed::scroll_area(
                ui,
                "candidates",
                egui::ScrollArea::vertical().max_height(132.0),
            )
            .show(ui, |ui| {
                for word in words
                    .matching(&selected.spelling)
                    .filter(|w| w.id != selected.id)
                {
                    let response = ui
                        .radio_value(&mut self.other, word.id, word_label(words, word))
                        .on_hover_text(&word.comment);
                    if self.other == word.id {
                        crate::ui::managed::focus_response(ui, "other-id", &response);
                    }
                }
            });
            ui.separator();
        }
        let command = match self.edit {
            Edit::Copy => {
                ui.label("Create a separate copy for this occurrence with the same gloss, comment and parent rule. Other occurrences and children stay with the original.");
                Some(self.command())
            }
            Edit::Assign => {
                ui.label(format!(
                    "Move this occurrence to #{}. Both words keep their glosses, comments and children.",
                    words.copy_number(&selected.spelling, self.other)?
                ));
                Some(self.command())
            }
            Edit::Merge => self.merge_preview(ui, session, &selected.spelling),
        };
        ui.separator();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(command.is_some(), egui::Button::new(confirm))
                .clicked()
            {
                return command;
            }
            if ui.button("Cancel").clicked() {
                ui.close();
            }
            None
        })
        .inner
    }

    fn merge_preview(
        &mut self,
        ui: &mut egui::Ui,
        session: &Session,
        spelling: &str,
    ) -> Option<Command> {
        let (source_id, destination_id) = self.merge_ids();
        let words = &session.project().words;
        let source = words.copy_number(spelling, source_id)?;
        let destination = words.copy_number(spelling, destination_id)?;
        let command = self.command();
        ui.horizontal(|ui| {
            ui.strong(format!("Keep #{destination}  ·  Remove #{source}"));
            if ui.small_button("Swap").clicked() {
                self.reverse = !self.reverse;
            }
        });
        match session.preview_merge(source_id, destination_id) {
            Ok(preview) => {
                ui.label(format!(
                    "Move all occurrences ({}) and direct children ({}) of #{source} to #{destination}. Keep the formation of #{destination}.",
                    preview.occurrences,preview.children
                ));
                if preview.discards_gloss || !preview.gloss.is_empty() {
                    let kept = if preview.gloss.is_empty() {
                        "(empty)"
                    } else {
                        &preview.gloss
                    };
                    ui.label(format!("Gloss kept from #{destination}: {kept}"));
                }
                if preview.discards_gloss {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        format!("The gloss on #{source} will be discarded."),
                    );
                }
                ui.strong(format!("Comment kept from #{destination}"));
                ui.push_id(("kept-comment", destination_id), |ui| {
                    crate::ui::managed::scroll_area(
                        ui,
                        "comment",
                        egui::ScrollArea::vertical().max_height(106.0),
                    )
                    .show(ui, |ui| {
                        if preview.comment.is_empty() {
                            ui.weak("No comment");
                        } else {
                            ui.label(&preview.comment);
                        }
                    });
                });
                if preview.discards_comment {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        format!("The comment on #{source} will be discarded."),
                    );
                }
                Some(command)
            }
            Err(error) => {
                ui.colored_label(ui.visuals().warn_fg_color, error.to_string());
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, Pos2};

    fn frame(app: &mut DecryptionApp, ctx: &Context, events: Vec<Event>) -> Vec<(String, Pos2)> {
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    Pos2::ZERO,
                    egui::vec2(960., 720.),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                let project = app.session.project();
                crate::ui::segment::render_segment(
                    ui,
                    &project.segments[0],
                    project,
                    1,
                    None,
                    false,
                    &mut vec![],
                );
                app.render_popups(ui.ctx(), &None, &None, &mut None);
            },
        );
        out.textures_delta.clear();
        out.shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                egui::Shape::Text(t) => Some((
                    t.galley.text().into(),
                    t.galley.rect.center() + t.pos.to_vec2(),
                )),
                _ => None,
            })
            .collect()
    }

    fn click(app: &mut DecryptionApp, ctx: &Context, label: &str) {
        frame(app, ctx, vec![]);
        let labels = frame(app, ctx, vec![]);
        let pos = labels
            .iter()
            .find(|(text, _)| text == label)
            .unwrap_or_else(|| panic!("Missing {label} in {labels:?}"))
            .1;
        frame(app, ctx, vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            frame(
                app,
                ctx,
                vec![Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                }],
            );
        }
    }

    #[test]
    fn merge_preview_follows_swap_and_warns_before_discarding_a_comment() {
        let ctx = Context::default();
        let mut app = DecryptionApp::default();
        app.session
            .load_json(include_str!(
                "../../../../tdector-app/tests/fixtures/word-identities.json"
            ))
            .unwrap();
        app.word_menu_popup = Some(("cats".into(), 0, 2, egui::pos2(90.0, 130.0)));
        click(&mut app, &ctx, "Merge Words…");
        for (keep, remove, comment) in [(1, 2, "first"), (2, 1, "second")] {
            if keep == 2 {
                click(&mut app, &ctx, "Swap");
            }
            frame(&mut app, &ctx, vec![]);
            let labels = frame(&mut app, &ctx, vec![]);
            let has = |label: &str| labels.iter().any(|(text, _)| text == label);
            assert!(has(&format!("Comment kept from #{keep}")), "{labels:?}");
            assert!(has(comment), "{labels:?}");
            assert!(has(&format!("The comment on #{remove} will be discarded.")));
        }
        click(&mut app, &ctx, "Confirm Merge");
        assert_eq!(app.session.word(3).unwrap().comment, "second");
        assert!(app.session.word(2).is_err());
    }

    fn badges(app: &mut DecryptionApp, ctx: &Context) -> Vec<String> {
        frame(app, ctx, vec![])
            .into_iter()
            .map(|(label, _)| label)
            .filter(|text| text.starts_with('#'))
            .collect()
    }

    #[test]
    fn formation_views_identify_the_parent_copy_even_for_a_unique_child() {
        let ctx = Context::default();
        let mut app = DecryptionApp::default();
        app.session
            .load_json(include_str!(
                "../../../../tdector-app/tests/fixtures/word-identities.json"
            ))
            .expect("two branches");
        let words = &app.session.project().words;
        let child = words.get(5).expect("catsb");
        assert!(word_label(words, child).starts_with("parent cats #2, rule 4"));
        let original = badges(&mut app, &ctx);
        app.formatting_chain_popup = Some(crate::ui::states::state::FormattingChainDialog {
            sentence_idx: 0,
            word_idx: 4,
        });
        frame(&mut app, &ctx, vec![]);
        let mut expected = original;
        // Only the intermediate word "cats" has multiple copies.
        expected.push("#2".into());
        assert_eq!(badges(&mut app, &ctx), expected);
    }

    #[test]
    fn ginger_copies_use_separate_numbers_for_each_spelling_after_reload() {
        let ctx = Context::default();
        let mut app = DecryptionApp::default();
        app.session
            .load_json(include_str!("../../../../sample/ginger.json"))
            .expect("load Ginger");
        let next_id = app.session.project().words.last_id() + 1;
        // Ginger and Kevin have two dictionary definitions each. Du has one.
        assert_eq!(badges(&mut app, &ctx), ["#1", "#1"]);
        for token in [0, 1, 2] {
            app.session
                .execute(Command::CopyWord { segment: 0, token })
                .expect("copy word");
        }
        assert_eq!(badges(&mut app, &ctx), ["#3", "#3", "#2"]);
        let snapshot = app.session.save_snapshot().expect("save Ginger");
        app.session
            .load_json(std::str::from_utf8(&snapshot.bytes).expect("JSON"))
            .expect("reload Ginger");
        assert_eq!(badges(&mut app, &ctx), ["#3", "#3", "#2"]);
        let project = app.session.project();
        let ginger = &project.segments[0].tokens[0];
        assert_eq!(ginger.word_id, next_id);
        assert_eq!(
            project
                .words
                .copy_number("ginger", project.segments[1].tokens[0].word_id),
            Some(1)
        );
    }

    #[test]
    fn menu_copy_and_merge_renumber_copies_within_one_spelling() {
        let ctx = Context::default();
        let mut app = DecryptionApp::default();
        app.session
            .import_text(
                "cat cat dog",
                "words",
                &tdector_eval::TokenizationRule::default_whitespace(),
            )
            .unwrap();
        assert!(badges(&mut app, &ctx).is_empty());
        let menu = || Some(("cat".into(), 0, 1, egui::pos2(90.0, 130.0)));
        app.word_menu_popup = menu();
        click(&mut app, &ctx, "Copy Word…");
        assert!(badges(&mut app, &ctx).is_empty());
        click(&mut app, &ctx, "Create Copy");
        assert_eq!(badges(&mut app, &ctx), ["#1", "#2"]);
        app.word_menu_popup = menu();
        click(&mut app, &ctx, "Merge Words…");
        click(&mut app, &ctx, "Cancel");
        assert_eq!(badges(&mut app, &ctx), ["#1", "#2"]);
        app.word_menu_popup = menu();
        click(&mut app, &ctx, "Merge Words…");
        click(&mut app, &ctx, "Swap");
        click(&mut app, &ctx, "Confirm Merge");
        assert!(badges(&mut app, &ctx).is_empty());
        assert_eq!(app.session.project().segments[0].tokens[0].word_id, 3);
        app.word_menu_popup = menu();
        click(&mut app, &ctx, "Copy Word…");
        click(&mut app, &ctx, "Create Copy");
        assert_eq!(badges(&mut app, &ctx), ["#1", "#2"]);
        app.word_menu_popup = menu();
        click(&mut app, &ctx, "Assign to Existing Word…");
        click(&mut app, &ctx, "Assign Occurrence");
        assert_eq!(badges(&mut app, &ctx), ["#1", "#1"]);
        assert!(app.session.word(4).is_ok());
    }
}
