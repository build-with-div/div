//! A wheel, a scrolling key and a finger over a shape in an SVG scroll what
//! the SVG is in.
//!
//! A shape has no box of its own in the page's layout; it scrolls with the
//! `<svg>` around it, whose nearest scroll container starts the scroll chain
//! (CSS Overscroll Behavior 1, section 3; SVG 2, section 8.1, "The SVG
//! viewport").
#![cfg(feature = "testing")]

use div::prelude::*;
use div::testing::TestApp;
use div::{Key, Modifiers, MouseButton, Point};

/// A page with a 200x200 scroller at its corner. Over (50, 50) there is a
/// shape; the content is 1200px high.
fn page() -> TestApp {
    TestApp::new(LogicalSize::new(400.0, 300.0)).mount(|| {
        view! {
            <div id="port" style:width="200px" style:height="200px" style:overflow="auto">
                <svg width="200" height="600" viewBox="0 0 200 600">
                    <g><rect id="shape" width="200" height="600" fill="green" /></g>
                </svg>
                <div style:height="600px"></div>
            </div>
        }
    })
}

fn scrolled(app: &TestApp) -> f64 {
    app.by_id("port").scroll_top().unwrap()
}

#[test]
fn a_wheel_over_a_shape_scrolls_the_page_around_it() {
    let mut app = page();
    app.wheel(Point::new(50.0, 50.0), Point::new(0.0, 60.0));
    app.advance_frames(60, 16.0);
    assert_eq!(scrolled(&app), 60.0);
}

#[test]
fn a_finger_on_a_shape_pans_the_page_around_it() {
    let mut app = page();
    app.touch_drag(Point::new(50.0, 150.0), Point::new(50.0, 50.0), 10);
    app.advance_frames(60, 16.0);
    assert!(scrolled(&app) > 50.0, "panned by {}", scrolled(&app));
}

#[test]
fn a_key_after_a_press_on_a_shape_scrolls_the_page_around_it() {
    let mut app = page();
    let at = Point::new(50.0, 50.0);
    app.pointer_down(at, MouseButton::Main, Modifiers::NONE);
    app.pointer_up(at, MouseButton::Main, Modifiers::NONE);
    app.press(Key::End);
    app.advance_frames(120, 16.0);
    assert!(scrolled(&app) > 900.0, "scrolled to {}", scrolled(&app));
}
