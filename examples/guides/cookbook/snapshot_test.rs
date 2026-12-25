//! A snapshot test: the frame is compared, pixel for pixel, with a PNG in
//! `tests/snapshots`. Run once with `DIV_UPDATE_SNAPSHOTS=1` to accept it.

use div::prelude::*;
use div::testing::TestApp;

fn badge() -> ViewNode {
    view! { <span style:background-color="#2563eb" style:color="white">"New"</span> }
}

/// In your app this is a `#[test]`. It needs an accepted PNG, so the example
/// only compiles here.
#[allow(dead_code)]
fn the_badge_matches_its_snapshot() {
    let ui = TestApp::new(LogicalSize::new(120.0, 40.0)).mount(badge);
    div::assert_snapshot!(ui, "badge");
}

#[test]
fn the_same_view_renders_the_same_png() {
    let frame = || {
        TestApp::new(LogicalSize::new(120.0, 40.0))
            .mount(badge)
            .render_png()
    };
    assert_eq!(frame(), frame());
}
