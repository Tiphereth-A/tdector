use crate::ui::states::state::DecryptionApp;
use eframe::egui;
use tdector_app::SimilarToken;

impl DecryptionApp {
    pub(super) fn render_similar_tokens_content(
        &self,
        ui: &mut egui::Ui,
        similar_tokens: &[SimilarToken],
    ) {
        if similar_tokens.is_empty() {
            ui.label("No similar tokens found.");
        }
        let custom_font_id = egui::FontId {
            size: egui::TextStyle::Body.resolve(ui.style()).size,
            family: egui::FontFamily::Name("SentenceFont".into()),
        };
        let has_custom_font = self.custom_font_name.is_some();

        crate::ui::managed::scroll_area(ui, "content", egui::ScrollArea::vertical())
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for similar_token in similar_tokens {
                    let word = if has_custom_font {
                        egui::RichText::new(&similar_token.word).font(custom_font_id.clone())
                    } else {
                        egui::RichText::new(&similar_token.word)
                    };
                    let details = egui::Label::new(
                        egui::RichText::new(format!(
                            "Levenshtein distance: {:.2}\nLongest common substring: {:.0}",
                            similar_token.distance, similar_token.lcs_length
                        ))
                        .weak(),
                    )
                    .wrap();
                    if ui.available_width() < 260.0 {
                        ui.label(word.strong());
                        ui.add(details);
                        ui.add_space(4.0);
                    } else {
                        ui.horizontal(|ui| {
                            ui.label(word);
                            ui.add(details);
                        });
                    }
                }
            });
    }
}
