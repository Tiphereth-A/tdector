use std::sync::Arc;
use tdector_app::{Command, SegmentId, TokenAnnotation, annotate_token};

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

/// Put copy numbers after the visible word. A joined run such as "12:30" stays
/// intact, with its badges in token order and each linked to its own menu.
fn render_copy_numbers(
    ui: &mut egui::Ui,
    segment: &Segment,
    project: &Project,
    group: std::ops::Range<usize>,
) -> Option<UiAction> {
    let mut action = None;
    for index in group {
        let token = &segment.tokens[index];
        let Some(number) = project.words.copy_number(&token.original, token.word_id) else {
            continue;
        };
        ui.add_space(TOKEN_SPACING_X);
        let badge = egui::RichText::new(format!("#{number}"))
            .small()
            .strong()
            .color(ui.visuals().hyperlink_color)
            .background_color(ui.visuals().faint_bg_color);
        let response = ui
            .add(egui::Label::new(badge).extend().sense(egui::Sense::click()))
            .on_hover_text(format!("Click to manage {} #{number}.", token.original));
        if response.clicked() || response.secondary_clicked() {
            action = Some(UiAction::ShowWordMenu(
                Arc::from(token.original.as_str()),
                index,
            ));
        }
    }
    action
}

/// Keep compact runs such as "12:30" together. Spaced boundaries and outer
/// punctuation get their own space beside the full width of the glosses.
fn render_token_groups<'a>(
    ui: &mut egui::Ui,
    segment: &Segment,
    project: &Project,
    font: &egui::FontId,
    highlight: impl Fn(&str) -> Option<&'a str>,
    mut render_gloss: impl FnMut(&mut egui::Ui, usize, &TokenAnnotation, egui::Color32),
) -> Option<UiAction> {
    let color = if ui.visuals().dark_mode {
        FONT_DARK
    } else {
        FONT_LIGHT
    };
    let annotations = segment
        .tokens
        .iter()
        .map(|token| annotate_token(project, token))
        .collect::<Vec<_>>();
    let spacing = ui.spacing().item_spacing.x;
    let mut prefix = (!segment.leading_separator.is_empty()).then(|| {
        ui.painter()
            .layout_no_wrap(segment.leading_separator.clone(), font.clone(), color)
    });
    let mut action = None;
    let mut start = 0;
    for end in 1..=segment.tokens.len() {
        let boundary = segment.separators.get(&(end - 1));
        if end < segment.tokens.len() && boundary.is_some_and(|s| !s.contains(char::is_whitespace))
        {
            continue;
        }
        let group = start..end;
        ui.vertical(|ui| {
            let glosses = ui.horizontal_top(|ui| {
                if let Some(prefix) = &prefix {
                    ui.add_space(prefix.size().x + spacing);
                }
                for index in group.clone() {
                    render_gloss(ui, index, &annotations[index], color);
                }
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                if let Some(prefix) = prefix.take() {
                    ui.add(egui::Label::new(prefix).extend());
                    ui.add_space(spacing);
                }
                for index in group {
                    let annotation = &annotations[index];
                    let text = &segment.tokens[index].original;
                    let mut response =
                        render_token_label(ui, text, highlight(text), font.clone(), color);
                    if !annotation.display_comment.is_empty() {
                        response = response.on_hover_text(&annotation.display_comment);
                    }
                    if response.clicked() {
                        action = Some(UiAction::Filter(Arc::from(text.as_str())));
                    } else if response.secondary_clicked() {
                        action = Some(UiAction::ShowWordMenu(Arc::from(text.as_str()), index));
                    }
                    if index + 1 == end
                        && let Some(clicked) = render_copy_numbers(ui, segment, project, start..end)
                    {
                        action = Some(clicked);
                    }
                    if let Some(separator) = segment.separators.get(&index)
                        && !separator.is_empty()
                    {
                        if index + 1 == end {
                            let remaining =
                                glosses.response.rect.right() - ui.next_widget_position().x;
                            ui.add_space(remaining.max(0.0) + spacing);
                        }
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(separator)
                                    .font(font.clone())
                                    .color(color),
                            )
                            .extend(),
                        );
                    }
                }
            });
        });
        start = end;
    }
    action
}

