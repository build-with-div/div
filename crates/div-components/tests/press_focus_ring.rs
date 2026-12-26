//! Which element has the focus, and whether it matches `:focus-visible`,
//! through mouse use of the slider, the select, the menu and the popover,
//! against pinned Chromium 147 (`tests/fidelity/fixtures/press-focus-v1`,
//! written by `tools/qualification/capture_press_focus_oracle.py`). The
//! captured page is our own: plain elements that focus what the components
//! focus, on the same events, and an `<input type="range">` for the slider.

#[path = "../../divui/tests/support/recorded_fonts.rs"]
mod recorded_fonts;

use div::prelude::*;
use div::{KeyEventType, Modifiers, MouseButton, MouseEventType};
use div_components::primitives::{Key, PopoverState, SliderOptions, SliderState};
use div_components::*;
use serde_json::{json, Value};

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/press-focus-v1/chromium-linux.json");

div::stylesheet!(seen {
    :focus-visible { flex-shrink: 7 !important }
});

/// The page of one part of the record, after a button to start from.
fn page(part: &str) -> Document {
    let document = Document::new(800, 600).unwrap();
    document.set_style_preset(PRESET).unwrap();
    document.adopt_stylesheet(&seen::SHEET).unwrap();
    with_document(&document, || {
        let shown = match part {
            "slider" => {
                let state = SliderState::new(SliderOptions {
                    default_value: vec![0.0],
                    ..SliderOptions::default()
                });
                view! { <Slider state={state} labels={vec!["Volume".to_owned()]} /> }
            }
            "select" => view! {
                <Select state={primitives::SelectState::new(Default::default())}>
                    <SelectTrigger><SelectValue placeholder={"Pick"} /></SelectTrigger>
                    <SelectContent position={SelectPosition::Popper}>
                        <SelectItem value={"one"}>"one"</SelectItem>
                        <SelectItem value={"two"}>"two"</SelectItem>
                    </SelectContent>
                </Select>
            },
            "menu" => view! {
                <DropdownMenu>
                    <DropdownMenuTrigger>"Open"</DropdownMenuTrigger>
                    <DropdownMenuContent>
                        <DropdownMenuItem>"one"</DropdownMenuItem>
                        <DropdownMenuItem>"two"</DropdownMenuItem>
                    </DropdownMenuContent>
                </DropdownMenu>
            },
            _ => {
                let state = PopoverState::new(Default::default());
                let close = state.clone();
                view! {
                    <Popover state={state}>
                        <PopoverTrigger>"Open"</PopoverTrigger>
                        <PopoverContent>
                            <button id="close" on:click={move |_: &Event| close.set_open(false)}>"Close"</button>
                        </PopoverContent>
                    </Popover>
                }
            }
        };
        let view = view! {
            <div>
                <button id="before" style="position: absolute; left: 20px; top: 0; width: 100px; height: 30px">"Before"</button>
                <div style="position: absolute; left: 20px; top: 80px; width: 200px">{shown}</div>
            </div>
        };
        mount_view(&document.body(), view);
    });
    settle(&document);
    document
}

/// Lets a frame run, and then every open and close animation end.
fn settle(document: &Document) {
    document.update_all().unwrap();
    let start = document.get_time().unwrap();
    for frame in [16.0, 400.0, 416.0, 432.0] {
        document.begin_frame(start + frame).unwrap();
    }
}

fn find(root: &Element, wanted: &str) -> Option<Element> {
    if name(root).as_deref() == Some(wanted) {
        return Some(root.clone());
    }
    let mut child = root.first_child().unwrap();
    while let Some(node) = child {
        if let Some(found) = find(&node, wanted) {
            return Some(found);
        }
        child = node.next_sibling().unwrap();
    }
    None
}

/// What the captured page calls `element`.
fn name(element: &Element) -> Option<String> {
    let attribute = |name: &str| element.get_attribute(name).unwrap();
    match attribute("role").as_deref() {
        Some("listbox" | "menu") => return Some("content".to_owned()),
        Some("option" | "menuitem") => return Some(element.text_content().unwrap()),
        _ => {}
    }
    Some(match attribute("data-slot").as_deref() {
        Some("slider-thumb") => "thumb".to_owned(),
        Some("slider") => "track".to_owned(),
        Some("select-trigger" | "dropdown-menu-trigger") => "trigger".to_owned(),
        Some("popover-trigger") => "popover-trigger".to_owned(),
        _ => return attribute("id"),
    })
}

fn state(document: &Document) -> Value {
    settle(document);
    match document.focused_element().unwrap() {
        Some(focused) => json!([
            name(&focused),
            focused.computed_style().unwrap().flex_shrink == 7.0
        ]),
        None => json!([null, false]),
    }
}

