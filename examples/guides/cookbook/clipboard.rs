//! Copy text to the system clipboard, and read it back.

use div::clipboard;
use div::prelude::*;

/// A button that copies `text`.
pub fn copy_button(text: String) -> ViewNode {
    let copied = create_signal(false);
    view! {
        <button on:click={move |_| {
            clipboard::write_text(text.clone());
            copied.set(true);
        }}>
            {if copied.get() { "Copied" } else { "Copy" }}
        </button>
    }
}

/// The text on the clipboard, or an empty string when there is none.
pub fn pasted() -> String {
    clipboard::read_text().unwrap_or_default()
}
