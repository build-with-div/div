//! The label and form API where Chromium has no counterpart to record: a
//! listener that destroys what the click or the submission was about to
//! use, the Rust errors, and `view!`. `forms_activation_oracle.rs` compares
//! the behavior itself with Chromium.

use div::prelude::*;
use div::Error;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

fn document() -> Document {
    Document::with_viewport_metrics(ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap())
        .unwrap()
}

fn child(document: &Document, parent: &Element, tag: &str, id: &str) -> Element {
    let element = Element::create(document, tag).unwrap();
    element.set_attribute("id", id).unwrap();
    parent.append_child(&element).unwrap();
    element
}

/// Count `event_type` on `element`.
fn count(element: &Element, event_type: &str) -> Rc<Cell<u32>> {
    let count = Rc::new(Cell::new(0));
    let counter = count.clone();
    element
        .on(event_type, move |_| counter.set(counter.get() + 1))
        .unwrap();
    count
}

#[test]
fn a_click_that_destroys_its_label_control_or_form_ends_quietly() {
    let document = document();
    let label = child(&document, &document.body(), "label", "label");
    let input = child(&document, &label, "input", "input");
    let doomed = label.clone();
    label
        .on("click", move |_| doomed.remove().unwrap())
        .unwrap();
    label.click().unwrap();
    assert!(label.is_connected().is_err());
    assert!(input.is_connected().is_err());

    // The control goes in its own `focus` listener, before its click.
    let label = child(&document, &document.body(), "label", "label");
    let input = child(&document, &label, "input", "input");
    let clicks = count(&label, "click");
    let doomed = input.clone();
    input
        .on("focus", move |_| doomed.remove().unwrap())
        .unwrap();
    label.click().unwrap();
    assert_eq!(clicks.get(), 1);

    let form = child(&document, &document.body(), "form", "form");
    let button = child(&document, &form, "button", "button");
    let submits = count(&form, "submit");
    let doomed = form.clone();
    button
        .on("click", move |_| doomed.remove().unwrap())
        .unwrap();
    button.click().unwrap();
    assert_eq!(submits.get(), 0);

    // The form goes in its own `submit` and `reset` listeners.
    for event in ["submit", "reset"] {
        let dialog = child(&document, &document.body(), "dialog", "dialog");
        let form = child(&document, &dialog, "form", "form");
        form.set_attribute("method", "dialog").unwrap();
        dialog.show().unwrap();
        let doomed = form.clone();
        form.on(event, move |_| doomed.remove().unwrap()).unwrap();
        if event == "submit" {
            form.request_submit(None).unwrap();
        } else {
            form.reset().unwrap();
        }
        assert!(form.is_connected().is_err());
        dialog.remove().unwrap();
    }
}

#[test]
fn a_change_listener_that_destroys_the_field_stops_the_submission() {
    let document = document();
    let form = child(&document, &document.body(), "form", "form");
    let input = child(&document, &form, "input", "input");
    child(&document, &form, "button", "button");
    let submits = count(&form, "submit");
    input.focus().unwrap();
    document.dispatch_text_input("x").unwrap();
    let doomed = input.clone();
    input
        .on("change", move |_| doomed.remove().unwrap())
        .unwrap();
    document
        .dispatch_key(KeyEventType::Down, Key::Enter, Modifiers::NONE, false)
        .unwrap();
    assert!(input.is_connected().is_err());
    assert_eq!(submits.get(), 0);
}

#[test]
fn a_form_submits_again_after_a_listener_panicked() {
    let document = document();
    let form = child(&document, &document.body(), "form", "form");
    let submits = Rc::new(Cell::new(0));
    let counter = submits.clone();
    form.on("submit", move |_| {
        counter.set(counter.get() + 1);
        assert!(counter.get() != 1, "the first submission fails");
    })
    .unwrap();
    let first = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        form.request_submit(None).unwrap();
    }));
    assert!(first.is_err());
    form.request_submit(None).unwrap();
    assert_eq!(submits.get(), 2);
}

#[test]
fn form_methods_reject_what_the_dom_rejects() {
    let document = document();
    let form = child(&document, &document.body(), "form", "form");
    let other = child(&document, &document.body(), "button", "other");
    let div = child(&document, &form, "div", "div");
    let submits = count(&form, "submit");
    assert!(matches!(
        div.request_submit(None),
        Err(Error::InvalidArgument("not a form"))
    ));
    assert!(matches!(
        div.reset(),
        Err(Error::InvalidArgument("not a form"))
    ));
    assert!(matches!(
        form.request_submit(Some(&div)),
        Err(Error::InvalidArgument(_))
    ));
    assert!(matches!(
        form.request_submit(Some(&other)),
        Err(Error::InvalidState(_))
    ));
    let foreign_document = self::document();
    let foreign = child(
        &foreign_document,
        &foreign_document.body(),
        "button",
        "foreign",
    );
    assert!(matches!(
        form.request_submit(Some(&foreign)),
        Err(Error::Engine(div::EngineError::WrongDocument))
    ));
    assert_eq!(submits.get(), 0);
}

