//! What the mouse does on scroll bars, against pinned Chromium 147.
//!
//! `tools/qualification/capture_scroll_bar_oracle.py` recorded trusted mouse
//! input in headless Chromium on Windows and on Linux. These tests build the
//! same pages, send the same input and compare what is scrolled, the events,
//! the focus, the selection, and `:hover` and `:active` after every step.

use div::prelude::*;
use div::{EventPhase, PointerInput, PointerInputKind};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

#[cfg(windows)]
const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/scroll-bar-v1/chromium-windows.json");
#[cfg(not(windows))]
const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/scroll-bar-v1/chromium-linux.json");

/// A frame of the display that the captures ran on, in milliseconds.
const FRAME: f64 = 1000.0 / 60.0;

const EVENTS: [&str; 25] = [
    "pointerover",
    "pointerdown",
    "pointermove",
    "pointerup",
    "pointercancel",
    "pointerout",
    "gotpointercapture",
    "lostpointercapture",
    "mouseover",
    "mousedown",
    "mousemove",
    "mouseup",
    "mouseout",
    "click",
    "auxclick",
    "dblclick",
    "contextmenu",
    "focus",
    "blur",
    "selectstart",
    "input",
    "change",
    "dragstart",
    "scrollend",
    "scroll",
];

/// Named gaps: what differs from Chromium after a step of a scenario.
fn gap(scenario: &str, scale: &str, step: usize, what: &str) -> bool {
    match (scenario, step, what) {
        // The corner between two bars is the box in Div, and the content
        // behind it in Chromium.
        ("corner", 1.., "hover") | ("corner", 1..=3, "events") | ("corner", 2, "active") => true,
        // A disabled control gets `mousedown` and `mouseup` in Div, wherever
        // it is pressed.
        ("text-area-disabled" | "list-disabled", 2 | 4, "events")
        | ("disabled-while-held", 5, "events") => true,
        // A press beside all text sends no `selectstart` to `<html>`, or one
        // to the nearest text.
        ("inert", 2, "events") | ("no-pointer-events", 1, "events") => true,
        // A drag from a press in a scroller without text scrolls it at its
        // edge in Div.
        ("no-pointer-events" | "press-content-release-on-bar", 2, "events" | "scrolled")
        | ("no-pointer-events" | "press-content-release-on-bar", 2 | 3, "offsets") => true,
        // The element above a removed one is `:active`: `<body>` in Div.
        ("removed-while-held", 4..=6, "active") => true,
        // At this scale the thumb starts anew where the pointer is when the
        // content grows.
        ("taller-while-held", 4..=6, "offsets") | ("taller-while-held", 4, "scrolled") => {
            scale == "1.5"
        }
        // Without another move, Chromium hovers the bar's element on.
        ("secondary-moved", 3, "hover") => cfg!(windows),
        // A context menu that opens at the press ends `:active`.
        ("secondary-moved", 2, "active") => !cfg!(windows),
        _ => false,
    }
}

struct Page {
    document: Document,
    elements: Vec<(String, Element)>,
    log: Rc<RefCell<Vec<(String, String)>>>,
    time: f64,
}

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap()
}

impl Page {
    fn new(oracle: &Value, tree: &str, style: &str, scale: f64) -> Self {
        let viewport = &oracle["viewport"];
        let document = Document::with_viewport_metrics(
            ViewportMetrics::from_logical_size(number(&viewport[0]), number(&viewport[1]), scale)
                .unwrap(),
        )
        .unwrap();
        let body = document.body();
        body.set_attribute("style", "margin: 0").unwrap();
        let mut page = Self {
            elements: vec![
                ("html".to_owned(), document.document_element()),
                ("body".to_owned(), body.clone()),
            ],
            document,
            log: Rc::default(),
            time: 0.0,
        };
        for node in oracle["pages"][tree].as_array().unwrap() {
            page.append(&body, node, style);
        }
        for event_type in EVENTS {
            for (name, element) in &page.elements {
                let (log, name) = (page.log.clone(), name.clone());
                element
                    .on(event_type, move |event| record(&log, &name, event))
                    .unwrap();
            }
            let log = page.log.clone();
            page.document
                .on(event_type, move |event| record(&log, "#document", event))
                .unwrap();
        }
        page.settle();
        page.log.borrow_mut().clear();
        page
    }

