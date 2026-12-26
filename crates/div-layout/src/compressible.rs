//! Replaced boxes and form controls that give way to their container: CSS
//! Sizing 3, section 5.2.2, as far as Chromium has it. The captures are in
//! `tests/fidelity/fixtures/percent-images-v1` and `compressible-controls-v1`.

use div_dom::{FormControlRole, NodeData, NodeId};
use div_geometry::{LayoutUnit, Length, LengthType};
use div_style::BoxSizing;

use crate::layout_context::LayoutDocument;

/// What is left and right of the swatch in a color input, in CSS pixels.
const SWATCH_EDGES: f32 = 6.0;

/// What the box contributes to the min-content width of its container when its
/// width follows that container: a border-box width, before the limits of the
/// box apply. `None` leaves the box at its natural size. `edges` are its
/// borders and its padding.
pub(crate) fn min_content_width(
    doc: &dyn LayoutDocument,
    node: NodeId,
    edges: LayoutUnit,
) -> Option<LayoutUnit> {
    let node = doc.node(node);
    let style = &node.style;
    // The width of a box with vertical lines is its block size.
    if !style.writing_mode.is_horizontal() {
        return None;
    }
    let Some(role) = node.form_control else {
        // A percentage maximum compresses only what isn't a form control.
        let follows = has_percentage(&style.width) || has_percentage(&style.max_width);
        return (follows && node.replaced.is_some()).then_some(edges);
    };
    if !has_percentage(&style.width) {
        return None;
    }
    match role {
        FormControlRole::TextInput
        | FormControlRole::FileInput
        | FormControlRole::Range
        | FormControlRole::Select
        | FormControlRole::TextArea => {
            let width = LayoutUnit::from_f32(style.width.calculated(0.0)).clamp_negative_to_zero();
            Some(if style.box_sizing == BoxSizing::BorderBox {
                width.max_of(edges)
            } else {
                width + edges
            })
        }
        FormControlRole::Progress | FormControlRole::Meter => Some(edges),
        FormControlRole::ColorInput if node.browser_control.is_some() => {
            Some(LayoutUnit::from_f32(doc.zoomed(SWATCH_EDGES)) + edges)
        }
        // The others contribute their content, whatever their width is.
        _ => None,
    }
}

/// The width of the inside of a control that the browser draws and that has no
/// boxes for it: the track of a slider, or the edges around a color swatch.
pub(crate) fn drawn_content_width(doc: &dyn LayoutDocument, node: NodeId) -> Option<LayoutUnit> {
    let node = doc.node(node);
    node.browser_control.as_ref()?;
    let css_pixels = match node.form_control? {
        FormControlRole::Range => 129.0,
        FormControlRole::ColorInput => SWATCH_EDGES,
        _ => return None,
    };
    (node.replaced.is_none()).then(|| LayoutUnit::from_f32(doc.zoomed(css_pixels)))
}

/// Whether the min-content size of the box itself, which its automatic and
/// `min-content` minimum widths start from, is its natural size all the same.
/// That of a form control is compressed too.
pub(crate) fn keeps_natural_minimum(node: &NodeData) -> bool {
    node.replaced.is_some() && node.form_control.is_none()
}

/// Whether a size has a percentage. A calculation of lengths alone has none.
pub(crate) fn has_percentage(length: &Length) -> bool {
    match length.length_type() {
        LengthType::Percent => true,
        LengthType::Calculated => length.calculated(0.0) != length.calculated(1024.0),
        _ => false,
    }
}
