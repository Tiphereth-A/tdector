use eframe::egui;
use tdector_app::LookupIndex;

use super::lookup::{PopupAction, show_lookup_window};
use crate::consts::ui::POPUP_REFERENCE_HEIGHT;
use crate::enums::{PinnedPopup, PopupRequest};
use crate::ui::popup_utils::create_popup_title;
use crate::ui::states::DecryptionApp;

#[derive(Debug, Clone)]
pub struct ReferencePopup {
    pub word: String,
}

impl ReferencePopup {
    pub(super) fn show(
        &self,
        app: &DecryptionApp,
        ctx: &egui::Context,
        usages: &LookupIndex,
        pinned: Option<u64>,
        popup_request: &mut Option<PopupRequest>,
    ) -> PopupAction {
        let prefix = if pinned.is_some() {
            "📌 References: "
        } else {
            "References: "
        };
        let title = create_popup_title(prefix, &self.word, app.custom_font_name.is_some());
        let window = app
            .popup_window("references", pinned, title)
            .id(egui::Id::unique("ref_popup"))
            .default_height(POPUP_REFERENCE_HEIGHT);
        show_lookup_window(window, ctx, pinned, |ui| {
            let Some(indices) = usages.as_ref().and_then(|map| map.get(&self.word)) else {
                ui.label("No usages found.");
                return;
            };
            for &index in indices {
                app.render_lookup_row(
                    ui,
                    index,
                    Some(&self.word),
                    egui::RichText::weak,
                    popup_request,
                );
            }
        })
    }
}

impl DecryptionApp {
    pub(super) fn render_reference_popup(
        &mut self,
        ctx: &egui::Context,
        usages: &LookupIndex,
        popup_request: &mut Option<PopupRequest>,
    ) {
        if let Some(popup) = self.reference_popup.take() {
            match popup.show(self, ctx, usages, None, popup_request) {
                PopupAction::Keep => self.reference_popup = Some(popup),
                PopupAction::Close => {}
                PopupAction::Pin => {
                    self.pinned_popups
                        .push(PinnedPopup::Reference(popup, self.next_popup_id));
                    self.next_popup_id += 1;
                }
            }
        }
    }
}
