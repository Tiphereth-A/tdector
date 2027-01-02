use eframe::egui;
use tdector_core::project::Word;

use crate::ui::popup_utils::create_popup_title;
use crate::ui::states::state::DecryptionApp;

impl DecryptionApp {
    pub(super) fn render_formatting_chain_popup(&mut self, ctx: &egui::Context) {
        let mut should_close = false;

        if let Some(dialog) = self.formatting_chain_popup.as_ref() {
            let mut open = true;
            let project = self.session.project();
            let token = project
                .segments
                .get(dialog.sentence_idx)
                .and_then(|segment| segment.tokens.get(dialog.word_idx));
            let path: Vec<_> = token
                .into_iter()
                .flat_map(|token| project.words.ancestors(token.word_id))
                .collect();
            let chain = self
                .session
                .formation_chain(dialog.sentence_idx, dialog.word_idx);
            let title_text = token
                .map(|token| token.original.as_str())
                .unwrap_or("Formatting Chain");
            let title = create_popup_title(
                "Formatting Chain: ",
                title_text,
                self.custom_font_name.is_some(),
            );

            self.popup_window("formation-chain", None, title)
                .id(egui::Id::unique("formatting_chain_popup"))
                .open(&mut open)
                .default_width(420.0)
                .default_height(260.0)
                .show(ctx, |ui| {
                    let font_family = if self.custom_font_name.is_some() {
                        egui::FontFamily::Name("SentenceFont".into())
                    } else {
                        egui::FontFamily::Proportional
                    };
                    let show_word = |ui: &mut egui::Ui, word: &Word| {
                        ui.label(egui::RichText::new(&word.spelling).family(font_family.clone()));
                        if let Some(number) = project.words.copy_number(&word.spelling, word.id) {
                            ui.strong(format!("#{number}"));
                        }
                    };
                    if let (Some(word), Some(base_word)) = (path.first(), path.last()) {
                        ui.horizontal(|ui| {
                            ui.label("Word: ");
                            show_word(ui, word);
                        });
                        ui.horizontal(|ui| {
                            ui.label("Base: ");
                            show_word(ui, base_word);
                        });
                        ui.separator();
                    }
                    match &chain {
                        Ok(steps) if steps.is_empty() => {
                            ui.label("No formation rules applied to this word.");
                        }
                        Ok(steps) => {
                            crate::ui::managed::scroll_area(
                                ui,
                                "content",
                                egui::ScrollArea::vertical(),
                            )
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                // Steps run from the root's first child to the selected word.
                                let results = path.iter().rev().skip(1);
                                for (index, (step, result)) in steps.iter().zip(results).enumerate()
                                {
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
                                            show_word(ui, result);
                                        });
                                    });
                                }
                            });
                        }
                        Err(error) => {
                            ui.colored_label(egui::Color32::LIGHT_RED, error.to_string());
                        }
                    }
                });
            if !open {
                should_close = true;
            }
        }
        if should_close {
            self.formatting_chain_popup = None;
        }
    }
}
