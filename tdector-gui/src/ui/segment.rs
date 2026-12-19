use std::sync::Arc;
use tdector_app::{Command, annotate_token};

use eframe::egui;

use crate::consts::{
    colors::{FONT_DARK, FONT_LIGHT, GLOSSBOX, GLOSSBOX_BYFORMATION, SENTENCEBOX},
    ui::{
        BOX_STROKE_WIDTH, GLOSS_BOX_EXTRA_WIDTH, GLOSS_BOX_INNER_MARGIN, GLOSS_BOX_LAYOUT_EXTRA,
        GLOSS_BOX_MIN_WIDTH, GLOSS_BOX_ROUNDING, GLOSS_FONT_SIZE, SEGMENT_SPACING_X,
        SEGMENT_VERTICAL_SPACING, TOKEN_FONT_SIZE, TOKEN_SPACING_X, TOKEN_SPACING_Y,
        TRANSLATION_BOX_INNER_MARGIN, TRANSLATION_BOX_ROUNDING, TRANSLATION_BOX_ROWS,
        TRANSLATION_BOX_STROKE_WIDTH,
    },
};
use crate::enums::UiAction;
use crate::ui::highlight::render_token_label;
use tdector_core::libs::{Project, Segment};

/// Only the word participates in search highlighting and word-menu clicks.
fn render_word(
    ui: &mut egui::Ui,
    segment: &Segment,
    index: usize,
    query: Option<&str>,
    font: egui::FontId,
    color: egui::Color32,
) -> egui::Response {
    let (prefix, word, suffix) = segment.word_parts(index);
    if prefix.is_empty() && suffix.is_empty() {
        return render_token_label(ui, word, query, font, color);
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let separator = |ui: &mut egui::Ui, text: &str| {
            if !text.is_empty() {
                ui.add(
                    egui::Label::new(egui::RichText::new(text).font(font.clone()).color(color))
                        .extend(),
                );
            }
        };
        separator(ui, prefix);
        let response = render_token_label(ui, word, query, font.clone(), color);
        separator(ui, suffix);
        response
    })
    .inner
}

pub fn render_clickable_tokens(
    ui: &mut egui::Ui,
    segment: &Segment,
    project: &Project,
    highlight_token: Option<&str>,
    use_custom_font: bool,
) -> Option<UiAction> {
    let mut clicked_action = None;

    let font_family = if use_custom_font {
        egui::FontFamily::Name("SentenceFont".into())
    } else {
        egui::FontFamily::Proportional
    };

    let text_color = if ui.visuals().dark_mode {
        FONT_DARK
    } else {
        FONT_LIGHT
    };

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = TOKEN_SPACING_X;
        ui.spacing_mut().item_spacing.y = TOKEN_SPACING_Y;
        for (word_idx, token) in segment.tokens.iter().enumerate() {
            let text = &token.original;

            let annotation = annotate_token(project, token);
            let comment = &annotation.display_comment;
            let gloss_owned = if annotation.formation_descriptions.is_empty() {
                annotation.base_gloss.clone()
            } else {
                format!(
                    "{} ({})",
                    annotation.base_gloss,
                    annotation.formation_descriptions.join(" + ")
                )
            };

            ui.vertical(|ui| {
                let gloss_richtext = egui::RichText::new(gloss_owned)
                    .family(egui::FontFamily::Proportional)
                    .size(GLOSS_FONT_SIZE)
                    .color(text_color);

                let gloss_resp = ui.add(egui::Label::new(gloss_richtext).extend());

                if !comment.is_empty() {
                    gloss_resp.on_hover_text(comment);
                }

                let mut resp = render_word(
                    ui,
                    segment,
                    word_idx,
                    highlight_token.filter(|word| *word == text),
                    egui::FontId::new(TOKEN_FONT_SIZE, font_family.clone()),
                    text_color,
                );

                if !comment.is_empty() {
                    resp = resp.on_hover_text(comment);
                }

                if resp.clicked() {
                    clicked_action = Some(UiAction::Filter(Arc::from(text.as_str())));
                } else if resp.secondary_clicked() {
                    clicked_action =
                        Some(UiAction::ShowWordMenu(Arc::from(text.as_str()), word_idx));
                }
            });
        }
    });
    clicked_action
}

