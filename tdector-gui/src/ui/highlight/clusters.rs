//! Recover the source ranges that epaint 0.38 discards after shaping.
//! Only partial matches need this map. All rendering uses the original galley.

use std::ops::Range;
use std::sync::{Arc, Weak};

use eframe::egui;
use harfrust::{Buffer, BufferFlags, Direction, Font, ShapeOptions, ShaperFont};
use unicode_general_category::{GeneralCategory, get_general_category};
use unicode_segmentation::UnicodeSegmentation;

struct Cluster {
    source: Range<usize>,
    glyphs: Range<usize>,
}

pub(super) fn visual_ranges(
    ui: &egui::Ui,
    galley: &Arc<egui::Galley>,
    matches: &[Range<usize>],
) -> Vec<Range<usize>> {
    if matches.is_empty() {
        return Vec::new();
    }
    let mut ranges: Vec<Range<usize>> = Vec::new();
    for cluster in cluster_map(ui, galley).iter() {
        let i = matches.partition_point(|m| m.end <= cluster.source.start);
        if i == matches.len() || matches[i].start >= cluster.source.end {
            continue;
        }
        // A match can span disjoint visual runs. Merge only neighboring glyphs,
        // and paint a ligature just once even when several matches overlap it.
        if let Some(last) = ranges.last_mut()
            && last.end == cluster.glyphs.start
        {
            last.end = cluster.glyphs.end;
        } else {
            ranges.push(cluster.glyphs.clone());
        }
    }
    ranges
}

fn cluster_map(ui: &egui::Ui, galley: &Arc<egui::Galley>) -> Arc<[Cluster]> {
    // Reuse the map while egui reuses this layout. The weak reference keeps the
    // allocation's address unique even if the font is replaced between frames.
    type Cache = egui::cache::FramePublisher<usize, (Weak<egui::Galley>, Arc<[Cluster]>)>;
    let key = Arc::as_ptr(galley) as usize;
    let cached = ui.memory_mut(|m| m.caches.cache::<Cache>().get(&key).cloned());
    let entry = cached.unwrap_or_else(|| {
        let map = shape(ui, galley).unwrap_or_default();
        (Arc::downgrade(galley), map.into())
    });
    let clusters = Arc::clone(&entry.1);
    ui.memory_mut(|m| m.caches.cache::<Cache>().set(key, entry));
    clusters
}

// Like epaint's segment_into_runs, resolve the first character of each
// grapheme against the active fallback chain, then group consecutive uses of one face.
fn font_runs(
    ui: &egui::Ui,
    family: &egui::FontFamily,
    text: &str,
) -> Option<Vec<(Range<usize>, egui::FontData)>> {
    ui.fonts_mut(|fonts| {
        let primary = fonts.definitions().families.get(family)?.first()?.clone();
        let faces = fonts.characters(family);
        let mut runs: Vec<(Range<usize>, String)> = Vec::new();
        let mut start = 0;
        for grapheme in text.graphemes(true) {
            let base = grapheme.chars().next()?;
            let face = faces
                .get(&base)
                .and_then(|names| names.first())
                .unwrap_or(&primary);
            let end = start + grapheme.chars().count();
            if let Some((range, prev)) = runs.last_mut()
                && prev == face
            {
                range.end = end;
            } else {
                runs.push((start..end, face.clone()));
            }
            start = end;
        }
        let defs = fonts.definitions();
        runs.into_iter()
            .map(|(range, name)| {
                let face = defs.font_data.get(&name).map(AsRef::as_ref).or_else(|| {
                    fonts
                        .discovered_fonts()
                        .iter()
                        .find(|f| f.name == name)
                        .map(|f| &f.data)
                })?;
                Some((range, face.clone()))
            })
            .collect()
    })
}

fn shape(ui: &egui::Ui, galley: &egui::Galley) -> Option<Vec<Cluster>> {
    let row = galley.rows.first()?;
    let family = &galley.job.sections[0].format.font_id.family;
    let text = galley.text();
    let chars: Vec<_> = text.chars().collect();
    let mut clusters = Vec::new();
    let mut slot = 0;
    let mut buffer = Buffer::new();
    for (run, data) in font_runs(ui, family, text)? {
        let font = Font::new(data.font, data.index)?;
        let coords = data.tweak.coords.as_ref();
        let instance =
            (!coords.is_empty()).then(|| font.instance_builder().variations(coords).build());
        let shaper = ShaperFont::new(instance.as_ref().unwrap_or(&font));
        let mut flags = BufferFlags::empty();
        flags.set(BufferFlags::BEGINNING_OF_TEXT, run.start == 0);
        flags.set(BufferFlags::END_OF_TEXT, run.end == chars.len());
        buffer.clear();
        buffer.set_flags(flags);
        // Label the input with logical character indices instead of UTF-8 offsets.
        for i in run.clone() {
            buffer.push(chars[i] as u32, i as u32);
        }
        buffer.guess_segment_properties();
        harfrust::shape(&shaper, &mut buffer, ShapeOptions::new()).ok()?;

        let mut groups = buffer
            .glyph_infos()
            .chunk_by(|a, b| a.cluster == b.cluster)
            .peekable();
        let mut previous = run.end;
        while let Some(group) = groups.next() {
            let start = group[0].cluster as usize;
            let next = groups.peek().map_or(run.end, |g| g[0].cluster as usize);
            let end = if buffer.direction() == Direction::RightToLeft {
                previous
            } else {
                next
            };
            previous = start;

            // Check alignment before using a reconstructed map to recolor a row.
            let emitted = emitted_count(group, chars[start]);
            if row
                .glyphs
                .get(slot..slot + emitted)?
                .iter()
                .any(|g| g.chr != chars[start])
            {
                return None;
            }
            // epaint's continuation slots use the next *visual* cluster, even in
            // RTL runs where they accumulate at the end of the run.
            let slots = emitted.max(next.saturating_sub(start));
            clusters.push(Cluster {
                source: start..end,
                glyphs: slot..slot + slots,
            });
            slot += slots;
        }
    }
    (slot == row.glyphs.len()).then_some(clusters)
}

// epaint drops duplicate .notdef glyphs and unsupported combining marks.
fn emitted_count(group: &[harfrust::GlyphInfo], base: char) -> usize {
    let visible = group.iter().filter(|g| g.glyph_id != 0).count();
    let replacement = group[0].glyph_id == 0
        && !matches!(
            get_general_category(base),
            GeneralCategory::NonspacingMark
                | GeneralCategory::SpacingMark
                | GeneralCategory::EnclosingMark
        );
    visible + usize::from(replacement)
}
