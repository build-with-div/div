//! Presses and keys on `<input type="range">` and `<summary>` beyond the
//! recorded pages (`native_controls_oracle.rs`, `touch_and_caret_oracle.rs`).
#![cfg(feature = "testing")]

use div::testing::TestApp;
use div::{
    AccessibilityAction, Document, Element, Key, LogicalSize, Modifiers, MouseButton, Point,
};
use std::cell::RefCell;
use std::rc::Rc;

type Log = Rc<RefCell<Vec<String>>>;

fn app() -> TestApp {
    let app = TestApp::new(LogicalSize::new(400.0, 300.0));
    app.document()
        .body()
        .set_attribute("style", "margin: 0")
        .unwrap();
    app
}

fn child(document: &Document, parent: &Element, tag: &str, attributes: &[(&str, &str)]) -> Element {
    let element = Element::create(document, tag).unwrap();
    for (name, value) in attributes {
        element.set_attribute(name, value).unwrap();
    }
    parent.append_child(&element).unwrap();
    element
}

fn listen(element: &Element, events: &[&'static str]) -> Log {
    let log = Log::default();
    for &name in events {
        let log = log.clone();
        element
            .on(name, move |_| log.borrow_mut().push(name.to_owned()))
            .unwrap();
    }
    log
}

fn taken(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.borrow_mut())
}

/// The range of native-popups-v1's `range_click`: from 0 to 10 over 100
/// pixels, its thumb's middle at 18 for the lowest value.
fn slider(app: &mut TestApp, attributes: &[(&str, &str)]) -> (Element, Log) {
    let document = app.document().clone();
    let style = "position: absolute; left: 10px; top: 10px; width: 116px; height: 20px; margin: 0";
    let mut all = vec![
        ("type", "range"),
        ("min", "0"),
        ("max", "10"),
        ("style", style),
    ];
    all.extend(attributes);
    let range = child(&document, &document.body(), "input", &all);
    let log = listen(&range, &["input", "change"]);
    app.advance_frame(16.0);
    (range, log)
}

fn value(range: &Element) -> String {
    range.control_value().unwrap().unwrap()
}

fn at(x: f64) -> Point {
    Point::new(x, 20.0)
}

#[test]
fn a_click_on_the_thumb_changes_nothing() {
    let mut app = app();
    let (range, log) = slider(&mut app, &[]);
    for x in [62.0, 68.0, 74.0] {
        app.pointer_down(at(x), MouseButton::Main, Modifiers::NONE);
        app.pointer_up(at(x), MouseButton::Main, Modifiers::NONE);
        assert_eq!((value(&range), taken(&log)), ("5".into(), vec![]), "{x}");
    }
}

// HTML Standard, "Range state": the default is the middle, and the value is
// on a step within the limits. Markup has no order, so neither has this.
#[test]
fn the_order_of_the_attributes_does_not_change_the_value() {
    let app = app();
    let document = app.document();
    let make = |attributes: &[(&str, &str)]| {
        value(&child(document, &document.body(), "input", attributes))
    };
    let wide = [
        ("type", "range"),
        ("value", "150"),
        ("min", "50"),
        ("max", "200"),
    ];
    let middle = [
        ("type", "range"),
        ("min", "1"),
        ("max", "10"),
        ("step", "4"),
    ];
    for first in 0..4 {
        let [mut wide, mut middle] = [wide, middle];
        wide.rotate_left(first);
        middle.rotate_left(first);
        assert_eq!((make(&wide).as_str(), make(&middle).as_str()), ("150", "5"));
        wide.reverse();
        middle.reverse();
        assert_eq!((make(&wide).as_str(), make(&middle).as_str()), ("150", "5"));
    }
}

/// A limit that changes takes the user's value along, and the thumb is held
/// where it is then painted.
#[test]
fn a_changed_limit_moves_the_users_value_and_the_thumb() {
    let mut app = app();
    let (range, log) = slider(&mut app, &[]);
    app.pointer_down(at(108.0), MouseButton::Main, Modifiers::NONE);
    app.pointer_up(at(108.0), MouseButton::Main, Modifiers::NONE);
    assert_eq!(value(&range), "9");
    range.set_attribute("max", "4").unwrap();
    range.set_attribute("max", "10").unwrap();
    assert_eq!(value(&range), "4");
    app.advance_frame(16.0);
    taken(&log);
    // The thumb's middle is at 18 + 40.
    app.pointer_down(at(52.0), MouseButton::Main, Modifiers::NONE);
    app.pointer_up(at(52.0), MouseButton::Main, Modifiers::NONE);
    assert_eq!((value(&range), taken(&log)), ("4".into(), vec![]));
}