pub fn render_clickable_tokens(
    ui: &mut egui::Ui,
    segment: &Segment,
    project: &Project,
    highlight_token: Option<&str>,
    use_custom_font: bool,
) -> Option<UiAction> {
    let family = if use_custom_font {
        egui::FontFamily::Name("SentenceFont".into())
    } else {
        egui::FontFamily::Proportional
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(TOKEN_SPACING_X, TOKEN_SPACING_Y);
        render_token_groups(
            ui,
            segment,
            project,
            &egui::FontId::new(TOKEN_FONT_SIZE, family),
            |text| highlight_token.filter(|word| *word == text),
            |ui, _, annotation, color| {
                let mut gloss = annotation.base_gloss.clone();
                if !annotation.formation_descriptions.is_empty() {
                    gloss.push_str(&format!(
                        " ({})",
                        annotation.formation_descriptions.join(" + ")
                    ));
                }
                let label = egui::RichText::new(gloss)
                    .family(egui::FontFamily::Proportional)
                    .size(GLOSS_FONT_SIZE)
                    .color(color);
                let response = ui.add(egui::Label::new(label).extend());
                if !annotation.display_comment.is_empty() {
                    response.on_hover_text(&annotation.display_comment);
                }
            },
        )
    })
    .inner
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
        let segment_id = project.segment_id(seg_num - 1);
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
            &format!("segment:{segment_id}"),
            egui::ScrollArea::horizontal(),
        )
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = SEGMENT_SPACING_X;
                let family = if use_custom_font {
                    egui::FontFamily::Name("SentenceFont".into())
                } else {
                    egui::TextStyle::Body.resolve(ui.style()).family
                };
                let font = egui::FontId::new(TOKEN_FONT_SIZE, family);
                if let Some(token_action) = render_token_groups(
                    ui,
                    segment,
                    project,
                    &font,
                    |_| highlight,
                    |ui, index, annotation, color| {
                        render_gloss_box(
                            ui,
                            &segment.tokens[index].original,
                            annotation,
                            &font,
                            color,
                            &format!("segment:{segment_id}:token:{index}:gloss"),
                            commands,
                        );
                    },
                ) {
                    action = token_action;
                }
            });
        });

        ui.add_space(SEGMENT_VERTICAL_SPACING);

        if let Some(translation) = render_translation_box(ui, segment, segment_id) {
            commands.push(Command::SetTranslation {
                segment: seg_num - 1,
                translation,
            });
        }
    });

    action
}

fn render_gloss_box(
    ui: &mut egui::Ui,
    word: &str,
    annotation: &TokenAnnotation,
    token_font_id: &egui::FontId,
    text_color: egui::Color32,
    control: &str,
    commands: &mut Vec<Command>,
) {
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
    let original_width = ui
        .painter()
        .layout_no_wrap(
            word.into(),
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
                                .id(crate::ui::managed::control_id(ui, control))
                                .text_color(text_color)
                                .align(egui::Align2::LEFT_CENTER)
                                .frame(egui::Frame::NONE),
                        );

                        if edit_resp.changed() {
                            commands.push(Command::SetGlossById {
                                word_id: annotation.base_word_id,
                                meaning: current_gloss,
                            });
                        }

                        if !comment.is_empty() {
                            edit_resp.on_hover_text(comment);
                        }
                    }
                });
        },
    );
}

