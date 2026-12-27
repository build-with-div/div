//! Show an image you hold as bytes, from a file or a download.

use div::prelude::*;
#[cfg(test)]
use div::testing::TestApp;
use div::Image;

/// A 1 by 1 PNG for the test; read your own with `Image::from_file`.
#[cfg(test)]
fn png() -> Vec<u8> {
    TestApp::new(LogicalSize::new(1.0, 1.0)).render_png()
}

fn picture(bytes: Vec<u8>) -> ViewNode {
    let image = Image::from_bytes(bytes).expect("a supported image");
    view! {
        <img id="picture" alt="A white square" style:width="32px" style:height="32px"
             ref={move |img: &Element| img.set_image(&image).expect("an <img>")} />
    }
}

#[test]
fn the_image_is_shown() {
    let bytes = png();
    let app = TestApp::new(LogicalSize::new(100.0, 100.0)).mount(move || picture(bytes));
    let rect = app.by_id("picture").bounding_rect().unwrap().unwrap();
    assert_eq!((rect.width, rect.height), (32.0, 32.0));
}