    fn append(&mut self, parent: &Element, node: &Value, more_style: &str) {
        if let Some(text) = node.as_str() {
            parent.set_text(text).unwrap();
            return;
        }
        let tag = node[0].as_str().unwrap();
        let element = Element::create(&self.document, tag).unwrap();
        for (name, value) in node[1].as_object().unwrap() {
            let mut value = value.as_str().unwrap().to_owned();
            if name == "style" && node[1]["id"] == "box" {
                value.push_str(more_style);
            }
            element.set_attribute(name, &value).unwrap();
        }
        parent.append_child(&element).unwrap();
        let name = node[1]["id"].as_str().unwrap_or(tag).to_owned();
        self.elements.push((name, element.clone()));
        for child in node[2].as_array().unwrap() {
            self.append(&element, child, "");
        }
    }

    fn find(&self, name: &str) -> &Element {
        let found = self.elements.iter().find(|(id, _)| id == name);
        &found.unwrap_or_else(|| panic!("no element {name}")).1
    }

    fn frame(&mut self) {
        self.time += FRAME;
        self.document.begin_frame(self.time).unwrap();
        self.document.dispatch_pending_events().unwrap();
    }

    fn offset(&self, name: &str) -> [f64; 2] {
        let element = self.find(name);
        [
            element.scroll_left().unwrap(),
            element.scroll_top().unwrap(),
        ]
    }

    fn offsets(&self) -> Value {
        let mut found = serde_json::Map::new();
        for name in ["box", "inner"] {
            let element = self.elements.iter().find(|(id, _)| id == name);
            if element.is_some_and(|(_, element)| element.is_connected().unwrap()) {
                found.insert(name.to_owned(), json!(self.offset(name)));
            }
        }
        found.insert("page".to_owned(), json!(self.offset("html")));
        Value::Object(found)
    }

    /// Frames until nothing has scrolled for longer than a held part waits.
    fn settle(&mut self) {
        let mut same = 0;
        while same < 20 {
            let before = self.offsets();
            self.frame();
            same = if self.offsets() == before {
                same + 1
            } else {
                0
            };
        }
    }

    fn mouse(&self, kind: &str, x: f64, y: f64, button: u64, shift: bool) {
        let kind = match kind {
            "move" => PointerInputKind::Move,
            "down" => PointerInputKind::Down,
            "up" => PointerInputKind::Up,
            other => panic!("unknown input {other}"),
        };
        let mut input = PointerInput::mouse(kind, x as f32, y as f32).with_button(match button {
            2 => MouseButton::Secondary,
            _ => MouseButton::Main,
        });
        if shift {
            input = input.with_modifiers(Modifiers::SHIFT);
        }
        if kind != PointerInputKind::Move {
            input = input.with_click_count(1);
        }
        self.document.dispatch_pointer_input(input).unwrap();
    }

    fn step(&mut self, input: &Value) {
        let kind = input[0].as_str().unwrap();
        match kind {
            "do" => self.script(input[1].as_str().unwrap()),
            "tap" => {
                for _ in 0..input[3].as_u64().unwrap() {
                    self.mouse("down", number(&input[1]), number(&input[2]), 1, false);
                    self.mouse("up", number(&input[1]), number(&input[2]), 1, false);
                }
            }
            _ => self.mouse(
                kind,
                number(&input[1]),
                number(&input[2]),
                input[3].as_u64().unwrap_or(1),
                input[4] == 8,
            ),
        }
        self.settle();
    }