fn render_translation_box(
    ui: &mut egui::Ui,
    segment: &Segment,
    segment_id: SegmentId,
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
                        &format!("segment:{segment_id}:translation"),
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

    fn plain_token(project: &mut Project, spelling: &str, gloss: &str) -> Token {
        let word_id = project
            .words
            .insert(spelling.into(), String::new(), None)
            .expect("insert plain word");
        project.words.set_gloss(word_id, gloss.into());
        Token {
            original: spelling.into(),
            word_id,
        }
    }

    #[test]
    fn copy_numbers_follow_the_word_in_editor_and_lookups() {
        let mut session = tdector_app::Session::default();
        session
            .load_json(include_str!(
                "../../../tdector-app/tests/fixtures/word-identities.json"
            ))
            .expect("two cats with separate IDs");
        let project = session.project();
        let mut row = project.segments[1].clone();
        row.separators.insert(1, ".".into());
        for editor in [true, false] {
            for joined in [false, true] {
                if joined {
                    row.separators.insert(0, String::new());
                } else {
                    row.separators.remove(&0);
                }
                let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
                    if editor {
                        render_segment(ui, &row, project, 2, None, false, &mut Vec::new());
                    } else {
                        render_clickable_tokens(ui, &row, project, None, false);
                    }
                });
                output.textures_delta.clear();
                let mut words = Vec::new();
                let mut labels = std::collections::BTreeMap::new();
                for shape in output.shapes {
                    if let egui::Shape::Text(text) = shape.shape {
                        let rect = text.galley.rect.translate(text.pos.to_vec2());
                        match text.galley.text() {
                            "cats" => words.push(rect),
                            label @ ("#1" | "#2" | ".") => {
                                labels.insert(label.to_owned(), rect);
                            }
                            _ => {}
                        }
                    }
                }
                assert_eq!(words.len(), 2);
                let first = labels["#1"];
                let second = labels["#2"];
                for badge in [first, second] {
                    assert!((badge.center().y - words[0].center().y).abs() <= 1.0);
                }
                if joined {
                    assert!((words[1].left() - words[0].right()).abs() <= 1.0);
                    assert!(words[1].right() < first.left() && first.right() < second.left());
                } else {
                    for (word, badge) in words.iter().zip([first, second]) {
                        let gap = badge.left() - word.right();
                        assert!((gap - TOKEN_SPACING_X).abs() <= 1.0);
                    }
                    assert!(first.right() < words[1].left());
                }
                assert!(second.right() < labels["."].left());
            }
        }
    }

    #[test]
    fn separators_sit_outside_their_gloss_columns() {
        let mut project = Project::default();
        let words = ["oktev", "bhh", "ee", "qhh"];
        let segment = Segment {
            tokens: words
                .map(|word| plain_token(&mut project, word, &format!("long gloss for {word}")))
                .into(),
            leading_separator: "— ".into(),
            separators: [(0, " (".into()), (3, ")".into())].into(),
            ..Default::default()
        };
        for editor in [true, false] {
            let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
                if editor {
                    render_segment(ui, &segment, &project, 1, None, false, &mut Vec::new());
                } else {
                    render_clickable_tokens(ui, &segment, &project, None, false);
                }
            });
            output.textures_delta.clear();
            let mut glosses = Vec::new();
            let mut labels = std::collections::BTreeMap::new();
            for shape in output.shapes {
                match shape.shape {
                    egui::Shape::Rect(rect) if editor && rect.stroke.color == GLOSSBOX => {
                        glosses.push(rect.rect);
                    }
                    egui::Shape::Text(text) => {
                        let bounds = text.galley.rect.translate(text.pos.to_vec2());
                        let label = text.galley.text().trim();
                        if !editor && label.starts_with("long gloss") {
                            glosses.push(bounds);
                        } else if words.contains(&label) || matches!(label, "—" | "(" | ")") {
                            labels.insert(label.to_owned(), bounds);
                        }
                    }
                    _ => {}
                }
            }
            assert_eq!(glosses.len(), 4);
            assert_eq!(labels.len(), 7);
            for (gloss, word) in glosses.iter().zip(words) {
                assert!(
                    (gloss.left() - labels[word].left()).abs() <= 1.0,
                    "editor={editor} {word} {gloss:?} vs {:?}",
                    labels[word]
                );
            }
            assert!(labels["—"].right() < glosses[0].left());
            assert!(labels["("].left() > glosses[0].right());
            assert!(labels["("].right() < glosses[1].left());
            assert!(labels[")"].left() > glosses[3].right());
            assert!(
                labels
                    .values()
                    .all(|label| label.y_range() == labels["oktev"].y_range())
            );
        }
    }

    #[test]
    fn separator_is_visible_without_widening_or_adding_a_gloss_box() {
        let mut project = Project::default();
        let token = plain_token(&mut project, "lela", "x");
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
    fn joined_words_touch_in_editor_and_lookups_even_with_a_wide_gloss() {
        let mut project = Project::default();
        let segment = Segment {
            tokens: ["12", "30", "ab", "cd", "end"]
                .map(|word| {
                    plain_token(
                        &mut project,
                        word,
                        if word == "12" {
                            "a very wide annotation"
                        } else {
                            ""
                        },
                    )
                })
                .into(),
            separators: [(0, ":".into()), (2, String::new())].into(),
            ..Default::default()
        };
        for editor in [true, false] {
            let mut output = egui::Context::default().run_ui(Default::default(), |ui| {
                if editor {
                    render_segment(ui, &segment, &project, 1, None, false, &mut Vec::new());
                } else {
                    render_clickable_tokens(ui, &segment, &project, None, false);
                }
            });
            output.textures_delta.clear();
            let mut words = Vec::new();
            for shape in output.shapes {
                if let egui::Shape::Text(text) = shape.shape
                    && matches!(text.galley.text(), "12" | ":" | "30" | "ab" | "cd" | "end")
                {
                    words.push(text.galley.rect.translate(text.pos.to_vec2()));
                }
            }
            assert_eq!(words.len(), 6);
            let gap = |i: usize| words[i + 1].left() - words[i].right();
            for i in [0, 1, 3] {
                assert!(gap(i).abs() <= 1.0, "editor={editor} gap {i} in {words:?}");
            }
            for i in [2, 4] {
                assert!(gap(i) > 1.0, "editor={editor} gap {i} in {words:?}");
            }
        }
    }

    #[test]
    fn formed_and_plain_words_share_gloss_height_and_baseline() {
        let mut project = Project::default();
        let cat = plain_token(&mut project, "cat", "feline");
        let cats = project
            .words
            .insert(
                "cats".into(),
                String::new(),
                Some(tdector_core::project::Formation {
                    parent_id: cat.word_id,
                    rule_id: 1,
                }),
            )
            .unwrap();
        project.formation_rules.push(tdector_eval::FormationRule {
            description: "plural".into(),
            rule_type: tdector_eval::FormationType::Inflection,
            command: r#"fn transform(word) { word + "s" }"#.into(),
            cached_ast: Default::default(),
        });
        let segment = Segment {
            tokens: vec![
                cat,
                Token {
                    original: "cats".into(),
                    word_id: cats,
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
