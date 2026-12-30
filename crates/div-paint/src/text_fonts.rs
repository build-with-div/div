//! Font lookups used by text decorations and glyph placement.

use div_dom::Document;
use div_geometry::TextEdging;
use div_style::{ComputedStyle, VerticalAlign};
use div_text::{shaping::ShapeResult, FontMetrics};

fn decorated(style: &ComputedStyle) -> bool {
    !style.text_decoration_line.is_none() || style.decorations.is_some()
}

pub(super) fn decoration_metrics(
    doc: &Document,
    style: &ComputedStyle,
    shape: &ShapeResult,
) -> FontMetrics {
    if decorated(style) {
        super::resolve_decoration_metrics(doc, style, shape)
    } else {
        // Neither decoration painter consumes metrics. Still visit both
        // paint phases for their opacity barriers in the recorded program.
        FontMetrics::default()
    }
}

/// The square-glyph adjustments in paint_text_glyphs can affect a turned
/// baseline, a subscript, an aliased strike or the deterministic profile.
/// Other text uses the same placement whatever the actual fallback face.
pub(super) fn needs_family(
    style: &ComputedStyle,
    rotated: bool,
    deterministic: bool,
    subscript_ancestor: bool,
) -> bool {
    rotated
        || deterministic
        || style.raster_configuration.author_text.edging == TextEdging::Alias
        || style.vertical_align == VerticalAlign::Sub
        || subscript_ancestor
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_style::{Display, TextDecorationLine};

    #[test]
    fn inherited_and_own_lines_both_need_the_styled_font() {
        let plain = ComputedStyle::initial();
        assert!(!decorated(&plain));
        let mut parent = plain.derive(|s| s.text_decoration_line = TextDecorationLine::UNDERLINE);
        assert!(decorated(&parent));
        div_style::decorations::propagate(&mut parent, &plain);
        let mut child = plain.derive(|s| s.display = Display::Inline);
        div_style::decorations::propagate(&mut child, &parent);
        assert!(child.text_decoration_line.is_none());
        assert!(decorated(&child));
        div_style::decorations::propagate(&mut child, &plain);
        assert!(!decorated(&child));
    }

    #[test]
    fn placement_inputs_that_can_depend_on_the_run_family() {
        let mut style = ComputedStyle::initial().derive(|s| {
            s.raster_configuration.author_text.edging = TextEdging::AntiAlias;
        });
        assert!(!needs_family(&style, false, false, false));
        assert!(needs_family(&style, true, false, false));
        assert!(needs_family(&style, false, true, false));
        assert!(needs_family(&style, false, false, true));
        style.update_derived(|s| s.vertical_align = VerticalAlign::Sub);
        assert!(needs_family(&style, false, false, false));
        style.update_derived(|s| {
            s.vertical_align = VerticalAlign::Baseline;
            s.raster_configuration.author_text.edging = TextEdging::Alias;
        });
        assert!(needs_family(&style, false, false, false));
    }
}
