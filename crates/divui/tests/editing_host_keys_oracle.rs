//! Replay the pinned Chromium 147 editing-host key recordings. Paths in the
//! fixture identify authored child nodes. Chrome expresses text offsets in
//! UTF-16; Div's selection API expresses them in UTF-8 bytes.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::prelude::*;
use div::{Key, KeyEventType, Modifiers, MouseButton, PointerInput, PointerInputKind, StylePreset};
use serde_json::{json, Value};
use std::{cell::RefCell, rc::Rc};

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/editing-host-keys-v1/chromium-linux.json");

/// Caret keys, joins of lines, Ctrl+A and selections that leave the host.
const MOVES: &str =
    include_str!("../../../tests/fidelity/fixtures/editing-host-keys-v1/moves-linux.json");

fn append(document: &Document, parent: &Element, spec: &Value) {
    if let Some(text) = spec.as_str() {
        parent.append_text_node(text).unwrap();
    } else {
        let name = spec[0].as_str().unwrap();
        let element = Element::create(document, name).unwrap();
        for (name, value) in spec[2].as_object().into_iter().flatten() {
            element
                .set_attribute(name, value.as_str().unwrap())
                .unwrap();
        }
        parent.append_child(&element).unwrap();
        for child in spec[1].as_array().unwrap() {
            append(document, &element, child);
        }
    }
}

