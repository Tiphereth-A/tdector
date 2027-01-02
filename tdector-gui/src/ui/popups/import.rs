use eframe::egui;
use egui::{Align, Color32, Layout, RichText, ScrollArea, TextEdit};

use crate::ui::managed::{control_id, focus_response, scroll_area};
use crate::ui::states::DecryptionApp;
use crate::ui::states::import::{ImportDialog, ImportFile, ImportTarget, Source, Tokenizer};

impl DecryptionApp {
    pub(crate) fn render_import_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.pending_import.take() else {
            return;
        };
        let mut open = true;
        let mut pick = None;
        let mut cancel = false;
        let mut apply = false;
        self.popup_window("import-options", None, "New Project")
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .collapsible(false)
            .resizable(true)
            .default_width(980.0)
            .default_height(540.0)
            .open(&mut open)
            .show(ctx, |ui| {
                let footer = 44.0 + ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
                let height = (ui.available_height() - footer).max(200.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), height),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ScrollArea::horizontal()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width().max(720.0));
                                ui.columns_const(|[inputs, tokenizer]| {
                                    inputs.columns_const(|[sentences, dictionary]| {
                                        if dialog.source_column(sentences, Source::Sentences) {
                                            pick = Some(ImportTarget::Text(Source::Sentences));
                                        }
                                        if dialog.source_column(dictionary, Source::Dictionary) {
                                            pick = Some(ImportTarget::Text(Source::Dictionary));
                                        }
                                    });
                                    if dialog.tokenizer_column(tokenizer) {
                                        pick = Some(ImportTarget::Script);
                                    }
                                });
                            });
                    },
                );
                ui.separator();
                let keep = ui.checkbox(
                    &mut dialog.replace_text,
                    "Keep vocabulary, word comments and formation rules from the current project",
                );
                focus_response(ui, "replace-text", &keep);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let size = egui::vec2(84.0, 26.0);
                    apply = ui
                        .add_enabled(
                            dialog.can_import(),
                            egui::Button::new(RichText::new("Create project").strong())
                                .fill(ui.visuals().selection.bg_fill)
                                .min_size(size),
                        )
                        .clicked();
                    cancel = ui.add_sized(size, egui::Button::new("Cancel")).clicked();
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(egui::Label::new("Click a line to preview its tokens. The first token is the keyword. Repeated keywords get separate copies.").truncate());
                    });
                });
            });

        if !open || cancel {
            return;
        }
        self.pending_import = Some(dialog);
        if let Some(target) = pick {
            self.pick_import_file(target, ctx);
        } else if apply && let Err(error) = self.apply_import(ctx) {
            self.error_message = Some(error.to_string());
        }
    }
}

impl ImportDialog {
    fn import_button(&self, ui: &mut egui::Ui, label: &str) -> bool {
        ui.add_enabled(
            self.pending_read.is_none(),
            egui::Button::new(label).min_size(egui::vec2(ui.available_width(), 26.0)),
        )
        .clicked()
    }

