use eframe::egui;
use tdector_app::LookupIndex;

use crate::enums::PopupRequest;
use crate::ui::states::DecryptionApp;

#[derive(Debug, Clone)]
pub struct ReferencePopup {
    pub word: String,
}

impl ReferencePopup {
    pub(super) fn render(
        &self,
        app: &DecryptionApp,
        ui: &mut egui::Ui,
        usages: &LookupIndex,
        popup_request: &mut Option<PopupRequest>,
    ) {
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
    }
}
