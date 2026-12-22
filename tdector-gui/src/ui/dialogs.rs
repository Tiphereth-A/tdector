use eframe::egui;

use crate::ui::states::DecryptionApp;

impl DecryptionApp {
    pub(crate) fn render_error_dialog(&mut self, ctx: &egui::Context) {
        if let Some(msg) = &self.error_message {
            let mut open = true;
            let mut should_close = false;
            self.centered_dialog("error", "Error")
                .resizable(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(msg);
                    ui.add_space(10.0);
                    if ui.button("OK").clicked() {
                        should_close = true;
                    }
                });
            if !open || should_close {
                self.error_message = None;
            }
        }
    }

    pub(crate) fn render_confirmation_dialog(&mut self, ctx: &egui::Context) {
        let mut confirmed_action = None;
        let mut close_dialog = false;

        let confirmation_data = self.confirmation.clone();

        if let Some((msg, action)) = confirmation_data {
            let mut open = true;
            self.centered_dialog("confirmation", "Confirmation")
                .resizable(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(&msg);
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Yes").clicked() {
                            confirmed_action = Some(action);
                            close_dialog = true;
                        }
                        if ui.button("No").clicked() {
                            close_dialog = true;
                        }
                    });
                });
            if !open {
                close_dialog = true;
            }
        }

        if close_dialog {
            self.confirmation = None;
        }

        if let Some(action) = confirmed_action {
            self.confirmation = None;
            self.execute_action(action, ctx);
        }
    }
}
