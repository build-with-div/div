//! Take files that the user drags in from the file manager.

use div::prelude::*;
#[cfg(test)]
use div::testing::TestApp;

fn drop_area() -> ViewNode {
    let names = create_signal(Vec::<String>::new());
    // Without this the area refuses the drop, as on the web.
    let over = |event: &Event| event.prevent_default();
    let dropped = move |event: &Event| {
        event.prevent_default();
        if let Some(data) = event.data_transfer() {
            // Each file also has its `path`, `size` and `mime_type`.
            names.set(data.files().into_iter().map(|file| file.name).collect());
        }
    };
    view! {
        <div id="area" style:width="200px" style:height="100px"
             on:dragover={over} on:drop={dropped}>
            {if names.get().is_empty() {
                "Drop files here".to_owned()
            } else {
                names.get().join(", ")
            }}
        </div>
    }
}

#[test]
fn the_names_of_the_dropped_files_are_shown() {
    let app = TestApp::new(LogicalSize::new(300.0, 200.0)).mount(drop_area);
    let at = app.center_of(&app.by_id("area"));
    app.document()
        .dispatch_file_drop(
            at.x as f32,
            at.y as f32,
            &["notes.txt".into(), "photo.png".into()],
            Modifiers::NONE,
        )
        .unwrap();
    assert!(app.find_text("notes.txt, photo.png").is_some());
}
