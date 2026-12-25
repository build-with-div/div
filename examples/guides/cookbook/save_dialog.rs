//! Ask where to save, then write the file off the UI thread.

use div::dialog;
use div::prelude::*;
use div::task::{spawn_blocking, spawn_local};

/// A button that saves `text` to a file the user picks.
pub fn save_button(text: Signal<String>) -> ViewNode {
    let status = create_signal(String::new());
    let save = move |_: &Event| {
        // Build the dialog in the handler: it belongs to the current window.
        let chosen = dialog::save_file()
            .title("Save note")
            .file_name("note.txt")
            .filter("Text", &["txt"])
            .pick();
        spawn_local(async move {
            match chosen.await {
                Ok(Some(path)) => {
                    let body = text.get();
                    let written = spawn_blocking(move || std::fs::write(path, body)).await;
                    status.set(match written {
                        Ok(()) => "Saved.".to_owned(),
                        Err(error) => error.to_string(),
                    });
                }
                Ok(None) => status.set("Cancelled.".to_owned()),
                Err(error) => status.set(error.to_string()),
            }
        })
        .detach();
    };
    view! {
        <div>
            <button on:click={save}>"Save…"</button>
            <p>{status.get()}</p>
        </div>
    }
}
