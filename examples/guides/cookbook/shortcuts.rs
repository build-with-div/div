//! Keyboard shortcuts: one `keydown` listener on the document.

use div::prelude::*;
#[cfg(test)]
use div::testing::TestApp;

fn editor() -> ViewNode {
    let saved = create_signal(0_u32);
    let _listener = current_document()
        .on("keydown", move |event: &Event| {
            let control = event.modifiers & Modifiers::CTRL.bits() as i32 != 0;
            if control && event.key() == Some(Key::Char('s')) {
                event.prevent_default();
                saved.update(|n| *n += 1);
            }
        })
        .expect("the document listens");
    view! { <p id="saved">{format!("Saved {} times", saved.get())}</p> }
}

#[test]
fn control_s_saves() {
    let mut app = TestApp::new(LogicalSize::new(300.0, 120.0)).mount(editor);
    app.press(Key::Char('s'));
    app.press_with(Modifiers::CTRL, Key::Char('s'));
    assert_eq!(app.by_id("saved").text_content().unwrap(), "Saved 1 times");
}
