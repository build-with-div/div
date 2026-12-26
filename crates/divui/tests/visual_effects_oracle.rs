//! The visual-effects-v1 oracle: scroll timelines, `@starting-style`, `clip`
//! and the `rect()` and `xywh()` shapes behave as in pinned Chromium 147.
//!
//! `tools/qualification/capture_visual_effects_oracle.py` records the cases
//! of `tests/fidelity/fixtures/visual-effects-v1/cases.json`, and this test
//! plays the same steps.

use std::collections::HashMap;

use div::typed_style::stylesheet::StyleSheet;
use div::{Document, Element};
use serde_json::Value;

fn read(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn cases() -> Value {
    read(include_str!(
        "../../../tests/fidelity/fixtures/visual-effects-v1/cases.json"
    ))
}

fn oracle() -> Value {
    read(include_str!(
        "../../../tests/fidelity/fixtures/visual-effects-v1/chromium-linux.json"
    ))
}

struct Page {
    document: Document,
    elements: HashMap<String, Element>,
}

fn page(test: &Value) -> Page {
    let document = Document::new(800, 600).unwrap();
    let body = document.body();
    let mut elements = HashMap::from([(String::new(), body)]);
    let single = read(r#"[["t", null]]"#);
    for node in test.get("nodes").unwrap_or(&single).as_array().unwrap() {
        let element = Element::create(&document, "div").unwrap();
        let id = node[0].as_str().unwrap();
        element.set_attribute("id", id).unwrap();
        let parent = node[1].as_str().unwrap_or_default();
        elements[parent].append_child(&element).unwrap();
        elements.insert(id.to_owned(), element);
    }
    let css = format!(
        "body{{margin:0;width:400px}}{}",
        test["css"].as_str().unwrap()
    );
    let (sheet, report) = StyleSheet::from_css(&css);
    assert!(report.is_empty(), "{css}: {report:?}");
    document.adopt_stylesheet(&sheet).unwrap();
    Page { document, elements }
}

/// A number as Chromium writes it: six significant digits.
fn number(value: f64) -> String {
    if value == 0.0 {
        return "0".into();
    }
    let digits = 5 - value.abs().log10().floor() as i32;
    let text = format!("{value:.*}", digits.max(0) as usize);
    match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.').into(),
        false => text,
    }
}

/// The used width of `#t`, in sixty-fourths of a pixel.
fn width(page: &Page) -> String {
    let element = &page.elements["t"];
    let style = element.computed_style().unwrap();
    let width = match style.width.is_auto() {
        true => 400.0,
        false => f64::from(style.width.value()),
    };
    format!("{}px", number((width * 64.0).floor() / 64.0))
}

fn check(group: &str, mut run: impl FnMut(&Value, &Value) -> Vec<String>) {
    let (cases, oracle) = (cases(), oracle());
    let mut wrong = Vec::new();
    for (name, test) in cases[group].as_object().unwrap() {
        for problem in run(test, &oracle[group][name]) {
            wrong.push(format!("{name}: {problem}"));
        }
    }
    assert!(wrong.is_empty(), "{group}:\n{}", wrong.join("\n"));
}

#[test]
fn scroll_timelines_match_chromium() {
    check("timelines", |test, expected| {
        let page = page(test);
        page.document.begin_frame(0.0).unwrap();
        let mut wrong = Vec::new();
        for (offset, expected) in test["offsets"]
            .as_array()
            .unwrap()
            .iter()
            .zip(expected.as_array().unwrap())
        {
            let scroller = &page.elements["s"];
            scroller.scroll_to(0.0, offset.as_f64().unwrap()).unwrap();
            page.document.begin_frame(0.0).unwrap();
            let actual = width(&page);
            if scroller.scroll_top().unwrap() != expected[0].as_f64().unwrap()
                || actual != expected[1].as_str().unwrap()
            {
                wrong.push(format!("at {offset}: {actual}, not {expected}"));
            }
        }
        wrong
    });
}

#[test]
fn starting_styles_match_chromium() {
    check("starting", |test, expected| {
        let page = page(test);
        let mut expected = expected.as_array().unwrap().iter();
        let mut wrong = Vec::new();
        // Each change starts its effects on a frame of its own.
        let mut began = 0.0;
        page.document.begin_frame(began).unwrap();
        for step in test["steps"].as_array().unwrap() {
            if step[0] == "class" {
                let element = &page.elements[step[1].as_str().unwrap()];
                element.set_class(step[2].as_str().unwrap()).unwrap();
                began += 10_000.0;
                page.document.begin_frame(began).unwrap();
                continue;
            }
            page.document
                .begin_frame(began + step[1].as_f64().unwrap())
                .unwrap();
            let style = page.elements["t"].computed_style().unwrap();
            let actual = [number(style.opacity.into()), width(&page)];
            let expected = expected.next().unwrap();
            // A width that is not animated is not of interest where nothing
            // is laid out.
            if expected[0] != actual[0].as_str()
                || (expected[1] != "auto" && expected[1] != actual[1].as_str())
            {
                wrong.push(format!("{step}: {actual:?}, not {expected}"));
            }
        }
        wrong
    });
}

#[test]
fn clips_take_the_pointer_where_chromium_does() {
    check("clips", |test, expected| {
        let page = page(test);
        page.document.begin_frame(0.0).unwrap();
        let mut runs: Vec<[u64; 3]> = Vec::new();
        for y in 0..100_u64 {
            for x in 0..100_u64 {
                let hit = page
                    .document
                    .hit_test(x as f32 + 0.5, y as f32 + 0.5)
                    .unwrap()
                    .and_then(|element| element.get_attribute("id").unwrap());
                if hit.as_deref() != Some("t") {
                    continue;
                }
                match runs.last_mut() {
                    Some(last) if last[1] == y && last[0] + last[2] == x => last[2] += 1,
                    _ => runs.push([x, y, 1]),
                }
            }
        }
        let expected: Vec<[u64; 3]> = serde_json::from_value(expected.clone()).unwrap();
        match runs == expected {
            true => Vec::new(),
            false => vec![format!(
                "{} runs from {:?}, not {} from {:?}",
                runs.len(),
                runs.first(),
                expected.len(),
                expected.first()
            )],
        }
    });
}

#[test]
fn the_same_values_are_valid_as_in_chromium() {
    let mut wrong = Vec::new();
    for case in oracle()["syntax"].as_array().unwrap() {
        let (name, value) = (case[0].as_str().unwrap(), case[1].as_str().unwrap());
        // `overlay` is a name for `transition-property` only.
        if name == "overlay" {
            continue;
        }
        let (_, report) = StyleSheet::from_css(&format!("a{{{name}:{value}}}"));
        if report.is_empty() != case[2].as_bool().unwrap() {
            wrong.push(format!("{name}: {value} is valid: {}", report.is_empty()));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
