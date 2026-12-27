//! A listener may change the tree during a mouse press: remove, replace or
//! move its own target, or remove an ancestor. The event path is fixed
//! before dispatch (DOM §2.9), and later steps (focus, activation, the
//! click after mouseup, hover) skip a target that is no longer connected,
//! so the dispatch itself still succeeds.

use div::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

#[derive(Clone, Copy, Debug)]
enum Change {
    Remove,
    Replace,
    Move,
    RemoveAncestor,
}

fn press(event: &str, change: Change, labelled: bool, focused: bool, modal: bool) {
    let document = Document::new(300, 200).unwrap();
    let body = document.body();
    body.set_attribute("style", "margin: 0").unwrap();
    let section = Element::create(&document, if modal { "dialog" } else { "div" }).unwrap();
    if modal {
        section
            .set_attribute("style", "margin: 0; padding: 0; border: none; inset: 0")
            .unwrap();
    }
    body.append_child(&section).unwrap();
    let button = Element::create(&document, "button").unwrap();
    button
        .set_attribute(
            "style",
            "display: block; width: 100px; height: 40px; margin: 0",
        )
        .unwrap();
    section.append_child(&button).unwrap();
    if labelled {
        let label = Element::create(&document, "span").unwrap();
        label.set_text("Close").unwrap();
        button.append_child(&label).unwrap();
    }
    let other = Element::create(&document, "div").unwrap();
    other.set_attribute("style", "height: 40px").unwrap();
    body.append_child(&other).unwrap();
    if modal {
        section.show_modal().unwrap();
    }
    document.update_all().unwrap();
    if focused {
        button.focus().unwrap();
    }

    let ran = Rc::new(Cell::new(0));
    let (counter, target, ancestor, elsewhere, doc) = (
        ran.clone(),
        button.clone(),
        section.clone(),
        other.clone(),
        document.clone(),
    );
    button
        .on(event, move |_| {
            counter.set(counter.get() + 1);
            match change {
                Change::Remove => target.remove().unwrap(),
                Change::Replace => {
                    let replacement = Element::create(&doc, "span").unwrap();
                    ancestor.insert_before(&replacement, &target).unwrap();
                    target.remove().unwrap();
                }
                Change::Move => elsewhere.append_child(&target).unwrap(),
                Change::RemoveAncestor => ancestor.remove().unwrap(),
            }
        })
        .unwrap();
    for kind in [
        MouseEventType::Down,
        MouseEventType::Up,
        MouseEventType::Move,
    ] {
        document
            .dispatch_mouse_event(kind, 50.0, 20.0, MouseButton::Main, Modifiers::NONE)
            .unwrap_or_else(|error| {
                panic!(
                    "{event} {change:?} {kind:?} labelled {labelled} focused {focused} \
                     modal {modal}: {error:?}"
                )
            });
    }
    assert_eq!(ran.get(), 1, "{event} {change:?}: the listener ran once");
    document.update_all().unwrap();
    document.hit_test(50.0, 20.0).unwrap();
}

#[test]
fn a_press_survives_any_tree_change_by_its_listeners() {
    for event in ["mousedown", "mouseup", "click"] {
        for change in [
            Change::Remove,
            Change::Replace,
            Change::Move,
            Change::RemoveAncestor,
        ] {
            for (labelled, focused) in [(false, false), (true, false), (false, true), (true, true)]
            {
                for modal in [false, true] {
                    press(event, change, labelled, focused, modal);
                }
            }
        }
    }
}

const BUTTON_STYLE: &str = "display: block; width: 100px; height: 40px; margin: 0";

fn headless() -> HeadlessApp {
    HeadlessApp::new(ViewportMetrics::from_logical_size(300.0, 200.0, 1.0).unwrap()).unwrap()
}

fn press_at_button(document: &Document, label: &str) {
    for kind in [
        MouseEventType::Down,
        MouseEventType::Up,
        MouseEventType::Move,
    ] {
        document
            .dispatch_mouse_event(kind, 50.0, 20.0, MouseButton::Main, Modifiers::NONE)
            .unwrap_or_else(|error| panic!("{label} {kind:?}: {error:?}"));
    }
    document.update_all().unwrap();
    document.hit_test(50.0, 20.0).unwrap();
}

