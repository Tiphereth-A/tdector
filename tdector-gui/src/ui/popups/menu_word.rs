use eframe::egui;

use super::word_edit::{Edit, WordEdit};
use crate::enums::PopupRequest;
use crate::ui::states::state::{DecryptionApp, RemoveFormationRuleDialog, WordFormationDialog};

impl DecryptionApp {
    pub(super) fn render_word_menu_popup(
        &mut self,
        ctx: &egui::Context,
        popup_request: &mut Option<PopupRequest>,
    ) {
        if let Some((word, sentence_idx, word_idx, cursor_pos)) =
            self.word_menu_popup.as_ref().cloned()
        {
            let mut should_close = false;

            let project = self.session.project();
            let Some(token) = project
                .segments
                .get(sentence_idx)
                .and_then(|s| s.tokens.get(word_idx))
            else {
                return;
            };
            let word_id = token.word_id;
            let link = project.formation(token);
            let existing_parent = link.map(|edge| edge.parent_id);
            let existing_base_word = existing_parent
                .and_then(|id| project.words.get(id))
                .map_or_else(|| word.clone(), |w| w.spelling.clone());
            let existing_rule_idx = link.map(|edge| edge.rule_index());
            let copy = project.words.copy_number(&word, word_id);

            self.popup_area("word-menu", cursor_pos).show(ctx, |ui| {
                egui::Frame::menu(ui.style()).show(ui, |ui| {
                    ui.set_min_width(180.0);
                    if let Some(number) = copy {
                        ui.strong(format!("{word} #{number}"));
                        ui.separator();
                    }

                    if ui
                        .add(egui::Button::new("Show Definition").frame(false))
                        .clicked()
                    {
                        *popup_request = Some(PopupRequest::Definition(word.clone()));
                        should_close = true;
                    }

                    if ui
                        .add(egui::Button::new("Show References").frame(false))
                        .clicked()
                    {
                        *popup_request = Some(PopupRequest::Reference(word.clone()));
                        should_close = true;
                    }

                    if ui
                        .add(egui::Button::new("Show Similar Tokens").frame(false))
                        .clicked()
                    {
                        *popup_request = Some(PopupRequest::SimilarTokens(word.clone()));
                        should_close = true;
                    }

                    if ui
                        .add(egui::Button::new("Set Word Formation Rule").frame(false))
                        .clicked()
                    {
                        if !self.open_from_mouse(
                            ui.ctx(),
                            "word-formation",
                            Some(&word),
                            Some(sentence_idx),
                            Some(word_idx),
                        ) {
                            let mut dialog = WordFormationDialog {
                                word_id,
                                parent_id: existing_parent,
                                selected_word: word.clone(),
                                base_word: existing_base_word.clone(),
                                preview: None,
                                selected_rule: existing_rule_idx,
                                related_words: Vec::new(),
                                rule_search_text: String::new(),
                            };
                            crate::ui::drafts::refresh_word_formation(&self.session, &mut dialog);
                            self.word_formation_popup = Some(dialog);
                        }
                        should_close = true;
                    }

                    if let Some(rule_idx) = existing_rule_idx
                        && ui
                            .add(egui::Button::new("Remove Formation Rule").frame(false))
                            .clicked()
                        && let Some(rule) = self
                            .session
                            .project()
                            .formation_rules
                            .get(rule_idx)
                            .cloned()
                    {
                        if !self.open_from_mouse(
                            ui.ctx(),
                            "remove-formation-rule",
                            Some(&word),
                            Some(sentence_idx),
                            Some(word_idx),
                        ) {
                            self.remove_formation_rule_popup = Some(RemoveFormationRuleDialog {
                                word_id,
                                sentence_idx,
                                word_idx,
                                formatted_word: word.clone(),
                                base_word: existing_base_word.clone(),
                                rule_description: rule.description.clone(),
                            });
                        }
                        should_close = true;
                    }

                    if ui
                        .add(egui::Button::new("Show Formatting Chain").frame(false))
                        .clicked()
                    {
                        *popup_request =
                            Some(PopupRequest::FormattingChain(sentence_idx, word_idx));
                        should_close = true;
                    }

                    ui.separator();
                    for (label, edit) in [
                        ("Copy Word…", Edit::Copy),
                        ("Assign to Existing Word…", Edit::Assign),
                        ("Merge Words…", Edit::Merge),
                    ] {
                        if (edit == Edit::Copy || copy.is_some())
                            && ui.add(egui::Button::new(label).frame(false)).clicked()
                        {
                            if !self.open_from_mouse(
                                ui.ctx(),
                                edit.kind(),
                                Some(&word),
                                Some(sentence_idx),
                                Some(word_idx),
                            ) {
                                self.word_edit =
                                    WordEdit::new(&self.session, sentence_idx, word_idx, edit);
                            }
                            should_close = true;
                        }
                    }
                    ui.separator();
                    self.render_update_comment_menu_item(
                        ui,
                        &word,
                        sentence_idx,
                        word_idx,
                        &mut should_close,
                    );
                });
            });

            if should_close {
                self.word_menu_popup = None;
            }
        }
    }
}
