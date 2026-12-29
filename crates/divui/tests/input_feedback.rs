//! Event and accessibility regressions from the fourth hosted input trial.
use div::prelude::*;
use std::{cell::RefCell, rc::Rc};

fn document() -> Document {
    Document::with_viewport_metrics(ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap())
        .unwrap()
}

#[test]
fn switch_state_reaches_accesskit_without_an_invented_role_description() {
    let doc = document();
    let switch = Element::create(&doc, "button").unwrap();
    switch.set_attribute("role", "switch").unwrap();
    switch.set_attribute("aria-label", "Use a proxy").unwrap();
    doc.body().append_child(&switch).unwrap();
    for on in [false, true, false] {
        switch
            .set_attribute("aria-checked", if on { "true" } else { "false" })
            .unwrap();
        let (_, node) = doc
            .accessibility_update()
            .unwrap()
            .nodes
            .into_iter()
            .find(|(_, node)| node.label() == Some("Use a proxy"))
            .unwrap();
        assert_eq!(node.role(), div::AccessibilityRole::Switch);
        assert_eq!(node.toggled(), Some(on.into()));
        assert_eq!(node.role_description(), None);
    }
}

#[test]
fn ime_cancel_announces_removal_before_the_preview_disappears() {
    for tag in ["input", "textarea"] {
        for explicit_clear in [true, false] {
            let doc = document();
            let field = Element::create(&doc, tag).unwrap();
            doc.body().append_child(&field).unwrap();
            field.focus().unwrap();
            doc.dispatch_composition_start().unwrap();
            doc.dispatch_composition_update("にほん").unwrap();
            let log = Rc::new(RefCell::new(Vec::new()));
            for name in [
                "compositionupdate",
                "beforeinput",
                "input",
                "compositionend",
            ] {
                let events = log.clone();
                let target = field.clone();
                field
                    .on(name, move |_| {
                        events
                            .borrow_mut()
                            .push((name, target.control_value().unwrap().unwrap()))
                    })
                    .unwrap();
            }
            if explicit_clear {
                doc.dispatch_composition_update("").unwrap();
            }
            doc.dispatch_composition_end("").unwrap();
            assert_eq!(
                *log.borrow(),
                [
                    ("compositionupdate", "にほん".into()),
                    ("beforeinput", "にほん".into()),
                    ("input", String::new()),
                    ("compositionend", String::new())
                ]
            );
        }
    }
}

#[test]
fn ime_host_composition_flags_follow_the_preview_and_commit() {
    let doc = document();
    let field = Element::create(&doc, "div").unwrap();
    field.set_attribute("contenteditable", "true").unwrap();
    doc.body().append_child(&field).unwrap();
    field.focus().unwrap();
    let log = Rc::new(RefCell::new(Vec::new()));
    for name in ["compositionstart", "compositionupdate", "compositionend"] {
        let events = log.clone();
        field
            .on(name, move |e| {
                events
                    .borrow_mut()
                    .push((name, e.is_composing, e.cancelable()))
            })
            .unwrap();
    }
    doc.dispatch_composition_start().unwrap();
    doc.dispatch_composition_update("你").unwrap();
    doc.dispatch_composition_end("你好").unwrap();
    assert_eq!(
        *log.borrow(),
        [
            ("compositionstart", true, true),
            // editing-host-keys-v1 records these as cancelable on the host.
            ("compositionupdate", true, true),
            ("compositionupdate", true, true),
            ("compositionend", false, true),
        ]
    );
}

#[test]
fn failed_validation_reaches_the_reader_without_changing_user_validity() {
    let doc = document();
    let form = Element::create(&doc, "form").unwrap();
    let field = Element::create(&doc, "input").unwrap();
    field.set_attribute("required", "").unwrap();
    field.set_attribute("aria-label", "City").unwrap();
    form.append_child(&field).unwrap();
    doc.body().append_child(&form).unwrap();
    let mut state = None;
    let mut invalid = || {
        for (_, node) in doc.accessibility_update().unwrap().nodes {
            if node.label() == Some("City") {
                state = Some(node.invalid().is_some());
            }
        }
        state.unwrap()
    };
    assert!(!invalid());
    assert!(!field.check_validity().unwrap());
    assert!(!field.matches(":user-invalid").unwrap());
    assert!(invalid());
    field.set_control_value("Paris").unwrap();
    assert!(!invalid());
    form.reset().unwrap();
    assert!(!invalid());
    form.request_submit(None).unwrap();
    assert!(invalid());
    field.set_attribute("disabled", "").unwrap();
    assert!(!invalid());
    field.set_attribute("aria-invalid", "true").unwrap();
    assert!(invalid());
}