fn markup(node: &Node, out: &mut String) {
    if let Some(text) = node.as_text() {
        for character in text.data().unwrap().chars() {
            match character {
                '\u{a0}' => out.push_str("&nbsp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '&' => out.push_str("&amp;"),
                _ => out.push(character),
            }
        }
    } else {
        let name = node.as_element().unwrap().local_name().unwrap().unwrap();
        out.push_str(&format!("<{name}>"));
        for child in node.child_nodes().unwrap() {
            markup(&child, out);
        }
        if !matches!(name.as_str(), "br" | "img" | "hr") {
            out.push_str(&format!("</{name}>"));
        }
    }
}

fn html(host: &Element) -> String {
    let mut html = String::new();
    for child in host.child_nodes().unwrap() {
        markup(&child, &mut html);
    }
    html
}

fn decode(host: &Element, path: &Value, offset: &Value) -> (Node, usize) {
    let mut node: Node = host.clone().into();
    for index in path.as_array().unwrap() {
        node = node.child_nodes().unwrap()[index.as_u64().unwrap() as usize].clone();
    }
    let utf16 = offset.as_u64().unwrap() as usize;
    let bytes = node.as_text().map_or(utf16, |text| {
        let data = text.data().unwrap();
        let index = data.char_indices().map(|(at, _)| at).chain([data.len()]);
        index
            .into_iter()
            .find(|&at| data[..at].encode_utf16().count() == utf16)
            .unwrap()
    });
    (node, bytes)
}

fn selection(document: &Document, host: &Element) -> Value {
    let root: Node = host.clone().into();
    let encode = |point: Option<div::SelectionPoint>| {
        let Some(point) = point else {
            return json!([null, 0]);
        };
        let offset = point.node.as_text().map_or(point.offset, |text| {
            text.data().unwrap()[..point.offset].encode_utf16().count()
        });
        let mut node = point.node;
        let mut path = Vec::new();
        while !node.is_same_node(&root).unwrap() {
            let Some(parent) = node.parent().unwrap() else {
                return json!([null, offset]);
            };
            let index = parent
                .child_nodes()
                .unwrap()
                .iter()
                .position(|child| node.is_same_node(child).unwrap())
                .unwrap();
            path.push(index);
            node = parent.into();
        }
        path.reverse();
        json!([path, offset])
    };
    let selection = document.selection();
    json!([
        encode(selection.anchor().unwrap()),
        encode(selection.focus().unwrap())
    ])
}

fn press(document: &Document, chord: &str) {
    let mut modifiers = Modifiers::NONE;
    let mut parts: Vec<_> = chord.split('+').collect();
    let key = match parts.pop().unwrap() {
        "Backspace" => Key::Backspace,
        "Delete" => Key::Delete,
        "Enter" => Key::Enter,
        "ArrowLeft" => Key::ArrowLeft,
        "ArrowRight" => Key::ArrowRight,
        "ArrowUp" => Key::ArrowUp,
        "ArrowDown" => Key::ArrowDown,
        "Home" => Key::Home,
        "End" => Key::End,
        "PageUp" => Key::PageUp,
        "PageDown" => Key::PageDown,
        " " => Key::Space,
        key => Key::Char(key.chars().next().unwrap()),
    };
    for modifier in parts {
        modifiers |= match modifier {
            "Control" => Modifiers::CTRL,
            "Shift" => Modifiers::SHIFT,
            _ => panic!("unknown modifier: {modifier}"),
        };
    }
    for kind in [KeyEventType::Down, KeyEventType::Up] {
        document.dispatch_key(kind, key, modifiers, false).unwrap();
    }
}

/// Drag with the primary button through points named as in the capture script.
fn drag(document: &Document, host: &Element, outside: &[Option<Element>; 2], names: &[Value]) {
    let points: Vec<(f32, f32)> = names
        .iter()
        .map(|name| {
            let own = host.bounding_rect().unwrap().unwrap();
            let (left, right) = (own.x + 1.0, own.x + own.width - 2.0);
            let (top, bottom) = (own.y + 5.0, own.y + own.height - 5.0);
            match name.as_str().unwrap() {
                "start" => (left, top),
                "end" => (right, bottom),
                "other" if names[0] == "start" => (right, bottom),
                "other" => (left, top),
                "margin" => (own.x - 4.0, bottom),
                "below" => (right, own.y + own.height + 150.0),
                "right" => (own.x + own.width + 4.0, top),
                "above" => (right, own.y - 4.0),
                "island-left" | "island-right" => {
                    let island = host.child_nodes().unwrap().remove(1);
                    let own = island.as_element().unwrap().bounding_rect().unwrap();
                    let own = own.unwrap();
                    let part = if name == "island-left" { 0.2 } else { 0.8 };
                    (own.x + own.width * part, own.y + own.height / 2.0)
                }
                name => {
                    let (end, far) = name
                        .strip_suffix("-far")
                        .map_or((name, false), |end| (end, true));
                    let element = outside[usize::from(end == "after")].as_ref();
                    let to = element.unwrap().bounding_rect().unwrap().unwrap();
                    let x = if (end == "before") != far {
                        to.x + 1.0
                    } else {
                        to.x + to.width - 2.0
                    };
                    (x, to.y + to.height / 2.0)
                }
            }
        })
        .collect();
    let send = |kind, (x, y): (f32, f32)| {
        let mut input = PointerInput::mouse(kind, x, y);
        if kind != PointerInputKind::Move {
            input = input.with_button(MouseButton::Main).with_click_count(1);
        }
        document.dispatch_pointer_input(input).unwrap();
    };
    send(PointerInputKind::Move, points[0]);
    send(PointerInputKind::Down, points[0]);
    for &point in &points[1..] {
        send(PointerInputKind::Move, point);
    }
    send(PointerInputKind::Up, points[points.len() - 1]);
}

#[test]
fn editing_host_keys_match_chromium() {
    replay(ORACLE, &[]);
}

/// The recorded cases in which Div still differs from Chrome. Each is a named
/// gap in `docs/progress/2026-12-26-editing-keys.md`.
const KNOWN_GAPS: &[&str] = &[
    "beside-blank-heading",
    "beside-two",
    "chip-break",
    "chip-cell",
    "chip-enter",
    "heading-enter",
    "in-break-blank-ArrowRight",
    "in-break-blank-Enter",
    "in-break-line-Enter",
    "inline-bold-after-backspace",
    "inline-bold-after-delete",
    "inline-bold-after-range",
    "inline-bold-after-whole",
    "inline-bold-between-end-backspace",
    "inline-bold-between-end-delete",
    "inline-bold-between-end-range",
    "inline-bold-out-more-whole",
    "inline-link-backspace",
    "inline-link-delete",
    "inline-link-range",
    "inline-moved-bold-span",
    "inline-moved-span-class",
    "inline-span-between-end-backspace",
    "inline-span-between-end-delete",
    "inline-span-between-end-range",
    "inline-span-mixed-whole",
    "inline-sub-around",
    "link-type-end",
    "paste-after-break",
    "paste-before-table",
    "picture-backspace",
    "picture-keys",
    "space-join",
    "space-join-left",
    "space-typed-join",
    "table-after-backspace",
    "table-after-word",
    "table-before-delete",
    "table-before-word-delete",
    "table-blank-div-before",
    "table-blank-p-before",
    "table-caption",
    "table-div-after-backspace",
    "table-keys",
    "table-p-after-backspace",
    "table-paste-end",
    "table-paste-middle",
    "table-paste-start",
    "table-text-after-backspace",
    "table-text-before-delete",
    "typed-lines",
];

#[test]
fn caret_keys_joined_lines_and_select_all_match_chromium() {
    replay(MOVES, KNOWN_GAPS);
}

/// Replay all cases. Exactly the ones in `gaps` differ from Chromium.
fn replay(oracle: &str, gaps: &[&str]) {
    let fixture: Value = serde_json::from_str(oracle).unwrap();
    let cases = fixture["cases"].as_object().unwrap();
    let mut failures = Vec::new();
    for (name, case) in cases {
        let replayed = std::panic::catch_unwind(|| replay_case(name, case));
        match replayed.unwrap_or_else(|_| Err(format!("{name} panics"))) {
            Err(failure) if !gaps.contains(&name.as_str()) => failures.push(failure),
            Ok(()) if gaps.contains(&name.as_str()) => {
                failures.push(format!("{name} matches now: take it off the list of gaps"));
            }
            _ => {}
        }
    }
    for gap in gaps {
        assert!(cases.contains_key(*gap), "no such case: {gap}");
    }
    let count = failures.len();
    assert!(
        failures.is_empty(),
        "{count} cases:\n{}",
        failures.join("\n")
    );
}

/// Numbers that look random and are the same in every run.
struct Numbers(u64);

impl Numbers {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % limit
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())]
    }
}

