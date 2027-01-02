//! CSS Overflow 4 §5.1 and pinned Chrome 147's text-limits-v1 `clamp-2`
//! capture: an overflowing vertical legacy box paints two lines with a marker.

#[path = "../src/card.rs"]
mod card;

#[test]
fn gallery_card_paints_two_lines_with_an_ellipsis() {
    let document = div::Document::new(400, 300).unwrap();
    div::with_document(&document, || {
        div::mount_view(&document.body(), card::section())
    });
    let root = document.body().first_child().unwrap().unwrap();
    let header = root.first_child().unwrap().unwrap();
    let title = header.first_child().unwrap().unwrap();
    assert_eq!(
        title.computed_style().unwrap().line_clamp().clone(),
        div::typed_style::LineClamp::LegacyLines(2)
    );

    // Use the capture's text, font, and width in the gallery title so its
    // exact ink spans are independent of the platform's system font.
    document
        .register_font_face(
            std::sync::Arc::<[u8]>::from(
                include_bytes!("../../../../crates/div-text/fonts/Ahem.ttf").as_slice(),
            ),
            div::FontFaceDescriptor::new("Ahem"),
        )
        .unwrap();
    for (name, value) in [
        ("font", "10px/10px Ahem"),
        ("width", "100px"),
        ("color", "black"),
        ("background-color", "white"),
    ] {
        title.set_style(name, value).unwrap();
    }
    title
        .set_text("aaa bbb ccc ddd eee fff ggg hhh iii jjj kkk")
        .unwrap();
    let rect = title.bounding_rect().unwrap().unwrap();
    assert_eq!((rect.width, rect.height), (100.0, 20.0));
    assert_eq!((rect.x.fract(), rect.y.fract()), (0.0, 0.0));
    let bitmap = document.render_to_bitmap().unwrap();
    // At midline, Ahem's glyph fills one 10px cell. In the second row,
    // x=70..80 is the ellipsis: the exact two-line capture without overflow
    // (`clamp-exact`) ends its second row at x=70 instead.
    for (dy, spans) in [(5, [(0, 30), (40, 70)]), (15, [(0, 30), (40, 80)])] {
        for dx in 0..100 {
            // CoreText's font smoothing reaches into the pixel beside a glyph,
            // in Chrome on a Mac too.
            let beside = spans
                .iter()
                .any(|&(start, end)| dx + 1 == start || dx == end);
            if cfg!(target_os = "macos") && beside {
                continue;
            }
            let index = (rect.y as usize + dy) * bitmap.stride() + (rect.x as usize + dx) * 4;
            let expected = if spans.iter().any(|&(start, end)| (start..end).contains(&dx)) {
                [0, 0, 0, 255]
            } else {
                [255, 255, 255, 255]
            };
            assert_eq!(
                &bitmap.pixels()[index..index + 4],
                &expected,
                "({dx}, {dy})"
            );
        }
    }
}
