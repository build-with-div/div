//! A modal dialog paints in the top layer (CSS Position 4, "Top Layer"):
//! above every box of the page whatever its `z-index`, without its
//! ancestors' opacity, and over its `::backdrop`, which covers the
//! viewport.

use div::prelude::*;

fn pixel(bitmap: &Bitmap, x: usize, y: usize) -> [u8; 4] {
    let offset = y * bitmap.stride() + x * 4;
    bitmap.pixels()[offset..offset + 4].try_into().unwrap()
}

/// A 200×200 page: a red box with `z-index: 1000` over everything, and a
/// green 100×100 modal dialog at the top left inside a half-transparent
/// wrapper.
fn page() -> (Document, Element) {
    let document = Document::new(200, 200).unwrap();
    let body = document.body();
    let wrapper = Element::create(&document, "div").unwrap();
    wrapper.set_attribute("style", "opacity: 0.5").unwrap();
    let dialog = Element::create(&document, "dialog").unwrap();
    dialog
        .set_attribute(
            "style",
            "margin: 0; padding: 0; border: none; width: 100px; height: 100px; \
             background-color: rgb(0, 255, 0)",
        )
        .unwrap();
    wrapper.append_child(&dialog).unwrap();
    body.append_child(&wrapper).unwrap();
    let cover = Element::create(&document, "div").unwrap();
    cover
        .set_attribute(
            "style",
            "position: absolute; left: 0; top: 0; width: 200px; height: 200px; \
             z-index: 1000; background-color: rgb(255, 0, 0)",
        )
        .unwrap();
    body.append_child(&cover).unwrap();
    (document, dialog)
}

/// Red and blue swap between RGBA and BGRA; sort the colour channels.
fn channels(pixel: [u8; 4]) -> [u8; 3] {
    let mut channels = [pixel[0], pixel[1], pixel[2]];
    channels.sort_unstable();
    channels
}

#[test]
fn a_modal_dialog_paints_above_the_page_and_its_ancestors_opacity() {
    let (document, dialog) = page();
    let before = document.render_to_bitmap().unwrap();
    assert_eq!(
        channels(pixel(&before, 50, 50)),
        [0, 0, 255],
        "red covers the closed dialog"
    );
    dialog.show_modal().unwrap();
    let bitmap = document.render_to_bitmap().unwrap();
    assert_eq!(pixel(&bitmap, 50, 50)[1], 255, "the dialog is opaque green");
    assert_eq!(channels(pixel(&bitmap, 50, 50)), [0, 0, 255]);
    // Outside the dialog its default backdrop, rgba(0, 0, 0, 0.1), dims
    // the red cover.
    let dimmed = channels(pixel(&bitmap, 150, 150));
    assert_eq!(dimmed[..2], [0, 0]);
    assert!((229..=230).contains(&dimmed[2]), "{dimmed:?}");
    dialog.close(None).unwrap();
    let after = document.render_to_bitmap().unwrap();
    assert_eq!(
        channels(pixel(&after, 150, 150)),
        [0, 0, 255],
        "the backdrop goes with the dialog"
    );
}

#[test]
fn an_authored_backdrop_replaces_the_default() {
    let (document, dialog) = page();
    dialog
        .set_backdrop_style(&div::style! { background-color: rgb(0, 0, 255); opacity: 0.5 })
        .unwrap();
    dialog.show_modal().unwrap();
    let backdrop = dialog.backdrop_style().unwrap().unwrap();
    assert_eq!(backdrop.opacity, 0.5);
    let bitmap = document.render_to_bitmap().unwrap();
    let [low, mid, high] = channels(pixel(&bitmap, 150, 150));
    assert_eq!(low, 0);
    assert!(
        (127..=128).contains(&mid) && (127..=128).contains(&high),
        "{mid} {high}"
    );
}

/// An author-placed backdrop sits at its CSS position at any device scale,
/// and catches presses only there.
#[test]
fn a_placed_backdrop_scales_with_the_device() {
    let document = Document::with_viewport_metrics(
        ViewportMetrics::from_logical_size(200.0, 200.0, 2.0).unwrap(),
    )
    .unwrap();
    let dialog = Element::create(&document, "dialog").unwrap();
    dialog
        .set_attribute(
            "style",
            "margin: 0; padding: 0; border: none; width: 10px; height: 10px; \
             background-color: rgb(0, 255, 0)",
        )
        .unwrap();
    document.body().append_child(&dialog).unwrap();
    dialog
        .set_backdrop_style(&div::style! {
            position: absolute; top: 100px; left: 100px; width: 50px; height: 50px;
            background-color: rgb(0, 0, 255);
        })
        .unwrap();
    dialog.show_modal().unwrap();
    let bitmap = document.render_to_bitmap().unwrap();
    assert_eq!(bitmap.width(), 400);
    // Device pixels: the backdrop covers (200, 200) to (300, 300).
    assert_eq!(channels(pixel(&bitmap, 210, 210)), [0, 0, 255]);
    assert_eq!(channels(pixel(&bitmap, 290, 290)), [0, 0, 255]);
    assert_ne!(channels(pixel(&bitmap, 310, 310)), [0, 0, 255]);
    assert_ne!(channels(pixel(&bitmap, 190, 190)), [0, 0, 255]);
    // Presses in CSS pixels: on the backdrop they reach the dialog.
    let hits_dialog = |x: f32, y: f32| {
        document
            .hit_test(x, y)
            .unwrap()
            .is_some_and(|hit| hit.is_same_node(&dialog).unwrap())
    };
    assert!(hits_dialog(120.0, 120.0));
    assert!(!hits_dialog(170.0, 170.0));
}