/// Content for a host: blocks in inline elements, tables, lists, white space
/// between blocks, breaks, images and noneditable elements.
fn random_content(numbers: &mut Numbers, depth: usize) -> Value {
    let count = 1 + numbers.below(3);
    let nodes: Vec<Value> = (0..count)
        .map(|_| {
            let inside = |numbers: &mut Numbers| match depth {
                0 => json!([numbers.pick(&["ab", "c", "d e", " f "])]),
                _ => random_content(numbers, depth - 1),
            };
            match numbers.below(if depth == 0 { 6 } else { 16 }) {
                0..=2 => json!(numbers.pick(&["gh", "i", "j k", " l"])),
                3 => json!(numbers.pick(&["\n", " ", "m"])),
                4 => json!(["br", []]),
                5 => json!([
                    "span",
                    ["X"],
                    { "contenteditable": "false" }
                ]),
                6..=8 => json!([numbers.pick(&["p", "div", "h1"]), inside(numbers)]),
                9..=11 => {
                    json!([numbers.pick(&["span", "b", "a", "i"]), inside(numbers)])
                }
                12 => json!([numbers.pick(&["p", "div"]), [["br", []]]]),
                13 => {
                    let items: Vec<_> = (0..1 + numbers.below(3))
                        .map(|_| json!(["li", inside(numbers)]))
                        .collect();
                    json!(["ul", items])
                }
                _ => {
                    let columns = 1 + numbers.below(3);
                    let rows: Vec<_> = (0..1 + numbers.below(3))
                        .map(|_| {
                            let cells: Vec<_> = (0..columns)
                                .map(|_| match numbers.below(5) {
                                    0 => json!(["td", []]),
                                    1 => json!(["td", [["br", []]]]),
                                    _ => json!(["td", inside(numbers)]),
                                })
                                .collect();
                            json!(["tr", cells])
                        })
                        .collect();
                    json!(["table", [["tbody", rows]]])
                }
            }
        })
        .collect();
    json!(nodes)
}