#[test]
fn a_label_reports_its_control() {
    let document = document();
    let label = child(&document, &document.body(), "label", "label");
    assert!(label.labeled_control().unwrap().is_none());
    let hidden = child(&document, &label, "input", "hidden");
    hidden.set_attribute("type", "hidden").unwrap();
    assert!(label.labeled_control().unwrap().is_none());
    child(&document, &label, "textarea", "nested");
    child(&document, &document.body(), "select", "named");
    let control = |element: &Element| {
        let control = element.labeled_control().unwrap()?;
        let attributes = control.attributes().unwrap();
        attributes
            .into_iter()
            .find_map(|(name, value)| (name == "id").then_some(value))
    };
    assert_eq!(control(&label).as_deref(), Some("nested"));
    label.set_attribute("for", "named").unwrap();
    assert_eq!(control(&label).as_deref(), Some("named"));
    label.set_attribute("for", "missing").unwrap();
    assert_eq!(control(&label), None);
    assert_eq!(control(&document.body()), None);
}

#[test]
fn a_view_form_submits_its_fields() {
    let document = document();
    let sent = Rc::new(RefCell::new(Vec::new()));
    let sink = sent.clone();
    let page = document.clone();
    div::with_document(&document, || {
        let form = view! {
            <form on:submit={move |event: &Event| {
                event.prevent_default();
                let email = page.element_by_id("email").unwrap().unwrap();
                let submitter = event.submitter().unwrap().local_name().unwrap();
                sink.borrow_mut().push((email.control_value().unwrap(), submitter));
            }}>
                <label id="label" for="email">"Email"</label>
                <input id="email" type="email" value="a@example.com" />
                <button>"Send"</button>
            </form>
        };
        mount_view(&document.body(), form);
    });
    let element = |id| document.element_by_id(id).unwrap().unwrap();
    element("label").click().unwrap();
    assert!(element("email").has_focus().unwrap());
    document
        .dispatch_key(KeyEventType::Down, Key::Enter, Modifiers::NONE, false)
        .unwrap();
    assert_eq!(
        *sent.borrow(),
        [(Some("a@example.com".to_owned()), Some("button".to_owned()))]
    );
}

/// Options as `(value attribute, text, selected)`.
fn select(
    document: &Document,
    form: &Element,
    options: &[(Option<&str>, &str, bool)],
) -> (Element, Vec<Element>) {
    let select = child(document, form, "select", "select");
    let mut elements = Vec::new();
    for (value, text, selected) in options {
        let option = child(document, &select, "option", text);
        option.append_text_node(text).unwrap();
        if let Some(value) = value {
            option.set_attribute("value", value).unwrap();
        }
        if *selected {
            option.set_attribute("selected", "").unwrap();
        }
        elements.push(option);
    }
    (select, elements)
}

#[test]
fn reset_returns_a_select_to_its_authored_option() {
    let document = document();
    let form = child(&document, &document.body(), "form", "form");
    let options = [
        (Some("1"), "One", false),
        (Some("2"), "Two", true),
        (Some("3"), "Three", false),
    ];
    let (select, options) = select(&document, &form, &options);
    let selected = || {
        options
            .iter()
            .map(|option| option.is_selected().unwrap())
            .collect::<Vec<_>>()
    };
    select.focus().unwrap();
    document
        .dispatch_key(KeyEventType::Down, Key::ArrowDown, Modifiers::NONE, false)
        .unwrap();
    assert_eq!(select.control_value().unwrap().as_deref(), Some("3"));
    assert_eq!(selected(), [false, false, true]);
    form.reset().unwrap();
    assert_eq!(select.control_value().unwrap().as_deref(), Some("2"));
    assert_eq!(selected(), [false, true, false]);
}

#[test]
fn a_reset_select_uses_its_option_text_or_its_own_value() {
    let document = document();
    let form = child(&document, &document.body(), "form", "form");
    let options = [
        (None, " Light \n mode ", false),
        (Some("dark"), "Dark", false),
    ];
    let (select, _) = select(&document, &form, &options);
    select.set_control_value("dark").unwrap();
    form.reset().unwrap();
    assert_eq!(
        select.control_value().unwrap().as_deref(),
        Some("Light mode")
    );
    // Div's own `value` attribute on a select is its default too.
    select.set_attribute("value", "dark").unwrap();
    select.set_control_value("other").unwrap();
    form.reset().unwrap();
    assert_eq!(select.control_value().unwrap().as_deref(), Some("dark"));
}
