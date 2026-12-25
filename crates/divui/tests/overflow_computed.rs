//! The computed overflow pair (CSS Overflow 3 §3): `visible` or `clip`
//! beside a scrolling value computes to `auto` or `hidden`, so the computed
//! style reports the pair layout uses.

use div::prelude::*;
use div::typed_style::Overflow;

fn pair(style: &str) -> (Overflow, Overflow) {
    let document = Document::new(200, 200).unwrap();
    let element = Element::create(&document, "div").unwrap();
    document.body().append_child(&element).unwrap();
    element.set_attribute("style", style).unwrap();
    let computed = element.computed_style().unwrap();
    (computed.overflow_x, computed.overflow_y)
}

#[test]
fn visible_beside_a_scrolling_value_computes_to_auto() {
    assert_eq!(pair("overflow-x: auto"), (Overflow::Auto, Overflow::Auto));
    assert_eq!(
        pair("overflow-y: scroll"),
        (Overflow::Auto, Overflow::Scroll)
    );
    assert_eq!(
        pair("overflow-x: hidden"),
        (Overflow::Hidden, Overflow::Auto)
    );
}

#[test]
fn clip_beside_a_scrolling_value_computes_to_hidden() {
    assert_eq!(
        pair("overflow-x: clip; overflow-y: scroll"),
        (Overflow::Hidden, Overflow::Scroll)
    );
}

#[test]
fn visible_and_clip_pairs_are_unchanged() {
    assert_eq!(pair(""), (Overflow::Visible, Overflow::Visible));
    assert_eq!(
        pair("overflow-x: clip; overflow-y: visible"),
        (Overflow::Clip, Overflow::Visible)
    );
}