    fn script(&self, name: &str) {
        let element = |name: &str| self.find(name).clone();
        match name {
            "focus-field" => element("field").focus().unwrap(),
            "focus-box" => element("box").focus().unwrap(),
            "select-words" => {
                element("field").focus().unwrap();
                let selection = self.document.selection();
                selection.select_all_children(&element("words")).unwrap();
            }
            "scroll-300" => element("box").scroll_to(0.0, 300.0).unwrap(),
            "scroll-end" => element("box").scroll_to(0.0, 99999.0).unwrap(),
            "scroll-both" => element("box").scroll_to(200.0, 200.0).unwrap(),
            "scroll-inner-end" => element("inner").scroll_to(0.0, 99999.0).unwrap(),
            "taller" => element("in")
                .set_attribute("style", "width:800px;height:1600px")
                .unwrap(),
            "remove" => element("box").detach().unwrap(),
            "hide-overflow" => {
                let style = element("box").get_attribute("style").unwrap().unwrap();
                let style = format!("{style}overflow:hidden");
                element("box").set_attribute("style", &style).unwrap();
            }
            "disable" => element("box").set_attribute("disabled", "").unwrap(),
            "show" => element("box").show_popover(None).unwrap(),
            "prevent" | "prevent-pointer" => {
                for event_type in ["pointerdown", "mousedown"] {
                    if name == "prevent" || event_type == "pointerdown" {
                        element("box")
                            .on(event_type, |event| event.prevent_default())
                            .unwrap();
                    }
                }
            }
            "capture" => {
                let words = element("words");
                element("box")
                    .on("pointerdown", move |_| {
                        words.set_pointer_capture(div::PointerId::MOUSE).unwrap();
                    })
                    .unwrap();
            }
            other => panic!("unknown script {other}"),
        }
    }

    /// The last of the elements that pass a test, in document order.
    fn last(&self, test: impl Fn(&Element) -> bool) -> String {
        let mut on = self
            .elements
            .iter()
            .filter(|(_, element)| element.is_connected().unwrap() && test(element));
        on.next_back()
            .map_or(String::new(), |(name, _)| name.clone())
    }

    fn focused(&self) -> String {
        let Some(focused) = self.document.focused_element().unwrap() else {
            return "body".to_owned();
        };
        let found = self
            .elements
            .iter()
            .find(|(_, element)| element.is_same_node(&focused).unwrap());
        found.map_or("body".to_owned(), |(name, _)| name.clone())
    }
}

fn record(log: &RefCell<Vec<(String, String)>>, target: &str, event: &Event) {
    if event.phase() != Some(EventPhase::Target) {
        return;
    }
    let text = match event.mouse_info() {
        Some(mouse) => {
            let button = match mouse.button {
                None => -1,
                Some(MouseButton::Main) => 0,
                Some(MouseButton::Secondary) => 2,
                Some(_) => 1,
            };
            format!(
                "{} {target} {button} {}",
                event.event_type,
                mouse.buttons.bits()
            )
        }
        None => format!("{} {target}", event.event_type),
    };
    log.borrow_mut().push((event.event_type.to_string(), text));
}

/// Whether two maps of offsets are the same, in the captures' precision.
fn same_offsets(expected: &Value, actual: &Value) -> bool {
    let (expected, actual) = (expected.as_object().unwrap(), actual.as_object().unwrap());
    expected.len() == actual.len()
        && expected.iter().all(|(name, at)| {
            let to = &actual[name];
            (0..2).all(|axis| (number(&at[axis]) - number(&to[axis])).abs() < 0.001)
        })
}

fn oracle() -> Value {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    oracle
}

