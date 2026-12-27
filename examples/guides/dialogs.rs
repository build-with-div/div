//! Dialogs: the HTML `<dialog>` element, shown as a modal.

use div::prelude::*;
#[cfg(test)]
use div::testing::TestApp;

fn delete_button() -> ViewNode {
    let dialog = create_node_ref();
    let result = create_signal(String::from("Nothing deleted."));
    let open = move |_: &Event| {
        if let Some(dialog) = dialog.get() {
            dialog.show_modal().expect("a connected dialog opens");
        }
    };
    let close = move |value: &'static str| {
        if let Some(dialog) = dialog.get() {
            dialog.close(Some(value)).expect("the dialog closes");
        }
    };
    let closed = move |event: &Event| {
        let dialog = event.target().expect("a close event has a target");
        if dialog.return_value().expect("a dialog") == "delete" {
            result.set("Deleted.".to_owned());
        }
    };
    view! {
        <div>
            <button id="open" on:click={open}>"Delete…"</button>
            <p id="result">{result.get()}</p>
            <dialog id="confirm" ref={dialog} on:close={closed}>
                <p>"Delete the file?"</p>
                <button id="cancel" on:click={move |_| close("cancel")}>"Cancel"</button>
                <button id="delete" on:click={move |_| close("delete")}>"Delete"</button>
            </dialog>
        </div>
    }
}

#[test]
fn the_return_value_decides() {
    let mut app = TestApp::new(LogicalSize::new(400.0, 300.0)).mount(delete_button);
    app.click(&app.by_id("open"));
    let dialog = app.by_id("confirm");
    assert!(dialog.get_attribute("open").unwrap().is_some());
    // Escape closes a modal dialog without a return value.
    app.press(Key::Escape);
    app.run_until_idle();
    assert_eq!(dialog.get_attribute("open").unwrap(), None);
    assert_eq!(
        app.by_id("result").text_content().unwrap(),
        "Nothing deleted."
    );

    app.click(&app.by_id("open"));
    app.click(&app.by_id("delete"));
    app.run_until_idle();
    assert_eq!(dialog.get_attribute("open").unwrap(), None);
    assert_eq!(app.by_id("result").text_content().unwrap(), "Deleted.");
}