    fn source_column(&mut self, ui: &mut egui::Ui, source: Source) -> bool {
        let label = match source {
            Source::Sentences => "Import sentences...",
            Source::Dictionary => "Import dictionary items...",
        };
        let pick = self.import_button(ui, label);

        let file = self.file(source);
        let mut clear = false;
        ui.horizontal(|ui| {
            if file.name.is_empty() {
                ui.weak("No file selected");
            } else {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    clear = ui.small_button("×").on_hover_text("Remove file").clicked();
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(egui::Label::new(&file.name).truncate())
                            .on_hover_text(&file.name);
                    });
                });
            }
        });
        ui.strong(format!("Preview ({} total)", file.count()));
        let mut select = None;
        pane(ui, |ui| {
            let rows =
                scroll_area(ui, source.label(), ScrollArea::vertical()).auto_shrink([false, false]);
            let height = ui.spacing().interact_size.y.max(
                ui.text_style_height(&egui::TextStyle::Button)
                    + 2.0 * ui.spacing().button_padding.y,
            );
            rows.show_rows(ui, height, file.count(), |ui, range| {
                for i in range {
                    let text = file.line(i);
                    let selected = self.selected == Some((source, i));
                    if ui
                        .add(egui::Button::selectable(selected, text).truncate())
                        .on_hover_text(text)
                        .clicked()
                    {
                        select = Some(i);
                    }
                }
            });
        });
        if clear {
            self.set_file(source, ImportFile::default());
        } else if let Some(index) = select {
            self.select_line(source, index);
        }
        pick
    }

    fn tokenizer_column(&mut self, ui: &mut egui::Ui) -> bool {
        let before = self.tokenizer;
        let pick = ui
            .horizontal(|ui| {
                ui.set_height(26.0);
                ui.strong("Tokenizer");
                let show_import = self.tokenizer == Tokenizer::Custom;
                let mut width = ui.available_width();
                if show_import {
                    width -= (width * 0.30).max(104.0) + ui.spacing().item_spacing.x;
                }
                let response = egui::ComboBox::from_id_salt("tokenizer")
                    .width(width)
                    .truncate()
                    .selected_text(self.tokenizer.label())
                    .show_ui(ui, |ui| {
                        for choice in [Tokenizer::Words, Tokenizer::Characters, Tokenizer::Custom] {
                            ui.selectable_value(&mut self.tokenizer, choice, choice.label());
                        }
                    });
                focus_response(ui, "tokenizer", &response.response);
                show_import && self.import_button(ui, "Import script...")
            })
            .inner;
        let changed = ui
            .horizontal(|ui| {
                ui.label("Test text");
                ui.add(
                    TextEdit::singleline(&mut self.test_text)
                        .id(control_id(ui, "test-text"))
                        .hint_text("Select a line or type sample text")
                        .desired_width(f32::INFINITY),
                )
                .changed()
            })
            .inner;
        if changed {
            self.selected = None;
        }
        let layout = Layout::top_down_justified(Align::Min);
        let size = ui.available_size();
        ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Min), |ui| {
            // Leave room for the indented lines in the built-in character script.
            let width = (size.x - ui.spacing().item_spacing.x) * 0.60;
            let edited = ui
                .allocate_ui_with_layout(egui::vec2(width, size.y), layout, |ui| {
                    self.script_pane(ui)
                })
                .inner;
            if edited || changed || before != self.tokenizer {
                self.refresh_preview();
            }
            ui.allocate_ui_with_layout(ui.available_size(), layout, |ui| {
                ui.strong("Token preview");
                pane(ui, |ui| {
                    scroll_area(ui, "preview", ScrollArea::vertical())
                        .auto_shrink([false, false])
                        .show(ui, |ui| match &self.preview {
                            Err(error) => {
                                ui.colored_label(ui.visuals().error_fg_color, error.to_string());
                            }
                            Ok(line) if line.tokens.is_empty() => {
                                ui.weak("No tokens");
                            }
                            Ok(line) => show_tokens(ui, line),
                        });
                });
            });
        });
        pick
    }

    fn script_pane(&mut self, ui: &mut egui::Ui) -> bool {
        let custom = self.tokenizer == Tokenizer::Custom;
        ui.strong(if custom {
            "Script (Rhai)"
        } else {
            "Script (read-only)"
        })
        .on_hover_text(
            r#"Return [0, word] or [1, separator] pairs. Words default to one space apart. Use [1, ". "] for a period and space or [1, ""] to join words."#,
        );
        pane(ui, |ui| {
            let scroll = if custom {
                ScrollArea::vertical()
            } else {
                ScrollArea::both()
            };
            scroll_area(ui, "script", scroll)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let font = egui::FontId::monospace(12.0);
                    if !custom {
                        let rule = self.rule();
                        let code = RichText::new(rule.command.trim()).font(font);
                        ui.add(egui::Label::new(code).extend());
                        return false;
                    }
                    ui.add(
                        TextEdit::multiline(&mut self.custom_script)
                            .id(control_id(ui, "script"))
                            .code_editor()
                            .font(font)
                            .frame(egui::Frame::NONE)
                            .desired_width(f32::INFINITY)
                            .min_size(ui.available_size()),
                    )
                    .changed()
                })
                .inner
        })
    }
}

impl Tokenizer {
    fn label(self) -> &'static str {
        match self {
            Self::Words => "Word-based (Spaces)",
            Self::Characters => "Character-based",
            Self::Custom => "Custom Script",
        }
    }
}

fn pane<R>(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::group(ui.style())
        .fill(ui.visuals().extreme_bg_color)
        .inner_margin(6)
        .show(ui, contents)
        .inner
}

fn show_tokens(ui: &mut egui::Ui, line: &tdector_eval::TokenizedLine) {
    let colors = if ui.visuals().dark_mode {
        [Color32::from_rgb(27, 68, 99), Color32::from_rgb(26, 81, 68)]
    } else {
        [
            Color32::from_rgb(203, 229, 252),
            Color32::from_rgb(196, 240, 222),
        ]
    };
    let font = egui::FontId::monospace(13.0);
    let has_separator = ui.fonts_mut(|fonts| fonts.has_glyph(&font, '\u{2423}'));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 5.0);
        for (i, token) in line.tokens.iter().enumerate() {
            if i > 0 && !line.separators.contains_key(&(i - 1)) {
                if has_separator {
                    ui.label(RichText::new("\u{2423}").font(font.clone()));
                } else {
                    // Some platforms lack OPEN BOX in their configured fonts.
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(10.0, 12.0), egui::Sense::hover());
                    let (a, b) = (rect.left_bottom(), rect.right_bottom());
                    let up = egui::vec2(0.0, -4.0);
                    ui.painter().add(egui::Shape::line(
                        vec![a + up, a, b, b + up],
                        egui::Stroke::new(1.1, ui.visuals().strong_text_color()),
                    ));
                }
            }
            let plain = egui::TextFormat::simple(font.clone(), ui.visuals().text_color());
            let mut label = egui::text::LayoutJob::default();
            if i == 0 && !line.leading_separator.is_empty() {
                label.append(&line.leading_separator, 0.0, plain.clone());
            }
            label.append(
                token,
                0.0,
                egui::TextFormat {
                    background: colors[i % colors.len()],
                    color: ui.visuals().strong_text_color(),
                    ..plain.clone()
                },
            );
            if let Some(suffix) = line.separators.get(&i) {
                label.append(suffix, 0.0, plain);
            }
            ui.label(label);
        }
    });
}
