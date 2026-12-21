use eframe::egui;
use tdector_app::LookupIndex;

use crate::enums::PopupRequest;
use crate::ui::states::DecryptionApp;

#[derive(Debug, Clone)]
pub struct DefinitionPopup {
    pub word: String,
}

impl DefinitionPopup {
    pub(super) fn render(
        &self,
        app: &DecryptionApp,
        ui: &mut egui::Ui,
        definitions: &LookupIndex,
        popup_request: &mut Option<PopupRequest>,
    ) {
        let Some(indices) = definitions.as_ref().and_then(|map| map.get(&self.word)) else {
            ui.label("No definitions found.");
            return;
        };
        for &index in indices {
            app.render_lookup_row(ui, index, None, egui::RichText::strong, popup_request);
        }
    }
}
