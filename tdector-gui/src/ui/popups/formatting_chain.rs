use eframe::egui;

use crate::ui::states::state::DecryptionApp;

impl DecryptionApp {
    pub(super) fn render_formation_chain(&self, ui: &mut egui::Ui) {
        if let Some(dialog) = self.formatting_chain_popup.as_ref() {
            let token_info = self
                .session
                .project()
                .segments
                .get(dialog.sentence_idx)
                .and_then(|segment| segment.tokens.get(dialog.word_idx))
                .map(|token| {
                    (
                        token.original.clone(),
                        token.base_word.as_ref().unwrap_or(&token.original).clone(),
                    )
                });
            let chain = self
                .session
                .formation_chain(dialog.sentence_idx, dialog.word_idx);
            let font_family = if self.custom_font_name.is_some() {
                egui::FontFamily::Name("SentenceFont".into())
            } else {
                egui::FontFamily::Proportional
            };
            crate::ui::managed::scroll_area(ui, "content", egui::ScrollArea::vertical())
                .min_scrolled_height(0.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if let Some((word, base_word)) = &token_info {
                        ui.horizontal(|ui| {
                            ui.label("Word: ");
                            ui.label(egui::RichText::new(word).family(font_family.clone()));
                        });
                        ui.horizontal(|ui| {
                            ui.label("Base: ");
                            ui.label(egui::RichText::new(base_word).family(font_family.clone()));
                        });
                        ui.separator();
                    }
                    match &chain {
                        Ok(steps) if steps.is_empty() => {
                            ui.label("No formation rules applied to this word.");
                        }
                        Ok(steps) => {
                            for (index, step) in steps.iter().enumerate() {
                                ui.group(|ui| {
                                    let type_prefix = match step.rule_type {
                                        crate::enums::FormationType::Derivation => "[D]",
                                        crate::enums::FormationType::Inflection => "[I]",
                                        crate::enums::FormationType::Nonmorphological => "[N]",
                                    };
                                    ui.label(format!(
                                        "Step {}: {} {}",
                                        index + 1,
                                        type_prefix,
                                        step.description,
                                    ));
                                    ui.horizontal(|ui| {
                                        ui.label("Result: ");
                                        ui.label(
                                            egui::RichText::new(&step.result)
                                                .family(font_family.clone()),
                                        );
                                    });
                                });
                            }
                        }
                        Err(error) => {
                            ui.colored_label(egui::Color32::LIGHT_RED, error.to_string());
                        }
                    }
                });
        }
    }
}
