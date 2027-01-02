use eframe::egui;

use crate::enums::PopupRequest;
use crate::ui;
use crate::ui::states::state::DecryptionApp;

impl DecryptionApp {
    pub(super) fn render_similar_content(
        &self,
        ui: &mut egui::Ui,
        similar_indices: &[(usize, f64)],
        popup_request: &mut Option<PopupRequest>,
    ) {
        if similar_indices.is_empty() {
            ui.label("No similar segments found.");
        }
        crate::ui::managed::scroll_area(ui, "content", egui::ScrollArea::vertical())
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (idx, score) in similar_indices {
                    if let Some(seg) = self.session.project().segments.get(*idx) {
                        ui.group(|ui| {
                            ui.horizontal(|ui| {
                                let mut label_resp = ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(format!(
                                            "{} (Score: {:.2})",
                                            self.session.project().segment_label(*idx),
                                            score
                                        ))
                                        .strong(),
                                    )
                                    .sense(egui::Sense::click()),
                                );
                                if !seg.comment.is_empty() {
                                    label_resp = label_resp.on_hover_text(&seg.comment);
                                }
                                if label_resp.secondary_clicked() {
                                    let cursor_pos = ui
                                        .ctx()
                                        .input(|i| i.pointer.interact_pos())
                                        .unwrap_or_default();
                                    *popup_request =
                                        Some(PopupRequest::SentenceMenu(*idx, cursor_pos));
                                }
                            });

                            crate::ui::managed::scroll_area(
                                ui,
                                &format!("segment:{}", self.session.project().segment_id(*idx)),
                                egui::ScrollArea::horizontal(),
                            )
                            .max_width(ui.available_width())
                            .show(ui, |ui| {
                                if let Some(action) = ui::render_clickable_tokens(
                                    ui,
                                    seg,
                                    self.session.project(),
                                    None,
                                    self.custom_font_name.is_some(),
                                ) {
                                    self.handle_ui_action(ui, action, popup_request, *idx);
                                }
                            });
                            ui.add_space(5.0);

                            if !seg.translation.is_empty() {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&seg.translation).italics(),
                                    )
                                    .wrap(),
                                );
                            }
                        });
                    }
                }
            });
    }
}
