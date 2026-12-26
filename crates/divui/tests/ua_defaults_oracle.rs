//! Plain HTML under `StylePreset::BROWSER` against pinned Chromium 147.
//!
//! `tools/qualification/capture_ua_defaults_oracle.py` records, for fragments
//! of HTML with no author CSS, the parsed tree and, for each element with an
//! `id`, its computed style and its box, with pinned Chromium on Linux and on
//! Windows. This test builds each tree through the public API, on the system
//! it runs on, and compares every longhand Div models and every box.
//!
//! What still differs is listed in `GAPS`, with the reason. A gap that no
//! longer differs fails the test, so the list stays exact.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::prelude::*;
use div::StylePreset;

#[path = "support/ua_compare.rs"]
mod ua_compare;
#[path = "support/ua_gaps.rs"]
mod ua_gaps;

fn probe_font(document: &Document) {
    let font = ua_compare::repository().join("crates/div-text/fonts/DejaVuSans.ttf");
    document
        .register_font_face(
            std::fs::read(font).unwrap(),
            FontFaceDescriptor::new("Probe"),
        )
        .unwrap();
}

#[test]
fn plain_html_looks_as_in_chromium() {
    ua_compare::compare(&ua_compare::Suite {
        fixtures: "tests/fidelity/fixtures/ua-defaults-v1",
        preset: StylePreset::BROWSER,
        font: probe_font,
        gaps: ua_gaps::GAPS,
        not_compared: ua_gaps::NOT_COMPARED,
    });
}
