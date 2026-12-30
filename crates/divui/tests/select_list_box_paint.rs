//! HTML, Rendering, "The select element". Only a drop-down has an arrow.

use div::prelude::*;

#[path = "select_list_box_paint/hidden_rows.rs"]
mod hidden_rows;

/// Look for ink in the interior of an empty select. Leave the border,
/// list box corners and any scroll bar outside the comparison.
fn has_arrow(size: &str, multiple: bool, native: bool) -> bool {
    let doc = Document::new(120, 80).unwrap();
    let select = Element::create(&doc, "select").unwrap();
    select.set_attribute("size", size).unwrap();
    if multiple {
        select.set_attribute("multiple", "").unwrap();
    }
    select.set_native_appearance(native).unwrap();
    select
        .apply_style(&style! {
            position: absolute; left: 0; top: 0; width: 120px; height: 80px;
            background-color: white;
        })
        .unwrap();
    doc.body().append_child(&select).unwrap();
    let bitmap = doc.render_to_bitmap().unwrap();
    (4..76).any(|y| {
        let row = &bitmap.pixels()[y * bitmap.stride()..][..120 * 4];
        row[4 * 100..4 * 117]
            .chunks_exact(4)
            .any(|pixel| pixel != &row[40..44])
    })
}

#[test]
fn only_a_native_drop_down_paints_an_arrow() {
    assert!(has_arrow("1", false, true));
    assert!(has_arrow("0", false, true));
    assert!(!has_arrow("1", false, false));
    assert!(!has_arrow("1", true, true));
    assert!(!has_arrow("4", false, true));
    assert!(!has_arrow(" +2", false, true));
}
