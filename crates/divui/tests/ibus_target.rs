//! Identity must follow the editor, not the native surface or caret.
#![cfg(any(
    all(feature = "windows", windows),
    all(feature = "linux", target_os = "linux")
))]
use div::{App, Element};
use div_platform::{PlatformApplication, PlatformEvent};

#[test]
fn ibus_focus_distinguishes_windows_popup_fields_and_passwords() {
    let make = || {
        let mut app = App::builder().build().unwrap();
        app.event(PlatformEvent::Focused(true)).unwrap();
        let doc = app.document();
        let input = Element::create(doc, "input").unwrap();
        doc.body().append_child(&input).unwrap();
        input.focus().unwrap();
        app
    };
    let app = make();
    let other = make();
    let original = app.text_input_id().unwrap();
    assert_ne!(other.text_input_id(), Some(original));
    let doc = app.document();
    let popup = Element::create(doc, "div").unwrap();
    popup.set_attribute("role", "dialog").unwrap();
    let input = Element::create(doc, "input").unwrap();
    popup.append_child(&input).unwrap();
    doc.body().append_child(&popup).unwrap();
    input.focus().unwrap();
    let id = app.text_input_id().unwrap();
    assert_ne!(id, original);
    doc.dispatch_text_input("a").unwrap();
    assert_eq!(app.text_input_id(), Some(id));
    input.set_attribute("type", "password").unwrap();
    assert_eq!(app.text_input_id(), None);
}
