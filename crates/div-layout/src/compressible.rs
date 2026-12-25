//! Replaced boxes that give way to their container: CSS Sizing 3, section
//! 5.2.2. `tests/fidelity/fixtures/percent-images-v1` has the captures.

use div_dom::NodeData;
use div_geometry::{Length, LengthType};

/// Whether the width of a replaced box or form control follows its container,
/// so that it contributes nothing but its edges and its minimum width to the
/// container's min-content width. A percentage maximum does it for images and
/// other replaced elements only.
pub(crate) fn is_compressible(node: &NodeData) -> bool {
    has_percentage(&node.style.width)
        || (node.form_control.is_none() && has_percentage(&node.style.max_width))
}

/// Whether a size has a percentage. A calculation of lengths alone has none.
fn has_percentage(length: &Length) -> bool {
    match length.length_type() {
        LengthType::Percent => true,
        LengthType::Calculated => length.calculated(0.0) != length.calculated(1024.0),
        _ => false,
    }
}
