//! Boxes that belong together: a translucent box and the positioned boxes in
//! it, the children of a table that share a cell, the lines of a text in a
//! flex container, and the spaces at the end of a line.
//!
//! The rules are those of CSS Color 4 (`opacity`), CSS Positioned Layout 3
//! (section 2.1), CSS 2.2 (section 17.2.1) and CSS Flexbox 1 (section 4). That
//! `opacity` makes no containing block is recorded from Chromium 147 in
//! `tests/fidelity/fixtures/oof-layout-v1`, and that nothing scrolls to the
//! spaces that hang at a line's end in `padded-line-scroll-v1`.

use div::prelude::*;

fn document() -> Document {
    let document = Document::new(400, 300).unwrap();
    document
        .register_font_face(
            std::sync::Arc::<[u8]>::from(
                include_bytes!("../../div-text/fonts/Ahem.ttf").as_slice(),
            ),
            FontFaceDescriptor::new("Ahem"),
        )
        .unwrap();
    let style = "margin:0;font:10px/1 Ahem;background:rgb(255,255,255)";
    document.body().set_attribute("style", style).unwrap();
    document
}

fn child(document: &Document, parent: &Element, tag: &str, style: &str) -> Element {
    let element = Element::create(document, tag).unwrap();
    element.set_attribute("style", style).unwrap();
    parent.append_child(&element).unwrap();
    element
}

fn rect(element: &Element) -> [f32; 4] {
    let rect = element.bounding_rect().unwrap().unwrap();
    [rect.x, rect.y, rect.width, rect.height]
}

fn pixel(document: &Document, x: usize, y: usize) -> [u8; 3] {
    let bitmap = document.render_to_bitmap().unwrap();
    let offset = y * bitmap.stride() + x * 4;
    bitmap.pixels()[offset..offset + 3].try_into().unwrap()
}

/// The ways a box can hold a positioned one.
const WRAPPERS: [&str; 5] = [
    "",
    "display:flex",
    "display:grid",
    "display:table",
    "display:inline-block;vertical-align:top",
];

#[test]
fn a_translucent_box_does_not_place_the_positioned_boxes_in_it() {
    for wrapper in WRAPPERS {
        for opacity in ["1", "0.5"] {
            let document = document();
            let style = "position:relative;width:300px;height:200px";
            let holder = child(&document, &document.body(), "div", style);
            child(&document, &holder, "div", "height:30px");
            let style = format!("opacity:{opacity};{wrapper}");
            let group = child(&document, &holder, "div", &style);
            // Something in the flow, so that a table has a cell for the rest.
            let inner = child(&document, &group, "div", "");
            let boxed = |style: &str| rect(&child(&document, &inner, "div", style));
            let place = "position:absolute;width:20px;height:10px;";
            assert_eq!(
                [
                    boxed("position:absolute;inset:0"),
                    boxed(&format!("{place}top:8px;right:8px")),
                    boxed(&format!("{place}bottom:0;left:50%")),
                    // Without insets a box stays where the flow would put it.
                    boxed(place),
                ],
                [
                    [0.0, 0.0, 300.0, 200.0],
                    [272.0, 8.0, 20.0, 10.0],
                    [150.0, 190.0, 20.0, 10.0],
                    [0.0, 30.0, 20.0, 10.0],
                ],
                "opacity {opacity}, {wrapper}"
            );
        }
    }
}

