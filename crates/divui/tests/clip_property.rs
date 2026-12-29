//! `clip`, and `clip-path` with `rect()` and `xywh()`: what is drawn and what
//! takes the pointer.

use div::prelude::*;

fn page(style: &str) -> (Document, Element) {
    let document = Document::new(100, 100).unwrap();
    let body = document.body();
    body.set_attribute("style", "margin: 0px").unwrap();
    let element = Element::create(&document, "div").unwrap();
    element.set_attribute("id", "t").unwrap();
    let base = "left: 10px; top: 10px; width: 60px; height: 60px; background-color: black";
    element
        .set_attribute("style", &format!("{base}; {style}"))
        .unwrap();
    body.append_child(&element).unwrap();
    (document, element)
}

/// Whether the element is drawn, and hit, in the middle of the pixel.
fn shows(document: &Document, x: usize, y: usize) -> bool {
    let bitmap = document.render_to_bitmap().unwrap();
    let drawn = bitmap.pixels()[y * bitmap.stride() + x * 4 + 1] < 128
        && bitmap.pixels()[y * bitmap.stride() + x * 4 + 3] > 128;
    let hit = document
        .hit_test(x as f32 + 0.5, y as f32 + 0.5)
        .unwrap()
        .and_then(|element| element.get_attribute("id").unwrap())
        .as_deref()
        == Some("t");
    assert_eq!(drawn, hit, "drawing and the pointer differ at {x}, {y}");
    drawn
}

#[test]
fn clip_cuts_an_absolutely_positioned_element() {
    let (document, element) = page("position: absolute; clip: rect(10px, 40px, auto, 20px)");
    assert!(shows(&document, 30, 20));
    assert!(shows(&document, 49, 69));
    for (x, y) in [(29, 20), (30, 19), (50, 30), (30, 70)] {
        assert!(!shows(&document, x, y), "{x}, {y}");
    }
    // It says nothing for an element in the flow.
    element
        .set_attribute(
            "style",
            "width: 60px; height: 60px; background-color: black; clip: rect(0, 0, 0, 0)",
        )
        .unwrap();
    assert!(shows(&document, 30, 30));
}

#[test]
fn a_visually_hidden_label_draws_nothing() {
    let (document, _) = page(
        "position: absolute; overflow: hidden; width: 1px; height: 1px; clip: rect(0, 0, 0, 0)",
    );
    assert!(!shows(&document, 10, 10));
}

#[test]
fn rect_and_xywh_cut_like_the_inset_with_the_same_edges() {
    for shape in ["rect(10px 40px 100% 20px)", "xywh(20px 10px 20px 50px)"] {
        let (document, _) = page(&format!("position: absolute; clip-path: {shape}"));
        assert!(shows(&document, 30, 20), "{shape}");
        assert!(shows(&document, 49, 69), "{shape}");
        for (x, y) in [(29, 20), (30, 19), (50, 30), (30, 70)] {
            assert!(!shows(&document, x, y), "{shape} {x}, {y}");
        }
    }
}

/// Chrome 147 cuts this fixed box at 150, for the pointer too, as `clip` and
/// `clip-path` hold for all that an element has in it. Div cuts only the boxes
/// that are laid out in the element.
#[test]
fn gap_a_fixed_box_inside_is_not_cut() {
    for style in [
        "clip: rect(auto, 150px, auto, auto)",
        "clip-path: inset(0 -50px 0 0)",
    ] {
        let document = Document::new(200, 100).unwrap();
        let body = document.body();
        body.set_attribute("style", "margin: 0px").unwrap();
        let outer = Element::create(&document, "div").unwrap();
        let base = "position: absolute; left: 0; top: 0; width: 100px; height: 100px";
        outer
            .set_attribute("style", &format!("{base}; {style}"))
            .unwrap();
        body.append_child(&outer).unwrap();
        let fixed = Element::create(&document, "div").unwrap();
        fixed.set_attribute("id", "t").unwrap();
        fixed
            .set_attribute(
                "style",
                "position: fixed; left: 80px; top: 0; width: 100px; height: 50px; \
                 background-color: black",
            )
            .unwrap();
        outer.append_child(&fixed).unwrap();
        assert!(shows(&document, 149, 20), "{style}");
        assert!(shows(&document, 179, 20), "{style}: the gap is closed");
    }
}
