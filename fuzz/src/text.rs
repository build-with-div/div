//! Text fields and an editing host under random keys, input method events,
//! pointer input and calls from the app.

use crate::input::Input;
use div::{
    Document, EditCommand, Element, Key, KeyEventType, Modifiers, PointerInput, PointerInputKind,
    RangeSelectionMode, SelectionDirection, TextDirection, TextUnit,
};

const OPERATIONS: usize = 200;
/// A field whose text is as long as this takes no more: repeated pastes
/// would double it each time.
const LONGEST: usize = 512;

const KEYS: &[Key] = &[
    Key::Backspace,
    Key::Delete,
    Key::ArrowLeft,
    Key::ArrowRight,
    Key::ArrowUp,
    Key::ArrowDown,
    Key::Home,
    Key::End,
    Key::PageUp,
    Key::PageDown,
    Key::Enter,
    Key::Tab,
    Key::Space,
    Key::Escape,
    Key::Insert,
    Key::Char('a'),
    Key::Char('c'),
    Key::Char('v'),
    Key::Char('x'),
    Key::Char('z'),
    Key::Char('y'),
    Key::Char('b'),
    Key::Char('7'),
    Key::Char('-'),
    Key::Char('\u{e9}'),
    Key::Char('\u{1f600}'),
];

const TEXTS: &[&str] = &[
    "a",
    "word and word",
    "line\nline\r\n",
    "\u{5e9}\u{5dc}\u{5d5}\u{5dd} abc",
    "e\u{301}",
    "\u{1f469}\u{200d}\u{1f469}\u{200d}\u{1f467}",
    "\u{1f1e9}\u{1f1ea}\u{1f1ef}",
    "\u{ac00}\u{1100}\u{1161}\u{11a8}",
    "\u{304b}\u{306a}",
    "\u{200b}\u{ad}\u{a0}\t",
    "2024-02-29",
    "-1e3",
    "",
];

const MODIFIERS: &[Modifiers] = &[
    Modifiers::NONE,
    Modifiers::SHIFT,
    Modifiers::CTRL,
    Modifiers(Modifiers::CTRL.0 | Modifiers::SHIFT.0),
    Modifiers::ALT,
];

/// The fields of the page, in order.
const FIELDS: &[(&str, &[(&str, &str)])] = &[
    ("input", &[("value", "first value")]),
    ("textarea", &[("rows", "2"), ("cols", "8")]),
    ("div", &[("contenteditable", "")]),
    ("div", &[("contenteditable", "plaintext-only")]),
    ("input", &[("type", "password"), ("maxlength", "6")]),
    (
        "input",
        &[("type", "number"), ("min", "-5"), ("step", "0.5")],
    ),
    ("input", &[("type", "date")]),
    ("input", &[("type", "search"), ("dir", "rtl")]),
    ("input", &[("readonly", ""), ("value", "fixed")]),
];

fn check(field: &Element) {
    // The selection is in the text that shows: the value of a number field
    // is empty while its text is no number yet. A password shows bullets.
    let shown = match field.get_attribute("type") {
        Ok(Some(kind)) if kind == "password" => field.control_value(),
        _ => field.control_display_value(),
    };
    // Not every field is a control.
    let Ok(Some(value)) = shown else {
        return;
    };
    if let Ok(Some((anchor, focus))) = field.selection() {
        for end in [anchor, focus] {
            assert!(
                value.is_char_boundary(end),
                "the selection {anchor}..{focus} is not in {value:?}"
            );
        }
    }
}

fn text_length(field: &Element) -> usize {
    match field.control_value() {
        Ok(Some(value)) => value.len(),
        _ => field.text_content().map_or(0, |text| text.len()),
    }
}

