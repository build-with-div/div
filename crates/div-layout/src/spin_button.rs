//! The two arrows at the end of a number field
//! (native-popups-v1, `boxes` and `spins`).

use div_dom::{Document, FormControlRole, NodeId};

use crate::fragment::Fragment;

/// The width of the arrows' button in CSS pixels.
const WIDTH: f32 = 15.0;

/// How much of a control's content width its spin button takes: some for a
/// number field that the browser draws, whether the button shows or not.
pub fn spin_button_width(doc: &Document, node: NodeId) -> f32 {
    let data = doc.node(node);
    let spins = data.form_control == Some(FormControlRole::TextInput)
        && data.browser_control.is_some()
        && doc
            .attribute(node, "type")
            .is_some_and(|kind| kind.eq_ignore_ascii_case("number"));
    if spins {
        doc.zoomed(WIDTH) * doc.element_zoom(node) as f32
    } else {
        0.0
    }
}

/// Where a number field has its spin button, from the field's border box:
/// left, top, right and bottom. It is as high as the field's line and at the
/// end of the content.
pub fn spin_button(doc: &Document, fragment: &Fragment) -> Option<(f32, f32, f32, f32)> {
    let width = spin_button_width(doc, fragment.node_id);
    if width == 0.0 {
        return None;
    }
    let (left, top, right, bottom) = crate::text_control::value_editor(doc, fragment)?.viewport;
    let rtl = doc.node(fragment.node_id).style.direction == div_style::Direction::Rtl;
    Some(if rtl {
        (left - width, top, left, bottom)
    } else {
        (right, top, right + width, bottom)
    })
}
