//! A change in a `picture`, or of an image's own attributes, chooses its
//! file again (HTML Standard, "Relevant mutations" of the `img` element and
//! "Updating the source set").
#![cfg(feature = "testing")]

use div::testing::TestApp;
use div::{Element, LogicalSize};

/// A 1 by 1 PNG file for every name that ends in `.png`.
fn app() -> TestApp {
    const PNG: &[u8] = include_bytes!("support/picture_changes/pixel.png");
    let app = TestApp::new(LogicalSize::new(400.0, 300.0));
    app.document()
        .set_resource_provider(|url: &str| url.ends_with(".png").then(|| PNG.to_vec()))
        .unwrap();
    app
}

fn element(app: &TestApp, tag: &str, attributes: &[(&str, &str)]) -> Element {
    let element = Element::create(app.document(), tag).unwrap();
    for (name, value) in attributes {
        element.set_attribute(name, value).unwrap();
    }
    element
}

fn source(app: &mut TestApp, image: &Element) -> String {
    app.advance_frames(2, 16.0);
    image.current_src().unwrap()
}

#[test]
fn sources_that_come_change_and_go_choose_again() {
    let mut app = app();
    let picture = element(&app, "picture", &[]);
    let image = element(&app, "img", &[("src", "own.png")]);
    picture.append_child(&image).unwrap();
    app.document().body().append_child(&picture).unwrap();
    assert_eq!(source(&mut app, &image), "own.png");

    let first = element(&app, "source", &[("srcset", "first.png")]);
    picture.insert_before(&first, &image).unwrap();
    assert_eq!(source(&mut app, &image), "first.png");
    first.set_attribute("media", "(max-width: 100px)").unwrap();
    assert_eq!(source(&mut app, &image), "own.png");
    first.remove_attribute("media").unwrap();
    first.set_attribute("srcset", "second.png").unwrap();
    assert_eq!(source(&mut app, &image), "second.png");
    first.set_attribute("type", "image/unknown").unwrap();
    assert_eq!(source(&mut app, &image), "own.png");
    first.remove_attribute("type").unwrap();
    assert_eq!(source(&mut app, &image), "second.png");

    // A source after the image does not count, and one that is gone neither.
    picture.append_child(&first).unwrap();
    assert_eq!(source(&mut app, &image), "own.png");
    picture.insert_before(&first, &image).unwrap();
    assert_eq!(source(&mut app, &image), "second.png");
    first.remove().unwrap();
    assert_eq!(source(&mut app, &image), "own.png");
}

#[test]
fn an_image_that_moves_into_or_out_of_a_picture_chooses_again() {
    let mut app = app();
    let picture = element(&app, "picture", &[]);
    picture
        .append_child(&element(&app, "source", &[("srcset", "source.png")]))
        .unwrap();
    let body = app.document().body();
    body.append_child(&picture).unwrap();
    let image = element(&app, "img", &[("src", "own.png")]);
    body.append_child(&image).unwrap();
    assert_eq!(source(&mut app, &image), "own.png");
    picture.append_child(&image).unwrap();
    assert_eq!(source(&mut app, &image), "source.png");
    body.append_child(&image).unwrap();
    assert_eq!(source(&mut app, &image), "own.png");
}

// The same for the insertion and the removal in a replacement, and for a move
// that keeps the state.
#[test]
fn a_replacement_and_a_move_choose_again() {
    let mut app = app();
    let picture = element(&app, "picture", &[]);
    let old = element(&app, "source", &[("srcset", "old.png")]);
    let new = element(&app, "source", &[("srcset", "new.png")]);
    let image = element(&app, "img", &[("src", "own.png")]);
    picture.append_child(&old).unwrap();
    picture.append_child(&image).unwrap();
    let body = app.document().body();
    body.append_child(&picture).unwrap();
    assert_eq!(source(&mut app, &image), "old.png");
    picture.replace_child(&new, &old.into()).unwrap();
    assert_eq!(source(&mut app, &image), "new.png");
    body.move_before(&image, None).unwrap();
    assert_eq!(source(&mut app, &image), "own.png");
    picture.move_before(&image, None).unwrap();
    assert_eq!(source(&mut app, &image), "new.png");
    picture.move_before(&new, None).unwrap();
    assert_eq!(source(&mut app, &image), "own.png");
}

#[test]
fn the_attributes_of_the_image_choose_again() {
    let mut app = app();
    let image = element(&app, "img", &[("src", "own.png")]);
    app.document().body().append_child(&image).unwrap();
    assert_eq!(source(&mut app, &image), "own.png");
    image
        .set_attribute("srcset", "small.png 100w, large.png 400w")
        .unwrap();
    assert_eq!(source(&mut app, &image), "large.png");
    image.set_attribute("sizes", "80px").unwrap();
    assert_eq!(source(&mut app, &image), "small.png");
    image.remove_attribute("srcset").unwrap();
    assert_eq!(source(&mut app, &image), "own.png");
}
