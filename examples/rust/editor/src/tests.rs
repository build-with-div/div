use super::*;
use crate::buffer::{Buffer, Position};
use div::testing::TestApp;
use div::{Modifiers, Point};
use serde_json::Value;
use std::time::Instant;

mod focus_scroll;

const UNDO: &str = include_str!("../../../../tests/fidelity/fixtures/editor-v1/undo-linux.json");

fn start(text: &str) -> (TestApp, Session) {
    let session = Session::new(text);
    let shared = session.clone();
    let mut app =
        TestApp::new(LogicalSize::new(800.0, 440.0)).mount(move || application_view(shared));
    app.advance_frames(2, 16.0);
    session.editor.focus().unwrap();
    (app, session)
}

fn text(session: &Session) -> String {
    session.editor.snapshot("\n").0
}

fn at(line: usize, column: usize) -> Position {
    Position::new(line, column)
}

/// The place of an offset in UTF-16 units, as the capture counts them.
fn place(text: &str, units: usize) -> Position {
    let mut seen = 0;
    let bytes = text
        .char_indices()
        .find(|(_, character)| {
            let here = seen >= units;
            seen += character.len_utf16();
            here
        })
        .map_or(text.len(), |(at, _)| at);
    Position::default().after(&text[..bytes])
}

fn asking(app: &TestApp) -> bool {
    let open = app.by_id("unsaved").get_attribute("open").unwrap();
    open.is_some()
}

/// The boxes of a class behind the text.
fn marks(app: &TestApp, class: &str) -> Vec<Element> {
    let nodes = app.by_id("marks").child_nodes().unwrap();
    let elements = nodes.iter().filter_map(Node::as_element);
    elements
        .filter(|it| it.has_class(class).unwrap())
        .cloned()
        .collect()
}

/// Where a line's character is in the window.
fn point(app: &TestApp, line: &str, column: usize) -> Point {
    let element = app.by_text(line);
    let node = element.first_child_node().unwrap().unwrap();
    let rects = node.as_text().unwrap().range_client_rects(column..column);
    let rect = rects.unwrap()[0];
    Point::new(
        f64::from(rect.x) + 0.5,
        f64::from(rect.y + rect.height / 2.0),
    )
}

#[test]
fn undo_and_redo_take_the_steps_chrome_takes() {
    // A program sets the value or the range in these, which no user does.
    let program = ["value-set", "same-value-set", "range-text"];
    // Chrome 147 splits a text area's typing one character after a new line;
    // the editor keeps it together.
    let differs = ["enter"];
    let capture: Value = serde_json::from_str(UNDO).unwrap();
    let mut replayed = 0;
    for (name, scenario) in capture["scenarios"].as_object().unwrap() {
        if program.contains(&name.as_str()) {
            continue;
        }
        let start_text = scenario["value"].as_str().unwrap();
        let (mut app, session) = start(start_text);
        let document = app.document().clone();
        let end = Buffer::new(start_text).end();
        session.editor.select(end, end).unwrap();
        let records = scenario["records"].as_array().unwrap();
        let mut same = true;
        for (step, record) in scenario["steps"]
            .as_array()
            .unwrap()
            .iter()
            .zip(&records[1..])
        {
            let word = |index: usize| step[index].as_str().unwrap();
            match step.as_str().unwrap_or_else(|| word(0)) {
                "undo" => app.press_with(Modifiers::CTRL, Key::Z),
                // The capture sends Ctrl+Z with a redo command: with nothing to
                // redo, Chrome takes the key for the undo it is.
                "redo" if !session.editor.status.get_untracked().can_redo => {
                    app.press_with(Modifiers::CTRL, Key::Z);
                }
                "redo" => app.press_with(Modifiers::CTRL | Modifiers::SHIFT, Key::Z),
                "type" => app.type_text(word(1)),
                "insert" => document.dispatch_text_input(word(1)).unwrap(),
                "paste" => {
                    document.set_clipboard_text(word(1)).unwrap();
                    app.press_with(Modifiers::CTRL, Key::V);
                }
                "cut" => app.press_with(Modifiers::CTRL, Key::X),
                "compose" => {
                    if !app
                        .by_id("keys")
                        .control_value()
                        .unwrap()
                        .is_some_and(|it| !it.is_empty())
                    {
                        document.dispatch_composition_start().unwrap();
                    }
                    document.dispatch_composition_update(word(1)).unwrap();
                }
                "commit" => document.dispatch_composition_end(word(1)).unwrap(),
                "blur" => app.by_id("keys").blur().unwrap(),
                "focus" => app.by_id("keys").focus().unwrap(),
                "select" => {
                    let now = text(&session);
                    let ends = [1, 2].map(|it| place(&now, step[it].as_u64().unwrap() as usize));
                    let backward = step[3] == "backward";
                    let (anchor, head) =
                        (ends[usize::from(backward)], ends[usize::from(!backward)]);
                    session.editor.select(anchor, head).unwrap();
                }
                "key" => match word(1) {
                    "Ctrl+Backspace" => app.press_with(Modifiers::CTRL, Key::Backspace),
                    "Backspace" => app.press(Key::Backspace),
                    "Delete" => app.press(Key::Delete),
                    "ArrowLeft" => app.press(Key::ArrowLeft),
                    "ArrowDown" => {
                        // The capture's caret goes to the end of a shorter
                        // line; it is there on both.
                        app.press(Key::ArrowDown);
                    }
                    "Enter" => app.press(Key::Enter),
                    key => panic!("no key {key}"),
                },
                kind => panic!("no step {kind}"),
            }
            let value = record[0].as_str().unwrap();
            let selection = session.editor.selection();
            let from = place(value, record[1].as_u64().unwrap() as usize);
            let to = place(value, record[2].as_u64().unwrap() as usize);
            let found = (session.editor.peek(), selection.from(), selection.to());
            let expected = (value.to_owned(), from, to);
            if differs.contains(&name.as_str()) {
                same &= found == expected;
            } else {
                assert_eq!(found, expected, "{name}: {step}");
            }
            if from != to {
                let backward = selection.head < selection.anchor;
                assert_eq!(record[3] == "backward", backward, "{name}: {step}");
            }
        }
        assert_eq!(same, !differs.contains(&name.as_str()), "{name}");
        replayed += 1;
    }
    assert_eq!(replayed, 24);
}

