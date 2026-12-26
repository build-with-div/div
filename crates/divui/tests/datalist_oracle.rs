//! A text field with a `list`: its picker indicator and the press on it
//! against pinned Windows Chromium 147
//! (`tests/fidelity/fixtures/datalist-v1/chromium-windows.json`, which
//! `tools/qualification/capture_datalist_oracle.py` records), and Div's own
//! suggestion list, which headless Chrome doesn't have.
#![cfg(feature = "testing")]

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::testing::TestApp;
use div::{Element, Key, LogicalSize, Modifiers, MouseButton, Point, StylePreset};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::rc::Rc;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/datalist-v1/chromium-windows.json");

fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap()
}

/// The capture's page: a field with a `list`, one without, and the list.
const OPTIONS: [(&str, Option<&str>, Option<&str>, &str, bool); 9] = [
    ("option", Some("apple"), None, "", false),
    ("option", Some("Apricot jam"), None, "", false),
    ("option", Some("pineapple"), Some("Pine"), "", false),
    ("option", Some("banana"), None, "Yellow", false),
    ("option", Some("grape"), Some("purple ape"), "", false),
    ("option", Some("apex"), None, "", true),
    ("option", None, None, "cherry text", false),
    ("option", Some(""), None, "empty", false),
    ("option", Some("apple"), None, "", false),
];

type Log = Rc<RefCell<Vec<Value>>>;

fn page() -> (TestApp, Element, Log) {
    let mut app = TestApp::new(LogicalSize::new(800.0, 600.0)).style_preset(StylePreset::BROWSER);
    let document = app.document().clone();
    let body = document.body();
    body.set_attribute("style", "margin: 0; font: 16px/20px sans-serif")
        .unwrap();
    let field = Element::create(&document, "input").unwrap();
    field.set_attribute("id", "field").unwrap();
    field.set_attribute("list", "fruit").unwrap();
    field.set_attribute("style", "width: 200px").unwrap();
    body.append_child(&field).unwrap();
    let plain = Element::create(&document, "input").unwrap();
    plain.set_attribute("id", "plain").unwrap();
    plain.set_attribute("style", "width: 200px").unwrap();
    body.append_child(&plain).unwrap();
    let list = Element::create(&document, "datalist").unwrap();
    list.set_attribute("id", "fruit").unwrap();
    for (tag, value, label, text, disabled) in OPTIONS {
        let option = Element::create(&document, tag).unwrap();
        if let Some(value) = value {
            option.set_attribute("value", value).unwrap();
        }
        if let Some(label) = label {
            option.set_attribute("label", label).unwrap();
        }
        if disabled {
            option.set_attribute("disabled", "").unwrap();
        }
        if !text.is_empty() {
            option.set_text(text).unwrap();
        }
        list.append_child(&option).unwrap();
    }
    body.append_child(&list).unwrap();
    let log: Log = Rc::default();
    for kind in [
        "pointerdown",
        "mousedown",
        "mouseup",
        "click",
        "focus",
        "blur",
        "keydown",
        "beforeinput",
        "input",
        "change",
    ] {
        let log = log.clone();
        document
            .on_capture(kind, move |event| {
                let target = event
                    .target()
                    .and_then(|target| target.get_attribute("id").unwrap())
                    .unwrap_or_default();
                let mut entry = vec![json!(kind), json!(target)];
                if let Some(info) = event.input_info() {
                    entry.push(json!(info.input_type().as_str()));
                }
                log.borrow_mut().push(json!(entry));
            })
            .unwrap();
    }
    app.pointer_move(Point::new(700.0, 500.0), Modifiers::NONE);
    app.advance_frame(16.0);
    app.advance_frame(16.0);
    log.borrow_mut().clear();
    (app, field, log)
}

fn take(log: &Log) -> Value {
    json!(std::mem::take(&mut *log.borrow_mut()))
}