pub fn render_segment(
    ui: &mut egui::Ui,
    segment: &Segment,
    project: &Project,
    seg_num: usize,
    highlight: Option<&str>,
    use_custom_font: bool,
    commands: &mut Vec<Command>,
) -> UiAction {
    let mut action = UiAction::None;
    ui.group(|ui| {
        let title = egui::RichText::new(project.segment_label(seg_num - 1)).weak();
        let mut title_resp = ui.add(egui::Label::new(title).sense(egui::Sense::click()));

        if !segment.comment.is_empty() {
            title_resp = title_resp.on_hover_text(&segment.comment);
        }

        if title_resp.secondary_clicked() {
            action = UiAction::ShowSentenceMenu(seg_num - 1);
        }

        crate::ui::managed::scroll_area(
            ui,
            &format!("segment:{}", seg_num - 1),
            egui::ScrollArea::horizontal(),
        )
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = SEGMENT_SPACING_X;
                for word_idx in 0..segment.tokens.len() {
                    let token_action = render_token_column(
                        ui,
                        segment,
                        project,
                        highlight,
                        use_custom_font,
                        word_idx,
                        seg_num - 1,
                        commands,
                    );

                    match token_action {
                        UiAction::Filter(_) => action = token_action,
                        UiAction::ShowSimilar(_) => action = token_action,
                        UiAction::ShowDefinition(_) => action = token_action,
                        UiAction::ShowReference(_) => action = token_action,
                        UiAction::ShowSentenceMenu(_) => action = token_action,
                        UiAction::ShowWordMenu(word, _) => {
                            action = UiAction::ShowWordMenu(word, word_idx);
                        }
                        UiAction::None => {}
                    }
                }
            });
        });

        ui.add_space(SEGMENT_VERTICAL_SPACING);

        if let Some(translation) = render_translation_box(ui, segment, seg_num - 1) {
            commands.push(Command::SetTranslation {
                segment: seg_num - 1,
                translation,
            });
        }
    });

    action
}

fn render_token_column(
    ui: &mut egui::Ui,
    segment: &Segment,
    project: &Project,
    highlight: Option<&str>,
    use_custom_font: bool,
    word_idx: usize,
    segment_idx: usize,
    commands: &mut Vec<Command>,
) -> UiAction {
    let token = &segment.tokens[word_idx];
    let annotation = annotate_token(project, token);
    let comment = &annotation.display_comment;
    let has_rule = annotation.is_derived;
    let gloss = if annotation.formation_descriptions.is_empty() {
        annotation.base_gloss.clone()
    } else {
        format!(
            "{} ({})",
            annotation.base_gloss,
            annotation.formation_descriptions.join("; ")
        )
    };

    let default_font_id = egui::TextStyle::Body.resolve(ui.style());
    let token_font_id = if use_custom_font {
        egui::FontId {
            size: TOKEN_FONT_SIZE,
            family: egui::FontFamily::Name("SentenceFont".into()),
        }
    } else {
        egui::FontId {
            size: TOKEN_FONT_SIZE,
            family: default_font_id.family.clone(),
        }
    };

    let original_width = ui
        .painter()
        .layout_no_wrap(
            token.original.as_str().into(),
            token_font_id.clone(),
            egui::Color32::PLACEHOLDER,
        )
        .rect
        .width();
    let gloss_width = ui
        .painter()
        .layout_no_wrap(
            gloss.as_str().into(),
            default_font_id.clone(),
            egui::Color32::PLACEHOLDER,
        )
        .rect
        .width();

    let width = (original_width.max(gloss_width) + GLOSS_BOX_EXTRA_WIDTH).max(GLOSS_BOX_MIN_WIDTH);
    // TextEdit enforces the theme's minimum interaction height even without a frame.
    let line_height =
        ui.text_style_height(&egui::TextStyle::Body) + ui.spacing().extra_text_line_spacing;
    let gloss_size = egui::vec2(width, line_height.max(ui.spacing().interact_size.y));

    let text_color = if ui.visuals().dark_mode {
        FONT_DARK
    } else {
        FONT_LIGHT
    };

    let mut action = UiAction::None;

    ui.allocate_ui_with_layout(
        egui::vec2(width + GLOSS_BOX_LAYOUT_EXTRA, 0.0),
        egui::Layout::top_down(egui::Align::LEFT),
        |ui| {
            let box_color = if gloss.is_empty() {
                ui.visuals().text_color()
            } else if has_rule {
                GLOSSBOX_BYFORMATION
            } else {
                GLOSSBOX
            };

            egui::Frame::NONE
                .stroke(egui::Stroke::new(BOX_STROKE_WIDTH, box_color))
                .inner_margin(GLOSS_BOX_INNER_MARGIN)
                .corner_radius(GLOSS_BOX_ROUNDING)
                .show(ui, |ui| {
                    if has_rule {
                        let label_resp = ui.add_sized(
                            gloss_size,
                            egui::Label::new(egui::RichText::new(&gloss).color(text_color))
                                .truncate(),
                        );

                        if !comment.is_empty() {
                            label_resp.on_hover_text(comment);
                        }
                    } else {
                        let mut current_gloss = annotation.base_gloss.clone();

                        let edit_resp = ui.add_sized(
                            gloss_size,
                            egui::TextEdit::singleline(&mut current_gloss)
                                .id(crate::ui::managed::control_id(
                                    ui,
                                    &format!("segment:{segment_idx}:token:{word_idx}:gloss"),
                                ))
                                .text_color(text_color)
                                .align(egui::Align2::LEFT_CENTER)
                                .frame(egui::Frame::NONE),
                        );

                        if edit_resp.changed() {
                            commands.push(Command::SetGloss {
                                word: annotation.base_word.clone(),
                                meaning: current_gloss,
                            });
                        }

                        if !comment.is_empty() {
                            edit_resp.on_hover_text(comment);
                        }
                    }
                });

            let mut label_resp =
                render_word(ui, segment, word_idx, highlight, token_font_id, text_color);

            if !comment.is_empty() {
                label_resp = label_resp.on_hover_text(comment);
            }

            if label_resp.clicked() {
                action = UiAction::Filter(Arc::from(token.original.as_str()));
            } else if label_resp.secondary_clicked() {
                action = UiAction::ShowWordMenu(Arc::from(token.original.as_str()), word_idx);
            }
        },
    );
    action
}

