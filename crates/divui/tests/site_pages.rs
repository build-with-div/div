//! The Rust code on the website's pages compiles: whole files that a page shows
//! (`<Example>`, `<Snippet>`), and every inline sample, which has to be a part
//! of one of them. Run with
//! `cargo test -p divui --features async,http,testing,dialog,menu --test site_pages`.
//!
//! The samples of `components.mdx` and `docs/guides/shadcn.mdx` are in
//! div-components' `site_page.rs`, and
//! the guides' files in `guides.rs`.

#![cfg(feature = "testing")]
// The snippets open windows, menus and dialogs: they compile, and nothing
// calls them. Components have names like types.
#![allow(dead_code, non_snake_case)]

use div::testing::TestApp;
use div::{LogicalSize, StylePreset};

#[path = "support/page_samples.rs"]
mod page_samples;

use page_samples::{is_part_of, names_in, pages, repository, rust_blocks};

#[path = "../../../site/showcase/src/docs"]
mod docs {
    pub mod cc_events;
    pub mod cc_flex;
    pub mod cc_fonts;
    pub mod cc_grid;
    pub mod cc_styling;
    pub mod cc_views;
    pub mod el_br;
    pub mod el_browser_defaults;
    pub mod el_button;
    pub mod el_details;
    pub mod el_div;
    pub mod el_embedded;
    pub mod el_fieldset;
    pub mod el_form;
    pub mod el_img;
    pub mod el_input_choice;
    pub mod el_input_other;
    pub mod el_input_text;
    pub mod el_lists;
    pub mod el_meter_progress;
    pub mod el_no_defaults;
    pub mod el_ruby;
    pub mod el_select;
    pub mod el_span;
    pub mod el_table;
    pub mod el_textarea;
}

#[path = "../../../site/showcase/src/snippets"]
mod snippets {
    pub mod accessibility;
    #[cfg(feature = "desktop")]
    pub mod app_minimal;
    pub mod async_tasks;
    pub mod clipboard;
    #[cfg(feature = "dialog")]
    pub mod dialogs;
    #[cfg(all(
        feature = "dialog",
        feature = "menu",
        feature = "notification",
        feature = "tray"
    ))]
    pub mod fragments;
    pub mod headless;
    #[cfg(feature = "http")]
    pub mod http;
    #[cfg(feature = "menu")]
    pub mod menus;
    #[cfg(feature = "notification")]
    pub mod notifications;
    pub mod testing;
    #[cfg(feature = "tray")]
    pub mod tray;
    #[cfg(feature = "desktop")]
    pub mod windows;
}

/// The examples, which the website shows next to a picture of each.
const EXAMPLES: &[(&str, fn() -> div::prelude::ViewNode)] = &[
    ("cc_events", docs::cc_events::example),
    ("cc_flex", docs::cc_flex::example),
    ("cc_fonts", docs::cc_fonts::example),
    ("cc_grid", docs::cc_grid::example),
    ("cc_styling", docs::cc_styling::example),
    ("cc_views", docs::cc_views::example),
    ("el_browser_defaults", docs::el_browser_defaults::example),
    ("el_br", docs::el_br::example),
    ("el_button", docs::el_button::example),
    ("el_details", docs::el_details::example),
    ("el_div", docs::el_div::example),
    ("el_embedded", docs::el_embedded::example),
    ("el_fieldset", docs::el_fieldset::example),
    ("el_form", docs::el_form::example),
    ("el_img", docs::el_img::example),
    ("el_input_choice", docs::el_input_choice::example),
    ("el_input_other", docs::el_input_other::example),
    ("el_input_text", docs::el_input_text::example),
    ("el_lists", docs::el_lists::example),
    ("el_meter_progress", docs::el_meter_progress::example),
    ("el_no_defaults", docs::el_no_defaults::example),
    ("el_ruby", docs::el_ruby::example),
    ("el_select", docs::el_select::example),
    ("el_span", docs::el_span::example),
    ("el_table", docs::el_table::example),
    ("el_textarea", docs::el_textarea::example),
];

/// The files that `<Snippet>` shows, and the inline samples.
const SNIPPETS: &[&str] = &[
    "accessibility",
    "app_minimal",
    "async_tasks",
    "clipboard",
    "dialogs",
    "fragments",
    "headless",
    "http",
    "menus",
    "notifications",
    "testing",
    "tray",
    "windows",
];

