//! Text is painted in its element's new style after a change that moves
//! nothing: the frame is that of a page that had the style from the start
//! (CSS Color 4, section 3; CSS Text Decoration 4, sections 2 to 4).

#![cfg(feature = "testing")]

use div::prelude::*;
use div::testing::TestApp;
use div::{StylePreset, StyleSheet};

/// What `.on` sets.
const CHANGES: &[&str] = &[
    "color: rgb(255, 0, 0)",
    "-webkit-text-fill-color: rgb(255, 0, 0)",
    "text-decoration-color: rgb(255, 0, 0)",
    "text-shadow: 2px 2px 0 rgb(255, 0, 0)",
    "text-emphasis-color: rgb(255, 0, 0)",
    "-webkit-text-stroke: 1px rgb(255, 0, 0)",
    "text-decoration-thickness: 4px",
    "visibility: hidden",
];
const BOXES: &[&str] = &["block", "flex", "grid", "inline-block"];

fn page(preset: StylePreset, display: &str, change: &str, on: Option<&'static str>) -> TestApp {
    // The two that color the text itself are tried on plain text.
    let extras = if change.contains("text-decoration")
        || change.contains("text-shadow")
        || change.contains("text-emphasis")
    {
        "p { text-decoration: overline } \
         main { text-decoration: underline; text-shadow: 1px 1px 0 rgb(0, 0, 255); text-emphasis: dot }"
    } else {
        ""
    };
    let css = format!(
        "body, p {{ margin: 0 }} p {{ display: {display} }} main {{ font-size: 24px }} {extras} \
         .on {{ {change} }}"
    );
    let (sheet, report) = StyleSheet::from_css(&css);
    assert!(report.is_empty(), "{report}");
    let ui = TestApp::new(LogicalSize::new(200.0, 80.0)).style_preset(preset);
    ui.document().adopt_stylesheet(&sheet).unwrap();
    ui.mount(move || {
        let class = move |id| if on == Some(id) { "on" } else { "" };
        view! { <main id="main" class={class("main")}><p id="p" class={class("p")}>"Text"</p></main> }
    })
}

#[test]
fn a_new_text_paint_shows_in_the_next_frame() {
    let mut stale = Vec::new();
    for (name, preset) in [
        ("browser", StylePreset::BROWSER),
        ("none", StylePreset::NONE),
    ] {
        for display in BOXES {
            for change in CHANGES {
                for id in ["p", "main"] {
                    // A line doesn't reach into an atomic inline box.
                    if *display == "inline-block" && id == "main" && change.contains("decoration") {
                        continue;
                    }
                    let ui = page(preset, display, change, None);
                    let before = ui.render_png();
                    let element = ui.by_id(id);
                    element.add_class("on").unwrap();
                    let after = ui.render_png();
                    let fresh = page(preset, display, change, Some(id)).render_png();
                    assert_ne!(before, fresh, "{change} on {id} changes nothing");
                    if after != fresh {
                        stale.push(format!("{name}, {display}: {change} on {id}"));
                    }
                    element.remove_class("on").unwrap();
                    if ui.render_png() != before {
                        stale.push(format!("{name}, {display}: no {change} on {id} again"));
                    }
                }
            }
        }
    }
    assert!(stale.is_empty(), "{}", stale.join("\n"));
}
