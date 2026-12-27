//! `@scope`, `@starting-style`, the form and direction pseudo-classes and
//! the newer media features against pinned Chromium 147.
//!
//! `tools/qualification/capture_selectors_cascade_oracle.py` recorded, in
//! `tests/fidelity/fixtures/selectors-cascade-v1`, each element's computed
//! `opacity` for the style sheets, trees and steps in `cases.json`, the
//! results of its media queries, and what matches `:user-valid` and
//! `:user-invalid` while the browser gets real mouse and key input. These
//! tests do the same in Div.

use div::typed_style::stylesheet::StyleSheet;
use div::{Document, Element, TextNode};
use serde_json::Value;

const CASES: &str =
    include_str!("../../../tests/fidelity/fixtures/selectors-cascade-v1/cases.json");
const CHROMIUM: &str =
    include_str!("../../../tests/fidelity/fixtures/selectors-cascade-v1/chromium-linux.json");

fn read(json: &str) -> Value {
    serde_json::from_str(json).unwrap()
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

/// An element of a case, with the text it started with.
struct Made {
    element: Element,
    text: Option<TextNode>,
}

struct Case {
    document: Document,
    elements: Vec<Made>,
    time: f64,
}

impl Case {
    fn new(case: &Value) -> Self {
        let document = Document::new(400, 300).unwrap();
        let (sheet, _) = StyleSheet::from_css(text(&case["css"]));
        document.adopt_stylesheet(&sheet).unwrap();
        let mut path = vec![document.body().clone()];
        let mut elements = Vec::new();
        for entry in case["tree"].as_array().unwrap() {
            let element = Element::create(&document, text(&entry[1])).unwrap();
            for (name, value) in entry[2].as_object().unwrap() {
                element.set_attribute(name, text(value)).unwrap();
            }
            let data = text(&entry[3]);
            let text = (!data.is_empty()).then(|| element.create_text_child(data).unwrap());
            path.truncate(entry[0].as_u64().unwrap() as usize + 1);
            path.last().unwrap().append_child(&element).unwrap();
            path.push(element.clone());
            elements.push(Made { element, text });
        }
        Self {
            document,
            elements,
            time: 0.0,
        }
    }

    /// Two frames, as the capture waits, and then the opacities.
    fn opacities(&mut self) -> Vec<String> {
        for _ in 0..2 {
            self.document.begin_frame(self.time).unwrap();
            self.time += 16.0;
        }
        let opacity = |made: &Made| made.element.computed_style().unwrap().opacity().to_string();
        self.elements.iter().map(opacity).collect()
    }

    fn act(&mut self, action: &[Value]) {
        let index = action[1].as_u64().unwrap() as usize;
        let value = action.get(2).and_then(Value::as_str);
        let made = &mut self.elements[index];
        let element = made.element.clone();
        match text(&action[0]) {
            "submit" => element.request_submit(None).unwrap(),
            "reset" => element.reset().unwrap(),
            "click" => element.click().unwrap(),
            "unhide" => assert!(element.remove_attribute("class").unwrap()),
            "value" => element.set_control_value(value.unwrap()).unwrap(),
            "text" => match &made.text {
                Some(node) => node.set_data(value.unwrap()).unwrap(),
                None => made.text = Some(element.create_text_child(value.unwrap()).unwrap()),
            },
            "prepend" => {
                let added = Element::create(&self.document, value.unwrap()).unwrap();
                if let Some(name) = action.get(3).and_then(Value::as_str) {
                    added.set_attribute(name, "").unwrap();
                }
                let parent = element.parent().unwrap().unwrap();
                parent.insert_before(&added, &element).unwrap();
                self.elements.push(Made {
                    element: added,
                    text: None,
                });
            }
            name => match value {
                Some(value) => element.set_attribute(name, value).unwrap(),
                None => assert!(element.remove_attribute(name).unwrap()),
            },
        }
    }
}

#[test]
fn styles_match_chromium() {
    let (cases, chromium) = (read(CASES), read(CHROMIUM));
    let mut wrong = Vec::new();
    for case in cases["cases"].as_array().unwrap() {
        let name = text(&case["name"]);
        let mut page = Case::new(case);
        let expected = chromium["cases"][name].as_array().unwrap();
        let none = Vec::new();
        let actions = case["actions"].as_array().unwrap_or(&none);
        assert_eq!(expected.len(), actions.len() + 1, "{name}");
        for (step, expected) in expected.iter().enumerate() {
            if step > 0 {
                page.act(actions[step - 1].as_array().unwrap());
            }
            let actual = page.opacities();
            let expected: Vec<_> = expected.as_array().unwrap().iter().map(text).collect();
            if actual != expected {
                wrong.push(format!(
                    "{name}, step {step}:\n  Div      {}\n  Chromium {}",
                    actual.join(" "),
                    expected.join(" ")
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn media_queries_match_chromium() {
    let (cases, chromium) = (read(CASES), read(CHROMIUM));
    let document = Document::new(400, 300).unwrap();
    let mut wrong = Vec::new();
    for query in cases["media"].as_array().unwrap() {
        let query = text(query);
        let matches = document.match_media(query).unwrap().matches().unwrap();
        if chromium["media"][query] != matches {
            wrong.push(format!("{query}: {matches}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn scope_preludes_match_chromium() {
    let chromium = read(CHROMIUM);
    let mut wrong = Vec::new();
    for (prelude, valid) in chromium["preludes"].as_object().unwrap() {
        let (sheet, _) =
            StyleSheet::from_css(&format!("@scope {prelude} {{ b {{ opacity: 1 }} }}"));
        // Chromium keeps a rule that names no root, but nothing matches it
        // ("scope: without a start"). Div leaves it out and says so.
        let names_a_root = prelude.trim_start().starts_with('(');
        if (sheet.rules().len() == 1) != (*valid == true && names_a_root) {
            wrong.push(format!("`{prelude}`: Chromium {valid}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The mouse and the keyboard, on the same page of controls.
#[cfg(feature = "testing")]
#[test]
fn only_what_the_user_changes_is_user_valid() {
    use div::testing::TestApp;
    use div::{Key, LogicalSize};

    let (cases, chromium) = (read(CASES), read(CHROMIUM));
    let sheet = StyleSheet::parse(
        "[type=checkbox], [type=radio] { width: 13px; height: 13px } \
         :user-valid { opacity: .2 } :user-invalid { opacity: .3 }",
    )
    .unwrap();
    let mut app = TestApp::new(LogicalSize::new(400.0, 300.0));
    let document = app.document().clone();
    document.adopt_stylesheet(&sheet).unwrap();
    let mut ids = Vec::new();
    let mut parents = vec![document.body().clone()];
    // The page has no text but the option's, and no nesting but the select's.
    let html = text(&cases["user"]["html"]);
    for tag in html.split('<').skip(1) {
        let (tag, data) = tag.split_once('>').unwrap();
        let mut words = tag.split(' ');
        let name = words.next().unwrap();
        if name.starts_with('/') {
            parents.pop();
            continue;
        }
        let element = Element::create(&document, name).unwrap();
        for word in words {
            let (name, value) = word.split_once('=').unwrap_or((word, ""));
            let value = value.trim_matches('"');
            element.set_attribute(name, value).unwrap();
            if name == "id" {
                ids.push(value.to_owned());
            }
        }
        if !data.is_empty() {
            element.append_text_node(data).unwrap();
        }
        parents.last().unwrap().append_child(&element).unwrap();
        if name != "input" {
            parents.push(element);
        }
    }
    let state = |app: &mut TestApp| {
        app.advance_frames(2, 16.0);
        let with = |app: &TestApp, opacity: f32| -> Vec<String> {
            let ids = ids.iter();
            ids.filter(|id| *app.by_id(id).computed_style().unwrap().opacity() == opacity)
                .cloned()
                .collect()
        };
        serde_json::json!([with(app, 0.2), with(app, 0.3)])
    };
    let expected = chromium["user"].as_array().unwrap();
    assert_eq!(state(&mut app), expected[0]);
    let mut wrong = Vec::new();
    let steps = cases["user"]["steps"].as_array().unwrap();
    assert_eq!(expected.len(), steps.len() + 1);
    for (step, expected) in steps.iter().zip(&expected[1..]) {
        let value = text(&step[1]);
        match text(&step[0]) {
            "click" => app.click(&app.by_id(value)),
            "focus" => app.by_id(value).focus().unwrap(),
            "type" => app.type_text(value),
            "press" => app.press(match value {
                "Tab" => Key::Tab,
                "Backspace" => Key::Backspace,
                "End" => Key::End,
                "ArrowDown" => Key::ArrowDown,
                "ArrowRight" => Key::ArrowRight,
                " " => Key::Space,
                other => panic!("no key {other}"),
            }),
            other => panic!("no step {other}"),
        }
        let actual = state(&mut app);
        if actual != *expected {
            wrong.push(format!("{step}: {actual}, Chromium {expected}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
