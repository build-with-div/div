//! The truncation boundary for the presentation of an unfocused text field.

use unicode_segmentation::UnicodeSegmentation;

use super::EditorLayout;

/// Find the visual edge of the last fully visible grapheme, leaving room
/// for the given marker advance. Return `None` if the text does not overflow
/// or its first visual grapheme must be clipped instead.
pub fn editor_ellipsis_boundary(layout: &EditorLayout, text: &str, marker: f32) -> Option<f32> {
    let [line] = layout.lines.as_slice() else {
        return None;
    };
    let rtl = layout.rtl;
    if if rtl {
        line.x >= 0.0
    } else {
        line.x + line.width <= layout.width
    } {
        return None;
    }
    let target = if rtl { marker } else { layout.width - marker };
    let mut edge = None;
    for run in &line.runs {
        let source = text.get(run.start()..run.end())?;
        let advance = if rtl { run.x + run.width } else { run.x };
        for (at, grapheme) in source.grapheme_indices(true) {
            let at = run.start() + at + if rtl != run.rtl { 0 } else { grapheme.len() };
            let index = match run.offsets.binary_search(&at) {
                Ok(index) => index,
                Err(_) => continue,
            };
            if index != 0
                && index + 1 != run.offsets.len()
                && run
                    .shape
                    .as_ref()
                    .is_some_and(|shape| !shape.safe_to_break_before(index))
            {
                continue;
            }
            let candidate = run.edge(index);
            if rtl && candidate < advance && candidate >= target {
                edge = Some(edge.map_or(candidate, |old: f32| old.min(candidate)));
            } else if !rtl && candidate > advance && candidate <= target {
                edge = Some(edge.map_or(candidate, |old: f32| old.max(candidate)));
            }
        }
    }
    edge
}
