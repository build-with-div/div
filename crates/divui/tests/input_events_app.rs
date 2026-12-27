//! Input through the native app's entry points (`PlatformApplication`), as the
//! desktop runtime delivers it: a burst of fast typing loses nothing, a dead
//! key composes with the key after it, files dropped from outside reach the
//! page, and `cursor: auto` shows the text cursor over selectable text.

#![cfg(any(
    all(feature = "windows", windows),
    all(feature = "linux", target_os = "linux")
))]

use std::cell::RefCell;
use std::rc::Rc;

use div::{App, Element, StylePreset};
use div_platform::{
    CursorIcon, KeyPhase, KeyboardInput, Modifiers, PlatformApplication, PlatformEvent,
};

fn key(app: &mut App, phase: KeyPhase, code: i32, key: &str, text: Option<&str>, repeat: bool) {
    app.key_input(KeyboardInput {
        phase,
        key_code: code,
        key_text: Some(key.to_owned()),
        text: text.map(str::to_owned),
        modifiers: Modifiers {
            shift: key.chars().next().is_some_and(char::is_uppercase),
            ..Modifiers::default()
        },
        repeat,
        physical: Default::default(),
    })
    .unwrap();
}

fn type_char(app: &mut App, character: char) {
    let text = character.to_string();
    let code = match character.to_ascii_uppercase() {
        upper @ ('A'..='Z' | '0'..='9') => upper as i32,
        ' ' => 32,
        _ => 0,
    };
    key(app, KeyPhase::Down, code, &text, Some(&text), false);
    key(app, KeyPhase::Up, code, &text, None, false);
}

fn field_app() -> (App, Element, Rc<RefCell<Vec<String>>>) {
    let mut app = App::builder().build().unwrap();
    let document = app.document().clone();
    let field = Element::create(&document, "input").unwrap();
    document.body().append_child(&field).unwrap();
    let log: Rc<RefCell<Vec<String>>> = Rc::default();
    for kind in ["keydown", "keypress", "beforeinput", "input", "keyup"] {
        let log = log.clone();
        field
            .on(kind, move |_| log.borrow_mut().push(kind.to_owned()))
            .unwrap();
    }
    field.focus().unwrap();
    app.render(0.0).unwrap();
    (app, field, log)
}

#[test]
fn fast_typing_loses_no_key_and_no_character() {
    let (mut app, field, log) = field_app();
    let sentence = "The quick brown fox jumps over the lazy dog 0123456789 ";
    let typed: String = sentence.repeat(12);
    // No frame between keys: everything arrives in one burst, as when the
    // event loop falls behind a fast typist.
    for character in typed.chars() {
        type_char(&mut app, character);
    }
    // Auto-repeat: held keys arrive as repeated keydowns with text.
    for _ in 0..40 {
        key(&mut app, KeyPhase::Down, 88, "x", Some("x"), true);
    }
    key(&mut app, KeyPhase::Up, 88, "x", None, false);
    app.render(16.0).unwrap();
    let expected = format!("{typed}{}", "x".repeat(40));
    assert_eq!(field.control_value().unwrap().unwrap(), expected);
    let count = |kind: &str| log.borrow().iter().filter(|entry| *entry == kind).count();
    let characters = expected.chars().count();
    assert_eq!(count("keydown"), characters);
    assert_eq!(count("keypress"), characters);
    assert_eq!(count("beforeinput"), characters);
    assert_eq!(count("input"), characters);
    assert_eq!(count("keyup"), typed.chars().count() + 1);
}

#[test]
fn typing_interleaved_with_frames_and_composition_keeps_order() {
    let (mut app, field, _) = field_app();
    let mut time = 0.0;
    for (index, character) in "abcdefghij".chars().enumerate() {
        type_char(&mut app, character);
        if index % 3 == 0 {
            time += 16.0;
            app.render(time).unwrap();
        }
    }
    app.event(PlatformEvent::CompositionStart).unwrap();
    app.event(PlatformEvent::CompositionUpdate("ni".into()))
        .unwrap();
    app.event(PlatformEvent::CompositionEnd("你".into()))
        .unwrap();
    for character in "klm".chars() {
        type_char(&mut app, character);
    }
    app.render(time + 16.0).unwrap();
    assert_eq!(field.control_value().unwrap().unwrap(), "abcdefghij你klm");
}

