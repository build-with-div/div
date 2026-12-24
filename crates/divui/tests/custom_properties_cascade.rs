//! Custom properties and `var()` with the features that landed beside them:
//! `calc()` for sizes, the browser preset's user agent sheet (`revert` has
//! an origin to roll back to) and the document root (`:root` is `<html>`).
//!
//! The expected values follow from the cascade and from the arithmetic of
//! fixed lengths. Chromium's values for `calc()` over `var()` in margins and
//! padding are pinned by the custom-properties-v1 oracle.

use div::typed_style::Length;
use div::{Document, Element, StylePreset, stylesheet};

stylesheet!(joint {
    #outer { width: 200px; --spacing: 4px; --x: 30px }
    #nine { width: calc(var(--spacing) * 9); height: 1px }
    #capped { width: 500px; max-width: calc(100% - var(--x)); height: 1px }
});

stylesheet!(reverting {
    p { margin-top: 3px; margin-bottom: 3px }
    #back { margin-top: revert }
    dialog { padding: 0 }
    #dialog-back { padding-top: revert }
});

stylesheet!(rooted {
    :root { --gap: 7px }
    #child { margin-left: var(--gap) }
});

fn child(document: &Document, parent: &Element, tag: &str, id: &str) -> Element {
    let element = Element::create(document, tag).unwrap();
    element.set_attribute("id", id).unwrap();
    parent.append_child(&element).unwrap();
    element
}

fn width(element: &Element) -> f32 {
    element.bounding_rect().unwrap().expect("a box").width
}

#[test]
fn calc_takes_var_in_sizes() {
    let document = Document::new(400, 300).unwrap();
    document.adopt_stylesheet(&joint::SHEET).unwrap();
    let outer = child(&document, &document.body(), "div", "outer");
    let nine = child(&document, &outer, "div", "nine");
    let capped = child(&document, &outer, "div", "capped");
    // 4px * 9.
    assert_eq!(width(&nine), 36.0);
    // min(500px, 200px - 30px).
    assert_eq!(width(&capped), 170.0);
}

#[test]
fn revert_rolls_back_to_the_browser_sheet() {
    let document = Document::new(400, 300).unwrap();
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    document.adopt_stylesheet(&reverting::SHEET).unwrap();
    let plain = child(&document, &document.body(), "p", "plain");
    let back = child(&document, &document.body(), "p", "back");
    let style = plain.computed_style().unwrap();
    assert_eq!(*style.margin_top(), Length::px(3.0));
    let style = back.computed_style().unwrap();
    // The user agent's `margin-top: 1em` at the initial 16px font size; the
    // author's `margin-bottom` still applies.
    assert_eq!(*style.margin_top(), Length::px(16.0));
    assert_eq!(*style.margin_bottom(), Length::px(3.0));
}

#[test]
fn revert_without_a_browser_sheet_is_unset() {
    let document = Document::new(400, 300).unwrap();
    document.adopt_stylesheet(&reverting::SHEET).unwrap();
    let back = child(&document, &document.body(), "p", "back");
    // No preset: the user agent origin holds no `p` rule, so `revert`
    // leaves the initial value.
    assert_eq!(
        *back.computed_style().unwrap().margin_top(),
        Length::px(0.0)
    );
}

#[test]
fn revert_in_a_dialog_reaches_the_dialog_rules() {
    for preset in [StylePreset::NONE, StylePreset::BROWSER] {
        let document = Document::new(400, 300).unwrap();
        document.set_style_preset(preset).unwrap();
        document.adopt_stylesheet(&reverting::SHEET).unwrap();
        let dialog = child(&document, &document.body(), "dialog", "dialog-back");
        dialog.set_attribute("open", "").unwrap();
        let style = dialog.computed_style().unwrap();
        // The dialog rules' `padding: 1em`; the author's `padding: 0`
        // keeps the other sides.
        assert_eq!(*style.padding_top(), Length::px(16.0), "{preset:?}");
        assert_eq!(*style.padding_left(), Length::px(0.0), "{preset:?}");
    }
}

#[test]
fn root_custom_properties_are_on_html() {
    let document = Document::new(400, 300).unwrap();
    document.adopt_stylesheet(&rooted::SHEET).unwrap();
    let html = document.document_element();
    assert_eq!(
        html.computed_style().unwrap().custom_property("--gap"),
        Some("7px")
    );
    let inner = child(&document, &document.body(), "div", "child");
    assert_eq!(
        *inner.computed_style().unwrap().margin_left(),
        Length::px(7.0)
    );
}
