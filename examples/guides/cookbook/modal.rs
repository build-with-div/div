//! A modal dialog around a form: the form's submit closes it.

use div::prelude::*;
#[cfg(test)]
use div::testing::TestApp;

fn rename() -> ViewNode {
    let name = create_signal(String::from("Draft"));
    let dialog = create_node_ref();
    let field = create_node_ref();
    let open = move |_: &Event| {
        if let Some(dialog) = dialog.get() {
            dialog.show_modal().expect("a connected dialog opens");
        }
    };
    let save = move |event: &Event| {
        event.prevent_default();
        if let (Some(field), Some(dialog)) = (field.get(), dialog.get()) {
            name.set(field.control_value().ok().flatten().unwrap_or_default());
            dialog.close(None).expect("the dialog closes");
        }
    };
    view! {
        <div>
            <p id="name">{name.get()}</p>
            <button id="rename" on:click={open}>"Rename"</button>
            <dialog id="dialog" ref={dialog}>
                <form on:submit={save}>
                    <input id="field" ref={field} />
                    <button id="save" type="submit">"Save"</button>
                </form>
            </dialog>
        </div>
    }
}

#[test]
fn saving_renames_and_closes() {
    let mut app = TestApp::new(LogicalSize::new(400.0, 300.0)).mount(rename);
    app.click(&app.by_id("rename"));
    app.click(&app.by_id("field"));
    app.type_text("Final");
    app.press(Key::Enter);
    assert_eq!(app.by_id("name").text_content().unwrap(), "Final");
    assert_eq!(app.by_id("dialog").get_attribute("open").unwrap(), None);
}
