//! Touch panning, `scroll-behavior`, the caret's reveal, hover after the
//! document changes and focus events of removed elements, against pinned
//! Chromium 147.
//!
//! `tools/qualification/capture_touch_and_caret_oracle.py` recorded what
//! Chrome-for-Testing 147.0.7727.50 does on Linux with CDP input
//! (`tests/fidelity/fixtures/touch-and-caret-v1`). Each file has one page and
//! its scenarios; this test builds the page, replays every step and compares
//! the events, every scroller's offset in device pixels, the hovered elements,
//! the focused element and the text controls' values. The steps in [`GAPS`]
//! differ for a named reason and must keep differing until the gap is closed.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::prelude::*;
use div::{FocusOptions, PointerInput, PointerInputKind, ScrollIntoViewOptions, ScrollToBehavior};
use serde_json::{Map, Value};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

macro_rules! fixture {
    ($name:literal) => {
        include_str!(concat!(
            "../../../tests/fidelity/fixtures/touch-and-caret-v1/",
            $name,
            ".json"
        ))
    };
}

/// Steps (scale or `None` for all, group, scenario, step) that differ from
/// Chromium, with the gap's name.
const GAPS: &[(Option<&str>, &str, &str, usize, &str)] = &[
    // One touch event moves both fingers there, so both `pointermove` events
    // come before the pan's cancels. Div's input is one finger at a time, as
    // the platform's is: the first finger's movement starts the pan.
    (None, "touch", "two_fingers", 2, "touch-frame (framework)"),
    // The pointer sets a range's value as if its thumb had no width.
    (
        None,
        "touch",
        "range_horizontal",
        1,
        "range-thumb-width (form controls)",
    ),
    (
        None,
        "touch",
        "range_horizontal",
        2,
        "range-thumb-width (form controls)",
    ),
    (
        None,
        "touch",
        "range_horizontal",
        3,
        "range-thumb-width (form controls)",
    ),
    // The scroller can go 0.5 device pixels further than its offset shows, so
    // Chromium pans it; Div's scroll range has whole device pixels.
    (
        Some("1.25"),
        "touch",
        "none_horizontal",
        2,
        "fractional-scroll-range (engine)",
    ),
    (
        Some("1.25"),
        "touch",
        "none_horizontal",
        3,
        "fractional-scroll-range (engine)",
    ),
    (
        Some("1.25"),
        "touch",
        "none_horizontal",
        4,
        "fractional-scroll-range (engine)",
    ),
    // In a control taller than the viewport, PageDown goes by what shows of
    // it, and then also scrolls the page to the control's left edge. Div goes
    // by the control's own height.
    (
        None,
        "caret",
        "page_down",
        3,
        "page-key-shown-height (framework)",
    ),
    (
        None,
        "caret",
        "page_down",
        4,
        "page-key-shown-height (framework)",
    ),
    // Chromium shows a moving finger 5 ms ahead of where it is, and leaves
    // the content there when the finger rests and lifts.
    (None, "flings", "hold_81", 1, "touch-prediction (framework)"),
    (None, "flings", "hold_90", 1, "touch-prediction (framework)"),
    (
        None,
        "flings",
        "hold_100",
        1,
        "touch-prediction (framework)",
    ),
];

const FRAME: f64 = 1000.0 / 60.0;

type Log = Rc<RefCell<Vec<String>>>;

struct Page {
    document: Document,
    elements: BTreeMap<String, Element>,
    /// Remove with [`Element::remove`], which destroys the element, and not
    /// with [`Element::detach`], which is DOM `remove()`.
    destroys: bool,
    initial: BTreeMap<String, String>,
    log: Log,
    now: Cell<f64>,
    /// The touch events' clock.
    clock: Cell<f64>,
    fingers: RefCell<BTreeMap<i64, (f32, f32)>>,
    marked: RefCell<Vec<(f64, f64)>>,
    scale: f64,
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap()
}

fn related(event: &Event, elements: &[(String, Element)]) -> String {
    event.related_target().map_or_else(
        || "null".into(),
        |element| name_of(&element, elements).unwrap_or_else(|| "?".into()),
    )
}

fn name_of(element: &Element, elements: &[(String, Element)]) -> Option<String> {
    elements
        .iter()
        .find(|(_, other)| other.is_same_node(element).unwrap_or(false))
        .map(|(name, _)| name.clone())
}

