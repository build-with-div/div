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
    // Half-transparent blue over the white page.
    assert!((127..=128).contains(&channels[0]), "{channels:?}");
    assert!((127..=128).contains(&channels[1]), "{channels:?}");
    assert_eq!(channels[2], 255, "{channels:?}");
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
