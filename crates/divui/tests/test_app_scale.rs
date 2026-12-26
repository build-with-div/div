//! `TestApp::scale` shows a page as Chromium 147 does at that display scale:
//! the `card` page of `device-pixel-boxes-v1`, whose borders of 4, 3, 1 and
//! 2 px round down to whole device pixels.

#![cfg(feature = "testing")]

use div::prelude::*;
use div::testing::TestApp;

#[path = "../../div-engine/tests/support/device_pixel_boxes.rs"]
mod recorded;

fn card() -> ViewNode {
    view! {
        <div id="card" style:position="absolute" style:left="2em" style:top="10vh"
            style:width="80px" style:height="40px" style:font-size="20px"
            style:border-style="solid" style:border-width="4px 3px 1px 2px" />
    }
}

#[test]
fn boxes_and_pictures_follow_the_scale() {
    for scale in [1.0, 1.25, 1.5, 1.75, 2.0, 3.0] {
        let app = TestApp::new(LogicalSize::new(320.0, 240.0))
            .scale(scale)
            .mount(card);
        let card = app.by_id("card").bounding_rect().unwrap().unwrap();
        assert_eq!(
            [card.x, card.y, card.width, card.height],
            recorded::bounds(scale, "card", "card"),
            "at {scale}"
        );
        // The picture is in device pixels: its size is in the PNG header.
        let png = app.render_png();
        let size = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
        assert_eq!(
            [f64::from(size(16)), f64::from(size(20))],
            [320.0 * scale, 240.0 * scale]
        );
    }
}

#[test]
fn a_page_can_ask_for_the_scale() {
    let at = |scale: f64| {
        let app = TestApp::new(LogicalSize::new(100.0, 100.0)).scale(scale);
        let query = app.document().match_media("(resolution: 1.5dppx)").unwrap();
        query.matches().unwrap()
    };
    assert!(at(1.5));
    assert!(!at(1.0));
}
