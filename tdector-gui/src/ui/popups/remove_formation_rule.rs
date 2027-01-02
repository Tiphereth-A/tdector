use eframe::egui;

use crate::ui::popup_utils::create_popup_title;
use crate::ui::states::state::DecryptionApp;

impl DecryptionApp {
    pub(super) fn render_remove_formation_rule_popup(&mut self, ctx: &egui::Context) {
        if let Some(mut dialog) = self.remove_formation_rule_popup.take() {
            let can_remove =
                crate::ui::drafts::refresh_remove_formation(&self.session, &mut dialog);
            let mut open = true;
            let mut should_close = false;
            let title = create_popup_title(
                "Remove Formation Rule: ",
                &dialog.formatted_word,
                self.custom_font_name.is_some(),
            );

            self.popup_window("remove-formation-rule", None, title)
                .id(egui::Id::unique("remove_formation_rule_popup"))
                .open(&mut open)
                .default_width(400.0)
                .show(ctx, |ui| {
                    let words = &self.session.project().words;
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Word:");
                        ui.strong(&dialog.formatted_word);
                        if let Some(number) = words.copy_number(&dialog.formatted_word, dialog.word_id) {
                            ui.strong(format!("#{number}"));
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Parent word:");
                        ui.strong(&dialog.base_word);
                        if let Some(link) = words.get(dialog.word_id).and_then(|word| word.formation)
                            && let Some(number) = words.copy_number(&dialog.base_word, link.parent_id)
                        {
                            ui.strong(format!("#{number}"));
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Last rule:");
                        ui.strong(&dialog.rule_description);
                    });
                    ui.separator();
                    ui.label(if can_remove {
                        "This word becomes a root. Its children, occurrences and comment stay with it. Other words with the same spelling are unchanged."
                    } else {
                        "No applied formation rule remains."
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(can_remove, egui::Button::new("Remove"))
                            .clicked()
                        {
                            should_close = self.apply_command(
                                tdector_app::Command::RemoveFormationRule {
                                    segment: dialog.sentence_idx,
                                    token: dialog.word_idx,
                                },
                                ctx,
                            );
                        }
                        if ui.button("Cancel").clicked() {
                            should_close = true;
                        }
                    });
                });

            if open && !should_close {
                self.remove_formation_rule_popup = Some(dialog);
            }
        }
    }
}
