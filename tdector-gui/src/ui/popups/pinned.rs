use tdector_app::LookupIndex;

use eframe::egui;

use super::lookup::PopupAction;
use crate::consts::ui::{POPUP_SIMILAR_HEIGHT, POPUP_WIDTH};
use crate::enums::{PinnedPopup, PopupRequest};
use crate::ui::states::state::DecryptionApp;

impl DecryptionApp {
    pub(crate) fn render_pinned_popups(
        &mut self,
        ctx: &egui::Context,
        headword_lookup: &LookupIndex,
        usage_lookup: &LookupIndex,
        popup_request: &mut Option<PopupRequest>,
    ) {
        let mut pinned_to_remove = Vec::new();

        for (i, popup) in self.pinned_popups.iter().enumerate() {
            let mut open = true;
            match popup {
                PinnedPopup::Definition(popup, id) => {
                    open = !matches!(
                        popup.show(self, ctx, headword_lookup, Some(*id), popup_request),
                        PopupAction::Close
                    );
                }
                PinnedPopup::Reference(popup, id) => {
                    open = !matches!(
                        popup.show(self, ctx, usage_lookup, Some(*id), popup_request),
                        PopupAction::Close
                    );
                }
                PinnedPopup::Similar(_target_idx, similar_indices, id, title) => {
                    self.popup_window("similar-segments", Some(*id), title.as_str())
                        .id(egui::Id::unique(id))
                        .open(&mut open)
                        .default_width(POPUP_WIDTH)
                        .default_height(POPUP_SIMILAR_HEIGHT)
                        .show(ctx, |ui| {
                            self.render_similar_content(
                                ui,
                                similar_indices.as_slice(),
                                popup_request,
                                Some(*id),
                            );
                        });
                }
            }
            if !open {
                pinned_to_remove.push(i);
            }
        }

        for i in pinned_to_remove.iter().rev() {
            self.pinned_popups.remove(*i);
        }
    }
}