fn render_translation_box(
    ui: &mut egui::Ui,
    segment: &Segment,
    segment_idx: usize,
) -> Option<String> {
    let mut translation = segment.translation.clone();
    let changed = egui::Frame::NONE
        .stroke(egui::Stroke::new(TRANSLATION_BOX_STROKE_WIDTH, SENTENCEBOX))
        .inner_margin(TRANSLATION_BOX_INNER_MARGIN)
        .corner_radius(TRANSLATION_BOX_ROUNDING)
        .show(ui, |ui| {
            let text_color = if ui.visuals().dark_mode {
                FONT_DARK
            } else {
                FONT_LIGHT
            };
            let mut layouter = |ui: &egui::Ui, string: &dyn egui::TextBuffer, wrap_width: f32| {
                let font_id = egui::TextStyle::Body.resolve(ui.style());
                ui.painter()
                    .layout(string.as_str().to_owned(), font_id, text_color, wrap_width)
            };

            ui.add(
                egui::TextEdit::multiline(&mut translation)
                    .id(crate::ui::managed::control_id(
                        ui,
                        &format!("segment:{segment_idx}:translation"),
                    ))
                    .desired_width(f32::INFINITY)
                    .desired_rows(TRANSLATION_BOX_ROWS)
                    .frame(egui::Frame::NONE)
                    .layouter(&mut layouter),
            )
            .changed()
        })
        .inner;
    changed.then_some(translation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::consts::colors::{HIGHLIGHT_BG, HIGHLIGHT_FG};
    use tdector_core::libs::Token;

    #[test]
    fn separator_is_visible_without_widening_or_adding_a_gloss_box() {
        let mut project = Project::default();
        project.vocabulary.insert("lela".into(), "x".into());
        let token = Token {
            original: "lela".into(),
            ..Default::default()
        };
        let segment = Segment {
            tokens: vec![token.clone(), token],
            separators: [(0, ".".into())].into(),
            ..Default::default()
        };
        let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
            render_segment(
                ui,
                &segment,
                &project,
                1,
                Some("a."),
                false,
                &mut Vec::new(),
            );
            render_clickable_tokens(ui, &segment, &project, Some("lela"), false);
        });
        output.textures_delta.clear();
        let mut widths = Vec::new();
        let mut labels = Vec::new();
        let mut highlights = 0;
        for shape in output.shapes {
            match shape.shape {
                egui::Shape::Rect(rect) if rect.stroke.color == GLOSSBOX => {
                    widths.push(rect.rect.width());
                }
                egui::Shape::Rect(rect) if rect.fill == HIGHLIGHT_BG => highlights += 1,
                egui::Shape::Text(text) if matches!(text.galley.text(), "lela" | ".") => {
                    labels.push(text.galley.text().to_owned());
                }
                _ => {}
            }
        }
        assert_eq!(labels, ["lela", ".", "lela", "lela", ".", "lela"]);
        assert_eq!(highlights, 2, "only the two lexical matches in references");
        assert_eq!(widths.len(), 2);
        assert_eq!(widths[0], widths[1]);
    }

    #[test]
    fn formed_and_plain_words_share_gloss_height_and_baseline() {
        let mut project = Project::default();
        project.vocabulary.insert("cat".into(), "feline".into());
        project.formation_rules.push(tdector_eval::FormationRule {
            description: "plural".into(),
            rule_type: tdector_eval::FormationType::Inflection,
            command: r#"fn transform(word) { word + "s" }"#.into(),
            cached_ast: Default::default(),
        });
        let segment = Segment {
            tokens: vec![
                Token {
                    original: "cat".into(),
                    ..Default::default()
                },
                Token {
                    original: "cats".into(),
                    base_word: Some("cat".into()),
                    formation_rule_indices: vec![0],
                },
            ],
            ..Default::default()
        };

        let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
            render_segment(ui, &segment, &project, 1, None, false, &mut Vec::new());
        });
        output.textures_delta.clear();
        let mut boxes = Vec::new();
        let mut words = Vec::new();
        let mut glosses = Vec::new();
        for shape in output.shapes {
            match shape.shape {
                egui::Shape::Rect(rect)
                    if matches!(rect.stroke.color, GLOSSBOX | GLOSSBOX_BYFORMATION) =>
                {
                    boxes.push(rect.rect.y_range());
                }
                egui::Shape::Text(text) => {
                    let bounds = text.galley.rect.translate(text.pos.to_vec2()).y_range();
                    match text.galley.text() {
                        "cat" | "cats" => words.push(bounds),
                        "feline" | "feline (plural)" => glosses.push(bounds),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        assert_eq!(boxes.len(), 2);
        assert_eq!(boxes[0], boxes[1]);
        assert_eq!(words.len(), 2);
        assert_eq!(words[0], words[1]);
        assert_eq!(glosses.len(), 2);
        assert_eq!(glosses[0], glosses[1]);
    }

    #[test]
    fn reference_highlight_covers_the_word_under_a_centered_mark() {
        let ctx = egui::Context::default();
        crate::platform::register_custom_font(
            &ctx,
            include_bytes!("../../../sample/epigraph.otf").to_vec(),
        );
        // Epigraph's plural “god” ends with a zero-advance mark centered over two glyphs.
        let word = "\u{f0015}\u{f000a}\u{f0001}";
        let segment = Segment {
            tokens: vec![Token {
                original: word.into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut output = ctx.run_ui(Default::default(), |ui| {
            render_clickable_tokens(ui, &segment, &Project::default(), Some(word), true);
        });
        output.textures_delta.clear();

        let mut background = egui::Rect::NOTHING;
        let mut glyphs = egui::Rect::NOTHING;
        for shape in ctx.tessellate(output.shapes, output.pixels_per_point) {
            if let egui::epaint::Primitive::Mesh(mesh) = shape.primitive {
                for vertex in mesh.vertices {
                    if vertex.color == HIGHLIGHT_BG {
                        background.extend_with(vertex.pos);
                    } else if vertex.color == HIGHLIGHT_FG {
                        glyphs.extend_with(vertex.pos);
                    }
                }
            }
        }
        assert!(glyphs.is_positive());
        assert!(
            background.contains_rect(glyphs),
            "{background:?} vs {glyphs:?}"
        );
    }
}
