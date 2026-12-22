use eframe::egui;

use crate::ui::states::state::{DecryptionApp, UpdateCommentDialog};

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
            self.open_word_comment(ui.ctx(), word, sentence_idx, word_idx);
            *should_close = true;
        }
    }

    pub(super) fn open_word_comment(
        &mut self,
        ctx: &egui::Context,
        word: &str,
        segment: usize,
        token: usize,
    ) {
        let draft = match UpdateCommentDialog::for_token(&self.session, segment, token) {
            Ok(draft) => draft,
            Err(error) => {
                self.error_message = Some(error.to_string());
                return;
            }
        };
        if !self.open_from_mouse(ctx, "word-comment", Some(word), Some(segment), Some(token)) {
            self.update_comment_popup = Some(draft);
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
                    match dialog.save_command(&self.session) {
                        Ok(command) => should_close = self.apply_command(command, &ctx),
                        Err(error) => self.error_message = Some(error.to_string()),
                    }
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