/// The states through `steps`, as the capture records them.
fn replay(document: &Document, steps: &[Value]) -> Value {
    let mut records = Vec::new();
    for step in steps {
        let place = step[1].as_str().unwrap_or_default();
        let states: Vec<Value> = match step[0].as_str().unwrap() {
            // The captured page chooses its menu here.
            "menu" => vec![state(document)],
            "key" => {
                // Shift, which starts nothing.
                let (code, text, held) = match Key::from_text(place) {
                    Some(key) => (key.code(), key.text(), Modifiers::NONE),
                    None => (16, None, Modifiers::SHIFT),
                };
                [KeyEventType::Down, KeyEventType::Up]
                    .map(|kind| {
                        document
                            .dispatch_key_input(kind, code, text, None, held)
                            .unwrap();
                        state(document)
                    })
                    .into()
            }
            _ => {
                let (x, y) = match place {
                    "empty" => (600.0, 400.0),
                    _ => {
                        let element =
                            find(&document.body(), place).unwrap_or_else(|| panic!("no {place}"));
                        let rect = element.bounding_rect().unwrap().unwrap();
                        (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
                    }
                };
                [
                    MouseEventType::Move,
                    MouseEventType::Down,
                    MouseEventType::Up,
                ]
                .map(|kind| {
                    document
                        .dispatch_mouse_event(kind, x, y, MouseButton::Main, Modifiers::NONE)
                        .unwrap();
                    state(document)
                })
                .into()
            }
        };
        records.push(Value::from(states));
    }
    records.into()
}

fn scenarios() -> Vec<(String, Value)> {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let scenarios = oracle["scenarios"].as_object().unwrap();
    assert_eq!(scenarios.len(), 80);
    scenarios
        .iter()
        .map(|(name, scenario)| (name.clone(), scenario.clone()))
        .collect()
}

/// Every scenario under `prefix` on the component `part`, with `renamed`
/// places.
fn compare(prefix: &str, part: &str, renamed: impl Fn(&Value) -> Value) -> (usize, Vec<String>) {
    let mut wrong = Vec::new();
    let mut count = 0;
    for (name, scenario) in scenarios() {
        if !name.starts_with(prefix) {
            continue;
        }
        count += 1;
        let steps = renamed(&scenario["steps"]);
        let expected = renamed(&scenario["states"]);
        let document = page(part);
        let states = replay(&document, steps.as_array().unwrap());
        if states != expected {
            wrong.push(format!(
                "{name}\n  Div      {states}\n  Chromium {expected}"
            ));
        }
    }
    (count, wrong)
}

fn check(prefix: &str, part: &str, scenarios: usize, renamed: impl Fn(&Value) -> Value) {
    let (count, wrong) = compare(prefix, part, renamed);
    assert!(
        wrong.is_empty(),
        "{} of {count} differ:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    assert_eq!(count, scenarios);
}

fn with_names(value: &Value, names: &[(&str, &str)]) -> Value {
    let mut text = value.to_string();
    for (from, to) in names {
        text = text.replace(&format!("\"{from}\""), &format!("\"{to}\""));
    }
    serde_json::from_str(&text).unwrap()
}

/// No ring after a press, one from the first key on, wherever the press was.
#[test]
fn a_pressed_slider_shows_its_ring_when_a_range_input_does() {
    check("slider/thumb/", "slider", 5, Value::clone);
    check("range/", "slider", 5, |value| {
        with_names(value, &[("range", "thumb")])
    });
    // On the track: the steps' place alone, not the focused thumb.
    check("range/", "slider", 5, |value| {
        let click = json!(["click", "range"]).to_string();
        let track = json!(["click", "track"]).to_string();
        let steps = value.to_string().replace(&click, &track);
        with_names(
            &serde_json::from_str(&steps).unwrap(),
            &[("range", "thumb")],
        )
    });
}

#[test]
fn a_select_used_with_the_mouse_shows_the_rings_of_chromium() {
    check("select/", "select", 25, Value::clone);
}

#[test]
fn a_menu_used_with_the_mouse_shows_the_rings_of_chromium() {
    check("menu/", "menu", 15, Value::clone);
}

#[test]
fn a_popover_used_with_the_mouse_shows_the_rings_of_chromium() {
    check("popover/", "popover", 15, Value::clone);
}

/// The thumb focused by a script, as the slider did, shows a ring after a
/// first press where a range input doesn't: the comparison above notices.
#[test]
fn a_scripted_focus_would_differ() {
    let oracle = scenarios();
    let of = |name: &str| {
        let (_, scenario) = oracle.iter().find(|(own, _)| own == name).unwrap();
        with_names(
            &scenario["states"],
            &[("range", "thumb"), ("script-thumb", "thumb")],
        )
    };
    assert_eq!(of("slider/thumb/fresh"), of("range/fresh"));
    assert_ne!(of("script-slider/thumb/fresh"), of("range/fresh"));
}
