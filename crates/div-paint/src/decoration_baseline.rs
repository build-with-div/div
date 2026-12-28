//! The baseline that the decorations of a text follow.
//!
//! An underline runs straight under text that `vertical-align` raises or lowers
//! in the box that has it (CSS Text Decoration 3, section 2.1), so it follows
//! the baseline of that box and not the text's. In Chromium 147 overlines and
//! lines through the text follow the text. The recording is the group `raised`
//! of `tests/fidelity/fixtures/text-details-v1`.

use div_dom::{Document, NodeId};
use div_layout::inline::raised_text::baseline_shift;
use div_layout::{Fragment, TextRunOrientation};
use div_style::{ComputedStyle, Display, VerticalAlign, WritingMode};
use div_text::{FontMetrics, ShapeResult};

use crate::applied_decorations::Place;

/// Where the decorations of the text `fragment` go, whose box is at (`left`,
/// `top`) and whose glyphs start at `origin`.
pub(crate) fn place(
    doc: &Document,
    fragment: &Fragment,
    style: &ComputedStyle,
    shape: &ShapeResult,
    metrics: &FontMetrics,
    origin: (f32, f32),
    (left, top): (f32, f32),
) -> Place {
    let is_vertical = matches!(
        style.writing_mode,
        WritingMode::VerticalRl | WritingMode::VerticalLr
    );
    let across = fragment.size.width.to_f32();
    let is_upright = fragment.text_run_orientation == TextRunOrientation::Upright;
    let is_turned = fragment.text_run_orientation == TextRunOrientation::Clockwise;
    let drops = drops(doc, fragment.node_id, style);
    if is_upright {
        // The glyphs stand, but the line runs down beside them.
        Place {
            origin: (0.0, metrics.int_ascent()),
            length: fragment.size.height.to_f32(),
            across: Some(across),
            turned_at: Some((left + across, top)),
            drops: vec![0.0; drops.len()],
        }
    } else {
        Place {
            origin,
            length: shape.width(),
            across: (is_vertical && is_turned).then_some(across),
            turned_at: None,
            drops,
        }
    }
}

/// For each of the decorations that `style` has, outermost first: how far the
/// baseline of its decorating box is under the baseline of the text `node`.
fn drops(doc: &Document, node: NodeId, style: &ComputedStyle) -> Vec<f32> {
    let mut left = style.decorations.as_deref().map_or(0, <[_]>::len);
    let mut drops = vec![0.0; left];
    if left == 0 || node.is_none() {
        return drops;
    }
    let mut drop = 0.0;
    let mut around = doc.node(node).parent;
    while left > 0 && !around.is_none() {
        let data = doc.node(around);
        if !data.style.text_decoration_line.is_none() {
            left -= 1;
            drops[left] = drop;
        }
        if data.style.display == Display::Inline
            && data.style.vertical_align != VerticalAlign::Baseline
            && !data.parent.is_none()
        {
            let Some(shift) = baseline_shift(doc, &data.style, &doc.node(data.parent).style) else {
                break;
            };
            drop -= shift;
        }
        around = data.parent;
    }
    drops
}
