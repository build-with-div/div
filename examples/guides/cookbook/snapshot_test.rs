//! Compare a frame against a reviewed PNG in `tests/snapshots`. This file goes
//! in your project's `tests` folder.
//! To accept an intentional change, rerun with `DIV_UPDATE_SNAPSHOTS=1`.

use div::prelude::*;
use div::testing::TestApp;

fn swatch() -> ViewNode {
    view! { <div style:width="8px" style:height="8px" style:background-color="#2563eb" /> }
}

#[test]
fn the_swatch_matches_its_snapshot() {
    let ui = TestApp::new(LogicalSize::new(8.0, 8.0)).mount(swatch);
    div::assert_snapshot!(ui, "guide-swatch");
}
