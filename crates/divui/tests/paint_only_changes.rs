//! A change that only paints lays nothing out, in an app's page as in the
//! engine's (`text_paint_layout.rs`), and a small change of a long list
//! restyles and lays out only what it can change.

#![cfg(feature = "testing")]

use div::prelude::*;
use div::testing::TestApp;
use div::StylePreset;
use div::StyleSheet;

const SHEET: &str = "\
    ul { margin: 0; padding: 0; list-style: none }\n\
    li { display: flex; gap: 8px; padding: 4px 8px; border-bottom: 1px solid #ddd }\n\
    li:hover { background-color: #eee }\n\
    li span { flex: 1; color: #222 }\n\
    li.ink { color: #00f }\n\
    li.ink span { color: #00f }\n\
    li.fill { background-color: #ffd }\n\
    li.line { text-decoration: underline; border-color: red }\n\
    li.tall { padding: 12px 8px }\n";

/// How many layouts a class of one row costs.
fn layouts_of(name: &'static str, preset: StylePreset) -> u64 {
    let (sheet, report) = StyleSheet::from_css(SHEET);
    assert!(report.is_empty(), "{report}");
    let ui = TestApp::new(LogicalSize::new(300.0, 200.0)).style_preset(preset);
    ui.document().adopt_stylesheet(&sheet).unwrap();
    let class = create_signal("");
    let ui = ui.mount(move || {
        view! {
            <ul>
                <li><span>"One"</span></li>
                <li class={move || class.get()}><span>"Two"</span></li>
            </ul>
        }
    });
    ui.document().update_all().unwrap();
    let before = ui.document().update_counts().unwrap();
    class.set(name);
    ui.document().update_all().unwrap();
    let after = ui.document().update_counts().unwrap();
    assert!(after.1 > before.1, "{name}");
    after.0 - before.0
}

#[test]
fn colors_need_no_layout() {
    for preset in [StylePreset::NONE, StylePreset::BROWSER] {
        for name in ["ink", "fill", "line"] {
            assert_eq!(layouts_of(name, preset), 0, "{name}");
        }
        assert_eq!(layouts_of("tall", preset), 1);
    }
}