impl Page {
    fn new(group: &Value, scale: &str, destroys: bool) -> Self {
        let viewport = &group["viewports"][scale];
        let ratio = number(&viewport[2]);
        // The window's device pixels, which `innerWidth` rounds.
        let size = |index: usize| (number(&viewport[index]) * ratio).ceil() / ratio;
        let document = Document::new(800, 600).unwrap();
        document
            .set_viewport(ViewportMetrics::from_logical_size(size(0), size(1), ratio).unwrap())
            .unwrap();
        let mut elements = BTreeMap::from([
            ("html".to_owned(), document.document_element()),
            ("body".to_owned(), document.body()),
        ]);
        document.body().set_attribute("style", "margin:0").unwrap();
        let mut initial = BTreeMap::new();
        for spec in group["page"].as_array().unwrap() {
            let (name, parent, tag) = (text(&spec[0]), text(&spec[1]), text(&spec[2]));
            let element = Element::create(&document, tag).unwrap();
            element.set_attribute("style", text(&spec[3])).unwrap();
            for (key, value) in spec[4].as_object().unwrap() {
                element.set_attribute(key, text(value)).unwrap();
            }
            if let Some(content) = spec[5].as_str() {
                element.append_text_node(content).unwrap();
            }
            elements[parent].append_child(&element).unwrap();
            if matches!(tag, "input" | "textarea") {
                let value = element.control_value().unwrap().unwrap_or_default();
                initial.insert(name.to_owned(), value);
            }
            elements.insert(name.to_owned(), element);
        }
        let log: Log = Rc::default();
        let known: Rc<Vec<(String, Element)>> = Rc::new(
            elements
                .iter()
                .map(|(name, element)| (name.clone(), element.clone()))
                .collect(),
        );
        let listener = |name: &str| {
            let (log, known, name) = (log.clone(), known.clone(), name.to_owned());
            let document = document.clone();
            move |event: &Event| {
                if event.phase() != Some(EventPhase::Target) {
                    return;
                }
                let kind = event.event_type.clone();
                let mut entry = format!("{kind}:{name}");
                if matches!(&*kind, "focus" | "blur" | "focusin" | "focusout") {
                    let active = document
                        .focused_element()
                        .unwrap()
                        .and_then(|element| name_of(&element, &known))
                        .unwrap_or_else(|| "body".into());
                    let connected = known
                        .iter()
                        .find(|(other, _)| *other == name)
                        .is_some_and(|(_, element)| element.is_connected().unwrap_or(false));
                    entry += &format!(
                        " related={} active={active} connected={connected}",
                        related(event, &known)
                    );
                }
                log.borrow_mut().push(entry);
            }
        };
        for kind in group["events"].as_array().unwrap() {
            for (name, element) in known.iter() {
                element.on(text(kind), listener(name)).unwrap();
            }
            document.on(text(kind), listener("document")).unwrap();
        }
        let page = Self {
            document,
            elements,
            destroys,
            initial,
            log,
            now: Cell::new(0.0),
            clock: Cell::new(0.0),
            fingers: RefCell::default(),
            marked: RefCell::default(),
            scale: ratio,
        };
        page.frames(2);
        page.log.borrow_mut().clear();
        page
    }

    fn element(&self, name: &str) -> &Element {
        &self.elements[name]
    }

    fn remove(&self, name: &str) {
        if self.destroys {
            self.element(name).remove().unwrap();
        } else {
            self.element(name).detach().unwrap();
        }
    }

    fn frames(&self, count: usize) {
        for _ in 0..count {
            self.now.set(self.now.get() + FRAME);
            self.document.begin_frame(self.now.get()).unwrap();
        }
    }

    fn wait(&self, milliseconds: f64) {
        self.frames((milliseconds / FRAME).ceil() as usize);
    }

    fn pointer(&self, input: PointerInput) {
        self.document.dispatch_pointer_input(input).unwrap();
    }