fn random_point(numbers: &mut Numbers, host: &Element) -> (Node, usize) {
    let mut node: Node = host.clone().into();
    loop {
        if let Some(text) = node.as_text() {
            let data = text.data().unwrap();
            let places: Vec<_> = data.char_indices().map(|(at, _)| at).collect();
            let at = numbers.below(places.len() + 1);
            return (node, places.get(at).copied().unwrap_or(data.len()));
        }
        let children = node.child_nodes().unwrap();
        if children.is_empty() || numbers.below(8) == 0 {
            return (node, numbers.below(children.len() + 1));
        }
        node = children[numbers.below(children.len())].clone();
    }
}

/// No key ends in an error or loses content for good: undo brings the host
/// back as it was. And a key at a caret takes no table cell away.
/// `DIV_RANDOM_HOSTS` sets how many hosts to try.
#[test]
fn any_key_in_any_host_can_be_undone() {
    let hosts = std::env::var("DIV_RANDOM_HOSTS")
        .ok()
        .map_or(150, |count| count.parse().unwrap());
    let keys = [
        "Backspace",
        "Delete",
        "Control+Backspace",
        "Control+Delete",
        "x",
        " ",
        "Enter",
        "Shift+Enter",
        "ArrowLeft",
        "ArrowDown",
        "Shift+ArrowRight",
        "Shift+ArrowDown",
        "Control+x",
    ];
    let mut failures = Vec::new();
    for seed in 1..=hosts {
        let mut numbers = Numbers(u64::wrapping_mul(seed, 0x9E37_79B9_7F4A_7C15));
        let document = Document::new(800, 600).unwrap();
        document.set_style_preset(StylePreset::BROWSER).unwrap();
        let host = Element::create(&document, "div").unwrap();
        host.set_attribute("contenteditable", "true").unwrap();
        for child in random_content(&mut numbers, 3).as_array().unwrap() {
            append(&document, &host, child);
        }
        document.body().append_child(&host).unwrap();
        host.focus().unwrap();
        document.begin_frame(0.0).unwrap();
        let original = html(&host);
        for _ in 0..25 {
            if numbers.below(3) == 0 {
                let (a, i) = random_point(&mut numbers, &host);
                let (f, j) = if numbers.below(2) == 0 {
                    (a.clone(), i)
                } else {
                    random_point(&mut numbers, &host)
                };
                let selection = document.selection();
                selection.set_base_and_extent(a, i, f, j).unwrap();
            }
            let key = numbers.pick(&keys);
            let (before, at) = (html(&host), selection(&document, &host));
            let pressed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                press(&document, key);
            }));
            let after = html(&host);
            if pressed.is_err() {
                failures.push(format!("host {seed}: {key} at {at} fails in {before}"));
                break;
            }
            let cells = |html: &str| html.matches("<td>").count();
            if at[0] == at[1] && cells(&before) != cells(&after) {
                failures.push(format!("host {seed}: {key} at {at} took a cell: {before}"));
            }
        }
        for _ in 0..60 {
            press(&document, "Control+z");
        }
        if html(&host) != original {
            failures.push(format!(
                "host {seed}: undo gives {}, not {original}",
                html(&host)
            ));
        }
    }
    let count = failures.len();
    assert!(failures.is_empty(), "{count}:\n{}", failures.join("\n"));
}

