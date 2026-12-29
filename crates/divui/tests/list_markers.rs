//! Numbers beside list items. In Ahem every digit and the point fill one em
//! and a space is empty, so the ink of a marker gives its length: HTML's
//! ordinal value of a list item, and CSS Counter Styles 3's `decimal` with
//! its suffix `. `, ending where the item's box starts.

use div::prelude::*;
use div::StyleSheet;

const SIZE: usize = 10;
const INDENT: usize = 100;

/// The first and last inked column of row `row`, left of the item's box.
fn ink(document: &Document, row: usize) -> Option<(usize, usize)> {
    let bitmap = document.render_to_bitmap().unwrap();
    let start = (row * SIZE + SIZE / 2) * bitmap.stride();
    let inked: Vec<usize> = (0..INDENT)
        .filter(|x| bitmap.pixels()[start + x * 4] < 128)
        .collect();
    Some((*inked.first()?, *inked.last()?))
}

#[test]
fn markers_number_their_items() {
    let document = Document::with_viewport_metrics(
        ViewportMetrics::from_logical_size(200.0, 100.0, 1.0).unwrap(),
    )
    .unwrap();
    let ahem = include_bytes!("../../div-text/fonts/Ahem.ttf").as_slice();
    document
        .register_font_face(
            std::sync::Arc::<[u8]>::from(ahem),
            FontFaceDescriptor::new("Ahem"),
        )
        .unwrap();
    document
        .body()
        .set_attribute(
            "style",
            "margin:0;font:10px/10px Ahem;background:#fff;color:#000",
        )
        .unwrap();
    let list = Element::create(&document, "ol").unwrap();
    list.set_attribute(
        "style",
        "margin:0;padding:0 0 0 100px;list-style-type:decimal",
    )
    .unwrap();
    list.set_attribute("start", "9").unwrap();
    let mut items = Vec::new();
    for _ in 0..3 {
        let item = Element::create(&document, "li").unwrap();
        item.set_text("x").unwrap();
        list.append_child(&item).unwrap();
        items.push(item);
    }
    document.body().append_child(&list).unwrap();
    // "9. ", "10. " and "11. ".
    assert_eq!(ink(&document, 0), Some((70, 89)));
    assert_eq!(ink(&document, 1), Some((60, 89)));
    assert_eq!(ink(&document, 2), Some((60, 89)));

    items[1].set_attribute("value", "123").unwrap();
    assert_eq!(ink(&document, 1), Some((50, 89)));
    assert_eq!(ink(&document, 2), Some((50, 89)), "124 follows");

    list.set_attribute(
        "style",
        "margin:0;padding:0 0 0 100px;list-style-type:lower-roman",
    )
    .unwrap();
    // "ix. "
    assert_eq!(ink(&document, 0), Some((60, 89)));
    list.set_attribute("style", "margin:0;padding:0 0 0 100px;list-style-type:none")
        .unwrap();
    assert_eq!(ink(&document, 0), None);
}

/// CSS Pseudo-Elements 4, section 4.2, has the animation properties among
/// those that apply to `::marker`. Div reads them there and runs nothing.
#[test]
fn gap_an_animation_of_a_marker_does_not_run() {
    let run = |rule: &str| {
        let document = Document::new(200, 40).unwrap();
        let sheet = format!(
            "@keyframes fade {{ from {{ color: rgb(255, 255, 255) }} \
             to {{ color: rgb(255, 255, 255) }} }} {rule} {{ animation: fade 1s infinite }}"
        );
        let sheet = StyleSheet::parse(&sheet).unwrap();
        document.adopt_stylesheet(&sheet).unwrap();
        let item = Element::create(&document, "li").unwrap();
        item.set_attribute(
            "style",
            "margin: 0 0 0 100px; font: 10px/10px serif; list-style-type: decimal; color: #000",
        )
        .unwrap();
        document
            .body()
            .set_attribute("style", "margin: 0; background: #fff")
            .unwrap();
        document.body().append_child(&item).unwrap();
        document.begin_frame(0.0).unwrap();
        document.begin_frame(500.0).unwrap();
        let bitmap = document.render_to_bitmap().unwrap();
        let mut pixels = bitmap.pixels().chunks(4);
        pixels.any(|pixel| pixel[0] < 128)
    };
    assert!(!run("li"), "the marker has the colour of its item");
    assert!(run("li::marker"), "the gap is closed");
}
