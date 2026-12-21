use eframe::egui;

use crate::ui::states::state::DecryptionApp;

impl DecryptionApp {
    pub(super) fn render_update_comment_menu_item(
        &mut self,
        ui: &mut egui::Ui,
        word: &str,
        sentence_idx: usize,
        word_idx: usize,
        should_close: &mut bool,
    ) {
        if ui
            .add(egui::Button::new("Update Comment").frame(false))
            .clicked()
        {
            let (target, current_comment) = match self.session.token_comment(sentence_idx, word_idx)
            {
                Ok(comment) => comment,
                Err(error) => {
                    self.error_message = Some(error.to_string());
                    *should_close = true;
                    return;
                }
            };
            if !self.open_from_mouse(
                ui.ctx(),
                "word-comment",
                Some(word),
                Some(sentence_idx),
                Some(word_idx),
            ) {
                self.update_comment_popup = Some(crate::ui::states::state::UpdateCommentDialog {
                    word: word.to_string(),
                    comment: current_comment,
                    target,
                });
            }
            *should_close = true;
        }
    }

    pub(super) fn render_word_comment(&mut self, ui: &mut egui::Ui) {
        if let Some(mut dialog) = self.update_comment_popup.take() {
            let ctx = ui.ctx().clone();
            let mut should_close = false;
            ui.label("Comment:");
            ui.add(
                egui::TextEdit::multiline(&mut dialog.comment)
                    .id(crate::ui::managed::control_id(ui, "comment")),
            );

            ui.separator();

            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    should_close = self.apply_command(
                        tdector_app::Command::SetWordComment {
                            target: dialog.target.clone(),
                            comment: dialog.comment.clone(),
                        },
                        &ctx,
                    );
                }
                if ui.button("Cancel").clicked() {
                    should_close = true;
                }
            });

            if !should_close {
                self.update_comment_popup = Some(dialog);
            }
        }
    }

    pub(super) fn render_segment_comment(&mut self, ui: &mut egui::Ui) {
        if let Some(mut dialog) = self.update_sentence_comment_popup.take() {
            let ctx = ui.ctx().clone();
            let mut should_close = false;
            ui.label("Comment:");
            ui.add(
                egui::TextEdit::multiline(&mut dialog.comment)
                    .id(crate::ui::managed::control_id(ui, "comment")),
            );

            ui.separator();

            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    should_close = self.apply_command(
                        tdector_app::Command::SetSegmentComment {
                            segment: dialog.segment_idx,
                            comment: dialog.comment.clone(),
                        },
                        &ctx,
                    );
                }
                if ui.button("Cancel").clicked() {
                    should_close = true;
                }
            });

            if !should_close {
                self.update_sentence_comment_popup = Some(dialog);
            }
        }
    }
}
