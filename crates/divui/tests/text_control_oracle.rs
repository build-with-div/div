//! Where text, caret and selection are in text controls, and how the mouse
//! and the caret keys move them, against pinned Chromium 147.
//!
//! `tools/qualification/capture_text_control_oracle.py` recorded every step:
//! the selection with its direction, the scroll offset and the scroll and
//! client sizes, and for a `shot` the colours painted over the control. Text
//! is in the bundled Ahem font at 10px, so each character is a square and
//! positions are whole pixels on every platform. [`PAINT_GAPS`] lists what differs
//! and must keep differing until it is fixed.

use div::prelude::*;
use div::{EngineOptions, RasterConfiguration, ViewportMetrics};
use serde_json::{json, Value};

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/text-control-v1/chromium-linux.json");

/// Scenarios whose painting differs from Chromium on Linux, with what differs.
/// Their values, selections and scroll offsets still have to match.
const PAINT_GAPS: &[(&str, &str)] = &[
    ("area_line_height", SELECTION_EDGE),
    ("area_selection", SELECTION_EDGE),
    (
        "area_type_scrolls",
        "the antialiased column left of the text after a partial repaint",
    ),
    ("input_drag", SELECTION_EDGE),
    ("input_line_height", SELECTION_EDGE),
    ("input_spacing", SELECTION_EDGE),
];
const SELECTION_EDGE: &str =
    "the antialiased columns where selected and unselected letters meet, one pixel wide";

struct Field {
    document: Document,
    element: Element,
}

impl Field {
    fn new(control: &Value) -> Self {
        let document = Document::with_options(
            ViewportMetrics::from_logical_size(400.0, 200.0, 1.0).unwrap(),
            EngineOptions {
                raster_configuration: RasterConfiguration::chromium_linux_lcd(),
            },
        )
        .unwrap();
        document
            .register_font_face(
                std::sync::Arc::<[u8]>::from(
                    include_bytes!("../../div-text/fonts/Ahem.ttf").as_slice(),
                ),
                FontFaceDescriptor::new("Ahem"),
            )
            .unwrap();
        let body = document.body();
        body.set_style("background", "#fff").unwrap();
        let element = Element::create(&document, control["tag"].as_str().unwrap()).unwrap();
        for (name, value) in control["attributes"].as_object().unwrap() {
            element
                .set_attribute(name, value.as_str().unwrap())
                .unwrap();
        }
        let page = "position:absolute;left:20px;top:20px;margin:0;box-sizing:content-box;\
            font-size:10px;line-height:1;font-family:Ahem;color:#00f;caret-color:#f00;\
            background:#fff;outline:none;border-radius:0;resize:none;";
        let own = control["css"].as_str().unwrap();
        for declaration in page.split(';').chain(own.split(';')) {
            if let Some((name, value)) = declaration.split_once(':') {
                element.set_style(name.trim(), value.trim()).unwrap();
            }
        }
        body.append_child(&element).unwrap();
        let value = control["value"].as_str().unwrap();
        element.set_control_value(value).unwrap();
        element.focus().unwrap();
        element.set_selection(value.len(), value.len()).unwrap();
        Self { document, element }
    }

    fn key(&self, code: i32, key: &str, text: Option<&str>, modifiers: Modifiers) {
        self.document
            .dispatch_key_input(KeyEventType::Down, code, Some(key), text, modifiers)
            .unwrap();
        self.document
            .dispatch_key_input(KeyEventType::Up, code, Some(key), None, modifiers)
            .unwrap();
    }

    fn press(&self, name: &str) {
        let mut modifiers = Modifiers::NONE;
        let mut key = name;
        while let Some((held, rest)) = key.split_once('+') {
            modifiers = modifiers
                | match held {
                    "Ctrl" => Modifiers::CTRL,
                    "Shift" => Modifiers::SHIFT,
                    other => panic!("modifier {other}"),
                };
            key = rest;
        }
        let code = match key {
            "Backspace" => 8,
            "Enter" => 13,
            "PageUp" => 33,
            "PageDown" => 34,
            "End" => 35,
            "Home" => 36,
            "ArrowLeft" => 37,
            "ArrowUp" => 38,
            "ArrowRight" => 39,
            "ArrowDown" => 40,
            "Delete" => 46,
            letter => i32::from(letter.to_ascii_uppercase().as_bytes()[0]),
        };
        self.key(code, key, (key == "Enter").then_some("\r"), modifiers);
    }

    fn mouse(&self, kind: PointerInputKind, x: f32, y: f32, count: u32, shift: bool) {
        self.document
            .dispatch_pointer_input(
                PointerInput::mouse(kind, 20.0 + x, 20.0 + y)
                    .with_click_count(count)
                    .with_modifiers(if shift {
                        Modifiers::SHIFT
                    } else {
                        Modifiers::NONE
                    }),
            )
            .unwrap();
    }