#[test]
fn the_pointer_selects_and_the_clipboard_takes_the_text() {
    let (mut app, session) = start("one two\nthree\n\nfour");
    let (from, to) = (point(&app, "one two", 4), point(&app, "four", 2));
    app.drag(from, to, 5);
    let selection = session.editor.selection();
    assert_eq!((selection.anchor, selection.head), (at(0, 4), at(3, 2)));
    app.press_with(Modifiers::CTRL, Key::C);
    assert_eq!(app.document().clipboard_text().unwrap(), "two\nthree\n\nfo");
    app.press_with(Modifiers::CTRL, Key::X);
    assert_eq!(text(&session), "one ur");
    app.press_with(Modifiers::CTRL, Key::V);
    app.press_with(Modifiers::CTRL, Key::V);
    assert_eq!(text(&session), "one two\nthree\n\nfotwo\nthree\n\nfour");

    let word = point(&app, "one two", 1);
    let down = |app: &mut TestApp| {
        app.pointer_down(word, div::MouseButton::Main, Modifiers::NONE);
        app.pointer_up(word, div::MouseButton::Main, Modifiers::NONE);
    };
    down(&mut app);
    assert_eq!(session.editor.selection().head, at(0, 1));
    down(&mut app);
    let selection = session.editor.selection();
    assert_eq!((selection.anchor, selection.head), (at(0, 0), at(0, 3)));
    down(&mut app);
    let selection = session.editor.selection();
    assert_eq!((selection.anchor, selection.head), (at(0, 0), at(1, 0)));

    // The selection is painted behind the text, and the caret at its end.
    let marks: Vec<Element> = marks(&app, "selected");
    let first = marks[0].bounding_rect().unwrap().unwrap();
    assert_eq!(f64::from(first.x), point(&app, "one two", 0).x - 0.5);
}

#[test]
fn a_text_of_a_hundred_thousand_lines_draws_only_what_is_in_view() {
    let long: Vec<String> = (0..100_000)
        .map(|it| format!("line {it} of the text"))
        .collect();
    let begun = Instant::now();
    let (mut app, session) = start(&long.join("\n"));
    println!("start: {:?}", begun.elapsed());
    assert!(session.editor.drawn_lines() < 45);

    app.press_with(Modifiers::CTRL, Key::End);
    app.advance_frame(16.0);
    assert!(app.find_text("line 99999 of the text").is_some());
    assert!(app.find_text("100000").is_some());
    let begun = Instant::now();
    for _ in 0..20 {
        app.type_text("x");
        app.advance_frame(16.0);
    }
    println!("20 keys with a frame each: {:?}", begun.elapsed());
    assert!(session.editor.drawn_lines() < 45);

    let begun = Instant::now();
    let middle = Point::new(400.0, 200.0);
    for _ in 0..20 {
        app.wheel(middle, Point::new(0.0, -400.0));
        app.advance_frames(12, 16.0);
    }
    println!("20 wheel turns, 12 frames each: {:?}", begun.elapsed());
    let top = app.by_id("scroller").scroll_top().unwrap();
    let line = (top / 20.0).ceil() as usize;
    assert!(top < 1_999_000.0, "{top}");
    assert!(app.find_text(&format!("line {line} of the text")).is_some());
    assert!(session.editor.drawn_lines() < 45);

    // Up and down keep the column, page keys move by the view.
    session.editor.select(at(50_000, 3), at(50_000, 3)).unwrap();
    app.press(Key::PageDown);
    app.press(Key::ArrowUp);
    let head = session.editor.selection().head;
    assert_eq!(head.column, 3);
    assert!((50_010..50_030).contains(&head.line), "{head:?}");
}

