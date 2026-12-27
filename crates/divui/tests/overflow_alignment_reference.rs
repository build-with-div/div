//! A native rendering smoke test for the table of clipped samples in
//! CSS Overflow's `overflow-alignment-001-ref`. The WPT replay separately
//! exercises the large generated fixture constructor that used to abort.

use div::{Document, Element};

fn append(document: &Document, parent: &Element, tag: &str, style: &str) -> Element {
    let child = Element::create(document, tag).unwrap();
    child.set_attribute("style", style).unwrap();
    parent.append_child(&child).unwrap();
    child
}

#[test]
fn render_a_table_of_clipped_alignment_samples() {
    let document = Document::new(192, 480).unwrap();
    let body = document.body();
    body.set_attribute("style", "margin: 0; background: white")
        .unwrap();
    let table = append(
        &document,
        &body,
        "table",
        "table-layout: fixed; width: 168px; border-spacing: 0",
    );
    let group = append(&document, &table, "tbody", "");
    for _ in 0..18 {
        let row = append(&document, &group, "tr", "");
        for _ in 0..7 {
            let cell = append(&document, &row, "td", "padding: 0");
            let clip = append(
                &document,
                &cell,
                "div",
                "position: relative; overflow: hidden; width: 24px; height: 24px",
            );
            let sample = append(
                &document,
                &clip,
                "div",
                "position: absolute; left: 0; top: 0; width: 72px; height: 72px; background: lime",
            );
            for _ in 0..9 {
                append(&document, &sample, "div", "height: 8px");
            }
        }
    }

    let frame = document.render_to_bitmap().unwrap();
    let pixel = |x: usize, y: usize| {
        let start = y * frame.stride() as usize + x * 4;
        &frame.pixels()[start..start + 4]
    };
    // CSS 2 §17.5.2.1: seven fixed-width columns fill the 168px table.
    // CSS 2 §11.1.1: the overflow-hidden sample paints only inside its clip.
    assert_eq!(pixel(167, 431), [0, 255, 0, 255]);
    assert_eq!(pixel(168, 431), [255, 255, 255, 255]);
    assert_eq!(pixel(167, 432), [255, 255, 255, 255]);
}