    fn apply(&self, step: &Value) {
        let text = || step[1].as_str().unwrap();
        let number = |index: usize| step[index].as_f64().unwrap() as f32;
        let count = |index: usize| step[index].as_u64().unwrap() as u32;
        match step[0].as_str().unwrap() {
            "shot" => {}
            "click" => {
                for click in 1..=count(3) {
                    let shift = step[4].as_bool().unwrap();
                    self.mouse(PointerInputKind::Down, number(1), number(2), click, shift);
                    self.mouse(PointerInputKind::Up, number(1), number(2), click, shift);
                }
            }
            "drag" => {
                let (from, to) = ((number(1), number(2)), (number(3), number(4)));
                for click in 1..=count(5) {
                    if click > 1 {
                        self.mouse(PointerInputKind::Up, from.0, from.1, click - 1, false);
                    }
                    self.mouse(PointerInputKind::Down, from.0, from.1, click, false);
                }
                let middle = ((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0);
                self.mouse(PointerInputKind::Move, middle.0, middle.1, 0, false);
                self.mouse(PointerInputKind::Move, to.0, to.1, 0, false);
                self.mouse(PointerInputKind::Up, to.0, to.1, count(5), false);
            }
            "select" => {
                let direction = match step[3].as_str().unwrap() {
                    "backward" => SelectionDirection::Backward,
                    "forward" => SelectionDirection::Forward,
                    _ => SelectionDirection::None,
                };
                self.element
                    .set_selection_range(count(1) as usize, count(2) as usize, direction)
                    .unwrap();
            }
            "scroll" => self
                .element
                .scroll_to(f64::from(number(1)), f64::from(number(2)))
                .unwrap(),
            "value" => self.element.set_control_value(text()).unwrap(),
            "key" => self.press(text()),
            "type" => {
                for character in text().chars() {
                    let character = character.to_string();
                    self.key(0, &character, Some(&character), Modifiers::NONE);
                }
            }
            "blur" => self.element.blur().unwrap(),
            "focus" => self.element.focus().unwrap(),
            other => panic!("step {other}"),
        }
    }

    fn record(&self, shot: bool) -> Value {
        let element = &self.element;
        let (start, end) = element.selection().unwrap().unwrap();
        let direction = match element.selection_direction().unwrap().unwrap() {
            SelectionDirection::Backward => "backward",
            _ => "forward",
        };
        let state = json!([
            start,
            end,
            direction,
            element.scroll_left().unwrap() as i64,
            element.scroll_top().unwrap() as i64,
            element.scroll_width().unwrap(),
            element.scroll_height().unwrap(),
            element.client_width().unwrap(),
            element.client_height().unwrap(),
            element.control_value().unwrap().unwrap().len(),
        ]);
        if shot {
            json!({"state": state, "painted": self.painted()})
        } else {
            json!({ "state": state })
        }
    }

    /// The boxes of the plain text, caret and selection colours. The capture
    /// blends the subpixels of neighbouring glyphs, which this leaves out.
    fn painted(&self) -> Value {
        let bitmap = self.document.render_to_bitmap().unwrap();
        let mut seen = std::collections::BTreeMap::<String, [usize; 5]>::new();
        for y in 0..100 {
            for x in 0..250 {
                let at = (y + 20) * bitmap.stride() + (x + 20) * 4;
                let pixel = &bitmap.pixels()[at..at + 3];
                if pixel == [255; 3] || pixel == [0; 3] {
                    continue;
                }
                let name = format!("#{:02x}{:02x}{:02x}", pixel[0], pixel[1], pixel[2]);
                let found = seen.entry(name).or_insert([x, y, x, y, 0]);
                *found = [
                    found[0].min(x),
                    found[1].min(y),
                    found[2].max(x),
                    found[3].max(y),
                    found[4] + 1,
                ];
            }
        }
        seen.into_iter()
            .map(|(name, [left, top, right, bottom, count])| {
                (
                    name,
                    json!([left, top, right - left + 1, bottom - top + 1, count]),
                )
            })
            .collect()
    }
}

/// What differs, and whether it is only the painting.
fn replay(scenario: &Value) -> (Vec<String>, bool) {
    let field = Field::new(&scenario["control"]);
    let mut differences = Vec::new();
    let mut only_painting = true;
    let steps = scenario["steps"].as_array().unwrap();
    let records = scenario["records"].as_array().unwrap();
    assert_eq!(steps.len(), records.len());
    for (step, expected) in steps.iter().zip(records) {
        field.apply(step);
        let actual = field.record(step[0] == "shot");
        // Text edges are antialiased as the platform does it, and the capture
        // is from Linux.
        let same_state = actual["state"] == expected["state"];
        if !same_state || (cfg!(target_os = "linux") && actual != *expected) {
            only_painting &= same_state;
            differences.push(format!(
                "{step}\n    Chromium {expected}\n    Div      {actual}"
            ));
        }
    }
    (differences, only_painting)
}

#[test]
fn text_controls_match_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let only = std::env::var("DIV_TEXT_SCENARIO").ok();
    let mut failures = Vec::new();
    let mut matching = 0;
    for (name, scenario) in oracle["scenarios"].as_object().unwrap() {
        if only.as_ref().is_some_and(|only| only != name) {
            continue;
        }
        let (differences, only_painting) = replay(scenario);
        let gap = PAINT_GAPS.iter().find(|(gap, _)| gap == name);
        match (differences.is_empty(), gap) {
            (true, Some((_, reason))) if cfg!(target_os = "linux") => {
                failures.push(format!("{name} matches now, so its gap can go: {reason}"));
            }
            (true, _) => matching += 1,
            (false, Some(_)) if only_painting => {}
            (false, _) => failures.push(format!("{name}:\n  {}", differences.join("\n  "))),
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} scenarios differ\n{}",
        failures.len(),
        failures.len() + matching,
        failures.join("\n")
    );
    assert!(
        only.is_some() || matching > 40,
        "only {matching} scenarios ran"
    );
}
