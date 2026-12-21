use eframe::egui;
use tdector_app::LookupIndex;

use super::lookup::{PopupAction, show_lookup_window};
use crate::consts::ui::POPUP_DEFINITION_HEIGHT;
use crate::enums::{PinnedPopup, PopupRequest};
use crate::ui::popup_utils::create_popup_title;
use crate::ui::states::DecryptionApp;

#[derive(Debug, Clone)]
pub struct DefinitionPopup {
    pub word: String,
}

impl DefinitionPopup {
    pub(super) fn show(
        &self,
        app: &DecryptionApp,
        ctx: &egui::Context,
        definitions: &LookupIndex,
        pinned: Option<u64>,
        popup_request: &mut Option<PopupRequest>,
    ) -> PopupAction {
        let prefix = if pinned.is_some() {
            "📌 Definition: "
        } else {
            "Definition: "
        };
        let title = create_popup_title(prefix, &self.word, app.custom_font_name.is_some());
        let window = app
            .popup_window("definition", pinned, title)
            .id(egui::Id::unique("def_popup"))
            .default_height(POPUP_DEFINITION_HEIGHT);
        show_lookup_window(window, ctx, pinned, |ui| {
            let Some(indices) = definitions.as_ref().and_then(|map| map.get(&self.word)) else {
                ui.label("No definitions found.");
                return;
            };
            for &index in indices {
                app.render_lookup_row(ui, index, None, egui::RichText::strong, popup_request);
            }
        })
    }
}

impl DecryptionApp {
    pub(super) fn render_definition_popup(
        &mut self,
        ctx: &egui::Context,
        definitions: &LookupIndex,
        popup_request: &mut Option<PopupRequest>,
    ) {
        if let Some(popup) = self.definition_popup.take() {
            match popup.show(self, ctx, definitions, None, popup_request) {
                PopupAction::Keep => self.definition_popup = Some(popup),
                PopupAction::Close => {}
                PopupAction::Pin => {
                    self.pinned_popups
                        .push(PinnedPopup::Definition(popup, self.next_popup_id));
                    self.next_popup_id += 1;
                }
            }
        }
    }
}