    /// One CDP touch event: `points` are the fingers that stay or move.
    fn touch(&self, kind: &str, points: &[(i64, f32, f32)], after: f64) {
        self.clock.set(self.clock.get() + after);
        let time = self.clock.get();
        let input = |id: i64, kind, (x, y): (f32, f32)| {
            PointerInput::touch(PointerId(id as i32 + 1), kind, x, y).at_time(time)
        };
        let held = self.fingers.borrow().clone();
        match kind {
            "start" | "move" => {
                for &(id, x, y) in points {
                    let before = self.fingers.borrow_mut().insert(id, (x, y));
                    let kind = match before {
                        None => PointerInputKind::Down,
                        Some(at) if at != (x, y) => PointerInputKind::Move,
                        Some(_) => continue,
                    };
                    self.pointer(input(id, kind, (x, y)));
                }
            }
            "end" | "cancel" => {
                for (id, at) in held {
                    if points.iter().any(|point| point.0 == id) {
                        continue;
                    }
                    self.fingers.borrow_mut().remove(&id);
                    let kind = if kind == "end" {
                        PointerInputKind::Up
                    } else {
                        PointerInputKind::Cancel
                    };
                    self.pointer(input(id, kind, at));
                }
            }
            other => panic!("unknown touch {other}"),
        }
    }

    fn prevent(&self, kind: &str, act: impl Fn() + 'static, once: bool) {
        let done = Cell::new(false);
        self.document
            .document_element()
            .on_capture(kind, move |event| {
                if once && done.replace(true) {
                    return;
                }
                if !once {
                    event.prevent_default();
                }
                act();
            })
            .unwrap();
    }

    fn places(&self) -> Vec<(f64, f64)> {
        self.elements
            .values()
            .map(|element| {
                (
                    element.scroll_left().unwrap_or(0.0),
                    element.scroll_top().unwrap_or(0.0),
                )
            })
            .collect()
    }

