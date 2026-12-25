//! An external SVG image must participate in paint damage tracking.

use div::prelude::*;
use div::Image;

fn document() -> (Document, Element, Element) {
    let document = Document::new(850, 650).unwrap();
    let image = Element::create(&document, "img").unwrap();
    image
        .set_attribute(
            "style",
            "display: block; width: 60px; height: 40px; margin: 4.25px; opacity: 0.7",
        )
        .unwrap();
    document.body().append_child(&image).unwrap();
    let block = Element::create(&document, "div").unwrap();
    block
        .set_attribute("style", "width: 40px; height: 20px; background: red")
        .unwrap();
    document.body().append_child(&block).unwrap();
    (document, image, block)
}

fn picture(color: &str) -> Image {
    Image::from_bytes(
        format!(
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 60 40' opacity='0.8'>\
             <rect width='60' height='40' fill='{color}'/>\
             <circle cx='40' cy='20' r='13' fill='white'/></svg>"
        )
        .into_bytes(),
    )
    .unwrap()
}

#[test]
fn retained_svg_frames_match_fresh_frames_without_rastering_the_viewport() {
    let (retained, image, block) = document();
    let green = picture("green");
    let blue = picture("blue");
    image.set_image(&green).unwrap();
    let first = retained.render_to_bitmap().unwrap();

    block.set_background_color(Color::BLACK).unwrap();
    let second = retained.render_to_bitmap().unwrap();
    let (fresh, fresh_image, fresh_block) = document();
    fresh_image.set_image(&green).unwrap();
    fresh_block.set_background_color(Color::BLACK).unwrap();
    assert_eq!(second.pixels(), fresh.render_to_bitmap().unwrap().pixels());
    assert_ne!(first.pixels(), second.pixels());
    let (partial, tiles, _, _) = retained.raster_stats();
    assert_eq!(
        (partial, tiles),
        (1, 1),
        "the unrelated box damages just its tile"
    );

    image.set_image(&blue).unwrap();
    let third = retained.render_to_bitmap().unwrap();
    let (fresh, fresh_image, fresh_block) = document();
    fresh_image.set_image(&blue).unwrap();
    fresh_block.set_background_color(Color::BLACK).unwrap();
    assert_eq!(third.pixels(), fresh.render_to_bitmap().unwrap().pixels());
    assert_ne!(second.pixels(), third.pixels());
    let (partial, tiles, _, _) = retained.raster_stats();
    assert_eq!(
        (partial, tiles),
        (2, 2),
        "a replacement damages the SVG's tile"
    );
}