#[test]
fn vertical_moves_aim_at_the_column_they_began_in() {
    let (mut app, session) = start("a long line\nab\n\nanother line");
    session.editor.select(at(0, 7), at(0, 7)).unwrap();
    let mut heads = Vec::new();
    for _ in 0..4 {
        app.press(Key::ArrowDown);
        heads.push(session.editor.selection().head);
    }
    assert_eq!(heads, [at(1, 2), at(2, 0), at(3, 7), at(3, 12)]);
}

#[test]
fn finding_goes_round_the_matches() {
    let (mut app, session) = start("Red green\nred\nblue RED");
    app.press_with(Modifiers::CTRL, Key::F);
    app.type_text("red");
    assert_eq!(app.by_id("find-count").text_content().unwrap(), "1 of 3");
    app.press(Key::Enter);
    assert_eq!(session.editor.selection().from(), at(1, 0));
    app.press(Key::Function(3));
    assert_eq!(session.editor.selection().from(), at(2, 5));
    app.click(&app.by_id("next"));
    assert_eq!(session.editor.selection().from(), at(0, 0));
    app.click(&app.by_id("previous"));
    assert_eq!(app.by_id("find-count").text_content().unwrap(), "3 of 3");
    assert_eq!(marks(&app, "found").len(), 3);
    app.by_id("find-text").focus().unwrap();
    app.press(Key::Escape);
    assert!(app.by_id("keys").has_focus().unwrap());
    app.type_text("!");
    assert_eq!(text(&session), "Red green\nred\nblue !");
}

#[test]
fn a_file_is_opened_edited_and_saved_with_its_line_breaks() {
    let path = std::env::temp_dir().join(format!("div-editor-{}.txt", std::process::id()));
    std::fs::write(&path, "\u{feff}one\r\ntwo\r\n").unwrap();
    let (mut app, session) = start("");
    session.files.open_path(path.clone());
    app.run_until_idle();
    assert_eq!(text(&session), "one\ntwo\n");
    assert!(!session.editor.status.get_untracked().modified);

    app.press(Key::End);
    app.press(Key::Enter);
    app.type_text("half");
    assert!(session.editor.status.get_untracked().modified);
    app.press_with(Modifiers::CTRL, Key::S);
    app.run_until_idle();
    let saved = std::fs::read(&path).unwrap();
    assert_eq!(saved, "\u{feff}one\r\nhalf\r\ntwo\r\n".as_bytes());
    assert!(!session.editor.status.get_untracked().modified);

    // Undoing past the save changes the text, and redoing it goes back.
    app.press_with(Modifiers::CTRL, Key::Z);
    assert!(session.editor.status.get_untracked().modified);
    app.press_with(Modifiers::CTRL, Key::Y);
    assert!(!session.editor.status.get_untracked().modified);

    // Leaving with changes asks first; "Save" writes them and goes on.
    app.type_text("!");
    app.press_with(Modifiers::CTRL, Key::N);
    let message = app.by_id("message").text_content().unwrap();
    assert!(asking(&app), "{message}");
    app.click(&app.by_id("cancel"));
    assert!(!asking(&app));
    assert_eq!(text(&session), "one\nhalf!\ntwo\n");
    app.press_with(Modifiers::CTRL, Key::N);
    app.click(&app.by_id("save"));
    app.run_until_idle();
    assert_eq!(text(&session), "");
    let saved = std::fs::read_to_string(&path).unwrap();
    assert_eq!(saved, "\u{feff}one\r\nhalf!\r\ntwo\r\n");

    std::fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
    session.files.open_path(path.clone());
    app.run_until_idle();
    let message = app.by_id("message").text_content().unwrap();
    assert!(message.contains("not UTF-8"), "{message}");
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn keys_type_the_characters_they_name() {
    let (mut app, session) = start("");
    app.type_text("  a");
    app.press(Key::Enter);
    app.type_text("b");
    app.press(Key::Tab);
    assert_eq!(text(&session), "  a\n  b    ");
    app.press_with(Modifiers::CTRL, Key::A);
    app.press(Key::Tab);
    assert_eq!(text(&session), "      a\n      b    ");
    app.press_with(Modifiers::SHIFT, Key::Tab);
    assert_eq!(text(&session), "  a\n  b    ");
    assert!(app.take_reported_errors().is_empty());
}