#[test]
fn change_comes_once_and_only_for_another_value() {
    let mut app = app();
    let (range, log) = slider(&mut app, &[]);
    app.pointer_down(at(68.0), MouseButton::Main, Modifiers::NONE);
    app.pointer_move(at(98.0), Modifiers::NONE);
    app.pointer_move(at(68.0), Modifiers::NONE);
    app.pointer_up(at(68.0), MouseButton::Main, Modifiers::NONE);
    assert_eq!(value(&range), "5");
    assert_eq!(taken(&log), ["input", "input"]);
    app.pointer_down(at(68.0), MouseButton::Main, Modifiers::NONE);
    app.pointer_move(at(98.0), Modifiers::NONE);
    app.pointer_up(at(98.0), MouseButton::Main, Modifiers::NONE);
    assert_eq!(value(&range), "8");
    assert_eq!(taken(&log), ["input", "change"]);
}

#[test]
fn other_buttons_leave_a_slider_alone() {
    let mut app = app();
    let (range, log) = slider(&mut app, &[]);
    for button in [MouseButton::Secondary, MouseButton::Auxiliary] {
        app.pointer_down(at(28.0), button, Modifiers::NONE);
        app.pointer_move(at(38.0), Modifiers::NONE);
        app.pointer_up(at(38.0), button, Modifiers::NONE);
    }
    assert_eq!((value(&range), taken(&log)), ("5".into(), vec![]));
}

// HTML Standard, rendering: "its lowest value is expected to be on the right
// side if the 'direction' property has a computed value of rtl".
#[test]
fn a_right_to_left_slider_starts_on_the_right() {
    let mut app = app();
    // Without the browser look `dir` sets no direction.
    let (range, _) = slider(&mut app, &[]);
    let style = range.get_attribute("style").unwrap().unwrap();
    range
        .set_attribute("style", &format!("{style}; direction: rtl"))
        .unwrap();
    app.advance_frame(16.0);
    app.pointer_down(at(38.0), MouseButton::Main, Modifiers::NONE);
    assert_eq!(value(&range), "8");
    app.pointer_move(at(98.0), Modifiers::NONE);
    assert_eq!(value(&range), "2");
    app.pointer_up(at(98.0), MouseButton::Main, Modifiers::NONE);
    assert_eq!(filled(&app), [false, true]);
    range.set_attribute("style", &style).unwrap();
    assert_eq!(filled(&app), [true, false]);
}

/// Whether the track of a slider at 2 of 10 has the accent colour in its
/// first and its last pixels.
fn filled(app: &TestApp) -> [bool; 2] {
    app.document().update_all().unwrap();
    let bitmap = app.document().render_to_bitmap().unwrap();
    [15, 121].map(|x| {
        let offset = 20 * bitmap.stride() + x * 4;
        let pixel = &bitmap.pixels()[offset..offset + 3];
        // The track itself is gray.
        pixel.iter().max().unwrap() - pixel.iter().min().unwrap() > 40
    })
}

#[test]
fn a_cancelled_press_does_not_take_hold_of_the_thumb() {
    let mut app = app();
    let (range, log) = slider(&mut app, &[]);
    range
        .on("mousedown", |event| event.prevent_default())
        .unwrap();
    app.pointer_down(at(28.0), MouseButton::Main, Modifiers::NONE);
    app.pointer_move(at(98.0), Modifiers::NONE);
    app.pointer_up(at(98.0), MouseButton::Main, Modifiers::NONE);
    assert_eq!((value(&range), taken(&log)), ("5".into(), vec![]));
}

/// Another button in the middle of a drag ends nothing, cancelled or not.
#[test]
fn a_cancelled_second_button_does_not_end_a_drag() {
    let mut app = app();
    let (range, log) = slider(&mut app, &[]);
    app.pointer_down(at(68.0), MouseButton::Main, Modifiers::NONE);
    range
        .on("mousedown", |event| event.prevent_default())
        .unwrap();
    app.pointer_down(at(68.0), MouseButton::Secondary, Modifiers::NONE);
    app.pointer_up(at(68.0), MouseButton::Secondary, Modifiers::NONE);
    app.pointer_move(at(98.0), Modifiers::NONE);
    app.pointer_up(at(98.0), MouseButton::Main, Modifiers::NONE);
    assert_eq!(value(&range), "8");
    assert_eq!(taken(&log), ["input", "change"]);
}

/// `<details><summary>` with these children, and content.
fn details(app: &mut TestApp, inside: &[(&str, &[(&str, &str)])]) -> (Element, Element, Log) {
    let document = app.document().clone();
    let details = child(&document, &document.body(), "details", &[]);
    let summary = child(&document, &details, "summary", &[]);
    for (tag, attributes) in inside {
        let element = child(&document, &summary, tag, attributes);
        if *tag != "input" {
            element.set_text("inside").unwrap();
        }
    }
    child(&document, &details, "p", &[("style", "height: 900px")]);
    let log = listen(&details, &["toggle"]);
    app.run_until_idle();
    app.advance_frame(16.0);
    (details, summary, log)
}

