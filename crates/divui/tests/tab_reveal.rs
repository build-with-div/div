//! How far the Tab key and `focus()` scroll, against pinned Chromium 147
//! (`tests/fidelity/fixtures/tab-reveal-v1`, written by
//! `tools/qualification/capture_tab_reveal_oracle.py`).

use div::prelude::*;
use div::testing::TestApp;
use serde_json::{json, Value};

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/tab-reveal-v1/chromium-linux.json");

fn places<'a>(oracle: &'a Value, case: &Value) -> &'a [Value] {
    let sideways = case["style"].as_str().unwrap().starts_with("sideways");
    let places = &oracle[if sideways { "sideways" } else { "places" }];
    places.as_array().unwrap()
}

fn open(oracle: &Value, case: &Value) -> TestApp {
    let size = LogicalSize::new(400.0, 300.0);
    let app = TestApp::new(size).mount(|| view! { <div id="around"></div> });
    let document = app.document().clone();
    let styles = &oracle["styles"][case["style"].as_str().unwrap()];
    let style = |at: usize| styles[at].as_str().unwrap();
    let add = |parent: &Element, tag: &str, id: &str, style: &str| {
        let element = Element::create(&document, tag).unwrap();
        element.set_attribute("id", id).unwrap();
        let style = format!("box-sizing: border-box; {style}");
        element.set_attribute("style", &style).unwrap();
        parent.append_child(&element).unwrap();
        element
    };
    let around = app.by_id("around");
    around
        .set_attribute("style", &format!("box-sizing: border-box; {}", style(1)))
        .unwrap();
    let scroller = add(&around, "div", "scroller", style(0));
    add(&scroller, "div", "content", "width: 900px; height: 2000px");
    let tag = match case["kind"].as_str().unwrap() {
        "field" => "input",
        "area" => "textarea",
        "box" => "div",
        tag => tag,
    };
    for (at, place) in places(oracle, case).iter().enumerate() {
        let style = format!(
            "position: absolute; margin: 0; padding: 0; border: 0; resize: none; \
             font: 16px/20px monospace; left: {}px; top: {}px; width: {}px; height: {}px{}",
            place[0],
            place[1],
            place[2],
            place[3],
            style(2)
        );
        let target = add(&scroller, tag, &format!("t{at}"), &style);
        match tag {
            "div" => target.set_attribute("tabindex", "0").unwrap(),
            "input" => target.set_attribute("value", "abc").unwrap(),
            "textarea" => drop(target.create_text_child("abc").unwrap()),
            _ => {}
        }
    }
    document.body().set_attribute("style", "margin: 0").unwrap();
    let page = document.document_element();
    page.set_attribute("style", "scrollbar-width: none")
        .unwrap();
    app
}

fn state(app: &TestApp) -> Value {
    let focused = app.document().focused_element().unwrap().unwrap();
    let mut state = vec![json!(focused.get_attribute("id").unwrap())];
    let page = app.document().document_element();
    for scroller in [app.by_id("scroller"), app.by_id("around"), page] {
        state.push(json!(scroller.scroll_left().unwrap()));
        state.push(json!(scroller.scroll_top().unwrap()));
    }
    json!(state)
}

#[test]
fn tab_and_focus_scroll_as_far_as_in_chromium() {
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    let (mut different, mut compared) = (Vec::new(), 0);
    for (name, case) in oracle["pages"].as_object().unwrap() {
        let mut app = open(&oracle, case);
        app.advance_frame(16.0);
        let last = places(&oracle, case).len() - 1;
        for (step, wanted) in case["steps"].as_array().unwrap().iter().enumerate() {
            if case["how"] == "script" {
                let at = step.min(2 * last - step);
                app.by_id(&format!("t{at}")).focus().unwrap();
            } else if step <= last {
                app.press(Key::Tab);
            } else {
                app.press_with(Modifiers::SHIFT, Key::Tab);
            }
            app.advance_frame(16.0);
            compared += 1;
            let name = format!("{name} step {step}");
            let same = state(&app)
                .as_array()
                .unwrap()
                .iter()
                .zip(wanted.as_array().unwrap())
                .all(|(own, other)| {
                    own == other || own.as_f64() == other.as_f64() && own.is_number()
                });
            if !same {
                different.push(format!("{name}: {} Chrome {wanted}", state(&app)));
            }
        }
    }
    assert_eq!(compared, 882);
    let count = different.len();
    assert!(
        different.is_empty(),
        "{count} of {compared}:\n{}",
        different.join("\n")
    );
}