/// Replay one case up to its first difference from Chromium.
fn replay_case(name: &str, case: &Value) -> Result<(), String> {
    let same = |what: &str, got: Value, expected: &Value| {
        if got == *expected {
            Ok(())
        } else {
            Err(format!("{what}\n  got      {got}\n  expected {expected}"))
        }
    };
    {
        let document = Document::new(800, 600).unwrap();
        document.set_style_preset(StylePreset::BROWSER).unwrap();
        let host = Element::create(&document, "div").unwrap();
        host.set_attribute("contenteditable", case["mode"].as_str().unwrap())
            .unwrap();
        for child in case["children"].as_array().unwrap() {
            append(&document, &host, child);
        }
        let options = &case["options"];
        for name in ["dir", "style"] {
            if let Some(value) = options[name].as_str() {
                host.set_attribute(name, value).unwrap();
            }
        }
        let body = document.body();
        let outside = |end: &str| {
            let spec = case["outside"].get(end)?;
            append(&document, &body, spec);
            body.child_nodes().unwrap().last()?.as_element().cloned()
        };
        let before = outside("before");
        body.append_child(&host).unwrap();
        let outside = [before, outside("after")];
        host.focus().unwrap();
        document.begin_frame(0.0).unwrap();
        let initial = &case["initial"]["selection"];
        // Chrome selects nothing in a host that begins with an element that
        // can't be edited.
        if !initial[0][0].is_null() {
            let (a, i) = decode(&host, &initial[0][0], &initial[0][1]);
            let (f, j) = decode(&host, &initial[1][0], &initial[1][1]);
            document
                .selection()
                .set_base_and_extent(a, i, f, j)
                .unwrap();
        }
        let events = Rc::new(RefCell::new(Vec::new()));
        let prevent: Rc<RefCell<Option<String>>> = Rc::default();
        let top = host.bounding_rect().unwrap().unwrap().y;
        let mut frame = 0.0;
        let more_events = options["events"].as_array().into_iter().flatten();
        for event_type in [
            "beforeinput",
            "input",
            "copy",
            "cut",
            "paste",
            "compositionstart",
            "compositionupdate",
            "compositionend",
        ]
        .into_iter()
        .chain(more_events.map(|name| name.as_str().unwrap()))
        {
            let (host, document, events, prevent) = (
                host.clone(),
                document.clone(),
                events.clone(),
                prevent.clone(),
            );
            let event_type = event_type.to_owned();
            host.clone().on(&event_type.clone(), move |event| {
                let input = event.input_info();
                if event_type == "beforeinput" && input.is_some_and(|i| prevent.borrow().as_deref() == Some(i.input_type().as_str())) {
                    event.prevent_default();
                }
                events.borrow_mut().push(json!({
                    "type": event_type, "inputType": input.map(|i| i.input_type().as_str()), "data": if event_type.starts_with("composition") { Some(event.key_text.as_str()) } else { input.and_then(|i| i.data()) },
                    "clipboard": event.data_transfer().map(|data| data.get_data("text/plain")), "composing": input.is_some_and(|i| i.is_composing()), "cancelable": event.cancelable(),
                    "prevented": event.default_prevented(), "html": html(&host),
                    "selection": selection(&document, &host),
                }));
            }).unwrap();
        }
        assert_eq!(
            html(&host),
            case["initial"]["html"].as_str().unwrap(),
            "{name} setup"
        );
        for (index, step) in case["steps"].as_array().unwrap().iter().enumerate() {
            let action = &step["action"];
            let action_type = action[0].as_str().unwrap();
            let key = if action_type == "key" {
                action[1].as_str().unwrap()
            } else {
                action_type
            };
            match action_type {
                "select" => {
                    let (a, i) = decode(&host, &action[1], &action[2]);
                    let (f, j) = if action[3].is_null() {
                        (a.clone(), i)
                    } else {
                        decode(&host, &action[3], &action[4])
                    };
                    document
                        .selection()
                        .set_base_and_extent(a, i, f, j)
                        .unwrap();
                }
                "outside" => {
                    let end = usize::from(action[1] == "after");
                    let text: Node = outside[end].as_ref().unwrap().clone().into();
                    let text = text.child_nodes().unwrap().remove(0);
                    let offset = action[2].as_u64().unwrap() as usize;
                    let selection = document.selection();
                    if action[3] == true {
                        let old = selection.anchor().unwrap().unwrap();
                        selection
                            .set_base_and_extent(text, offset, old.node, old.offset)
                            .unwrap();
                    } else {
                        selection.extend(text, offset).unwrap();
                    }
                }
                "drag" => drag(&document, &host, &outside, &action.as_array().unwrap()[1..]),
                "prevent" => *prevent.borrow_mut() = action[1].as_str().map(str::to_owned),
                "set-text" => {
                    let (node, _) = decode(&host, &action[1], &json!(0));
                    node.as_text()
                        .unwrap()
                        .set_data(action[2].as_str().unwrap())
                        .unwrap();
                }
                "clipboard" => document
                    .set_clipboard_text(action[1].as_str().unwrap())
                    .unwrap(),
                "compose" => {
                    if index == 0 || case["steps"][index - 1]["action"][0] != "compose" {
                        document.dispatch_composition_start().unwrap();
                    }
                    document
                        .dispatch_composition_update(action[1].as_str().unwrap())
                        .unwrap();
                }
                "commit" => document
                    .dispatch_composition_end(action[1].as_str().unwrap())
                    .unwrap(),
                "empty-composition" => document.dispatch_composition_end("").unwrap(),
                "key" => press(&document, key),
                _ => panic!("unexpected operation {action:?}"),
            }
            let label = format!("{name}, step {index}: {action}");
            let got = json!(std::mem::take(&mut *events.borrow_mut()));
            same(
                &format!("markup: {label}"),
                json!(html(&host)),
                &step["html"],
            )?;
            same(
                &format!("text: {label}"),
                json!(host.text_content().unwrap()),
                &step["text"],
            )?;
            same(
                &format!("selection: {label}"),
                selection(&document, &host),
                &step["selection"],
            )?;
            same(&format!("events: {label}"), got, &step["events"])?;
            // How far a page scrolls depends on the size of the window.
            if let Some(scroll) = step["scroll"].as_f64() {
                for _ in 0..60 {
                    frame += 1.0 / 60.0;
                    document.begin_frame(frame).unwrap();
                }
                let scrolled = host.bounding_rect().unwrap().unwrap().y != top;
                same(
                    &format!("scrolled: {label}"),
                    json!(scrolled),
                    &json!(scroll != 0.0),
                )?;
            }
        }
    }
    Ok(())
}

