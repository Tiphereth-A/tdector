use std::ops::Range;
use std::sync::Arc;

use eframe::egui;

use crate::consts::colors::{HIGHLIGHT_BG, HIGHLIGHT_FG};

mod clusters;
#[cfg(test)]
mod script_tests;

pub(super) fn render_token_label(
    ui: &mut egui::Ui,
    text: &str,
    query: Option<&str>,
    font_id: egui::FontId,
    text_color: egui::Color32,
) -> egui::Response {
    // Shape the entire word together. Splitting at a match boundary can move
    // contextual marks away from the center of the word.
    let query = query.filter(|q| !q.is_empty());
    let whole_word = query == Some(text);
    let color = if whole_word { HIGHLIGHT_FG } else { text_color };
    let job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font_id, color);
    let mut galley = ui.painter().layout_job(job);
    let mut backgrounds = Vec::new();
    let mut add_background = |rect| backgrounds.push((ui.painter().add(egui::Shape::Noop), rect));
    if whole_word {
        add_background(galley.rect.union(galley.mesh_bounds));
    } else if let Some(query) = query {
        let matches = match_ranges(text, query);
        for range in clusters::visual_ranges(ui, &galley, &matches) {
            if let Some(rect) = highlight_glyphs(&mut galley, range) {
                add_background(rect);
            }
        }
    }

    let response = ui.add(egui::Label::new(galley).sense(egui::Sense::click()));
    for (index, rect) in backgrounds {
        let rect = rect.translate(response.rect.min.to_vec2()).expand(1.0);
        ui.painter()
            .set(index, egui::Shape::rect_filled(rect, 0.0, HIGHLIGHT_BG));
    }
    response
}

// Keep logical character offsets here. Case conversion can change both the
// byte length and the number of characters in the original text.
fn match_ranges(text: &str, query: &str) -> Vec<Range<usize>> {
    let lower = text.to_lowercase();
    let query = query.to_lowercase();
    let mut matches = lower.match_indices(&query).peekable();
    if matches.peek().is_none() {
        return Vec::new();
    }

    let mut offset = 0;
    let ends: Vec<_> = text
        .chars()
        .map(|ch| {
            offset += ch.to_lowercase().map(char::len_utf8).sum::<usize>();
            offset
        })
        .collect();
    matches
        .map(|(start, matched)| {
            let first = ends.partition_point(|&end| end <= start);
            let last = ends.partition_point(|&end| end < start + matched.len());
            first..last + 1
        })
        .collect()
}

fn highlight_glyphs(galley: &mut Arc<egui::Galley>, range: Range<usize>) -> Option<egui::Rect> {
    let placed = Arc::make_mut(galley).rows.first_mut()?;
    let row = Arc::make_mut(&mut placed.row);
    let glyphs = row.glyphs.get(range.clone())?;
    let start = glyphs.first()?.first_vertex as usize;
    let end = row
        .glyphs
        .get(range.end)
        .map_or(row.visuals.glyph_vertex_range.end, |g| {
            g.first_vertex as usize
        });

    // Include the advance of every base glyph and the ink of zero-width marks.
    let mut rect = egui::Rect::NOTHING;
    for glyph in glyphs {
        if glyph.advance_width > 0.0 {
            rect = rect.union(glyph.font_rect());
        }
    }
    for vertex in &mut row.visuals.mesh.vertices[start..end] {
        vertex.color = HIGHLIGHT_FG;
        rect.extend_with(vertex.pos);
    }
    rect.is_positive()
        .then(|| rect.translate(placed.pos.to_vec2()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_use_original_character_positions_after_lowercasing() {
        assert_eq!(match_ranges("İxKx", "X"), [1..2, 3..4]);
        assert_eq!(match_ranges("kK", "K"), [0..1, 1..2]);
    }

    #[test]
    fn partial_highlight_keeps_the_mark_centered_over_the_word() {
        let ctx = egui::Context::default();
        crate::platform::register_custom_font(
            &ctx,
            include_bytes!("../../../sample/epigraph.otf").to_vec(),
        );
        let render = |query| {
            let mut output = ctx.run_ui(Default::default(), |ui| {
                render_token_label(
                    ui,
                    // Plural "god" in visual order, with the mark before KO BU.
                    "\u{f0001}\u{f0015}\u{f000a}",
                    query,
                    egui::FontId::new(20.0, egui::FontFamily::Name("SentenceFont".into())),
                    egui::Color32::WHITE,
                );
            });
            output.textures_delta.clear();
            let mut positions = Vec::new();
            let mut background = egui::Rect::NOTHING;
            for clipped in output.shapes {
                match clipped.shape {
                    egui::Shape::Text(text) => {
                        positions.extend(text.galley.rows[0].glyphs.iter().map(|g| g.pos));
                    }
                    egui::Shape::Rect(rect) if rect.fill == HIGHLIGHT_BG => background = rect.rect,
                    _ => {}
                }
            }
            (positions, background)
        };
        let (plain, _) = render(None);
        let (filtered, background) = render(Some("\u{f000a}"));
        assert_eq!(plain.len(), 3);
        assert_eq!(plain, filtered);
        // The zero-width mark's origin should sit between the two syllables.
        assert!((plain[0].x - plain[2].x).abs() < 1.0);
        assert!(background.is_positive());
        assert!((background.width() - (plain[2].x - plain[1].x)).abs() <= 3.0);
    }
}