// HTML Standard, "The summary element": its activation behavior opens or
// closes the parent. The keyboard activates it as it does a button.
#[test]
fn enter_and_space_open_and_close_a_summary() {
    let mut app = app();
    let (details, summary, log) = details(&mut app, &[("span", &[])]);
    summary.focus().unwrap();
    for (key, open) in [
        (Key::Enter, true),
        (Key::Enter, false),
        (Key::Space, true),
        (Key::Space, false),
    ] {
        app.press(key);
        app.run_until_idle();
        assert_eq!(details.is_open().unwrap(), open);
        assert_eq!(taken(&log), ["toggle"]);
    }
    // Space presses it and lets it go: it neither opens yet nor scrolls.
    app.key_down(Modifiers::NONE, Key::Space);
    assert!(!details.is_open().unwrap());
    app.key_up(Modifiers::NONE, Key::Space);
    assert!(details.is_open().unwrap());
    app.press(Key::Space);
    let page = app.document().document_element();
    assert_eq!(page.scroll_top().unwrap(), 0.0);
}

#[test]
fn a_cancelled_key_does_not_open_a_summary() {
    let mut app = app();
    let (details, summary, _) = details(&mut app, &[]);
    summary
        .on("keydown", |event| event.prevent_default())
        .unwrap();
    summary.focus().unwrap();
    app.press(Key::Enter);
    app.press(Key::Space);
    assert!(!details.is_open().unwrap());
}

// DOM Standard, "dispatch": a click has one activation target, the nearest
// element around it with an activation behavior.
#[test]
fn a_press_inside_a_summary_opens_it_unless_a_control_takes_it() {
    // An `input` has no size of its own without the browser look.
    const BOX: &str = "display: inline-block; width: 20px; height: 20px";
    let cases: [(&str, &[(&str, &str)], bool); 6] = [
        ("span", &[], true),
        ("h3", &[], true),
        ("a", &[], true),
        ("a", &[("href", "#x")], false),
        ("button", &[("type", "button")], false),
        ("input", &[("type", "checkbox"), ("style", BOX)], false),
    ];
    for (tag, attributes, opens) in cases {
        let mut app = app();
        let (details, summary, _) = details(&mut app, &[(tag, attributes)]);
        let inside = summary.first_child().unwrap().unwrap();
        app.click(&inside);
        assert_eq!(details.is_open().unwrap(), opens, "{tag} {attributes:?}");
    }
}

/// Only the first summary of its parent is one.
#[test]
fn a_second_summary_opens_nothing() {
    let mut app = app();
    let (details, _, _) = details(&mut app, &[]);
    let document = app.document().clone();
    details.set_open(true).unwrap();
    let second = child(&document, &details, "summary", &[]);
    second.set_text("second").unwrap();
    app.advance_frame(16.0);
    app.click(&second);
    assert!(details.is_open().unwrap());
}

// HTML Standard, "The details element": an insertion closes the element when
// its group has an open one, and "details name group" is about one tree.
#[test]
fn a_replacement_joins_the_group_of_its_tree() {
    let mut app = app();
    let (first, _, _) = details(&mut app, &[]);
    first.set_attribute("name", "group").unwrap();
    first.set_open(true).unwrap();
    let place = Element::create(app.document(), "div").unwrap();
    let body = app.document().body();
    body.append_child(&place).unwrap();
    let second = Element::create(app.document(), "details").unwrap();
    second.set_attribute("open", "").unwrap();
    second.set_attribute("name", "group").unwrap();
    // Outside the document it is in another tree.
    assert!(first.is_open().unwrap() && second.is_open().unwrap());
    body.replace_child(&second, &place.into()).unwrap();
    assert!(first.is_open().unwrap() && !second.is_open().unwrap());
    // An element that has left its group does not close another one, and it
    // counts again under a new name.
    first.set_attribute("name", "other").unwrap();
    second.set_open(true).unwrap();
    assert!(first.is_open().unwrap() && second.is_open().unwrap());
    first.set_attribute("name", "group").unwrap();
    assert!(!first.is_open().unwrap() && second.is_open().unwrap());
    second.remove().unwrap();
    first.set_open(true).unwrap();
    assert!(first.is_open().unwrap());
}

// HTML Standard, "The details element": every change of `open` queues
// `toggle`, and one element of a name group is open.
#[test]
fn expand_and_collapse_fire_toggle_and_close_the_rest_of_the_group() {
    let mut app = app();
    let (first, _, _) = details(&mut app, &[]);
    let (second, _, _) = details(&mut app, &[]);
    for element in [&first, &second] {
        element.set_attribute("name", "group").unwrap();
    }
    let logs = [&first, &second].map(|element| listen(element, &["toggle", "input", "change"]));
    let mut act = |element: &Element, action| {
        element.perform_accessibility_action(action).unwrap();
        app.advance_frame(16.0);
        let open = [&first, &second].map(|element| element.is_open().unwrap());
        (open, logs.each_ref().map(|log| log.take().len()))
    };
    use AccessibilityAction::{Collapse, Expand};
    assert_eq!(act(&first, Expand), ([true, false], [1, 0]));
    assert_eq!(act(&second, Expand), ([false, true], [1, 1]));
    assert_eq!(act(&second, Expand), ([false, true], [0, 0]));
    assert_eq!(act(&second, Collapse), ([false, false], [0, 1]));
}
