//! Form controls whose page changes under the user: options that come and go
//! while their list is open, a new default after a reset, a window that loses
//! the focus while an input method composes, and controls that leave.
#![cfg(feature = "testing")]

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::testing::TestApp;
use div::{Element, Error, Key, LogicalSize, Modifiers, MouseButton, Point, StylePreset};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

fn app() -> TestApp {
    let app = TestApp::new(LogicalSize::new(300.0, 200.0)).style_preset(StylePreset::BROWSER);
    app.document()
        .body()
        .set_attribute("style", "margin: 0")
        .unwrap();
    app
}

fn child(app: &TestApp, parent: &Element, tag: &str, attributes: &[(&str, &str)]) -> Element {
    let element = Element::create(app.document(), tag).unwrap();
    for (name, value) in attributes {
        element.set_attribute(name, value).unwrap();
    }
    parent.append_child(&element).unwrap();
    element
}

fn frame(app: &mut TestApp) {
    app.advance_frame(16.0);
    app.advance_frame(16.0);
}

fn value(control: &Element) -> String {
    control.control_value().unwrap().unwrap_or_default()
}

/// The names of the `types` that `element` hears.
fn log(element: &Element, types: &[&'static str]) -> Rc<RefCell<Vec<&'static str>>> {
    let heard: Rc<RefCell<Vec<&'static str>>> = Rc::default();
    for &name in types {
        let heard = heard.clone();
        element
            .on(name, move |_| heard.borrow_mut().push(name))
            .unwrap();
    }
    heard
}

/// A select with the options A, B and C, its list open, and its events.
fn open_select() -> (
    TestApp,
    Element,
    [Element; 3],
    Rc<RefCell<Vec<&'static str>>>,
) {
    let mut app = app();
    let style = "position: absolute; left: 10px; top: 10px; width: 100px; height: 20px; margin: 0";
    let body = app.document().body();
    let select = child(&app, &body, "select", &[("style", style)]);
    let options = ["A", "B", "C"].map(|name| {
        let option = child(&app, &select, "option", &[]);
        option.set_text(name).unwrap();
        option
    });
    frame(&mut app);
    app.click(&select);
    frame(&mut app);
    assert!(select.is_picker_open().unwrap());
    let heard = log(&select, &["input", "change"]);
    (app, select, options, heard)
}

/// Press and release on a row of the list, the first one being 0.
fn press_row(app: &mut TestApp, row: usize) {
    let row = Point::new(60.0, 41.0 + 19.0 * row as f64);
    app.pointer_move(row, Modifiers::NONE);
    app.pointer_down(row, MouseButton::Main, Modifiers::NONE);
    app.pointer_up(row, MouseButton::Main, Modifiers::NONE);
    frame(app);
}

/// A press chooses the row it is on, in the list as it is by then.
#[test]
fn an_open_list_chooses_the_option_it_shows() {
    let (mut app, select, _, heard) = open_select();
    press_row(&mut app, 1);
    assert_eq!(value(&select), "B");
    assert_eq!(*heard.borrow(), ["input", "change"]);

    // One option more before them.
    for (row, name) in ["X", "A", "B", "C"].into_iter().enumerate() {
        let (mut app, select, [first, ..], heard) = open_select();
        let more = Element::create(app.document(), "option").unwrap();
        more.set_text("X").unwrap();
        select.insert_before(&more, &first).unwrap();
        frame(&mut app);
        assert!(select.is_picker_open().unwrap());
        press_row(&mut app, row);
        assert!(!select.is_picker_open().unwrap());
        assert_eq!(value(&select), name);
        assert_eq!(select.selected_indices().unwrap(), [row]);
        assert_eq!(heard.borrow().is_empty(), name == "A");
    }

    // One less, and new elements for the same options.
    let (mut app, select, [_, second, _], _) = open_select();
    second.remove().unwrap();
    frame(&mut app);
    press_row(&mut app, 1);
    assert_eq!(value(&select), "C");
    let (mut app, select, options, _) = open_select();
    for option in options {
        option.remove().unwrap();
    }
    for name in ["X", "A", "B"] {
        child(&app, &select, "option", &[]).set_text(name).unwrap();
    }
    frame(&mut app);
    press_row(&mut app, 2);
    assert_eq!(value(&select), "B");
}

#[test]
fn an_open_list_does_not_choose_an_option_that_left_or_was_disabled() {
    for disables in [false, true] {
        let (mut app, select, [_, second, third], heard) = open_select();
        if disables {
            third.set_attribute("disabled", "").unwrap();
        } else {
            second.remove().unwrap();
        }
        frame(&mut app);
        press_row(&mut app, 2);
        assert_eq!(value(&select), "A");
        assert_eq!(select.selected_indices().unwrap(), [0]);
        assert!(heard.borrow().is_empty());
        // A press on a row that can't be chosen leaves the list open, one
        // where there is no row any more closes it.
        assert_eq!(select.is_picker_open().unwrap(), disables);
    }
}

/// A list that is made again stays where the user scrolled it.
#[test]
fn an_open_list_stays_scrolled_when_its_options_change() {
    let chosen = |changes: bool| {
        let (mut app, select, [first, ..], _) = open_select();
        for index in 0..40 {
            let option = child(&app, &select, "option", &[]);
            option.set_text(&format!("Item {index}")).unwrap();
        }
        frame(&mut app);
        app.press(Key::End);
        frame(&mut app);
        if changes {
            first.set_text("Z").unwrap();
            frame(&mut app);
        }
        press_row(&mut app, 2);
        value(&select)
    };
    assert_eq!(chosen(true), chosen(false));
    assert!(chosen(true).starts_with("Item 3"), "{}", chosen(true));
}

#[test]
fn a_suggestion_replaces_the_spaces_around_an_email_too() {
    let mut app = app();
    let body = app.document().body();
    let field = child(
        &app,
        &body,
        "input",
        &[("type", "email"), ("list", "people")],
    );
    let list = child(&app, &body, "datalist", &[("id", "people")]);
    child(&app, &list, "option", &[("value", "ann@x.y")]);
    frame(&mut app);
    field.focus().unwrap();
    app.type_text(" a");
    frame(&mut app);
    assert!(app.document().has_open_popup());
    app.press(Key::ArrowDown);
    app.press(Key::Enter);
    assert_eq!(value(&field), "ann@x.y");
}

#[test]
fn undo_after_a_reset_and_a_new_default_keeps_the_new_default() {
    for tag in ["input", "textarea"] {
        let mut app = app();
        let body = app.document().body();
        let form = child(&app, &body, "form", &[]);
        let field = child(&app, &form, tag, &[]);
        let set_default = |text: &str| {
            if tag == "input" {
                field.set_attribute("value", text).unwrap();
            } else {
                field.set_text(text).unwrap();
            }
        };
        set_default("hello world");
        frame(&mut app);
        field.focus().unwrap();
        app.press(Key::End);
        app.type_text("!");
        app.press(Key::Backspace);
        assert_eq!(value(&field), "hello world");
        form.reset().unwrap();
        set_default("hi");
        for _ in 0..3 {
            app.press_with(Modifiers::CTRL, Key::Char('z'));
            assert_eq!(value(&field), "hi", "{tag}");
        }
        for _ in 0..3 {
            app.press_with(Modifiers::CTRL, Key::Char('y'));
            assert_eq!(value(&field), "hi", "{tag}");
        }
        // The next edit can be undone.
        app.press(Key::End);
        app.type_text("?");
        assert_eq!(value(&field), "hi?", "{tag}");
        app.press_with(Modifiers::CTRL, Key::Char('z'));
        assert_eq!(value(&field), "hi", "{tag}");
    }
}

#[test]
fn a_reset_that_changes_nothing_keeps_the_undo_steps() {
    let mut app = app();
    let body = app.document().body();
    let form = child(&app, &body, "form", &[]);
    let field = child(&app, &form, "input", &[("value", "hello")]);
    frame(&mut app);
    field.focus().unwrap();
    app.press(Key::End);
    app.type_text("!");
    app.press(Key::Backspace);
    form.reset().unwrap();
    app.press_with(Modifiers::CTRL, Key::Char('z'));
    assert_eq!(value(&field), "hello!");
}

#[test]
fn a_number_that_is_no_date_leaves_a_date_field_as_it_is() {
    let app = app();
    let body = app.document().body();
    for (kind, text) in [
        ("date", "2026-01-15"),
        ("week", "2026-W03"),
        ("datetime-local", "2026-01-15T11:59"),
        ("number", "4"),
    ] {
        let field = child(&app, &body, "input", &[("type", kind), ("value", text)]);
        for number in [f64::INFINITY, f64::NEG_INFINITY] {
            // HTML, "Common input element APIs": a TypeError.
            assert!(matches!(
                field.set_value_as_number(number),
                Err(Error::InvalidArgument(_))
            ));
            assert_eq!(value(&field), text);
        }
        if kind == "number" {
            continue;
        }
        for number in [1e300, -1e300, 1e30, -1e30] {
            field.set_value_as_number(number).unwrap();
            assert!([text, ""].contains(&value(&field).as_str()), "{kind}");
        }
    }
    let field = child(&app, &body, "input", &[("type", "date")]);
    // The last day of ECMAScript's time range, and the day after it.
    field.set_value_as_number(8.64e15).unwrap();
    assert_eq!(value(&field), "275760-09-13");
    field.set_value_as_number(8.64e15 + 86_400_000.0).unwrap();
    assert_eq!(value(&field), "275760-09-13");
}

#[test]
fn a_window_that_loses_the_focus_ends_a_composition_in_an_editing_host() {
    let mut app = app();
    let body = app.document().body();
    let host = child(&app, &body, "div", &[("contenteditable", "")]);
    host.set_text("ab").unwrap();
    frame(&mut app);
    host.focus().unwrap();
    app.press(Key::End);
    let heard = log(&host, &["compositionstart", "compositionend", "blur"]);
    let ended: Rc<RefCell<Vec<String>>> = Rc::default();
    let texts = ended.clone();
    host.on("compositionend", move |event| {
        texts.borrow_mut().push(event.key_text.clone())
    })
    .unwrap();
    let document = app.document().clone();
    document.dispatch_composition_start().unwrap();
    document.dispatch_composition_update("n").unwrap();
    document.dispatch_composition_update("ni").unwrap();
    assert_eq!(host.text_content().unwrap(), "abni");
    document.set_window_focus(false).unwrap();
    // As the text field that the window's focus was recorded with: the
    // preview stays, and the composition's end comes last.
    assert_eq!(host.text_content().unwrap(), "abni");
    assert_eq!(
        *heard.borrow(),
        ["compositionstart", "blur", "compositionend"]
    );
    assert_eq!(*ended.borrow(), ["ni"]);
    document.set_window_focus(true).unwrap();
    app.press_with(Modifiers::CTRL, Key::Char('z'));
    assert_eq!(host.text_content().unwrap(), "ab", "one undo step");
    app.press_with(Modifiers::CTRL, Key::Char('y'));
    assert_eq!(host.text_content().unwrap(), "abni");
    // One without text ends too, and changes nothing.
    document.dispatch_composition_start().unwrap();
    document.set_window_focus(false).unwrap();
    assert_eq!(host.text_content().unwrap(), "abni");
    assert_eq!(*ended.borrow(), ["ni", ""]);
}

#[test]
fn a_reset_callback_goes_with_its_control() {
    let app = app();
    let body = app.document().body();
    let form = child(&app, &body, "form", &[]);
    let held = Rc::new(());
    let order: Rc<RefCell<Vec<usize>>> = Rc::default();
    let add = |parent: &Element, at: usize| {
        let field = child(&app, parent, "input", &[]);
        let (held, order) = (held.clone(), order.clone());
        field
            .on_form_reset(move || {
                let _ = &held;
                order.borrow_mut().push(at);
            })
            .unwrap();
        field
    };
    let kept = add(&form, 0);
    let removed = add(&form, 1);
    let replaced = child(&app, &form, "div", &[]);
    add(&replaced, 2);
    let last = add(&form, 3);
    kept.on_form_reset({
        let order = order.clone();
        move || order.borrow_mut().push(4)
    })
    .unwrap();
    assert_eq!(Rc::strong_count(&held), 5);
    removed.remove().unwrap();
    assert_eq!(Rc::strong_count(&held), 4, "without any reset");
    replaced.set_text("gone").unwrap();
    assert_eq!(Rc::strong_count(&held), 3);
    form.reset().unwrap();
    assert_eq!(*order.borrow(), [0, 3, 4], "in the order they were added");
    // Out of the document but still there, a control keeps its callback.
    last.detach().unwrap();
    assert_eq!(Rc::strong_count(&held), 3);
    form.append_child(&last).unwrap();
    order.borrow_mut().clear();
    form.reset().unwrap();
    assert_eq!(*order.borrow(), [0, 3, 4]);
}

#[test]
fn a_reset_callback_may_remove_controls_as_it_goes() {
    let app = app();
    let body = app.document().body();
    let form = child(&app, &body, "form", &[]);
    let first = child(&app, &form, "input", &[]);
    let second = child(&app, &form, "input", &[]);
    let ran = Rc::new(Cell::new(0));
    let (count, gone) = (ran.clone(), second.clone());
    first
        .on_form_reset(move || {
            count.set(count.get() + 1);
            let _ = gone.remove();
        })
        .unwrap();
    let count = ran.clone();
    second
        .on_form_reset(move || count.set(count.get() + 100))
        .unwrap();
    form.reset().unwrap();
    assert_eq!(ran.get(), 1);
    form.reset().unwrap();
    assert_eq!(ran.get(), 2);
}
