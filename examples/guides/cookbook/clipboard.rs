//! Copy text to the system clipboard, and read it back.

use div::clipboard;
use div::prelude::*;

/// A button that copies `text`.
pub fn copy_button(text: String) -> ViewNode {
    let copied = create_signal(false);
    view! {
        <button on:click={move |_| {
            // Fails while another program keeps the clipboard in use.
            copied.set(clipboard::write_text(text.clone()).is_ok());
        }}>
            {if copied.get() { "Copied" } else { "Copy" }}
        </button>
    }
}

/// The text on the clipboard, or an empty string when there is none.
pub fn pasted() -> String {
    clipboard::read_text().unwrap_or_default()
}

#[test]
fn the_button_copies_text_to_the_headless_clipboard() {
    use div::testing::TestApp;

    let mut app =
        TestApp::new(LogicalSize::new(180.0, 80.0)).mount(|| copy_button("A note".into()));
    assert_eq!(pasted(), "");
    app.click(&app.by_text("Copy"));
    assert_eq!(pasted(), "A note");
    assert!(app.find_text("Copied").is_some());
}