#[test]
fn a_translucent_box_draws_the_positioned_boxes_in_it() {
    // The same black box in a group whose other box is in the flow.
    let plain = document();
    let group = child(&plain, &plain.body(), "div", "opacity:0.5");
    let style = "width:40px;height:40px;background:rgb(0,0,0)";
    child(&plain, &group, "div", style);
    let style = "position:relative;top:-40px;left:20px;width:60px;height:40px;\
        background:rgb(255,255,255)";
    child(&plain, &group, "div", style);
    let half_black = pixel(&plain, 10, 10);
    assert!((120..=135).contains(&half_black[0]), "{half_black:?}");

    for wrapper in WRAPPERS {
        let document = document();
        let style = "position:relative;width:300px;height:200px";
        let holder = child(&document, &document.body(), "div", style);
        let group = child(&document, &holder, "div", &format!("opacity:0.5;{wrapper}"));
        let inner = child(&document, &group, "div", "");
        let style = "width:40px;height:40px;background:rgb(0,0,0)";
        child(&document, &inner, "div", style);
        // Over half of the box in the flow. One group: the page shows through
        // once, and not the box below.
        let style = "position:absolute;top:0;left:20px;width:60px;height:40px;z-index:9;\
            background:rgb(255,255,255)";
        child(&document, &inner, "div", style);
        let style = "position:absolute;top:100px;left:0;width:40px;height:40px;z-index:9;\
            background:rgb(0,0,0)";
        child(&document, &inner, "div", style);
        // The group is one entry of the stacking order, whatever is in it.
        let style = "position:relative;top:60px;width:20px;height:80px;\
            background:rgb(255,255,255)";
        child(&document, &holder, "div", style);

        let half = pixel(&document, 10, 10);
        assert_eq!(half, half_black, "{wrapper}: the box in the flow");
        assert_eq!(
            pixel(&document, 30, 10),
            [255; 3],
            "{wrapper}: over the first box"
        );
        assert_eq!(
            pixel(&document, 30, 120),
            half,
            "{wrapper}: outside the wrapper"
        );
        assert_eq!(
            pixel(&document, 10, 120),
            [255; 3],
            "{wrapper}: under a later box"
        );
        group
            .set_attribute("style", &format!("opacity:0;{wrapper}"))
            .unwrap();
        assert_eq!(pixel(&document, 30, 120), [255; 3], "{wrapper}: invisible");
        group.set_attribute("style", wrapper).unwrap();
        assert_eq!(pixel(&document, 30, 120), [0; 3], "{wrapper}: opaque");
    }
}

#[test]
fn a_fade_takes_the_positioned_boxes_along_from_its_first_step() {
    let steps = |style: &str| {
        let document = document();
        let holder = child(&document, &document.body(), "div", "position:relative");
        let fade = "transition:opacity 100ms linear;opacity";
        let group = child(&document, &holder, "div", &format!("{fade}:1"));
        let style = format!("width:40px;height:40px;background:rgb(0,0,0);{style}");
        child(&document, &group, "div", &style);
        document.advance_time(0.0).unwrap();
        let mut steps = vec![pixel(&document, 10, 10)];
        for opacity in ["0", "1"] {
            let style = format!("{fade}:{opacity}");
            group.set_attribute("style", &style).unwrap();
            for _ in 0..5 {
                steps.push(pixel(&document, 10, 10));
                document.advance_time_by(25.0).unwrap();
            }
        }
        steps
    };
    let in_flow = steps("");
    assert!((120..=135).contains(&in_flow[3][0]), "{in_flow:?}");
    assert_eq!(steps("position:absolute;top:0"), in_flow);
}

/// A box around one of a fixed size.
fn block(document: &Document, parent: &Element, width: u32, height: u32) -> Element {
    let outer = child(document, parent, "div", "");
    child(
        document,
        &outer,
        "div",
        &format!("width:{width}px;height:{height}px"),
    );
    outer
}

#[test]
fn the_children_of_a_table_that_are_no_parts_share_a_cell() {
    let document = document();
    let table = child(
        &document,
        &document.body(),
        "div",
        "display:table;margin:0 auto",
    );
    let title = block(&document, &table, 80, 20);
    let text = block(&document, &table, 50, 30);
    assert_eq!(
        [&table, &title, &text].map(rect),
        [
            [160.0, 0.0, 80.0, 50.0],
            [160.0, 0.0, 80.0, 20.0],
            [160.0, 20.0, 80.0, 30.0],
        ]
    );
}

#[test]
fn the_texts_and_inline_boxes_of_a_table_share_a_line() {
    let document = document();
    let table = child(&document, &document.body(), "div", "display:table");
    table.append_text_node("Hello ").unwrap();
    let first = child(&document, &table, "b", "font-weight:400");
    first.append_text_node("wor").unwrap();
    table.append_text_node(" ").unwrap();
    let second = child(&document, &table, "b", "font-weight:400");
    second.append_text_node("ld").unwrap();
    let place = |element: &Element| rect(element).map(f32::round);
    assert_eq!(place(&table), [0.0, 0.0, 120.0, 10.0]);
    assert_eq!(place(&first), [60.0, 0.0, 30.0, 10.0]);
    assert_eq!(place(&second), [100.0, 0.0, 20.0, 10.0]);
}

