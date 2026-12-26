use div::prelude::*;
use div::{ForcedColors, NotificationPriority};

fn copy_link(document: Document) -> ViewNode {
    let failed = document.clone();
    view! {
        <div>
            <button on:click={move |_| document.aria_notify("Link copied").unwrap()}>
                "Copy link"
            </button>
            <button on:click={move |_| {
                failed
                    .aria_notify_with("Connection lost", NotificationPriority::High)
                    .unwrap();
            }}>
                "Disconnect"
            </button>
        </div>
    }
}

/// Look at the app as someone with a contrast theme sees it.
fn preview_contrast_theme(document: &Document, on: bool) -> Result<(), Error> {
    document.set_forced_colors(on.then_some(ForcedColors::DARK))
}
