//! Exercise both public highlight paths with one representative per Unicode 18.0 block.
//! The generated fixtures are local. No display server or system fonts are required.

use egui::{Context, Rect, Shape, epaint::TextShape};
use tdector_core::libs::{Project, Segment, Token, filtering::FilterOperation};
use tdector_gui::{
    consts::colors::{HIGHLIGHT_BG, HIGHLIGHT_FG},
    ui::{render_clickable_tokens, render_segment},
};

const BLOCKS: &str = include_str!("data/unicode-18.0.0/blocks.tsv");
const SUBSET: &[u8] = include_bytes!("data/unicode-18.0.0/fallback.ttf");

fn context_with_subset(only_subset: bool) -> Context {
    let ctx = Context::default();
    let mut fonts = egui::FontDefinitions::default();
    fonts
        .font_data
        .insert("subset".into(), egui::FontData::from_static(SUBSET).into());
    let family = fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default();
    if only_subset {
        // Force the carrier and its combining marks to use the same face.
        family.clear();
    }
    family.push("subset".into());
    ctx.set_fonts(fonts);
    ctx
}

struct Rendered {
    label: TextShape,
    backgrounds: Vec<Rect>,
}

enum View<'a> {
    Filter(Option<&'a str>),
    References(&'a str),
}

fn render(ctx: &Context, project: &Project, view: View<'_>) -> Rendered {
    let segment = &project.segments[0];
    let word = &segment.tokens[0].original;
    let mut output = ctx.run_ui(Default::default(), |ui| match view {
        View::References(query) => {
            render_clickable_tokens(ui, &segment.tokens, project, Some(query), false);
        }
        View::Filter(query) => {
            render_segment(ui, segment, project, 1, query, false, &mut Vec::new());
        }
    });
    output.textures_delta.clear();

    let mut label = None;
    let mut backgrounds = Vec::new();
    for shape in output.shapes {
        match shape.shape {
            Shape::Text(text) if text.galley.text() == word => label = Some(text),
            Shape::Rect(rect) if rect.fill == HIGHLIGHT_BG => backgrounds.push(rect.rect),
            _ => {}
        }
    }
    Rendered {
        label: label.unwrap_or_else(|| panic!("missing token label for {word:?}")),
        backgrounds,
    }
}

fn check_block(
    ctx: &Context,
    sample: char,
    category: &str,
    case: &str,
    expected_hits: Option<usize>,
) {
    // Give marks a base to modify. Format controls have no ink of their own,
    // so search for the sequence containing both the carrier and the control.
    let unit = match category {
        "Mn" | "Cf" => format!("q{sample}"),
        _ => sample.to_string(),
    };
    let query = if category == "Cf" {
        unit.clone()
    } else {
        sample.to_string()
    };
    // Wide separators leave room for overhanging ink (e.g. U+2044).
    // Asymmetric padding makes a reversed selection observable.
    let word = format!("@{unit}%{unit}#&");
    let token = Token {
        original: word.clone(),
        ..Default::default()
    };
    let segment = Segment {
        tokens: vec![token],
        ..Default::default()
    };
    let project = Project {
        segments: vec![segment],
        ..Default::default()
    };
    assert_eq!(
        FilterOperation::apply_filter(&project, &query),
        [0],
        "{case}"
    );

    let plain = render(ctx, &project, View::Filter(None));
    assert!(plain.backgrounds.is_empty(), "{case}");
    let partial = render(ctx, &project, View::Filter(Some(&query)));
    let whole = render(ctx, &project, View::References(&word));
    let non_match = render(ctx, &project, View::References(&query));
    assert!(non_match.backgrounds.is_empty(), "{case}");
    assert_eq!(partial.backgrounds.len(), 2, "{case}");
    assert_eq!(whole.backgrounds.len(), 1, "{case}");
    assert_eq!(plain.label.pos, partial.label.pos, "{case}");
    let baseline = &plain.label.galley.rows[0];

    for (rendered, full) in [(&partial, false), (&whole, true)] {
        let row = &rendered.label.galley.rows[0];
        assert_eq!(row.glyphs, baseline.glyphs, "{case}");
        let origin = rendered.label.pos.to_vec2() + row.pos.to_vec2();
        let mut hits = 0;
        let mut guards = 0;
        for (i, glyph) in row.glyphs.iter().enumerate() {
            let first = glyph.first_vertex as usize;
            let end = row
                .glyphs
                .get(i + 1)
                .map_or(row.visuals.glyph_vertex_range.end, |g| {
                    g.first_vertex as usize
                });
            if first == end {
                continue; // Invisible continuation of a cluster.
            }
            let guard = matches!(glyph.chr, '@' | '%' | '#' | '&');
            if guard {
                guards += 1;
            } else {
                hits += 1;
            }
            let selected = full || !guard;
            let mut ink = Rect::NOTHING;
            for vertex in &row.visuals.mesh.vertices[first..end] {
                ink.extend_with(vertex.pos + origin);
                assert_eq!(
                    vertex.color == HIGHLIGHT_FG,
                    selected,
                    "{case}: foreground of {glyph:?}"
                );
            }
            assert_eq!(
                rendered
                    .backgrounds
                    .iter()
                    .any(|rect| rect.contains_rect(ink)),
                selected,
                "{case}: background of {glyph:?}"
            );
        }
        assert_eq!(guards, 4, "{case}");
        assert!(hits >= 2, "{case}: expected two visible samples");
        if let Some(expected) = expected_hits {
            assert_eq!(hits, expected, "{case}: wrong visible glyph count");
        }
    }
}

#[test]
fn highlights_every_unicode_18_block() {
    let default_fonts = Context::default();
    let fallback = context_with_subset(false);
    let subset = context_with_subset(true);
    let data = egui::FontData::from_static(SUBSET);
    let face = harfrust::Font::new(data.font, data.index).expect("valid Unicode subset");
    let shaper = harfrust::ShaperFont::new(&face);
    let mut glyphs = std::collections::HashSet::new();
    let mut rendered = 0;
    let mut surrogates = 0;
    let mut previous = None;
    for line in BLOCKS.lines().filter(|s| !s.starts_with('#')) {
        let fields: Vec<_> = line.split('\t').collect();
        let [start, end, sample, category, name] = fields.as_slice() else {
            panic!("malformed block record: {line}");
        };
        let hex = |s| u32::from_str_radix(s, 16).expect("hex code point");
        let (start, end, cp) = (hex(start), hex(end), hex(sample));
        assert!(previous.is_none_or(|prev| prev < start), "{line}");
        previous = Some(end);
        assert!((start..=end).contains(&cp), "{line}");
        if *category == "Cs" {
            // Surrogates cannot occur in a Rust str. Check every value in these blocks.
            assert!((start..=end).all(|n| char::from_u32(n).is_none()), "{line}");
            surrogates += 1;
            continue;
        }
        let ch = char::from_u32(cp).expect("Unicode scalar");
        let id = shaper
            .nominal_glyph(cp)
            .unwrap_or_else(|| panic!("missing glyph for {line}"));
        assert!(glyphs.insert(id), "shared placeholder glyph for {line}");
        let invisible = *category == "Cf" || matches!(cp, 0xFE00 | 0xE0100);
        let has_ink = shaper
            .glyph_extents(id)
            .is_some_and(|e| e.width != 0 && e.height != 0);
        assert_eq!(has_ink, !invisible, "unexpected outline for {line}");
        // Only the subset guarantees separate ink for every visible mark.
        let expected = if *category == "Mn" && !invisible {
            4
        } else {
            2
        };
        for (ctx, label, hits) in [
            (&default_fonts, "default", None),
            (&fallback, "fallback", None),
            (&subset, "subset only", Some(expected)),
        ] {
            check_block(
                ctx,
                ch,
                category,
                &format!("{name} U+{cp:04X} ({label})"),
                hits,
            );
        }
        rendered += 1;
    }
    assert_eq!((rendered, surrogates), (350, 3));
}