#[test]
fn a_run_beside_the_parts_of_a_table_has_a_cell_of_its_own() {
    // The run is in the table beside a row, in the table's one row group
    // beside a row, or inside an element without a box.
    for around in ["", "display:table-row-group", "display:contents"] {
        let document = document();
        let table = child(&document, &document.body(), "div", "display:table");
        let parent = match around {
            "" => table.clone(),
            style => child(&document, &table, "div", style),
        };
        let row = child(&document, &parent, "div", "display:table-row");
        let cell = child(&document, &row, "div", "display:table-cell");
        block(&document, &cell, 30, 10);
        let first = block(&document, &parent, 80, 20);
        let second = block(&document, &parent, 50, 30);
        assert_eq!(
            [&table, &cell, &first, &second].map(rect),
            [
                [0.0, 0.0, 80.0, 60.0],
                [0.0, 0.0, 80.0, 10.0],
                [0.0, 10.0, 80.0, 20.0],
                [0.0, 30.0, 80.0, 30.0],
            ],
            "{around}"
        );
    }
}

#[test]
fn a_run_beside_the_cells_of_a_row_has_a_cell_of_its_own() {
    let document = document();
    let table = child(
        &document,
        &document.body(),
        "div",
        "display:table;line-height:0",
    );
    let row = child(&document, &table, "div", "display:table-row");
    let style = "display:table-cell;vertical-align:top";
    let before = child(&document, &row, "div", style);
    block(&document, &before, 30, 10);
    let first = block(&document, &row, 40, 10);
    let second = block(&document, &row, 20, 10);
    let after = child(&document, &row, "div", style);
    block(&document, &after, 25, 10);
    assert_eq!(
        [&table, &before, &first, &second, &after].map(rect),
        [
            [0.0, 0.0, 95.0, 20.0],
            [0.0, 0.0, 30.0, 20.0],
            [30.0, 0.0, 40.0, 10.0],
            [30.0, 10.0, 40.0, 10.0],
            [70.0, 0.0, 25.0, 20.0],
        ]
    );
}

#[test]
fn a_flex_container_is_as_wide_as_the_longest_line_of_its_text() {
    for display in ["inline-flex", "inline-block"] {
        let document = document();
        let element = |width: &str| {
            let style = format!("display:{display};width:{width}");
            child(&document, &document.body(), "div", &style)
        };
        let width = |element: &Element| rect(element)[2].round();
        let lines = |width: &str| {
            let element = element(width);
            element.append_text_node("Save all").unwrap();
            child(&document, &element, "br", "");
            element.append_text_node("changes").unwrap();
            element
        };
        assert_eq!(width(&lines("auto")), 80.0, "{display}");
        assert_eq!(width(&lines("max-content")), 80.0, "{display}");
        assert_eq!(width(&lines("min-content")), 70.0, "{display}");
        // Two texts side by side: a word can go over from one to the other.
        let texts = |width: &str| {
            let element = element(width);
            element.append_text_node("aaaa bb").unwrap();
            element.append_text_node("bbb cc").unwrap();
            element
        };
        assert_eq!(width(&texts("auto")), 130.0, "{display}");
        assert_eq!(width(&texts("min-content")), 50.0, "{display}");
    }
}

#[test]
fn a_box_does_not_scroll_to_the_spaces_that_hang_at_the_end_of_a_line() {
    let scroll = |style: &str, text: &str, in_span: bool| {
        let document = document();
        let style = format!(
            "width:100px;height:100px;overflow:auto;scrollbar-width:none;white-space:pre-wrap;{style}"
        );
        let holder = child(&document, &document.body(), "div", &style);
        let parent = if in_span {
            child(&document, &holder, "span", "")
        } else {
            holder.clone()
        };
        parent.append_text_node(text).unwrap();
        [holder.scroll_width(), holder.scroll_height()].map(|size| size.unwrap())
    };
    for style in [
        "",
        "direction:rtl",
        "writing-mode:vertical-rl",
        "writing-mode:vertical-lr;direction:rtl",
        "writing-mode:sideways-lr",
    ] {
        for in_span in [false, true] {
            // After the last word, before a wrap and before a line break.
            for text in [
                "abcdefgh        ",
                "abcdefgh        ij",
                "abcdefgh        \nij",
            ] {
                let found = scroll(style, text, in_span);
                assert_eq!(found, [100, 100], "{style} {text:?} {in_span}");
            }
        }
    }
    // A word that is too long still counts, without the spaces after it.
    assert_eq!(scroll("", "abcdefghijkl    ", false), [120, 100]);
    // Those of `pre` don't hang.
    assert_eq!(scroll("white-space:pre", "abcdefgh    ", false), [120, 100]);
}
