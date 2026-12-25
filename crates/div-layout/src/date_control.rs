//! Sizes of a date or time field.
//!
//! HTML sections 4.10.5.1.7 to 4.10.5.1.11 leave them to the browser. They are
//! measured from pinned Chromium 147 in English (United States), cases
//! `date-fields` and `time-fields` of `tests/fidelity/fixtures/ua-defaults-v1`.

use div_dom::{ControlPicker, DateField, Document, NodeId};
use div_geometry::LayoutUnit;
use div_text::{Font, TextDirection, TextShaper};

/// The width a text takes on the layout grid.
pub fn part_width(font: &Font, text: &str) -> f32 {
    let width = TextShaper::new()
        .shape(text, font, TextDirection::Ltr)
        .width();
    LayoutUnit::from_f32_ceil(width).to_f32()
}

/// The space beside a part that can be edited.
pub const PART_PADDING: f32 = 1.0;

/// The side of a button's picture and the space around it.
pub fn picker_size(doc: &Document, node: NodeId, picker: ControlPicker) -> (f32, f32) {
    let font_size = doc.node(node).style.font_size;
    match picker {
        ControlPicker::Calendar => (font_size, doc.zoomed(2.0)),
        ControlPicker::Clock => (font_size * 1.05, doc.zoomed(3.0)),
    }
}

/// The natural width and height of a field's content: room for the widest
/// text of every part, and the button.
pub fn natural_size(
    doc: &Document,
    node: NodeId,
    field: &DateField,
    picker: ControlPicker,
    font: &Font,
    line: f32,
) -> (f32, f32) {
    let padding = doc.zoomed(2.0 * PART_PADDING);
    let text: f32 = field
        .parts
        .iter()
        .map(|part| {
            let widest = part
                .candidates()
                .iter()
                .map(|text| part_width(font, text))
                .fold(0.0, f32::max);
            widest + if part.unit.is_some() { padding } else { 0.0 }
        })
        .sum();
    let (side, space) = picker_size(doc, node, picker);
    let button = side + 2.0 * space;
    // The clock keeps its distance from the text, another one on Windows
    // (ua-defaults-v1, case `date-buttons` on both platforms).
    let gap = match picker {
        ControlPicker::Calendar => 0.0,
        ControlPicker::Clock => doc.zoomed(if cfg!(windows) { 8.0 } else { 6.0 }),
    };
    (text.ceil() + gap + button, (line + padding).max(button))
}
