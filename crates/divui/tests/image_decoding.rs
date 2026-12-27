//! Large pictures are decoded on other threads: a frame that needs one is
//! painted without it, and the next one has the same pixels as a page that
//! decodes while it paints.
#![cfg(feature = "testing")]

use div::prelude::*;
use div::{Image, Namespace};
use std::cell::RefCell;
use std::rc::Rc;

fn app(width: f64, height: f64, scale: f64) -> HeadlessApp {
    let app = HeadlessApp::new(ViewportMetrics::from_logical_size(width, height, scale).unwrap())
        .unwrap();
    app.document()
        .body()
        .set_attribute("style", "margin: 0; overflow: hidden")
        .unwrap();
    app
}

/// A PNG file of `width` by `height` pixels with something in all of them.
fn photo(width: f64, height: f64, colors: &str) -> Vec<u8> {
    let app = app(width, height, 1.0);
    app.document()
        .body()
        .set_attribute(
            "style",
            &format!(
                "margin: 0; height: {height}px; background: \
                 repeating-linear-gradient(37deg, {colors} 90px)"
            ),
        )
        .unwrap();
    app.document().render_to_png_buffer().unwrap()
}

fn show(app: &HeadlessApp, bytes: &[u8], style: &str) -> Element {
    let image = Element::create(app.document(), "img").unwrap();
    image.set_attribute("style", style).unwrap();
    image
        .set_image(&Image::from_bytes(bytes.to_vec()).unwrap())
        .unwrap();
    app.document().body().append_child(&image).unwrap();
    image
}

fn pixels(app: &HeadlessApp) -> Vec<u8> {
    app.document().render_to_bitmap().unwrap().pixels().to_vec()
}

fn is_blank(pixels: &[u8]) -> bool {
    pixels.iter().all(|byte| *byte == 255)
}

const PLACES: [(&str, f64); 4] = [
    ("display: block", 1.0),
    ("display: block; width: 300px", 1.0),
    (
        "display: block; width: 300px; height: 200px; object-fit: cover",
        1.25,
    ),
    ("display: block; width: 150px", 2.0),
];

#[test]
fn a_large_picture_comes_with_a_later_frame_and_the_same_pixels() {
    let photo = photo(1400.0, 1000.0, "red, blue 40px, #0a0");
    for (style, scale) in PLACES {
        // On a thread of its own, which has no picture decoded yet.
        let bytes = photo.clone();
        let at_once = std::thread::spawn(move || {
            let app = app(400.0, 300.0, scale);
            show(&app, &bytes, style);
            pixels(&app)
        })
        .join()
        .unwrap();
        let bytes = photo.clone();
        let later = std::thread::spawn(move || {
            let mut app = app(400.0, 300.0, scale);
            app.document().set_background_image_decoding(true).unwrap();
            show(&app, &bytes, style);
            assert!(is_blank(&pixels(&app)), "{style}");
            assert_eq!(div_engine_cache(), 0);
            app.run_until_idle().unwrap();
            let shown = pixels(&app);
            app.run_until_idle().unwrap();
            assert_eq!(pixels(&app), shown, "{style}");
            shown
        })
        .join()
        .unwrap();
        assert!(!is_blank(&later));
        assert!(at_once == later, "{style} at {scale}");
    }
}

/// An `image` in an `svg` that shows `file`.
fn show_in_svg(app: &HeadlessApp, file: &Image, placement: &[(&str, &str)]) {
    let document = app.document();
    let root = Element::create_ns(document, Namespace::Svg, "svg").unwrap();
    root.set_attribute("style", "display: block; width: 400px; height: 300px")
        .unwrap();
    let image = Element::create_ns(document, Namespace::Svg, "image").unwrap();
    image.set_attribute("href", file.url()).unwrap();
    for (name, value) in placement {
        image.set_attribute(name, value).unwrap();
    }
    root.append_child(&image).unwrap();
    document.body().append_child(&root).unwrap();
}

#[test]
fn a_large_picture_in_svg_comes_with_a_later_frame_too() {
    let photo = photo(1400.0, 1000.0, "red, blue 40px, #0a0");
    for (placement, scale) in [
        (&[("x", "10"), ("width", "300")][..], 1.0),
        (
            &[("width", "120"), ("transform", "scale(2) rotate(5)")],
            1.25,
        ),
        (
            &[
                ("width", "100"),
                ("height", "100"),
                ("preserveAspectRatio", "xMidYMid slice"),
            ],
            2.0,
        ),
    ] {
        let shown = |background: bool| {
            let bytes = photo.clone();
            // On a thread of its own, which has no picture decoded yet.
            let paint = move || {
                let file = Image::from_bytes(bytes).unwrap();
                let mut app = app(400.0, 300.0, scale);
                app.document()
                    .set_background_image_decoding(background)
                    .unwrap();
                show_in_svg(&app, &file, placement);
                if background {
                    assert!(is_blank(&pixels(&app)), "{placement:?}");
                    app.run_until_idle().unwrap();
                }
                pixels(&app)
            };
            std::thread::spawn(paint).join().unwrap()
        };
        let at_once = shown(false);
        assert!(!is_blank(&at_once));
        assert!(at_once == shown(true), "{placement:?} at {scale}");
    }
}