fn step(document: &Document, fields: &[Element], input: &mut Input<'_>, time: &mut f64) {
    let field = &fields[input.index(fields.len())];
    let short = fields.iter().all(|field| text_length(field) < LONGEST);
    match input.byte() % 18 {
        0 | 1 => {
            let _ = field.focus();
        }
        2..=5 => {
            let (key, modifiers) = (input.pick(KEYS), input.pick(MODIFIERS));
            let grows = matches!(key, Key::Char(_) | Key::Space | Key::Enter | Key::Insert);
            if short || !grows {
                let _ = document.dispatch_key(KeyEventType::Down, key, modifiers, input.flag());
                let _ = document.dispatch_key(KeyEventType::Up, key, modifiers, false);
            }
        }
        6 if short => {
            let _ = document.dispatch_text_input(input.pick(TEXTS));
        }
        7 if short => {
            let text = input.text(12);
            let _ = document.dispatch_text_input(&text);
        }
        8 => {
            let _ = document.dispatch_composition_start();
        }
        9 if short => {
            let _ = document.dispatch_composition_update(input.pick(TEXTS));
        }
        10 if short => {
            let _ = document.dispatch_composition_end(input.pick(TEXTS));
        }
        11 => {
            let _ = document.dispatch_composition_cancel();
        }
        12 => {
            let length = text_length(field) + 2;
            let (start, end) = (input.index(length), input.index(length));
            let _ = match input.byte() % 3 {
                0 => field.set_selection(start, end),
                1 => field.set_selection_range(start, end, SelectionDirection::Backward),
                _ if short => field.replace_control_range(
                    input.pick(TEXTS),
                    start,
                    end,
                    input.pick(&[
                        RangeSelectionMode::Preserve,
                        RangeSelectionMode::Select,
                        RangeSelectionMode::Start,
                        RangeSelectionMode::End,
                    ]),
                ),
                _ => Ok(()),
            };
        }
        13 => {
            let direction = input.pick(&[TextDirection::Backward, TextDirection::Forward]);
            let unit = input.pick(&[
                TextUnit::Grapheme,
                TextUnit::Word,
                TextUnit::Line,
                TextUnit::Document,
            ]);
            let extend = input.flag();
            let _ = field.edit_text(input.pick(&[
                EditCommand::Move {
                    direction,
                    unit,
                    extend,
                },
                EditCommand::Delete { direction, unit },
                EditCommand::SelectAll,
                EditCommand::Undo,
                EditCommand::Redo,
            ]));
        }
        14 => {
            let _ = match input.byte() % 6 {
                0 => field.set_control_value(input.pick(TEXTS)),
                1 => field.set_text(input.pick(TEXTS)),
                2 => field.set_attribute(
                    "type",
                    input.pick(&["text", "number", "date", "time", "checkbox", "email"]),
                ),
                3 => field.set_attribute("maxlength", input.pick(&["0", "3", "x"])),
                4 => field.set_attribute("disabled", ""),
                _ => field.remove_attribute("disabled").map(drop),
            };
        }
        15 => {
            let (x, y) = (input.coordinate(), input.coordinate());
            for kind in input.pick(&[
                &[PointerInputKind::Down, PointerInputKind::Up][..],
                &[PointerInputKind::Down],
                &[PointerInputKind::Move],
                &[PointerInputKind::Up],
            ]) {
                let _ = document.dispatch_pointer_input(PointerInput::mouse(*kind, x, y));
            }
        }
        16 => {
            // Take a field out of the page, or put it back.
            if matches!(field.is_connected(), Ok(true)) {
                let _ = field.detach();
            } else {
                let _ = document.body().append_child(field);
            }
        }
        _ => {
            *time += 100.0;
            document.begin_frame(*time).unwrap();
        }
    }
}

pub fn text_editing(data: &[u8]) {
    let mut input = Input::new(data);
    let document = Document::new(200, 160).unwrap();
    let mut fields = Vec::new();
    for (name, attributes) in FIELDS {
        let field = Element::create(&document, name).unwrap();
        for (attribute, value) in *attributes {
            field.set_attribute(attribute, value).unwrap();
        }
        document.body().append_child(&field).unwrap();
        fields.push(field);
    }
    let bold = Element::create(&document, "b").unwrap();
    bold.append_text_node("bold").unwrap();
    fields[2].append_text_node("some ").unwrap();
    fields[2].append_child(&bold).unwrap();
    fields[2].append_text_node(" text").unwrap();

    // What an app's listeners do: refuse an edit, and change a value while
    // it is being edited.
    let options = input.byte();
    if options & 1 == 1 {
        let _ = document.on("beforeinput", |event| {
            let data = event.input_info().and_then(|info| info.data());
            if data.is_some_and(|data| data.contains('7')) {
                event.prevent_default();
            }
        });
    }
    if options & 2 == 2 {
        // Weak, since the document owns its listeners.
        let target = fields[0].downgrade();
        let _ = fields[0].on("input", move |_| {
            let target = target.upgrade().unwrap();
            if let Ok(Some(value)) = target.control_value() {
                let _ = target.set_control_value(&value.to_uppercase());
            }
        });
    }
    if options & 4 == 4 {
        let target = fields[1].downgrade();
        let _ = fields[1].on("compositionupdate", move |_| {
            let _ = target.upgrade().unwrap().detach();
        });
    }
    document.begin_frame(0.0).unwrap();
    let mut time = 0.0;
    for _ in 0..OPERATIONS {
        if input.is_empty() {
            break;
        }
        step(&document, &fields, &mut input, &mut time);
        for field in &fields {
            check(field);
        }
    }
    document.begin_frame(time + 16.0).unwrap();
    let _ = document.render_to_bitmap();
}
