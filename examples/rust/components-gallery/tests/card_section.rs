//! Exercise the standalone Card section before it is registered in the gallery.

#[path = "../src/card.rs"]
mod card;

#[test]
fn card_gallery_sections_can_set_a_title_limit() {
    let document = div::Document::new(400, 300).unwrap();
    div::with_document(&document, || {
        div::mount_view(&document.body(), card::section())
    });
    let root = document.body().first_child().unwrap().unwrap();
    let header = root.first_child().unwrap().unwrap();
    let title = header.first_child().unwrap().unwrap();
    let style = title.computed_style().unwrap();
    assert_eq!(
        style.line_clamp(),
        &div::typed_style::LineClamp::LegacyLines(2)
    );
}