/// White space between blocks costs a key no more than its share: four times
/// the blocks take about four times the time, not sixteen times.
#[test]
fn a_key_is_linear_in_the_white_space_between_blocks() {
    let time = |blocks: usize, keys: &[&str]| {
        let attempt = || {
            let document = Document::new(800, 600).unwrap();
            document.set_style_preset(StylePreset::BROWSER).unwrap();
            let host = Element::create(&document, "div").unwrap();
            host.set_attribute("contenteditable", "true").unwrap();
            for _ in 0..blocks {
                append(&document, &host, &json!(["p", ["ab"]]));
                append(&document, &host, &json!("\n"));
            }
            document.body().append_child(&host).unwrap();
            host.focus().unwrap();
            document.begin_frame(0.0).unwrap();
            press(&document, "x");
            let (last, before) = keys.split_last().unwrap();
            for key in before {
                press(&document, key);
            }
            let start = std::time::Instant::now();
            press(&document, last);
            start.elapsed()
        };
        (0..3).map(|_| attempt()).min().unwrap()
    };
    for keys in [["x"].as_slice(), &["Control+a", "Delete"]] {
        let (some, more) = (time(500, keys), time(2000, keys));
        eprintln!("{keys:?}: 500 blocks {some:?}, 2000 blocks {more:?}");
        assert!(more < some * 10, "{keys:?}: {some:?}, then {more:?}");
    }
}

/// A host with one text node, focused and with no selection set.
fn focused_host(text: &str) -> (Document, Element) {
    let document = Document::new(800, 600).unwrap();
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    let host = Element::create(&document, "div").unwrap();
    host.set_attribute("contenteditable", "true").unwrap();
    host.append_text_node(text).unwrap();
    document.body().append_child(&host).unwrap();
    host.focus().unwrap();
    document.begin_frame(0.0).unwrap();
    (document, host)
}

