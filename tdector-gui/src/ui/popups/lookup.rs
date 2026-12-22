use eframe::egui;

use crate::enums::{PopupRequest, UiAction};
use crate::ui::managed::scroll_area;
use crate::ui::states::DecryptionApp;

impl DecryptionApp {
    pub(super) fn render_lookup_row(
        &self,
        ui: &mut egui::Ui,
        index: usize,
        highlight: Option<&str>,
        style: fn(egui::RichText) -> egui::RichText,
        popup_request: &mut Option<PopupRequest>,
    ) {
        let Some(segment) = self.session.project().segments.get(index) else {
            return;
        };
        ui.horizontal(|ui| {
            let title = self.session.project().segment_label(index);
            let mut label = ui.add(egui::Label::new(title).sense(egui::Sense::click()));
            if !segment.comment.is_empty() {
                label = label.on_hover_text(&segment.comment);
            }
            if label.secondary_clicked() {
                let position = ui
                    .ctx()
                    .input(|input| input.pointer.interact_pos())
                    .unwrap_or_default();
                *popup_request = Some(PopupRequest::SentenceMenu(index, position));
            }
            ui.vertical(|ui| {
                scroll_area(
                    ui,
                    &format!("segment:{}", self.session.project().segment_id(index)),
                    egui::ScrollArea::horizontal(),
                )
                .max_width(ui.available_width())
                .show(ui, |ui| {
                    if let Some(action) = crate::ui::render_clickable_tokens(
                        ui,
                        segment,
                        self.session.project(),
                        highlight,
                        self.custom_font_name.is_some(),
                    ) {
                        self.handle_ui_action(ui, action, popup_request, index);
                    }
                });
                ui.add_space(5.0);
                ui.add(egui::Label::new(style(egui::RichText::new(&segment.translation))).wrap());
            });
        });
        ui.separator();
    }

    pub(crate) fn handle_ui_action(
        &self,
        ui: &egui::Ui,
        action: UiAction,
        popup_request: &mut Option<PopupRequest>,
        sentence_idx: usize,
    ) {
        let cursor = || {
            ui.ctx()
                .input(|input| input.pointer.interact_pos())
                .unwrap_or_default()
        };
        match action {
            UiAction::ShowDefinition(word) => {
                *popup_request = Some(PopupRequest::Definition(word.to_string()));
            }
            UiAction::ShowReference(word) => {
                *popup_request = Some(PopupRequest::Reference(word.to_string()));
            }
            UiAction::ShowWordMenu(word, word_idx) => {
                *popup_request = Some(PopupRequest::WordMenu(
                    word.to_string(),
                    sentence_idx,
                    word_idx,
                    cursor(),
                ));
            }
            UiAction::ShowSentenceMenu(index) => {
                *popup_request = Some(PopupRequest::SentenceMenu(index, cursor()));
            }
            UiAction::ShowSimilar(number) => {
                *popup_request = Some(PopupRequest::Similar(number - 1));
            }
            UiAction::Filter(text) => {
                *popup_request = Some(PopupRequest::Filter(text.to_string()));
            }
            UiAction::None => {}
        }
    }
}
