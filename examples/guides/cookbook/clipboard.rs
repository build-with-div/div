//! Copy text to the system clipboard, and read it back.

use div::clipboard::{self, ClipboardContent};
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

/// Copy a link: rich text editors get the link, and others its address.
pub fn copy_link(name: &str, address: &str) -> Result<(), div::Error> {
    let name = name.replace('&', "&amp;").replace('<', "&lt;");
    let href = address.replace('&', "&amp;").replace('"', "&quot;");
    clipboard::write(ClipboardContent {
        text: Some(address.into()),
        html: Some(format!("<a href=\"{href}\">{name}</a>")),
        ..ClipboardContent::default()
    })
}

#[test]
fn a_link_is_copied_as_html_and_as_text() {
    copy_link("Q&A", "https://example.com/?a=1&b=2").unwrap();
    let content = clipboard::read().unwrap();
    assert_eq!(content.text.unwrap(), "https://example.com/?a=1&b=2");
    assert_eq!(
        content.html.unwrap(),
        "<a href=\"https://example.com/?a=1&amp;b=2\">Q&amp;A</a>"
    );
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