/// Focus alone puts the caret at the start (every `initial` in the
/// recordings), and the first key moves on from there.
#[test]
fn a_caret_key_works_before_anything_was_selected() {
    let (document, host) = focused_host("hello");
    press(&document, "ArrowRight");
    assert_eq!(
        selection(&document, &host),
        json!([[[0], 1], [[0], 1]]),
        "ArrowRight after focus()"
    );
}

/// The end of a line that wraps and the start of the next one are one place in
/// the text (`caret-wrap`). End shows the caret on the line it was on.
#[test]
fn the_caret_at_the_end_of_a_wrapped_line_is_painted_on_that_line() {
    let (document, host) = focused_host("aaa bbb");
    let ahem = include_bytes!("../../div-text/fonts/Ahem.ttf").as_slice();
    document
        .register_font_face(
            std::sync::Arc::<[u8]>::from(ahem),
            div::FontFaceDescriptor::new("Ahem"),
        )
        .unwrap();
    document.body().set_attribute("style", "margin:0").unwrap();
    host.set_attribute(
        "style",
        "outline:none;width:80px;font:20px/32px Ahem;color:black;caret-color:red",
    )
    .unwrap();
    let caret = |key: &str| {
        press(&document, key);
        let bitmap = document.render_to_bitmap().unwrap();
        let red = bitmap
            .pixels()
            .chunks_exact(4)
            .position(|pixel| pixel == [255, 0, 0, 255]);
        let at = red.expect("a caret") as u32;
        (at % 800, at / 800 / 32)
    };
    assert_eq!(caret("Home"), (0, 0), "at the start");
    assert_eq!(caret("End"), (60, 0), "at the end of the first line");
    assert_eq!(caret("ArrowRight"), (20, 1), "in the second line");
    assert_eq!(caret("Home"), (0, 1), "at the start of the second line");
    // The line no longer wraps, and the caret is between the words.
    caret("Home");
    caret("ArrowUp");
    assert_eq!(caret("End"), (60, 0), "at the end of the first line again");
    host.set_style("width", "300px").unwrap();
    assert_eq!(caret("ArrowRight"), (100, 0), "after the first b");
    assert_eq!(caret("End"), (140, 0), "at the end of the only line");
}

/// `selectstart` can be canceled (Selection API, "user interactions"): then
/// the selection does not begin.
#[test]
fn a_refused_selectstart_keeps_the_caret_and_the_selection() {
    let (document, host) = focused_host("hello");
    press(&document, "End");
    let caret = selection(&document, &host);
    host.on("selectstart", |event| event.prevent_default())
        .unwrap();
    for key in ["Shift+ArrowLeft", "Shift+Home", "Control+a"] {
        press(&document, key);
        assert_eq!(selection(&document, &host), caret, "{key}");
    }
}

#[test]
fn native_composition_cancel_restores_the_original_range_and_tree() {
    let document = Document::new(800, 600).unwrap();
    let host = Element::create(&document, "div").unwrap();
    host.set_attribute("contenteditable", "true").unwrap();
    let first = Element::create(&document, "b").unwrap();
    let second = Element::create(&document, "i").unwrap();
    first.append_text_node("abc").unwrap();
    second.append_text_node("def").unwrap();
    host.append_child(&first).unwrap();
    host.append_child(&second).unwrap();
    document.body().append_child(&host).unwrap();
    host.focus().unwrap();
    document.begin_frame(0.0).unwrap();
    document
        .selection()
        .set_base_and_extent(
            first.child_nodes().unwrap().remove(0),
            1,
            second.child_nodes().unwrap().remove(0),
            3,
        )
        .unwrap();
    let original_html = html(&host);
    let original_selection = selection(&document, &host);
    document.dispatch_composition_start().unwrap();
    document.dispatch_composition_update("n").unwrap();
    document.dispatch_composition_update("に").unwrap();
    assert_ne!(html(&host), original_html);
    document.dispatch_composition_cancel().unwrap();
    assert_eq!(html(&host), original_html);
    assert_eq!(selection(&document, &host), original_selection);
    press(&document, "Control+z");
    assert_eq!(html(&host), original_html);
}