/// How many decoded pictures this thread keeps.
fn div_engine_cache() -> usize {
    div_engine::decoded_image_cache_entries().0
}

#[test]
fn backgrounds_wait_too_and_small_pictures_do_not() {
    let photo = Image::from_bytes(photo(1400.0, 1000.0, "red, blue 40px, #0a0")).unwrap();
    let small = include_bytes!("../../../brand/icon/favicon-32.png");
    let mut app = app(400.0, 300.0, 1.0);
    app.document().set_background_image_decoding(true).unwrap();
    show(&app, small, "display: block");
    assert!(!is_blank(&pixels(&app)));
    let small = pixels(&app);
    let block = Element::create(app.document(), "div").unwrap();
    block
        .set_attribute(
            "style",
            &format!("height: 100px; background: url({})", photo.url()),
        )
        .unwrap();
    app.document().body().append_child(&block).unwrap();
    assert!(pixels(&app) == small);
    app.run_until_idle().unwrap();
    assert!(pixels(&app) != small);
}

#[test]
fn a_page_can_wait_for_the_pixels() {
    let photo = photo(1400.0, 1000.0, "red, blue 40px, #0a0");
    let mut app = app(400.0, 300.0, 1.0);
    app.document().set_background_image_decoding(true).unwrap();
    // `decoding="sync"` paints it with the frame.
    let image = Element::create(app.document(), "img").unwrap();
    image.set_attribute("decoding", "sync").unwrap();
    let file = Image::from_bytes(photo.clone()).unwrap();
    image.set_image(&file).unwrap();
    app.document().body().append_child(&image).unwrap();
    assert!(!is_blank(&pixels(&app)));
    image.remove().unwrap();
    assert!(is_blank(&pixels(&app)));

    // `decode()` settles once they are there.
    let other = self::photo(1300.0, 1000.0, "#0a0, red 20px, black");
    let image = Element::create(app.document(), "img").unwrap();
    let file = Image::from_bytes(other).unwrap();
    image.set_image(&file).unwrap();
    let result = Rc::new(RefCell::new(None));
    let (heard, waiting) = (result.clone(), image.decode().unwrap());
    div::task::spawn_local(async move {
        *heard.borrow_mut() = Some(waiting.await);
    })
    .detach();
    assert_eq!(*result.borrow(), None);
    app.run_until_idle().unwrap();
    assert_eq!(*result.borrow(), Some(Ok(())));
    app.document().body().append_child(&image).unwrap();
    assert!(!is_blank(&pixels(&app)));
}

#[test]
fn a_damaged_picture_paints_nothing() {
    let mut photo = photo(1400.0, 1000.0, "red, blue 40px, #0a0");
    // The header stays, so the file has a size; its pixels are gone.
    let data = photo.windows(4).position(|kind| kind == b"IDAT").unwrap();
    photo[data + 4..].fill(0);
    let mut app = app(400.0, 300.0, 1.0);
    app.document().set_background_image_decoding(true).unwrap();
    show(&app, &photo, "display: block");
    for _ in 0..3 {
        assert!(is_blank(&pixels(&app)));
        app.run_until_idle().unwrap();
    }
}

#[test]
fn frames_of_a_large_animation_are_decoded_ahead() {
    // Two frames of 600 by 500 pixels: a small file, much to decode.
    let clock = include_bytes!("../../../tests/fidelity/fixtures/animated-image-v1/play-3.gif");
    let mut large = clock.to_vec();
    large[6..10].copy_from_slice(&[600_u16.to_le_bytes(), 500_u16.to_le_bytes()].concat());
    let mut app = app(400.0, 300.0, 1.0);
    app.document().set_background_image_decoding(true).unwrap();
    show(&app, &large, "display: block");
    let document = app.document().clone();
    document.begin_frame(0.0).unwrap();
    assert!(is_blank(&pixels(&app)));
    app.run_until_idle().unwrap();
    document.begin_frame(50.0).unwrap();
    let first = pixels(&app);
    assert_eq!(first[..3], [255, 0, 0]);
    // The second frame was decoded ahead, so it is there when it is due.
    app.run_until_idle().unwrap();
    document.begin_frame(100.0).unwrap();
    assert_eq!(pixels(&app)[..3], [0, 128, 0]);
}
