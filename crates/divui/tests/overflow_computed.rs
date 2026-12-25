//! The computed overflow pair (CSS Overflow 3 §3): `visible` or `clip`
//! beside a scrolling value computes to `auto` or `hidden`, so the computed
//! style reports the pair layout uses.

use div::prelude::*;
use div::typed_style::{CaptionSide, Overflow};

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

/// CSS 2.2, section 17.4.1: `caption-side` is inherited, so a table can place
/// its caption.
#[test]
fn a_caption_takes_the_side_of_its_table() {
    let document = Document::new(200, 200).unwrap();
    let table = Element::create(&document, "table").unwrap();
    let caption = Element::create(&document, "caption").unwrap();
    table.append_child(&caption).unwrap();
    document.body().append_child(&table).unwrap();
    table.set_caption_side(CaptionSide::Bottom).unwrap();
    assert_eq!(
        caption.computed_style().unwrap().caption_side,
        CaptionSide::Bottom
    );
}
