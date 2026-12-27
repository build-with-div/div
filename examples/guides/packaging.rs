//! Packaging: the app gives its id, name and window here, and
//! `div build` puts the binary and the `assets` folder in `dist/`.

use div::prelude::*;
use div::{AppSpec, StylePreset};

#[cfg(test)]
use div::testing::TestApp;

fn notes() -> ViewNode {
    view! { <p id="hello">"Notes"</p> }
}

// The same ID goes in package.metadata.div.id in Cargo.toml.
fn app() -> AppSpec {
    App::new("dev.example.notes")
        .name("Notes")
        .style_preset(StylePreset::BROWSER)
        .window(
            WindowSpec::new("main")
                .title("Notes")
                .size(720.0, 480.0)
                .min_size(360.0, 240.0),
            notes,
        )
}

fn main() -> Result<(), Error> {
    app().run()
}

#[test]
fn the_root_view_mounts_without_a_window() {
    assert_eq!(app().id(), "dev.example.notes");
    let app = TestApp::new(LogicalSize::new(720.0, 480.0)).mount(notes);
    assert_eq!(app.by_id("hello").text_content().unwrap(), "Notes");
}
