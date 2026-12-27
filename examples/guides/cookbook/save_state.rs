//! Keep state in a file, and write it whenever it changes.

use std::path::PathBuf;

use div::prelude::*;
#[cfg(test)]
use div::testing::TestApp;

/// In an app, take the folder from `div::paths::of("your.app.id")`, create
/// it once with `create()`, and put the file inside its data folder.
fn counter(file: PathBuf) -> ViewNode {
    let start = std::fs::read_to_string(&file)
        .ok()
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(0_u32);
    let count = create_signal(start);
    create_effect(move || {
        if let Err(error) = std::fs::write(&file, count.get().to_string()) {
            eprintln!("could not save: {error}");
        }
    });
    view! {
        <button id="add" on:click={move |_| count.update(|n| *n += 1)}>{count.get()}</button>
    }
}

#[test]
fn the_count_survives_a_restart() {
    let file = std::env::temp_dir().join(format!("div-recipe-{}", std::process::id()));
    let _ = std::fs::write(&file, "41");
    let path = file.clone();
    let mut app = TestApp::new(LogicalSize::new(200.0, 100.0)).mount(move || counter(path));
    app.click(&app.by_id("add"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "42");
}
