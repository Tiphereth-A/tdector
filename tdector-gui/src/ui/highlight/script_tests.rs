use super::*;

// Each expected string lists the visible base glyphs in visual order.
// A ligature carries the first character of its source cluster.
fn check_cases(ctx: &egui::Context, font: egui::FontId, cases: &[(&str, &str, &str)]) {
    for &(word, query, expected) in cases {
        let render = |filter| {
            let mut output = ctx.run_ui(Default::default(), |ui| {
                render_token_label(ui, word, filter, font.clone(), egui::Color32::WHITE);
            });
            output.textures_delta.clear();
            let mut label = None;
            let mut backgrounds = Vec::new();
            for clipped in output.shapes {
                match clipped.shape {
                    egui::Shape::Text(text) => label = Some(text),
                    egui::Shape::Rect(rect) if rect.fill == HIGHLIGHT_BG => {
                        backgrounds.push(rect.rect);
                    }
                    _ => {}
                }
            }
            (label.expect("token label"), backgrounds)
        };
        let (plain, _) = render(None);
        let (filtered, backgrounds) = render(Some(query));
        let row = &filtered.galley.rows[0];
        assert_eq!(plain.galley.rows[0].glyphs, row.glyphs, "{word} / {query}");

        let mut highlighted = String::new();
        for glyph in row.glyphs.iter().filter(|g| g.advance_width > 0.0) {
            let vertex = &row.visuals.mesh.vertices[glyph.first_vertex as usize];
            let colored = vertex.color == HIGHLIGHT_FG;
            let center = filtered.pos + row.pos.to_vec2() + glyph.font_rect().center().to_vec2();
            assert_eq!(
                backgrounds.iter().any(|rect| rect.contains(center)),
                colored,
                "background of {:?} in {word} / {query}",
                glyph.chr
            );
            if colored {
                highlighted.push(glyph.chr);
            }
        }
        assert_eq!(highlighted, expected, "{word} / {query}");
    }
}

#[test]
fn matches_inside_ffi_highlight_the_ligature() {
    check_cases(
        &egui::Context::default(),
        egui::FontId::proportional(42.0),
        &[
            ("office", "i", "f"),
            ("affix", "fi", "f"),
            ("office", "f", "f"),
        ],
    );
}

#[test]
fn mixed_direction_matches_can_have_disjoint_visual_ranges() {
    let ctx = egui::Context::default();
    let mut fonts = egui::FontDefinitions::default();
    let family = egui::FontFamily::Proportional;
    fonts.font_data.insert(
        "epigraph".into(),
        Arc::new(egui::FontData::from_static(include_bytes!(
            "../../../../sample/epigraph.otf"
        ))),
    );
    fonts
        .families
        .entry(family.clone())
        .or_default()
        .push("epigraph".into());
    ctx.set_fonts(fonts);
    // The two Epigraph characters use a separate face. The Hebrew run
    // between them is RTL, even on hosts that render it with missing-glyph boxes.
    let token = "\u{f000a}שלום\u{f0015}";
    check_cases(
        &ctx,
        egui::FontId::new(42.0, family),
        &[
            (token, "\u{f000a}ש", "\u{f000a}ש"),
            (token, "ם\u{f0015}", "ם\u{f0015}"),
        ],
    );
}

#[cfg(windows)]
fn check_windows_font(name: &str, cases: &[(&str, &str, &str)]) {
    let fonts = std::path::PathBuf::from(std::env::var_os("WINDIR").expect("Windows directory"))
        .join("Fonts");
    let path = fonts.join(name);
    if !path.exists() {
        return; // Some Windows language fonts are optional.
    }
    let ctx = egui::Context::default();
    crate::platform::register_custom_font(&ctx, std::fs::read(path).expect("read font"));
    let font = egui::FontId::new(42.0, egui::FontFamily::Name("SentenceFont".into()));
    check_cases(&ctx, font, cases);
}

#[cfg(windows)]
#[test]
fn arabic_matches_follow_visual_clusters() {
    check_windows_font(
        "arial.ttf",
        &[
            ("سلام", "س", "س"),
            ("سلام", "م", "م"),
            ("سلام", "ا", "ل"),
            ("سَلَام", "س", "س"),
            ("سَلَام", "م", "م"),
            ("سَلَام", "\u{064e}", "لس"),
        ],
    );
}

#[cfg(windows)]
#[test]
fn hebrew_matches_follow_visual_clusters() {
    check_windows_font(
        "david.ttf",
        &[
            ("שלום", "ש", "ש"),
            ("שלום", "ם", "ם"),
            ("שָׁלוֹם", "ש", "ש"),
            ("שָׁלוֹם", "ם", "ם"),
            ("שָׁלוֹם", "\u{05b8}", "ש"),
            ("שמש", "שמ", "מש"),
        ],
    );
}

#[cfg(windows)]
#[test]
fn horizontal_mongolian_matches_ligatures_and_repeated_letters() {
    check_windows_font(
        "monbaiti.ttf",
        &[
            ("ᠮᠣᠩᠭᠣᠯ", "ᠭ", "ᠩ"),
            ("ᠮᠣᠩᠭᠣᠯ", "ᠣ", "ᠣᠣ"),
            ("ᠮᠣᠩᠭᠣᠯ", "ᠯ", "ᠯ"),
        ],
    );
}
