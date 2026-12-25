//! The two arrows at the end of a number field
//! (native-popups-v1, `boxes` and `spins`), and the clear button at the end
//! of a search field (form-extras-v1, `search`).

use div_dom::{Document, FormControlRole, NodeId};

use crate::fragment::Fragment;

/// The width of the arrows' button in CSS pixels.
const WIDTH: f32 = 15.0;

/// A search field's clear button: 1px after the text, 9px wide, then 3px to
/// the content's end. A press 8 to 16px inside the right edge of a 200px
/// field, with its 2px border and 2px padding, clears it (form-extras-v1,
/// `search`).
const CANCEL_BEFORE: f32 = 1.0;
const CANCEL_WIDTH: f32 = 9.0;
const CANCEL_AFTER: f32 = 3.0;

fn input_type_is(doc: &Document, node: NodeId, kind: &str) -> bool {
    let data = doc.node(node);
    data.form_control == Some(FormControlRole::TextInput)
        && data.browser_control.is_some()
        && doc
            .attribute(node, "type")
            .is_some_and(|value| value.eq_ignore_ascii_case(kind))
}

/// How much of a control's content width its spin button takes: some for a
/// number field that the browser draws, whether the button shows or not.
pub fn spin_button_width(doc: &Document, node: NodeId) -> f32 {
    let width = if input_type_is(doc, node, "number") {
        WIDTH
    } else if input_type_is(doc, node, "search") {
        // The clear button's room is kept whether it shows or not.
        CANCEL_BEFORE + CANCEL_WIDTH + CANCEL_AFTER
    } else {
        return 0.0;
    };
    doc.zoomed(width) * doc.element_zoom(node) as f32
}

/// Where a search field has its clear button, from the field's border box:
/// left, top, right and bottom, as high as the field's line. Whether it
/// shows is the painter's and the press's to decide.
pub fn search_cancel_button(doc: &Document, fragment: &Fragment) -> Option<(f32, f32, f32, f32)> {
    if !input_type_is(doc, fragment.node_id, "search") {
        return None;
    }
    let scale = doc.zoomed(1.0) * doc.element_zoom(fragment.node_id) as f32;
    let (left, top, right, bottom) = crate::text_control::value_editor(doc, fragment)?.viewport;
    let rtl = doc.node(fragment.node_id).style.direction == div_style::Direction::Rtl;
    Some(if rtl {
        let end = left - CANCEL_BEFORE * scale;
        (end - CANCEL_WIDTH * scale, top, end, bottom)
    } else {
        let start = right + CANCEL_BEFORE * scale;
        (start, top, start + CANCEL_WIDTH * scale, bottom)
    })
}

/// Where a number field has its spin button, from the field's border box:
/// left, top, right and bottom. It is as high as the field's line and at the
/// end of the content.
pub fn spin_button(doc: &Document, fragment: &Fragment) -> Option<(f32, f32, f32, f32)> {
    if !input_type_is(doc, fragment.node_id, "number") {
        return None;
    }
    let width = spin_button_width(doc, fragment.node_id);
    let (left, top, right, bottom) = crate::text_control::value_editor(doc, fragment)?.viewport;
    let rtl = doc.node(fragment.node_id).style.direction == div_style::Direction::Rtl;
    Some(if rtl {
        (left - width, top, left, bottom)
    } else {
        (right, top, right + width, bottom)
    })
}
