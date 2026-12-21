use eframe::egui;

use crate::consts::ui::POPUP_WIDTH;
use crate::enums::{PopupRequest, UiAction};
use crate::ui::managed::{ManagedWindow, scroll_area};
use crate::ui::states::DecryptionApp;

pub(super) enum PopupAction {
    Keep,
    Pin,
    Close,
}

pub(super) fn show_lookup_window(
    mut window: ManagedWindow<'_>,
    ctx: &egui::Context,
    pinned: Option<u64>,
    content: impl FnOnce(&mut egui::Ui),
) -> PopupAction {
    if let Some(id) = pinned {
        window = window.id(egui::Id::unique(id));
    }
    let mut open = true;
    let mut action = PopupAction::Keep;
    window
        .open(&mut open)
        .default_width(POPUP_WIDTH)
        .show(ctx, |ui| {
            if pinned.is_none() {
                if ui.button("📌 Pin").clicked() {
                    action = PopupAction::Pin;
                }
                ui.separator();
            }
            scroll_area(ui, "content", egui::ScrollArea::vertical())
                .auto_shrink([false, false])
                .show(ui, content);
        });
    if open { action } else { PopupAction::Close }
}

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

    pub(super) fn handle_ui_action(
        &self,
        ui: &egui::Ui,
        action: UiAction,
        popup_request: &mut Option<PopupRequest>,
        sentence_idx: usize,
    ) {
        match action {
            UiAction::ShowDefinition(word) => {
                *popup_request = Some(PopupRequest::Definition(word.to_string()));
            }
            UiAction::ShowReference(word) => {
                *popup_request = Some(PopupRequest::Reference(word.to_string()));
            }
            UiAction::ShowWordMenu(word, word_idx) => {
                let cursor_pos = ui
                    .ctx()
                    .input(|input| input.pointer.interact_pos())
                    .unwrap_or_default();
                *popup_request = Some(PopupRequest::WordMenu(
                    word.to_string(),
                    sentence_idx,
                    word_idx,
                    cursor_pos,
                ));
            }
            UiAction::Filter(text) => {
                *popup_request = Some(PopupRequest::Filter(text.to_string()));
            }
            _ => {}
        }
    }
}
