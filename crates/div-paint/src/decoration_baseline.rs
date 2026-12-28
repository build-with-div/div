//! The baseline that a decoration line follows.
//!
//! The line of a decorating box runs straight under text that `vertical-align`
//! raises or lowers in it (CSS Text Decoration 3, section 2.1), so it follows
//! the baseline of that box and not the text's. The recording is the group
//! `raised` of `tests/fidelity/fixtures/text-details-v1`.

use div_dom::{Document, NodeId};
use div_layout::inline::raised_text::baseline_shift;
use div_style::{ComputedStyle, Display, VerticalAlign};

/// For each of the decorations that `style` has, outermost first: how far the
/// baseline of its decorating box is under the baseline of the text `node`.
pub(crate) fn drops(doc: &Document, node: NodeId, style: &ComputedStyle) -> Vec<f32> {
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