/// The listener disposes the reactive scope that owns the button: a `Show`
/// turning false, or a `For` row going away.
#[test]
fn a_press_survives_its_listener_disposing_the_buttons_scope() {
    for event in ["mousedown", "mouseup", "click"] {
        let shown = create_signal(true);
        let mut app = headless();
        app.mount(move || {
            view! {
                <div style="margin: 0">
                    {Show(
                        move || shown.get(),
                        || ViewNode::Empty,
                        || view! { <button id="b" style={BUTTON_STYLE}>"Close"</button> },
                    )}
                </div>
            }
        })
        .unwrap();
        let document = app.document();
        document.body().set_attribute("style", "margin: 0").unwrap();
        let button = document.element_by_id("b").unwrap().unwrap();
        button.on(event, move |_| shown.set(false)).unwrap();
        press_at_button(&document, &format!("Show {event}"));
        assert!(
            document.element_by_id("b").unwrap().is_none(),
            "Show {event}"
        );

        let rows = create_signal(vec![1_u32]);
        let mut app = headless();
        app.mount(move || {
            view! {
                <div style="margin: 0">
                    {For(
                        move || rows.get(),
                        |row| *row,
                        |row| view! { <button id={format!("row{row}")} style={BUTTON_STYLE}>"Row"</button> },
                    )}
                </div>
            }
        })
        .unwrap();
        let document = app.document();
        document.body().set_attribute("style", "margin: 0").unwrap();
        let button = document.element_by_id("row1").unwrap().unwrap();
        button.on(event, move |_| rows.set(Vec::new())).unwrap();
        press_at_button(&document, &format!("For {event}"));
        assert!(
            document.element_by_id("row1").unwrap().is_none(),
            "For {event}"
        );
    }
}

/// Removal inside the focus listener the press fires on the button, and
/// inside the blur listener it fires on the element that had focus.
#[test]
fn a_press_survives_removal_in_the_focus_and_blur_it_fires() {
    for (event, remove_focused) in [("focus", false), ("blur", false), ("blur", true)] {
        let document = Document::new(300, 200).unwrap();
        let body = document.body();
        body.set_attribute("style", "margin: 0").unwrap();
        let button = Element::create(&document, "button").unwrap();
        button.set_attribute("style", BUTTON_STYLE).unwrap();
        body.append_child(&button).unwrap();
        let input = Element::create(&document, "input").unwrap();
        body.append_child(&input).unwrap();
        document.update_all().unwrap();
        input.focus().unwrap();
        let ran = Rc::new(Cell::new(0));
        let counter = ran.clone();
        let (listener_target, removed) = if event == "focus" {
            (button.clone(), button.clone())
        } else if remove_focused {
            (input.clone(), input.clone())
        } else {
            (input.clone(), button.clone())
        };
        listener_target
            .on(event, move |_| {
                counter.set(counter.get() + 1);
                removed.remove().unwrap();
            })
            .unwrap();
        press_at_button(
            &document,
            &format!("{event} removing focused {remove_focused}"),
        );
        assert_eq!(ran.get(), 1, "{event} removing focused {remove_focused}");
    }
}

/// A keyboard click (Enter on keydown, Space on keyup) whose listeners
/// remove the button, in keydown, keyup or click.
#[test]
fn a_keyboard_click_survives_its_listener_removing_the_button() {
    for key in [Key::Enter, Key::Space] {
        for event in ["keydown", "keyup", "click"] {
            let document = Document::new(300, 200).unwrap();
            let button = Element::create(&document, "button").unwrap();
            document.body().append_child(&button).unwrap();
            document.update_all().unwrap();
            button.focus().unwrap();
            let ran = Rc::new(Cell::new(0));
            let (counter, target) = (ran.clone(), button.clone());
            button
                .on(event, move |_| {
                    counter.set(counter.get() + 1);
                    target.remove().unwrap();
                })
                .unwrap();
            for kind in [KeyEventType::Down, KeyEventType::Up] {
                document
                    .dispatch_key(kind, key, Modifiers::NONE, false)
                    .unwrap_or_else(|error| panic!("{key:?} {event} {kind:?}: {error:?}"));
            }
            assert_eq!(ran.get(), 1, "{key:?} {event}");
            document.update_all().unwrap();
        }
    }
}