fn press(app: &mut TestApp, x: f64, y: f64) {
    let at = Point::new(x, y);
    app.pointer_move(at, Modifiers::NONE);
    app.pointer_down(at, MouseButton::Main, Modifiers::NONE);
    app.pointer_up(at, MouseButton::Main, Modifiers::NONE);
    app.advance_frame(16.0);
}

fn type_keys(app: &mut TestApp, text: &str) {
    app.type_text(text);
    app.advance_frame(16.0);
}

fn value(field: &Element) -> String {
    field.control_value().unwrap().unwrap_or_default()
}

fn base64(text: &str) -> Vec<u8> {
    let digit = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        _ => 63,
    };
    let digits: Vec<u8> = text.bytes().filter(|c| *c != b'=').map(digit).collect();
    digits
        .chunks(4)
        .flat_map(|chunk| {
            let bits = chunk.iter().enumerate().fold(0u32, |bits, (at, digit)| {
                bits | u32::from(*digit) << (18 - 6 * at)
            });
            let bytes = [(bits >> 16) as u8, (bits >> 8) as u8, bits as u8];
            bytes[..chunk.len() - 1].to_vec()
        })
        .collect()
}

/// The pixels of a PNG as grey levels, rows of columns.
fn grey(bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut data).unwrap();
    let samples = info.color_type.samples();
    data[..info.buffer_size()]
        .chunks_exact(info.width as usize * samples)
        .map(|row| row.chunks_exact(samples).map(|pixel| pixel[0]).collect())
        .collect()
}

/// Where the field's end is darker than half, as rows of `#` and `.`: the
/// indicator's shape, without the field's border.
fn shape(rows: &[Vec<u8>]) -> Vec<String> {
    rows[2..rows.len() - 2]
        .iter()
        .map(|row| {
            row[180..204]
                .iter()
                .map(|level| if *level < 128 { '#' } else { '.' })
                .collect()
        })
        .collect()
}

fn div_shape(app: &TestApp) -> Vec<String> {
    let bitmap = app.document().render_to_bitmap().unwrap();
    let rows: Vec<Vec<u8>> = (0..21)
        .map(|y| {
            (0..208)
                .map(|x| bitmap.pixels()[y * bitmap.stride() + x * 4])
                .collect()
        })
        .collect();
    shape(&rows)
}

#[test]
fn the_indicator_shows_while_the_field_is_hovered_or_focused() {
    let chrome = &oracle()["results"]["indicator"];
    assert_eq!(chrome["box"], json!([0, 0, 208, 21]));
    let chrome_shape = |name: &str| shape(&grey(&base64(chrome[name].as_str().unwrap())));
    let (mut app, field, _) = page();
    let rect = field.bounding_rect().unwrap().unwrap();
    assert_eq!((rect.width, rect.height), (208.0, 21.0));
    assert_eq!(div_shape(&app), chrome_shape("unfocused"), "unfocused");
    app.pointer_move(Point::new(20.0, 10.0), Modifiers::NONE);
    app.advance_frame(16.0);
    assert_eq!(div_shape(&app), chrome_shape("hovered"), "hovered");
    app.pointer_move(Point::new(700.0, 500.0), Modifiers::NONE);
    field.focus().unwrap();
    app.advance_frame(16.0);
    assert_eq!(div_shape(&app), chrome_shape("focused"), "focused");
}