#[test]
fn a_dead_key_types_nothing_and_the_next_key_carries_the_composed_letter() {
    let (mut app, field, log) = field_app();
    let keys: Rc<RefCell<Vec<String>>> = Rc::default();
    {
        let keys = keys.clone();
        field
            .on("keydown", move |event| {
                keys.borrow_mut().push(event.key_text.clone())
            })
            .unwrap();
    }
    // A dead acute accent, then E: the system gives the second key "é".
    key(&mut app, KeyPhase::Down, 222, "Dead", None, false);
    key(&mut app, KeyPhase::Up, 222, "Dead", None, false);
    key(&mut app, KeyPhase::Down, 69, "é", Some("é"), false);
    key(&mut app, KeyPhase::Up, 69, "é", None, false);
    app.render(16.0).unwrap();
    assert_eq!(field.control_value().unwrap().unwrap(), "é");
    assert_eq!(*keys.borrow(), ["Dead", "é"]);
    assert_eq!(
        log.borrow()
            .iter()
            .filter(|entry| *entry == "input")
            .count(),
        1
    );
}

#[test]
fn files_dropped_from_outside_reach_the_page() {
    let mut app = App::builder().build().unwrap();
    let document = app.document().clone();
    let zone = Element::create(&document, "div").unwrap();
    zone.set_attribute("style", "width: 300px; height: 200px")
        .unwrap();
    document.body().append_child(&zone).unwrap();
    let log: Rc<RefCell<Vec<String>>> = Rc::default();
    for kind in ["dragenter", "dragover", "drop", "dragleave"] {
        let log = log.clone();
        zone.on(kind, move |event| {
            if kind == "dragover" {
                event.prevent_default();
                if log.borrow().last().is_some_and(|last| last == "dragover") {
                    return;
                }
            }
            let entry = match (kind, event.data_transfer()) {
                ("drop", Some(transfer)) => {
                    let names: Vec<String> = transfer
                        .files()
                        .iter()
                        .map(|file| file.name.clone())
                        .collect();
                    format!("drop {}", names.join(","))
                }
                _ => kind.to_owned(),
            };
            log.borrow_mut().push(entry);
        })
        .unwrap();
    }
    app.render(0.0).unwrap();
    let directory = std::env::temp_dir().join(format!("div-file-drop-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let first = directory.join("notes.txt");
    let second = directory.join("photo.png");
    std::fs::write(&first, b"hello").unwrap();
    std::fs::write(&second, b"png").unwrap();
    app.event(PlatformEvent::FileDragMoved { x: 40.0, y: 30.0 })
        .unwrap();
    app.event(PlatformEvent::HoveredFile(first.clone()))
        .unwrap();
    app.event(PlatformEvent::HoveredFile(second.clone()))
        .unwrap();
    app.event(PlatformEvent::FileDragMoved { x: 60.0, y: 40.0 })
        .unwrap();
    app.event(PlatformEvent::DroppedFile(first.clone()))
        .unwrap();
    app.event(PlatformEvent::DroppedFile(second.clone()))
        .unwrap();
    app.dispatch_pending_events().unwrap();
    assert_eq!(
        *log.borrow(),
        ["dragenter", "dragover", "drop notes.txt,photo.png"]
    );
    std::fs::remove_file(first).unwrap();
    std::fs::remove_file(second).unwrap();
    std::fs::remove_dir(directory).unwrap();
}

#[test]
fn auto_cursor_is_the_text_cursor_over_selectable_text_only() {
    // The browser's stylesheet gives links `cursor: pointer`.
    let mut app = App::builder()
        .style_preset(StylePreset::BROWSER)
        .build()
        .unwrap();
    let document = app.document().clone();
    document
        .body()
        .set_attribute("style", "margin: 0; font: 16px/20px sans-serif")
        .unwrap();
    let add = |tag: &str, style: &str, text: &str| {
        let element = Element::create(&document, tag).unwrap();
        element
            .set_attribute("style", &format!("display: block; height: 40px; {style}"))
            .unwrap();
        element.set_text(text).unwrap();
        document.body().append_child(&element).unwrap();
        element
    };
    let _ = add("p", "margin: 0", "Selectable");
    let _ = add("div", "user-select: none", "Not selectable");
    let _ = add("button", "", "Button");
    let link = add("a", "", "Link");
    link.set_attribute("href", "#x").unwrap();
    let _ = add("div", "cursor: help", "Help");
    app.render(0.0).unwrap();
    let mut at = |x, y| app.cursor_icon(x, y).unwrap();
    assert_eq!(at(10.0, 10.0), CursorIcon::Text, "on the text");
    assert_eq!(at(290.0, 10.0), CursorIcon::Default, "beside the text");
    assert_eq!(at(10.0, 30.0), CursorIcon::Default, "below the line");
    assert_eq!(at(10.0, 50.0), CursorIcon::Default, "user-select: none");
    assert_eq!(at(10.0, 90.0), CursorIcon::Default, "a button's label");
    assert_eq!(at(10.0, 130.0), CursorIcon::Pointer, "a link");
    assert_eq!(at(10.0, 170.0), CursorIcon::Help, "an authored cursor");
    assert_eq!(at(10.0, 500.0), CursorIcon::Default, "the empty page");
}
