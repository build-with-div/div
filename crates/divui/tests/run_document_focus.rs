//! A document that a program fills before `App::run_document` has had its
//! focus events by then. The window that opens doesn't repeat them.
//!
//! `run_document` runs as it is, up to its first frame: `DIV_RENDER_PNG`
//! gives the document an active window without opening one. The variable
//! belongs to the whole process, so this file has one test.

use div::prelude::*;
use div::ListenerOptions;
use std::cell::RefCell;
use std::rc::Rc;

type Log = Rc<RefCell<Vec<String>>>;

/// Log the document's focus events, each with its target.
fn listen(document: &Document) -> Log {
    let log = Log::default();
    let capture = ListenerOptions {
        capture: true,
        ..Default::default()
    };
    for event_type in ["focus", "focusin", "blur", "focusout"] {
        let log = log.clone();
        document
            .on_with(event_type, capture, move |event| {
                let id = event.target().unwrap().get_attribute("id").unwrap();
                let target = id.unwrap_or_else(|| "window".into());
                log.borrow_mut().push(format!("{event_type} {target}"));
            })
            .unwrap();
    }
    log
}

fn focus_a_field(document: &Document) {
    let field = Element::create(document, "input").unwrap();
    field.set_id("field").unwrap();
    document.body().append_child(&field).unwrap();
    field.focus().unwrap();
}

#[test]
fn run_document_does_not_repeat_a_focus_the_element_has_heard_of() {
    let image = std::env::temp_dir().join(format!("div-run-focus-{}.png", std::process::id()));
    std::env::set_var("DIV_RENDER_PNG", &image);

    let mut mounted = App::builder().build().unwrap();
    mounted.mount(|| view! { <p>"text"</p> }).unwrap();
    let document = Document::new(320, 200).unwrap();
    let adopted = App::from_document(document, WindowOptions::default()).unwrap();
    let unheard = App::builder().build().unwrap();
    unheard.document().set_window_focus(false).unwrap();

    let once = ["focus field", "focusin field"];
    for (app, before, after) in [
        (mounted, &once[..], &["focus window"][..]),
        (adopted, &once, &["focus window"]),
        // The program said itself that the window is away: nothing heard yet.
        (
            unheard,
            &[],
            &["focus window", "focus field", "focusin field"],
        ),
    ] {
        let log = listen(app.document());
        focus_a_field(app.document());
        assert_eq!(log.borrow_mut().split_off(0), before);
        app.run_document().unwrap();
        assert_eq!(*log.borrow(), after);
    }
    std::fs::remove_file(&image).unwrap();
}