fn read(path: &str) -> String {
    std::fs::read_to_string(repository().join(path)).unwrap_or_else(|error| {
        panic!("{path}: {error}");
    })
}

#[cfg(all(
    feature = "dialog",
    feature = "http",
    feature = "menu",
    feature = "notification",
    feature = "tray"
))]
/// The files compiled into this test with all of its features, and the template of `div new`, which
/// `tools/framework/check_cli_template.py` builds.
fn compiled() -> Vec<String> {
    let examples = EXAMPLES
        .iter()
        .map(|(name, _)| format!("site/showcase/src/docs/{name}.rs"));
    let snippets = SNIPPETS
        .iter()
        .map(|name| format!("site/showcase/src/snippets/{name}.rs"));
    let mut sources: Vec<String> = examples.chain(snippets).map(|name| read(&name)).collect();
    let template = read("crates/div-cli/templates/default/src/app.rs.tmpl");
    sources.push(template.replace("{{name}}", "my-app"));
    sources
}

// Only a build that compiled every file may say so.
#[cfg(all(
    feature = "dialog",
    feature = "http",
    feature = "menu",
    feature = "notification",
    feature = "tray"
))]
#[test]
fn every_rust_sample_of_a_page_is_compiled() {
    let sources = compiled();
    let mut count = 0;
    let mut unknown = Vec::new();
    for (page, text) in pages() {
        // Their samples use div-components, which has a test of its own.
        if page == "components.mdx" || page.ends_with("/guides/shadcn.mdx") {
            continue;
        }
        for (line, sample) in rust_blocks(&text) {
            count += 1;
            if !is_part_of(&sample, &sources) {
                unknown.push(format!("{page}:{line}\n{sample}"));
            }
        }
    }
    assert!(count > 20, "only {count} samples were found");
    assert!(
        unknown.is_empty(),
        "samples that no test compiles; write them in site/showcase/src/snippets/fragments.rs too:\n{}",
        unknown.join("\n")
    );
}

#[test]
fn every_example_and_snippet_of_a_page_is_compiled_and_shown() {
    let list = read("site/showcase/src/docs/mod.rs").replace("\r\n", "\n");
    let mut shown = Vec::new();
    for (page, text) in pages() {
        for (name, rest) in names_in(&text, "Example") {
            assert!(
                EXAMPLES.iter().any(|(known, _)| *known == name),
                "{page} shows {name}"
            );
            // The page says with which preset the picture was drawn.
            let browser = list.contains(&format!("    {name}: 480 browser,\n"));
            assert!(browser || list.contains(&format!("    {name}: 480,\n")));
            assert_eq!(rest.starts_with(" browser "), browser, "{page}: {name}");
            shown.push(name.to_owned());
        }
        for (name, _) in names_in(&text, "Snippet") {
            assert!(SNIPPETS.contains(&name), "{page} shows {name}");
            shown.push(name.to_owned());
        }
    }
    let names = EXAMPLES.iter().map(|(name, _)| *name);
    for name in names.chain(SNIPPETS.iter().copied()) {
        assert!(
            name == "fragments" || shown.iter().any(|known| known == name),
            "no page shows {name}"
        );
    }
}

#[test]
fn a_changed_sample_is_found() {
    let page = "text\n\n```rust\nlet x = call(1);\n```\n\n```toml\na = 1\n```\n";
    let blocks = rust_blocks(page);
    assert_eq!(blocks, [(3, "let x = call(1);\n".to_owned())]);
    let sources = ["fn f() {\n    let x = call(\n        1,\n    );\n}".to_owned()];
    assert!(is_part_of(&blocks[0].1, &sources));
    assert!(!is_part_of("let x = call(2);", &sources));
    assert!(!is_part_of("", &sources));
}

#[test]
fn every_example_builds_and_has_a_box() {
    for (name, example) in EXAMPLES {
        for preset in [StylePreset::NONE, StylePreset::BROWSER] {
            let mut app = TestApp::new(LogicalSize::new(480.0, 800.0))
                .style_preset(preset)
                .mount(example);
            app.run_until_idle();
            let root = app.document().body().first_child().unwrap().unwrap();
            let rect = root.bounding_rect().unwrap().expect("a box");
            assert!(rect.height > 0.0, "{name} with {preset:?}");
            assert!(app.take_reported_errors().is_empty(), "{name}");
        }
    }
}
