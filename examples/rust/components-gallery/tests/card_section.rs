//! Exercise the Card section with a title limit.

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
    // Tailwind's `line-clamp-2` is `-webkit-line-clamp: 2` in a
    // `-webkit-box`: the legacy form.
    assert_eq!(
        style.line_clamp(),
        &div::typed_style::LineClamp::LegacyLines(2)
    );
}
