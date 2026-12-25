//! Packaging: the app gives its id, name, icon and window here, and
//! `div build` puts the binary and the `assets` folder in `dist/`.

use div::prelude::*;
use div::testing::TestApp;

fn notes() -> ViewNode {
    view! { <p id="hello">"Notes"</p> }
}

/// What `main` runs. `App::new` takes the same id as
/// `package.metadata.div.id` in `Cargo.toml`.
pub fn run() -> Result<(), Error> {
    App::new("dev.example.notes")
        .name("Notes")
        .window(
            WindowSpec::new("main")
                .title("Notes")
                .size(720.0, 480.0)
                .min_size(360.0, 240.0),
            notes,
        )
        .run()
}

#[test]
fn the_root_view_mounts_without_a_window() {
    let app = TestApp::new(LogicalSize::new(720.0, 480.0)).mount(notes);
    assert_eq!(app.by_id("hello").text_content().unwrap(), "Notes");
}