#[test]
#[cfg_attr(not(target_os = "linux"), ignore = "Linux Chromium raster oracle")]
fn editing_host_caret_pixels_match_chromium() {
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../tests/fidelity/fixtures/editing-host-keys-v1/carets-linux.json"
    ))
    .unwrap();
    let width = fixture["width"].as_u64().unwrap();
    let height = fixture["height"].as_u64().unwrap();
    let mut mismatches = Vec::new();
    let expected = |runs: &Value| -> Vec<[u8; 4]> {
        runs.as_array()
            .unwrap()
            .iter()
            .flat_map(|run| {
                let rgb = u32::from_str_radix(run[1].as_str().unwrap(), 16).unwrap();
                std::iter::repeat_n(
                    [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, 255],
                    run[0].as_u64().unwrap() as usize,
                )
            })
            .collect()
    };
    let caret_bounds = |pixels: &[u8]| {
        let mut bounds = [width, height, 0, 0];
        for (index, pixel) in pixels.chunks_exact(4).enumerate() {
            if pixel == [255, 0, 0, 255] {
                let (x, y) = (index as u64 % width, index as u64 / width);
                bounds = [
                    bounds[0].min(x),
                    bounds[1].min(y),
                    bounds[2].max(x + 1),
                    bounds[3].max(y + 1),
                ];
            }
        }
        bounds
    };
    for (name, case) in fixture["cases"].as_object().unwrap() {
        let document = Document::with_options(
            div::ViewportMetrics::from_logical_size(width as f64, height as f64, 1.0).unwrap(),
            div::EngineOptions {
                raster_configuration: div::RasterConfiguration::chromium_linux_lcd(),
            },
        )
        .unwrap();
        document.set_style_preset(StylePreset::BROWSER).unwrap();
        document
            .register_font_face(
                std::sync::Arc::<[u8]>::from(
                    include_bytes!("../../div-text/fonts/Ahem.ttf").as_slice(),
                ),
                div::FontFaceDescriptor::new("Ahem"),
            )
            .unwrap();
        document
            .body()
            .set_attribute("style", fixture["style"].as_str().unwrap())
            .unwrap();
        let host = Element::create(&document, "div").unwrap();
        host.set_attribute("style", fixture["host_style"].as_str().unwrap())
            .unwrap();
        host.set_attribute("contenteditable", case["mode"].as_str().unwrap())
            .unwrap();
        for child in case["children"].as_array().unwrap() {
            append(&document, &host, child);
        }
        document.body().append_child(&host).unwrap();
        host.focus().unwrap();
        let (node, offset) = decode(&host, &case["select"][0], &case["select"][1]);
        document
            .selection()
            .set_base_and_extent(node.clone(), offset, node, offset)
            .unwrap();
        if let Some(key) = case["key"].as_str() {
            press(&document, key);
        }
        assert_eq!(selection(&document, &host), case["selection"], "{name}");
        for phase in ["visible", "hidden"] {
            if phase == "hidden" {
                host.set_style("caret-color", "transparent").unwrap();
            }
            let bitmap = document.render_to_bitmap().unwrap();
            let pixels = bitmap.pixels();
            let expected = expected(&case[phase]);
            assert_eq!(pixels.len(), expected.len() * 4);
            let different = pixels
                .chunks_exact(4)
                .zip(expected)
                .filter(|(actual, expected)| *actual != expected)
                .count();
            let bounds = caret_bounds(pixels);
            eprintln!(
                "{name} {phase}: {different} different pixels, caret {bounds:?} (Chrome {})",
                case["caret"]
            );
            if different != 0 {
                mismatches.push((name, phase, different, bounds));
            }
        }
    }
    assert!(mismatches.is_empty(), "{mismatches:?}");
}