#[test]
fn a_press_on_the_indicator_focuses_the_field_and_opens_every_suggestion() {
    let chrome = &oracle()["results"]["indicator_press"];
    let (mut app, field, log) = page();
    press(&mut app, 200.0, 10.5);
    let events: Vec<Value> = chrome["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| json!([entry[0], entry[1]]))
        .collect();
    assert_eq!(take(&log), json!(events));
    assert!(app.document().has_open_popup());
    // Every suggestion, in order: the last one is `cherry text`.
    app.press(Key::ArrowUp);
    app.press(Key::Enter);
    app.advance_frame(16.0);
    assert_eq!(value(&field), "cherry text");
    assert!(!app.document().has_open_popup());
    // A second press on the indicator of an open list closes it.
    press(&mut app, 200.0, 10.5);
    assert!(app.document().has_open_popup());
    press(&mut app, 200.0, 10.5);
    assert!(!app.document().has_open_popup());
}

#[test]
fn typing_filters_the_suggestions_and_the_keys_pick_one() {
    let (mut app, field, log) = page();
    field.focus().unwrap();
    app.advance_frame(16.0);
    type_keys(&mut app, "ap");
    assert!(app.document().has_open_popup());
    // apple, Apricot jam, pineapple and grape (by its label "purple ape").
    let picked = |presses: usize| {
        let (mut app, field, _) = page();
        field.focus().unwrap();
        type_keys(&mut app, "ap");
        for _ in 0..presses {
            app.press(Key::ArrowDown);
        }
        app.press(Key::Enter);
        app.advance_frame(16.0);
        value(&field)
    };
    assert_eq!(
        (1..=5).map(picked).collect::<Vec<_>>(),
        ["apple", "Apricot jam", "pineapple", "grape", "grape"]
    );
    // The page sees the typing but not the keys the list takes.
    log.borrow_mut().clear();
    app.press(Key::ArrowDown);
    app.press(Key::Enter);
    app.advance_frame(16.0);
    assert_eq!(
        take(&log),
        json!([
            ["beforeinput", "field", "insertReplacementText"],
            ["input", "field", "insertReplacementText"],
        ])
    );
    assert_eq!(value(&field), "apple");
    assert!(!app.document().has_open_popup());
    // The change comes when the field is left.
    app.press(Key::Tab);
    assert_eq!(take(&log)[1], json!(["change", "field"]));
}

#[test]
fn escape_closes_the_list_and_the_keys_go_back_to_the_field() {
    let (mut app, field, log) = page();
    field.focus().unwrap();
    type_keys(&mut app, "ap");
    app.press(Key::Escape);
    assert!(!app.document().has_open_popup());
    assert_eq!(value(&field), "ap");
    log.borrow_mut().clear();
    // Enter goes to the page again; ArrowDown opens the list once more.
    app.press(Key::Enter);
    assert_eq!(take(&log)[0], json!(["keydown", "field"]));
    app.press(Key::ArrowDown);
    assert!(app.document().has_open_popup());
    // Nothing that matches closes it.
    type_keys(&mut app, "zzz");
    assert!(!app.document().has_open_popup());
    // Neither does a field emptied by Backspace show it.
    let (mut app, field, _) = page();
    field.focus().unwrap();
    type_keys(&mut app, "a");
    assert!(app.document().has_open_popup());
    app.press(Key::Backspace);
    app.advance_frame(16.0);
    assert!(!app.document().has_open_popup());
}

#[test]
fn the_pointer_picks_a_suggestion() {
    let (mut app, field, _) = page();
    field.focus().unwrap();
    type_keys(&mut app, "pine");
    assert!(app.document().has_open_popup());
    // The list is below the field: its first row.
    press(&mut app, 20.0, 21.0 + 10.0);
    assert_eq!(value(&field), "pineapple");
    assert!(!app.document().has_open_popup());
    // A press elsewhere closes it without a pick.
    type_keys(&mut app, "x");
    let (mut app, field, _) = page();
    field.focus().unwrap();
    type_keys(&mut app, "pine");
    press(&mut app, 600.0, 400.0);
    assert!(!app.document().has_open_popup());
    assert_eq!(value(&field), "pine");
}

#[test]
fn a_field_without_a_usable_list_offers_nothing() {
    for (name, value) in [("list", "nothing"), ("readonly", ""), ("type", "number")] {
        let (mut app, field, _) = page();
        field.set_attribute(name, value).unwrap();
        field.focus().unwrap();
        app.advance_frame(16.0);
        app.press(Key::ArrowDown);
        assert!(!app.document().has_open_popup(), "{name}={value}");
    }
}