    fn act(&self, action: &Value) {
        let rest = action.as_array().unwrap();
        let behavior = |value: Option<&Value>| match value.and_then(Value::as_str) {
            None | Some("auto") => ScrollToBehavior::Auto,
            Some("instant") => ScrollToBehavior::Instant,
            Some("smooth") => ScrollToBehavior::Smooth,
            Some(other) => panic!("unknown behavior {other}"),
        };
        let at = |index: usize| (number(&rest[index]) as f32, number(&rest[index + 1]) as f32);
        let element = |index: usize| self.element(text(&rest[index]));
        match text(&rest[0]) {
            "scrollTo" => {
                let target = match text(&rest[1]) {
                    "body" => self.document.document_element(),
                    name => self.element(name).clone(),
                };
                target
                    .scroll_to_with(number(&rest[2]), number(&rest[3]), behavior(rest.get(4)))
                    .unwrap();
            }
            "scrollBy" => element(1)
                .scroll_by(number(&rest[2]), number(&rest[3]))
                .unwrap(),
            "scrollTop" => element(1).scroll_to(0.0, number(&rest[2])).unwrap(),
            "scrollIntoView" => element(1)
                .scroll_into_view_with(ScrollIntoViewOptions::default(), behavior(rest.get(2)))
                .unwrap(),
            "style" => {
                let name = text(&rest[1]);
                self.element(name)
                    .set_style(text(&rest[2]), text(&rest[3]))
                    .unwrap();
            }
            "attribute" => element(1)
                .set_attribute(text(&rest[2]), text(&rest[3]))
                .unwrap(),
            "remove" => self.remove(text(&rest[1])),
            "clear" if self.destroys => element(1).remove_all_children().unwrap(),
            "clear" => {
                while let Some(child) = element(1).first_child().unwrap() {
                    child.detach().unwrap();
                }
            }
            "append" => element(2).append_child(element(1)).unwrap(),
            "replace" => {
                let parent = element(1).parent().unwrap().unwrap();
                parent.insert_before(element(2), element(1)).unwrap();
                self.remove(text(&rest[1]));
            }
            "text" => element(1).set_text(text(&rest[2])).unwrap(),
            "focus" => element(1)
                .focus_with(FocusOptions {
                    prevent_scroll: rest.len() == 2,
                    ..FocusOptions::default()
                })
                .unwrap(),
            "value" => element(1).set_control_value(text(&rest[2])).unwrap(),
            "select" => element(1)
                .set_selection_range(
                    number(&rest[2]) as usize,
                    number(&rest[3]) as usize,
                    SelectionDirection::Forward,
                )
                .unwrap(),
            "prevent" => self.prevent(text(&rest[1]), || {}, false),
            "capture" => {
                let captor = element(1).clone();
                element(1)
                    .on("pointerdown", move |event| {
                        let id = event.pointer_info().unwrap().pointer_id;
                        captor.set_pointer_capture(id).unwrap();
                    })
                    .unwrap();
            }
            "removeOn" => {
                let (target, destroys) = (element(2).clone(), self.destroys);
                let remove = move || {
                    if destroys {
                        target.remove().unwrap();
                    } else {
                        target.detach().unwrap();
                    }
                };
                self.prevent(text(&rest[1]), remove, true);
            }
            "focusOn" => {
                let target = element(2).clone();
                let focus = move || {
                    target
                        .focus_with(FocusOptions {
                            prevent_scroll: true,
                            ..FocusOptions::default()
                        })
                        .unwrap();
                };
                self.prevent(text(&rest[1]), focus, true);
            }
            "both" => rest[1..].iter().for_each(|action| self.act(action)),
            "mark" => *self.marked.borrow_mut() = self.places(),
            "moved" => {
                let still = *self.marked.borrow() == self.places();
                let word = if still { "still" } else { "moved" };
                self.log.borrow_mut().push(word.into());
            }
            "touch" => match text(&rest[1]) {
                kind @ ("end" | "cancel") => {
                    self.touch(kind, &[], if kind == "end" { 1000.0 } else { 100.0 });
                }
                kind => {
                    let (x, y) = at(2);
                    self.touch(kind, &[(1, x, y)], 100.0);
                }
            },
            "touches" => {
                let kind = text(&rest[1]);
                let points: Vec<_> = rest[2]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|point| {
                        (
                            point[0].as_i64().unwrap(),
                            number(&point[1]) as f32,
                            number(&point[2]) as f32,
                        )
                    })
                    .collect();
                self.touch(kind, &points, if kind == "end" { 1000.0 } else { 100.0 });
            }
            "tap" => {
                let (x, y) = at(1);
                self.touch("start", &[(1, x, y)], 100.0);
                self.touch("end", &[], 10.0);
            }
            "flick" => {
                let ((x, y), (vx, vy)) = (at(1), at(3));
                self.touch("start", &[(1, x, y)], 20.0);
                for index in 1..=6 {
                    let part = 0.01 * index as f32;
                    self.touch("move", &[(1, x + vx * part, y + vy * part)], 10.0);
                }
                self.touch("end", &[], rest.get(5).map_or(10.0, number));
            }
            "path" => {
                let (x, mut y) = at(1);
                self.touch("start", &[(1, x, y)], 20.0);
                for step in rest[3].as_array().unwrap() {
                    y -= number(step) as f32;
                    self.touch("move", &[(1, x, y)], 10.0);
                }
                self.touch("end", &[], 10.0);
            }
            "mouse" => {
                let (x, y) = at(2);
                let kind = match text(&rest[1]) {
                    "move" => PointerInputKind::Move,
                    "down" => PointerInputKind::Down,
                    "up" => PointerInputKind::Up,
                    other => panic!("unknown mouse input {other}"),
                };
                self.pointer(PointerInput::mouse(kind, x, y));
            }
            "wheel" => {
                let ((x, y), (dx, dy)) = (at(1), at(3));
                self.document
                    .dispatch_wheel_event(x, y, dx, dy, Modifiers::NONE)
                    .unwrap();
                self.wait(600.0);
            }
            "key" => self.key(text(&rest[1])),
            "compose" => {
                self.document.dispatch_composition_start().unwrap();
                self.document
                    .dispatch_composition_update(text(&rest[1]))
                    .unwrap();
            }
            "wait" => self.wait(number(&rest[1])),
            other => panic!("unknown action {other}"),
        }
    }

    fn key(&self, chord: &str) {
        let (held, name) = match chord.split_once('+') {
            Some((held, name)) => (held, name),
            None => ("", chord),
        };
        let modifiers = match held {
            "" => Modifiers::NONE,
            "Shift" => Modifiers::SHIFT,
            "Control" => Modifiers::CTRL,
            other => panic!("unknown modifier {other}"),
        };
        let key = match name {
            "ArrowUp" => Key::ArrowUp,
            "ArrowDown" => Key::ArrowDown,
            "ArrowLeft" => Key::ArrowLeft,
            "ArrowRight" => Key::ArrowRight,
            "PageUp" => Key::PageUp,
            "PageDown" => Key::PageDown,
            "Home" => Key::Home,
            "End" => Key::End,
            "Enter" => Key::Enter,
            "Escape" => Key::Escape,
            "Backspace" => Key::Backspace,
            "Delete" => Key::Delete,
            "Shift" => Key::Shift,
            " " => Key::Space,
            other => Key::Char(other.chars().next().unwrap()),
        };
        for kind in [KeyEventType::Down, KeyEventType::Up] {
            self.document
                .dispatch_key(kind, key, modifiers, false)
                .unwrap();
        }
    }

    /// The state after a step, in the capture's shape.
    fn take(&self) -> Map<String, Value> {
        let mut taken = Map::new();
        let events: Vec<String> = self.log.borrow_mut().drain(..).collect();
        let mut offsets = Map::new();
        let mut hovered = Vec::new();
        let mut values = Map::new();
        for (name, element) in &self.elements {
            if let Some(initial) = self.initial.get(name) {
                let value = element.control_value().ok().flatten();
                if let Some(value) = value.filter(|value| value != initial) {
                    values.insert(name.clone(), value.into());
                }
            }
            if !element.is_connected().unwrap_or(false) {
                continue;
            }
            let element = match name.as_str() {
                "html" => continue,
                "body" => &self.document.document_element(),
                _ => element,
            };
            let at = [
                element.scroll_left().unwrap(),
                element.scroll_top().unwrap(),
            ];
            if at != [0.0, 0.0] {
                offsets.insert(name.clone(), at.to_vec().into());
            }
            if name != "body" && element.is_hovered().unwrap() {
                hovered.push(name.clone());
            }
        }
        if !events.is_empty() {
            taken.insert("events".into(), events.into());
        }
        if !offsets.is_empty() {
            taken.insert("offsets".into(), offsets.into());
        }
        if !hovered.is_empty() {
            taken.insert("hovered".into(), hovered.into());
        }
        if !values.is_empty() {
            taken.insert("values".into(), values.into());
        }
        let focused = self
            .document
            .focused_element()
            .unwrap()
            .and_then(|focused| {
                self.elements
                    .iter()
                    .find(|(_, element)| element.is_same_node(&focused).unwrap_or(false))
                    .map(|(name, _)| name.clone())
            })
            .unwrap_or_else(|| "body".into());
        taken.insert("focused".into(), focused.into());
        taken
    }
}

