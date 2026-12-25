//! `::backdrop` in a style sheet: a rule whose selector ends in `::backdrop`
//! styles the backdrop of each top-layer element its subject matches (CSS
//! Position 4), never the element itself. `set_backdrop_style` comes after
//! it, like a `style` attribute.

use div::prelude::*;
use div::stylesheet;

stylesheet!(backdrop_sheet {
    dialog::backdrop { background-color: rgb(0, 0, 255); opacity: 0.5 }
    .dim::backdrop { background-color: rgb(255, 0, 0) }
    #plain::backdrop { opacity: 0.25 }
});

fn pixel(bitmap: &Bitmap, x: usize, y: usize) -> [u8; 4] {
    let offset = y * bitmap.stride() + x * 4;
    bitmap.pixels()[offset..offset + 4].try_into().unwrap()
}

/// The colour pinned Chromium draws at (150, 150) in a scene of
/// `tools/qualification/capture_backdrop_pixels_oracle.py`.
fn recorded(scene: &str) -> [u8; 3] {
    const ORACLE: &str =
        include_str!("../../../tests/fidelity/fixtures/backdrop-pixels-v1/chromium-linux.json");
    let oracle: serde_json::Value = serde_json::from_str(ORACLE).unwrap();
    [0, 1, 2].map(|index| {
        let channel = &oracle["rgba_at_150_150"][scene][index];
        channel.as_u64().unwrap().try_into().unwrap()
    })
}

fn modal(document: &Document, class: Option<&str>) -> Element {
    let dialog = Element::create(document, "dialog").unwrap();
    dialog
        .set_attribute(
            "style",
            "margin: 0; padding: 0; border: none; width: 10px; height: 10px",
        )
        .unwrap();
    if let Some(class) = class {
        dialog.add_class(class).unwrap();
    }
    document.body().append_child(&dialog).unwrap();
    dialog
}

stylesheet!(nested_sheet {
    dialog::backdrop, .plain {
        background-color: rgb(0, 0, 255);
        .title { width: 30px }
        &.dim { width: 40px }
        @media (min-width: 1px) { opacity: 0.5 }
    }
});

/// CSS Nesting 1, section 3: `&` cannot stand for a pseudo-element.
#[test]
fn a_rule_nested_in_a_backdrop_rule_matches_no_element_through_it() {
    let document = Document::new(200, 200).unwrap();
    document.adopt_stylesheet(&nested_sheet::SHEET).unwrap();
    let dialog = modal(&document, Some("dim"));
    let title = |parent: &Element| {
        let title = Element::create(&document, "div").unwrap();
        title.add_class("title").unwrap();
        parent.append_child(&title).unwrap();
        title.computed_style().unwrap().width
    };
    dialog.show_modal().unwrap();
    assert_ne!(title(&dialog), Length::px(30.0));
    assert_eq!(dialog.computed_style().unwrap().width, Length::px(10.0));
    // Declarations of a group rule in the block still style the backdrop.
    assert_eq!(dialog.backdrop_style().unwrap().unwrap().opacity, 0.5);
    // The list's other selector is not affected.
    let plain = Element::create(&document, "div").unwrap();
    plain.add_class("plain").unwrap();
    document.body().append_child(&plain).unwrap();
    assert_eq!(title(&plain), Length::px(30.0));
}

#[test]
fn a_backdrop_rule_styles_the_backdrop_not_the_element() {
    let document = Document::new(200, 200).unwrap();
    document.adopt_stylesheet(&backdrop_sheet::SHEET).unwrap();
    let dialog = modal(&document, None);
    dialog.show_modal().unwrap();
    let backdrop = dialog.backdrop_style().unwrap().unwrap();
    assert_eq!(backdrop.opacity, 0.5);
    assert_eq!(backdrop.background_color, Color::from_rgba8(0, 0, 255, 255));
    let own = dialog.computed_style().unwrap();
    assert_eq!(own.opacity, 1.0);
    let bitmap = document.render_to_bitmap().unwrap();
    let mut channels = pixel(&bitmap, 150, 150)[..3].to_vec();
    channels.sort_unstable();
    // Half-transparent blue over the white page. Blue is the largest
    // channel, and the other two are equal.
    assert_eq!(channels, recorded("half_blue_over_white"));
}

#[test]
fn more_specific_rules_and_the_api_come_later() {
    let document = Document::new(200, 200).unwrap();
    document.adopt_stylesheet(&backdrop_sheet::SHEET).unwrap();
    let dialog = modal(&document, Some("dim"));
    dialog.show_modal().unwrap();
    let backdrop = dialog.backdrop_style().unwrap().unwrap();
    // `.dim::backdrop` outranks `dialog::backdrop` for the colour.
    assert_eq!(backdrop.background_color, Color::from_rgba8(255, 0, 0, 255));
    assert_eq!(backdrop.opacity, 0.5);
    dialog
        .set_backdrop_style(&div::style! { opacity: 0.75 })
        .unwrap();
    assert_eq!(dialog.backdrop_style().unwrap().unwrap().opacity, 0.75);
}

#[test]
fn an_element_without_a_backdrop_ignores_its_backdrop_rule() {
    let document = Document::new(200, 200).unwrap();
    document.adopt_stylesheet(&backdrop_sheet::SHEET).unwrap();
    let plain = Element::create(&document, "div").unwrap();
    plain.set_attribute("id", "plain").unwrap();
    document.body().append_child(&plain).unwrap();
    assert_eq!(plain.computed_style().unwrap().opacity, 1.0);
}