#[test]
fn presses_and_drags_do_what_they_do_in_chromium() {
    let oracle = oracle();
    let mut failures = Vec::new();
    let mut steps = 0;
    for (scale, record) in oracle["scales"].as_object().unwrap() {
        for (name, scenario) in record["scenarios"].as_object().unwrap() {
            let tree = scenario["page"].as_str().unwrap();
            let mut page = Page::new(&oracle, tree, "", scale.parse().unwrap());
            for (index, step) in scenario["steps"].as_array().unwrap().iter().enumerate() {
                page.step(&step["input"]);
                steps += 1;
                let log = page.log.take();
                let events: Vec<_> = log
                    .iter()
                    .filter(|(event_type, _)| event_type != "scroll")
                    .map(|(_, text)| text.clone())
                    .collect();
                let scrolled: BTreeSet<_> = log
                    .iter()
                    .filter_map(|(_, text)| text.strip_prefix("scroll "))
                    .collect();
                let expected_scrolled: BTreeSet<_> = step["scrolled"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|name| name.as_str().unwrap())
                    .collect();
                let offsets = page.offsets();
                let expected = &step["offsets"];
                let same = same_offsets(expected, &offsets);
                for (what, same, expected, actual) in [
                    ("offsets", same, expected.clone(), offsets),
                    ("events", false, step["events"].clone(), json!(events)),
                    ("scrolled", false, json!(expected_scrolled), json!(scrolled)),
                    ("focus", false, step["focus"].clone(), json!(page.focused())),
                    (
                        "selected",
                        false,
                        step["selected"].clone(),
                        json!(page.document.selection().text().unwrap()),
                    ),
                    (
                        "hover",
                        false,
                        step["hover"].clone(),
                        json!(page.last(|element| element.is_hovered().unwrap())),
                    ),
                    (
                        "active",
                        false,
                        step["active"].clone(),
                        json!(page.last(|element| element.is_active().unwrap())),
                    ),
                ] {
                    // After a release that ended no scroll, `:active` stays in
                    // Chromium until the next move: a named gap.
                    let kept = what == "active"
                        && step["input"][0] == "up"
                        && actual == ""
                        && !events.iter().any(|event| event.starts_with("scrollend"));
                    let known = gap(name, scale, index, what) || kept && expected != "";
                    if (same || expected == actual) == known {
                        failures.push(format!(
                            "{name} at {scale}, step {index} {}, {what}:\n  chromium {expected}\n  div      {actual}",
                            step["input"]
                        ));
                    }
                }
            }
        }
    }
    assert!(steps > 400, "{steps}");
    assert!(
        failures.is_empty(),
        "{} differences\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// Without animations a step is there at once, and its `scrollend` still comes
/// once, at the release.
#[test]
fn a_step_without_animations_ends_once() {
    let oracle = oracle();
    let scenarios = &oracle["scales"]["1"]["scenarios"];
    for name in ["click-arrow", "click-track", "snap-arrow", "snap-track"] {
        let tree = scenarios[name]["page"].as_str().unwrap();
        let mut page = Page::new(&oracle, tree, "", 1.0);
        page.document.set_prefers_reduced_motion(true).unwrap();
        for (index, step) in scenarios[name]["steps"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
        {
            page.step(&step["input"]);
            let ends = |event: &&str| event.starts_with("scrollend");
            let expected = step["events"].as_array().unwrap();
            let expected = expected.iter().filter_map(Value::as_str).filter(ends);
            let log = page.log.take();
            let actual = log.iter().map(|(_, text)| text.as_str()).filter(ends);
            assert_eq!(actual.count(), expected.count(), "{name}, step {index}");
            assert!(
                same_offsets(&step["offsets"], &page.offsets()),
                "{name}, step {index}: {}",
                page.offsets()
            );
        }
    }
}

#[test]
fn every_part_scrolls_as_far_as_in_chromium() {
    let oracle = oracle();
    let mut failures = Vec::new();
    for (scale, record) in oracle["scales"].as_object().unwrap() {
        for (name, places) in record["places"].as_object().unwrap() {
            for place in places["places"].as_array().unwrap() {
                let tree = places["page"].as_str().unwrap();
                let mut page = Page::new(&oracle, tree, "", scale.parse().unwrap());
                for script in places["first"].as_array().unwrap() {
                    page.step(&json!(["do", script]));
                }
                let points = place["points"].as_array().unwrap();
                let at = |index: usize| (number(&points[index][0]), number(&points[index][1]));
                let last = points.len() - 1;
                for (kind, (x, y)) in [("move", at(0)), ("down", at(0))]
                    .into_iter()
                    .chain((1..=last).map(|index| ("move", at(index))))
                    .chain([("up", at(last))])
                {
                    page.step(&json!([kind, x, y]));
                }
                let offsets = page.offsets();
                if !same_offsets(&place["offsets"], &offsets) {
                    failures.push(format!(
                        "{name} at {scale}, {}:\n  chromium {}\n  div      {offsets}",
                        place["points"], place["offsets"]
                    ));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} differences\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn the_thumb_goes_back_as_far_beside_its_bar_as_in_chromium() {
    let oracle = oracle();
    let mut checked = 0;
    for (scale, record) in oracle["scales"].as_object().unwrap() {
        for (name, limit) in record["let_go"].as_object().unwrap() {
            let horizontal = name.starts_with("horizontal");
            let outwards = if name.ends_with("before") { -1.0 } else { 1.0 };
            let mut page = Page::new(&oracle, "box", "", scale.parse().unwrap());
            page.script("scroll-both");
            page.settle();
            let mouse = |kind: &str, along: f64, across: f64| {
                let (x, y) = if horizontal {
                    (along, across)
                } else {
                    (across, along)
                };
                page.mouse(kind, x, y, 1, false);
            };
            mouse("down", 100.0, 227.0);
            let scrolled_at = |across: f64| {
                mouse("move", 110.0, across);
                page.offset("box")[usize::from(!horizontal)] != 200.0
            };
            // Without a limit, any distance keeps the thumb.
            let last = limit.as_f64().unwrap_or(outwards * 900.0);
            assert!(scrolled_at(last), "{name} at {scale}");
            assert_eq!(
                scrolled_at(last + outwards),
                limit.is_null(),
                "{name} at {scale}"
            );
            assert!(scrolled_at(227.0), "{name} at {scale}");
            checked += 1;
        }
    }
    assert_eq!(checked, 8);
}

/// A pixel of each part of the page `box`, scrolled by one pixel.
const PARTS: [(&str, f64, f64); 7] = [
    ("thumb", 227.5, 60.0),
    ("track", 227.5, 170.0),
    ("button-start", 222.0, 24.0),
    ("arrow-start", 227.5, 30.0),
    ("button-end", 222.0, 214.0),
    ("arrow-end", 227.5, 212.0),
    ("other-thumb", 60.0, 227.5),
];

#[test]
fn hovered_and_held_parts_have_chromiums_colours() {
    let oracle = oracle();
    let mut failures = Vec::new();
    for (scale, record) in oracle["scales"].as_object().unwrap() {
        for (scheme, states) in record["colours"].as_object().unwrap() {
            let style = match scheme.as_str() {
                "light" => "",
                "dark" => "color-scheme:dark",
                other => panic!("unknown scheme {other}"),
            };
            let mut page = Page::new(&oracle, "box", style, scale.parse().unwrap());
            page.find("box").scroll_to(0.0, 1.0).unwrap();
            page.settle();
            let mut check = |page: &mut Page, state: &str| {
                page.frame();
                let bitmap = page.document.render_to_bitmap().unwrap();
                let expected = states[state].as_object().unwrap();
                assert_eq!(expected.len(), PARTS.len());
                let scale: f64 = scale.parse().unwrap();
                for (part, x, y) in PARTS {
                    let (x, y) = ((x * scale) as usize, (y * scale) as usize);
                    let at = (y * bitmap.width() as usize + x) * 4;
                    let pixel = &bitmap.pixels()[at..at + 3];
                    let actual = format!("{:02x}{:02x}{:02x}", pixel[0], pixel[1], pixel[2]);
                    if expected[part] != actual {
                        failures.push(format!(
                            "{scheme} at {scale}, {state}: {part} is {actual}, chromium {}",
                            expected[part]
                        ));
                    }
                }
            };
            check(&mut page, "none");
            for (state, x, y) in [
                ("on-thumb", 227.0, 75.0),
                ("on-track", 227.0, 170.0),
                ("on-arrow", 227.0, 210.0),
            ] {
                page.mouse("move", x, y, 1, false);
                check(&mut page, state);
            }
            page.mouse("move", 227.0, 75.0, 1, false);
            page.mouse("down", 227.0, 75.0, 1, false);
            check(&mut page, "holds-thumb");
            page.mouse("move", 300.0, 75.0, 1, false);
            check(&mut page, "holds-thumb-beside");
            page.mouse("up", 300.0, 75.0, 1, false);
            check(&mut page, "released-beside");
            page.find("box").scroll_to(0.0, 599.0).unwrap();
            page.settle();
            page.mouse("move", 227.0, 210.0, 1, false);
            page.mouse("down", 227.0, 210.0, 1, false);
            page.settle();
            check(&mut page, "holds-arrow");
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// How far a held part's scroll can be before or after Chromium's. Its runs
/// are up to 22 ms apart: a press falls anywhere between two frames, and so
/// does the start of the repeat.
const SPREAD_MS: f64 = 25.0;

#[test]
fn a_held_part_scrolls_on_as_fast_as_in_chromium() {
    let oracle = oracle();
    let mut failures = Vec::new();
    for (name, x, y, end) in [
        ("arrow", 227.0, 210.0, false),
        ("arrow-back", 227.0, 25.0, true),
        ("track", 227.0, 190.0, false),
        ("track-near", 227.0, 120.0, false),
    ] {
        let mut page = Page::new(&oracle, "box", "", 1.0);
        if end {
            page.script("scroll-end");
            page.settle();
        }
        let top = |page: &Page| page.offset("box")[1];
        page.mouse("down", x, y, 1, false);
        let mut tops = vec![top(&page)];
        for _ in 0..60 {
            page.frame();
            tops.push(top(&page));
        }
        let at = |ms: f64| tops[((ms / FRAME).max(0.0) as usize).min(tops.len() - 1)];
        let runs = oracle["times"][name].as_array().unwrap();
        assert!(runs.len() >= 5);
        for (run, frames) in runs.iter().enumerate() {
            for frame in frames.as_array().unwrap() {
                let (ms, expected) = (number(&frame[0]), number(&frame[1]));
                let (one, other) = (at(ms - SPREAD_MS), at(ms + SPREAD_MS));
                if !(one.min(other) - 1.0..=one.max(other) + 1.0).contains(&expected) {
                    failures.push(format!(
                        "{name}, run {run}, {ms} ms: chromium {expected}, div {one} to {other}"
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_step_takes_as_long_as_in_chromium() {
    let oracle = oracle();
    let mut checked = 0;
    for (scale, heights) in oracle["times"]["steps"].as_object().unwrap() {
        for (height, runs) in heights.as_object().unwrap() {
            let height: f64 = height.parse().unwrap();
            let style = format!(
                "height:{}px;width:115px;transform:scale(.2);transform-origin:0 0",
                height + 15.0
            );
            let mut page = Page::new(&oracle, "box", &style, scale.parse().unwrap());
            let content = page.find("in");
            content
                .set_attribute("style", "width:800px;height:20000px")
                .unwrap();
            page.settle();
            let (x, y) = (20.0 + 107.0 / 5.0, 20.0 + (height - 20.0) / 5.0);
            page.mouse("down", x, y, 1, false);
            page.mouse("up", x, y, 1, false);
            let mut moved: Option<(f64, f64)> = None;
            let mut last = page.offset("box")[1];
            for _ in 0..400 {
                page.time += 1.0;
                page.document.begin_frame(page.time).unwrap();
                let top = page.offset("box")[1];
                if top != last {
                    moved = Some((moved.map_or(page.time, |(first, _)| first), page.time));
                    last = top;
                }
            }
            let took = moved.map(|(first, end)| end - first);
            let ends: Vec<_> = runs
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|run| run.as_array().unwrap().last())
                .map(|frame| (number(&frame[0]), number(&frame[1])))
                .collect();
            let Some(took) = took else {
                assert!(ends.is_empty(), "{height} at {scale}");
                continue;
            };
            assert_eq!(ends.len(), runs.as_array().unwrap().len());
            for (ms, top) in ends {
                assert!(
                    (top - last).abs() < 0.001,
                    "{height} at {scale}: {last}, chromium {top}"
                );
                assert!(
                    (took - ms).abs() <= SPREAD_MS,
                    "{height} at {scale}: {took} ms, chromium {ms}"
                );
            }
            checked += 1;
        }
    }
    assert_eq!(checked, 20);
}

/// A handler can destroy the box whose scroll bar is held, or show another
/// one in its place.
#[test]
fn a_box_can_be_destroyed_while_its_scroll_bar_is_held() {
    let oracle = oracle();
    for (x, y) in [(227.0, 60.0), (227.0, 180.0), (227.0, 210.0)] {
        for released_first in [false, true] {
            let mut page = Page::new(&oracle, "box", "", 1.0);
            page.mouse("move", x, y, 1, false);
            page.mouse("down", x, y, 1, false);
            page.frame();
            if released_first {
                page.mouse("up", x, y, 1, false);
            }
            page.find("box").remove().unwrap();
            page.elements
                .retain(|(name, _)| name != "box" && name != "in");
            let tree = oracle["pages"]["box"][0].clone();
            let body = page.document.body();
            page.append(&body, &tree, "");
            page.settle();
            page.document.render_to_bitmap().unwrap();
            assert_eq!(page.offset("box"), [0.0, 0.0]);
            page.mouse("move", x, y - 1.0, 1, false);
            page.mouse("up", x, y - 1.0, 1, false);
            page.settle();
            assert_eq!(page.offset("box"), [0.0, 0.0]);
            // The new one works.
            page.mouse("down", 227.0, 60.0, 1, false);
            page.mouse("move", 227.0, 80.0, 1, false);
            page.mouse("up", 227.0, 80.0, 1, false);
            assert_eq!(page.offset("box"), [0.0, 98.0]);
        }
    }
}

/// The frames of a test app are the clock of a held arrow.
#[cfg(feature = "testing")]
#[test]
fn a_test_app_holds_an_arrow_and_drags_the_thumb() {
    use div::testing::TestApp;
    let mut app = TestApp::new(LogicalSize::new(300.0, 300.0)).mount(|| {
        view! {
            <div
                id="box"
                style="position:absolute;left:20px;top:20px;width:215px;height:215px;overflow:scroll"
            >
                <div style="width:800px;height:800px"></div>
            </div>
        }
    });
    let scroller = app.document().query_selector("#box").unwrap().unwrap();
    let top = || scroller.scroll_top().unwrap();
    let main = |app: &mut TestApp, down: bool, x: f64, y: f64| {
        let (at, button) = (Point { x, y }, MouseButton::Main);
        if down {
            app.pointer_down(at, button, Modifiers::NONE);
        } else {
            app.pointer_up(at, button, Modifiers::NONE);
        }
    };
    app.advance_frame(FRAME);
    main(&mut app, true, 227.0, 210.0);
    app.advance_frames(14, FRAME);
    assert_eq!(top(), 40.0);
    // 30 frames are half a second: 400 pixels.
    app.advance_frames(31, FRAME);
    let held = top();
    assert!((400.0..=480.0).contains(&held), "{held}");
    main(&mut app, false, 227.0, 210.0);
    app.advance_frames(30, FRAME);
    assert_eq!(top(), held);

    scroller.scroll_to(0.0, 0.0).unwrap();
    app.advance_frame(FRAME);
    app.drag(Point { x: 227.0, y: 60.0 }, Point { x: 227.0, y: 80.0 }, 4);
    assert_eq!(top(), 98.0);
}
