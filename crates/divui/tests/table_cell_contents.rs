//! A table places its cells' contents once, and a row's children that are no
//! cells share one anonymous cell. The numbers are pinned Chromium 147's
//! (147.0.7727.50, recorded on 26 December 2026 at 1x and 1.25x with the same
//! results; experiment `chrome_table_fixes2.py`). The contents are inline
//! blocks of fixed sizes, so no text width plays a part.

use div::prelude::*;
use div::StylePreset;

fn document() -> Document {
    let document = Document::new(800, 600).unwrap();
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    document
        .register_font_face(
            std::sync::Arc::<[u8]>::from(
                include_bytes!("../../div-text/fonts/Ahem.ttf").as_slice(),
            ),
            FontFaceDescriptor::new("Ahem"),
        )
        .unwrap();
    document.body().set_attribute("style", "margin:0").unwrap();
    document
}

fn child(document: &Document, parent: &Element, tag: &str, style: &str) -> Element {
    let element = Element::create(document, tag).unwrap();
    element.set_attribute("style", style).unwrap();
    parent.append_child(&element).unwrap();
    element
}

/// An inline block of a fixed size, at the top of its line.
fn block(document: &Document, parent: &Element, width: u32, height: u32) -> Element {
    child(
        document,
        parent,
        "span",
        &format!("display:inline-block;width:{width}px;height:{height}px;vertical-align:top"),
    )
}

fn rect(rect: Rect) -> [f32; 4] {
    [rect.x, rect.y, rect.width, rect.height]
}

const CELL: &str = "font:20px/1 Ahem;vertical-align:middle;width:6em;height:20em;\
    display:table-cell;column-count:2;column-gap:0";

/// A cell with columns, 400px high, holds nine 20px lines in each column.
/// The table centres them once: the multicol layout of the cell does not
/// centre them too.
#[test]
fn a_table_places_a_cell_with_columns_once() {
    // (wrapper, extra cell style, first line, last line)
    let cases = [
        ("", "", [0.0, 110.0, 60.0, 20.0], [60.0, 270.0, 60.0, 20.0]),
        (
            "display:table",
            "",
            [0.0, 110.0, 60.0, 20.0],
            [60.0, 270.0, 60.0, 20.0],
        ),
        (
            "display:table",
            ";vertical-align:bottom",
            [0.0, 220.0, 60.0, 20.0],
            [60.0, 380.0, 60.0, 20.0],
        ),
    ];
    for (wrapper, extra, first, last) in cases {
        let document = document();
        let body = document.body();
        let parent = if wrapper.is_empty() {
            body.clone()
        } else {
            child(&document, &body, "div", wrapper)
        };
        let cell = child(&document, &parent, "div", &format!("{CELL}{extra}"));
        let span = child(&document, &cell, "span", "");
        let lines: Vec<Element> = (0..18).map(|_| block(&document, &span, 60, 20)).collect();
        let at = |line: &Element| rect(line.bounding_rect().unwrap().unwrap());
        assert_eq!(
            (at(&lines[0]), at(&lines[17])),
            (first, last),
            "{wrapper} {extra}"
        );
    }
}

/// Inline content and blocks in a row are one anonymous cell (CSS 2.2,
/// section 17.2.1), so the blocks stack in it, as wide as its widest line.
#[test]
fn a_rows_children_that_are_no_cells_share_one_cell() {
    for wrapper in ["", "display:table"] {
        let document = document();
        let body = document.body();
        let parent = if wrapper.is_empty() {
            body.clone()
        } else {
            child(&document, &body, "div", wrapper)
        };
        let row = child(
            &document,
            &parent,
            "div",
            "display:table-row;font:16px/1 Ahem",
        );
        block(&document, &row, 48, 16);
        let a = child(&document, &row, "div", "");
        block(&document, &a, 112, 16);
        let b = child(&document, &row, "div", "");
        block(&document, &b, 80, 16);
        block(&document, &row, 64, 16);
        let found = [&row, &a, &b].map(|element| rect(element.bounding_rect().unwrap().unwrap()));
        assert_eq!(
            found,
            [
                [0.0, 0.0, 112.0, 64.0],
                [0.0, 16.0, 112.0, 16.0],
                [0.0, 32.0, 112.0, 16.0],
            ],
            "{wrapper}"
        );
    }
}