/// Whether two steps agree: offsets as whole device pixels, hovered elements
/// as sets.
fn same(got: &Map<String, Value>, want: &Map<String, Value>, scale: f64) -> bool {
    let sorted = |value: Option<&Value>| {
        let mut names: Vec<_> = value
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|name| text(name).to_owned())
            .collect();
        names.sort();
        names
    };
    let device = |value: Option<&Value>| -> BTreeMap<String, Vec<i64>> {
        value
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .map(|(name, at)| {
                let at = at.as_array().unwrap().iter().map(|offset| {
                    let pixels = number(offset) * scale;
                    assert!(
                        (pixels - pixels.round()).abs() < 0.001,
                        "{name} is at {pixels} device pixels"
                    );
                    pixels.round() as i64
                });
                (name.clone(), at.collect())
            })
            .collect()
    };
    got.get("events") == want.get("events")
        && got.get("values") == want.get("values")
        && got.get("focused") == want.get("focused")
        && sorted(got.get("hovered")) == sorted(want.get("hovered"))
        && (want.get("offsets").and_then(Value::as_str) == Some("between")
            || device(got.get("offsets")) == device(want.get("offsets")))
}

/// Replay a group. `prepare` changes what is compared of a step: ours, then
/// Chromium's.
fn replay(
    group_name: &str,
    json: &str,
    destroys: bool,
    skip: impl Fn(&str) -> bool,
    prepare: impl Fn(&str, usize, bool, &mut Map<String, Value>, &mut Map<String, Value>),
) {
    let group: Value = serde_json::from_str(json).unwrap();
    assert_eq!(group["chromium"], "147.0.7727.50");
    let mut failures = Vec::new();
    let mut compared = 0;
    let mut gaps = vec![false; GAPS.len()];
    for (scale, scenarios) in group["scales"].as_object().unwrap() {
        for (name, steps) in scenarios.as_object().unwrap() {
            if skip(name) {
                continue;
            }
            let page = Page::new(&group, scale, destroys);
            let steps = steps.as_array().unwrap();
            for (index, step) in steps.iter().enumerate() {
                page.act(&step["action"]);
                page.frames(2);
                let mut got = page.take();
                let mut want = step.as_object().unwrap().clone();
                want.remove("action");
                prepare(name, index, index + 1 == steps.len(), &mut got, &mut want);
                let gap = GAPS.iter().position(|(at, group, scenario, step, _)| {
                    at.is_none_or(|at| at == scale)
                        && *group == group_name
                        && scenario == name
                        && *step == index
                });
                let same = same(&got, &want, page.scale);
                compared += 1;
                match gap {
                    Some(gap) => gaps[gap] |= !same,
                    None if !same => failures.push(format!(
                        "{scale} {name} step {index} {}\n  Chromium {}\n  Div      {}",
                        step["action"],
                        Value::from(want),
                        Value::from(got),
                    )),
                    None => {}
                }
            }
        }
    }
    for (seen, (_, group, scenario, step, gap)) in gaps.iter().zip(GAPS) {
        if *group == group_name && !seen {
            failures.push(format!(
                "{scenario} step {step} matches: remove the gap {gap}"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {compared} steps differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn a_finger_pans_as_in_chromium() {
    replay(
        "touch",
        fixture!("touch"),
        false,
        |_| false,
        |_, _, _, _, _| {},
    );
}

#[test]
fn a_straight_pan_keeps_to_its_axis_as_in_chromium() {
    replay(
        "rails",
        fixture!("rails"),
        false,
        |_| false,
        |_, _, _, _, _| {},
    );
}

#[test]
fn hover_follows_moved_content_as_in_chromium() {
    replay(
        "hover",
        fixture!("hover"),
        false,
        |_| false,
        |_, _, _, _, _| {},
    );
}

#[test]
fn removal_blurs_as_in_chromium() {
    replay(
        "removal",
        fixture!("removal"),
        false,
        |_| false,
        |_, _, _, _, _| {},
    );
}

/// The same with [`Element::remove`]: an element that was destroyed hears and
/// has nothing more.
#[test]
fn destroying_a_focused_element_blurs_it_first() {
    replay(
        "removal",
        fixture!("removal"),
        true,
        |_| false,
        |name, _, _, got, want| {
            for step in [got, want] {
                step.remove("values");
                if let Some(events) = step.get_mut("events").and_then(Value::as_array_mut) {
                    events.retain(|event| !text(event).ends_with("connected=false"));
                    for event in events.iter_mut().filter(|_| name == "remove_in_blur") {
                        // Nor is it an event's related target.
                        *event = text(event).replace("related=child", "related=null").into();
                    }
                    if events.is_empty() {
                        step.remove("events");
                    }
                }
            }
        },
    );
}

/// The caret's place depends on the capture's fonts.
#[test]
#[cfg_attr(not(target_os = "linux"), ignore = "linux-oracle")]
fn typing_reveals_the_caret_as_in_chromium() {
    replay(
        "caret",
        fixture!("caret"),
        false,
        |_| false,
        |name, index, _, got, want| {
            if name == "smooth_box" && index == 3 {
                // On its way: how far two frames after a key brought it is a
                // matter of the capture's timing.
                for step in [got, want] {
                    let box_at = step.remove("offsets").unwrap_or_default();
                    assert!(number(box_at.pointer("/box/1").unwrap_or(&0.into())) < 10.0);
                }
            }
        },
    );
}

#[test]
fn scroll_behavior_animates_as_in_chromium() {
    replay(
        "smooth",
        fixture!("smooth"),
        false,
        |_| false,
        |name, index, last, got, want| {
            // "between" says that the offset was neither the start nor the end.
            if !last && want.get("offsets").and_then(Value::as_str) == Some("between") {
                assert!(
                    got.contains_key("offsets"),
                    "{name} step {index} did not start"
                );
            }
        },
    );
}

/// Flings that reach a limit, or that something stops. Offsets are recorded
/// at the end only, and how many moves come before a pan is not.
#[test]
fn a_fling_ends_as_in_chromium() {
    let timed = |name: &str| ["tap_stops", "press_stops", "script_during", "slow"].contains(&name);
    replay(
        "flings",
        fixture!("flings"),
        false,
        // Where the uneven ones end tells the speed: see the next test.
        |name| name.starts_with("path_"),
        |name, _, last, got, want| {
            if timed(name) || !last {
                got.remove("offsets");
                if let Some(events) = got.get_mut("events").and_then(Value::as_array_mut) {
                    events.retain(|event| !text(event).contains("pointermove"));
                    if events.is_empty() {
                        got.remove("events");
                    }
                }
            }
            if want
                .get("events")
                .and_then(Value::as_array)
                .is_some_and(Vec::is_empty)
            {
                want.remove("events");
            }
        },
    );
}

/// Chromium's fast touch updates predict 5 ms ahead of the input. Subtract
/// that displacement before comparing the page-visible rounded offsets.
fn without_touch_prediction(speed: f64, chromium: f64) -> i64 {
    let ahead = if speed < 400.0 { 0.0 } else { speed * 0.005 };
    (chromium - ahead).round() as i64
}

#[test]
fn a_fling_goes_as_far_as_in_chromium() {
    let curves: Value = serde_json::from_str(fixture!("curves")).unwrap();
    let group: Value = serde_json::from_str(fixture!("smooth")).unwrap();
    let mut differences = Vec::new();
    for (run, fling) in curves["flung"].as_array().unwrap().iter().enumerate() {
        let speed = number(&fling["speed"]);
        let page = Page::new(&group, "1", false);
        page.act(&serde_json::json!(["style", "smooth", "height", "260px"]));
        page.act(&serde_json::json!(["flick", 120, 260, 0, -speed]));
        page.wait(2600.0);
        let end = page.element("smooth").scroll_top().unwrap().round() as i64;
        let samples = fling["samples"].as_array().unwrap();
        let chromium = number(&samples[samples.len() - 1][2]);
        let corrected = without_touch_prediction(speed, chromium);
        println!(
            "{run}: {speed} px/s: Div {end}, Chromium {chromium} (without prediction {corrected})"
        );
        if end != corrected {
            differences.push((run, speed as i64, end, chromium as i64, corrected));
        }
    }
    // (record index, speed, Div, recorded Chrome, Chrome minus prediction).
    assert_eq!(
        differences,
        [
            (3, 400, 39, 40, 38),
            (5, 700, 119, 123, 120),
            (21, 400, 39, 40, 38),
            (23, 700, 119, 123, 120),
            (24, 1000, 234, 238, 233),
        ]
    );
}

#[test]
fn fast_flings_are_limited_by_the_layout_viewport_not_the_scrollport() {
    let curves: Value = serde_json::from_str(fixture!("curves")).unwrap();
    let mut differences = Vec::new();
    for (run, fling) in curves["fling_limits"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        let (target, height, port, speed) = (
            text(&fling["target"]),
            number(&fling["viewport"]),
            number(&fling["scrollport"]),
            number(&fling["speed"]),
        );
        let mut nodes = vec![serde_json::json!([
            "spacer",
            target,
            "div",
            "position:absolute;left:0;top:0;width:300px;height:14000px",
            {},
            null
        ])];
        if target == "inner" {
            nodes.insert(0, serde_json::json!([
                "inner", "body", "div", format!("position:absolute;left:0;top:0;width:300px;height:{port}px;overflow:auto;scrollbar-width:none"),
                {}, null
            ]));
        }
        let page = Page::new(
            &serde_json::json!({
                "page": nodes, "events": [], "viewports": { "1": [800, height, 1] }
            }),
            "1",
            false,
        );
        page.act(&serde_json::json!(["flick", 120, 140, 0, -speed]));
        page.wait(2600.0);
        let scroller = if target == "body" {
            page.document.document_element()
        } else {
            page.element(target).clone()
        };
        let end = scroller.scroll_top().unwrap().round() as i64;
        let chromium = number(&fling["end"]);
        let corrected = without_touch_prediction(speed, chromium);
        println!(
            "{run}: {target} in {height} px, {speed} px/s: Div {end}, Chromium {chromium} (without prediction {corrected})"
        );
        if end != corrected {
            differences.push((
                run,
                target,
                height as i64,
                speed as i64,
                end,
                chromium as i64,
                corrected,
            ));
        }
    }
    // (record index, scroller, viewport, speed, Div, Chrome, Chrome minus prediction).
    assert_eq!(
        differences,
        [
            (4, "inner", 180, 5000, 825, 849, 824),
            (5, "inner", 180, 6000, 885, 914, 884),
            (12, "body", 1500, 3000, 1866, 1880, 1865),
            (24, "body", 3000, 5000, 5010, 5034, 5009),
            (25, "body", 3000, 6000, 7150, 7179, 7149),
            (26, "body", 3000, 6500, 8361, 8392, 8360),
            (27, "body", 3000, 7000, 9405, 9439, 9404),
            (28, "body", 3000, 8000, 9465, 9504, 9464),
            (29, "body", 3000, 10000, 9585, 9634, 9584),
            (31, "inner", 3000, 6000, 7150, 7178, 7148),
            (32, "inner", 3000, 6500, 8361, 8392, 8360),
            (40, "inner", 180, 5000, 825, 849, 824),
            (41, "inner", 180, 6000, 885, 914, 884),
            (48, "body", 1500, 3000, 1866, 1880, 1865),
            (60, "body", 3000, 5000, 5010, 5034, 5009),
            (61, "body", 3000, 6000, 7150, 7178, 7148),
            (62, "body", 3000, 6500, 8361, 8392, 8360),
            (63, "body", 3000, 7000, 9405, 9439, 9404),
            (65, "body", 3000, 10000, 9585, 9634, 9584),
            (67, "inner", 3000, 6000, 7150, 7179, 7149),
            (68, "inner", 3000, 6500, 8361, 8392, 8360),
        ]
    );
}

#[test]
fn touch_rails_and_fling_history_have_the_recorded_boundaries() {
    let curves: Value = serde_json::from_str(fixture!("curves")).unwrap();
    let rails: Value = serde_json::from_str(fixture!("rails")).unwrap();
    let smooth: Value = serde_json::from_str(fixture!("smooth")).unwrap();
    let mut differences = Vec::new();
    for (run, probe) in curves["touch_calibration"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        let name = text(&probe["name"]);
        let rail = name.starts_with("rail_");
        let page = Page::new(if rail { &rails } else { &smooth }, "1", false);
        let (target, chromium) = if let Some(actions) = probe["actions"].as_array() {
            for action in actions {
                page.act(action);
            }
            let end = &probe["end"];
            (text(&probe["scroller"]), (number(&end[0]), number(&end[1])))
        } else {
            page.act(&serde_json::json!(["style", "smooth", "height", "260px"]));
            for (index, movement) in probe["moves"].as_array().unwrap().iter().enumerate() {
                page.touch(
                    if index == 0 { "start" } else { "move" },
                    &[(1, 120.0, number(&movement[1]) as f32)],
                    number(&movement[0]),
                );
            }
            page.touch("end", &[], 10.0);
            page.wait(1800.0);
            ("smooth", (0.0, number(&probe["end"])))
        };
        let element = page.element(target);
        let end = (
            element.scroll_left().unwrap().round() as i64,
            element.scroll_top().unwrap().round() as i64,
        );
        let corrected = if rail {
            chromium.1 as i64
        } else {
            without_touch_prediction(2000.0, chromium.1)
        };
        if end != (chromium.0 as i64, corrected) {
            differences.push((
                run,
                name,
                end,
                (chromium.0 as i64, chromium.1 as i64),
                corrected,
            ));
        }
    }
    // CDP releases at the 80 ms boundary in this case; the two runs differ.
    assert_eq!(
        differences,
        [(32, "fling_hold_80", (0, 105), (0, 871), 861)]
    );
}

/// Every offset that Chromium showed at an animation frame. Its frames were
/// 16666 whole microseconds apart; the recorded times are rounded to 0.1 ms.
#[test]
fn a_smooth_scroll_takes_chromiums_curve() {
    let curves: Value = serde_json::from_str(fixture!("curves")).unwrap();
    let group: Value = serde_json::from_str(fixture!("smooth")).unwrap();
    let mut compared = 0;
    for scroll in curves["scripted"].as_array().unwrap() {
        let page = Page::new(&group, "1", false);
        let element = page.element("smooth");
        element
            .scroll_to(number(&scroll["to"][0]), number(&scroll["to"][1]))
            .unwrap();
        let start = page.now.get();
        let samples = scroll["samples"].as_array().unwrap();
        for sample in samples {
            let frame = ((number(&sample[0]) - number(&samples[0][0])) * 0.06).round();
            page.document
                .begin_frame(start + FRAME + frame * 16.666)
                .unwrap();
            let shown = [
                element.scroll_left().unwrap().round(),
                element.scroll_top().unwrap().round(),
            ];
            let wanted = [number(&sample[1]), number(&sample[2])];
            assert_eq!(shown, wanted, "to {} at {} ms", scroll["to"], sample[0]);
            compared += 1;
        }
    }
    assert!(compared > 500);
}
