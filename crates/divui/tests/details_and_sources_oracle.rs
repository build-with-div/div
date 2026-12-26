//! `details` and its summary, the files an `img` chooses from, lazy images,
//! `output` and hidden inputs against pinned Windows Chromium 147:
//! `tests/fidelity/fixtures/details-and-sources-v1/chromium-windows.json`,
//! which `tools/qualification/capture_details_and_sources_oracle.py` records.
#![cfg(feature = "testing")]

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::testing::TestApp;
use div::{Element, Key, LogicalSize, Modifiers, StylePreset};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::rc::Rc;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/details-and-sources-v1/chromium-windows.json");

fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap()
}

type Log = Rc<RefCell<Vec<Value>>>;

/// A PNG file of one colour, with its pixels stored and not compressed.
fn png(width: u32, height: u32) -> Vec<u8> {
    let crc = |bytes: &[u8]| {
        !bytes.iter().fold(!0_u32, |crc, byte| {
            (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
                (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg())
            })
        })
    };
    let row = 1 + width as usize * 3;
    let mut data = vec![0x78, 0x01];
    let (mut a, mut b) = (1_u32, 0_u32);
    for line in 0..height {
        let bytes = vec![0_u8; row];
        for byte in &bytes {
            a = (a + u32::from(*byte)) % 65521;
            b = (b + a) % 65521;
        }
        data.push(u8::from(line + 1 == height));
        data.extend((row as u16).to_le_bytes());
        data.extend((!(row as u16)).to_le_bytes());
        data.extend(bytes);
    }
    data.extend((b << 16 | a).to_be_bytes());
    let mut header = Vec::new();
    header.extend(width.to_be_bytes());
    header.extend(height.to_be_bytes());
    header.extend([8, 2, 0, 0, 0]);
    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    for (kind, data) in [(b"IHDR", header), (b"IDAT", data), (b"IEND", Vec::new())] {
        file.extend((data.len() as u32).to_be_bytes());
        let body = [&kind[..], &data].concat();
        file.extend(&body);
        file.extend(crc(&body).to_be_bytes());
    }
    file
}

/// The capture's rows: `[tag, attributes, children]`, or text.
fn build(app: &TestApp, parent: &Element, rows: &Value) {
    for row in rows.as_array().unwrap() {
        if let Some(text) = row.as_str() {
            parent.append_text_node(text).unwrap();
            continue;
        }
        let element = Element::create(app.document(), row[0].as_str().unwrap()).unwrap();
        for (name, value) in row[1].as_object().unwrap() {
            element
                .set_attribute(name, value.as_str().unwrap())
                .unwrap();
        }
        build(app, &element, &row[2]);
        parent.append_child(&element).unwrap();
    }
}

fn page_at(rows: &Value, scale: f64) -> (TestApp, Log) {
    let app = TestApp::new(LogicalSize::new(800.0, 600.0))
        .scale(scale)
        .style_preset(StylePreset::BROWSER);
    let document = app.document().clone();
    document
        .set_resource_provider(|url: &str| {
            let width = url.strip_prefix('w')?.split('.').next()?.parse().ok()?;
            Some(png(width, width / 2))
        })
        .unwrap();
    let log: Log = Rc::default();
    for kind in ["click", "toggle", "load", "error", "input", "change", "reset"] {
        let log = log.clone();
        document
            .on_capture(kind, move |event| {
                let target = event.target().unwrap();
                let Some(id) = target.get_attribute("id").unwrap() else {
                    return;
                };
                log.borrow_mut().push(if kind == "toggle" {
                    json!([kind, id, event.old_state, event.new_state])
                } else {
                    json!([kind, id])
                });
            })
            .unwrap();
    }
    document
        .body()
        .set_attribute("style", "margin: 0; font: 16px/20px sans-serif")
        .unwrap();
    build(&app, &document.body(), rows);
    let mut app = app;
    app.advance_frames(3, 16.0);
    (app, log)
}

fn page(rows: &Value) -> (TestApp, Log) {
    page_at(rows, 1.0)
}

fn take(app: &mut TestApp, log: &Log) -> Value {
    app.advance_frames(2, 16.0);
    json!(std::mem::take(&mut *log.borrow_mut()))
}

fn is_open(app: &TestApp, id: &str) -> Value {
    json!(app.by_id(id).is_open().unwrap())
}

#[test]
fn a_click_in_a_summary_does_what_chromium_does() {
    let oracle = oracle();
    for (id, chrome) in oracle["results"]["details"]["clicks"].as_object().unwrap() {
        let (mut app, log) = page(&oracle["pages"]["summary"]);
        log.borrow_mut().clear();
        let target = app.by_id(id);
        app.click(&target);
        assert_eq!(take(&mut app, &log), chrome["events"], "{id}");
        assert_eq!(is_open(&app, "details"), chrome["open"], "{id}");
    }
}

#[test]
fn enter_and_space_open_what_has_the_focus() {
    let oracle = oracle();
    for (case, chrome) in oracle["results"]["details"]["keys"].as_object().unwrap() {
        let [focus, key, cancelled] = case.split(' ').collect::<Vec<_>>()[..] else {
            panic!("{case}");
        };
        let (mut app, log) = page(&oracle["pages"]["summary"]);
        let details = if focus == "bare" { "bare" } else { "details" };
        app.by_id(focus).focus().unwrap();
        if cancelled != "plain" {
            app.document()
                .on_capture(cancelled, |event| event.prevent_default())
                .unwrap();
        }
        log.borrow_mut().clear();
        let key = if key == "enter" { Key::Enter } else { Key::Space };
        app.key_down(Modifiers::NONE, key);
        let events = take(&mut app, &log);
        assert_eq!(events, chrome["down"]["events"], "{case}, down");
        assert_eq!(is_open(&app, details), chrome["down"]["open"], "{case}, down");
        app.key_up(Modifiers::NONE, key);
        let events = take(&mut app, &log);
        assert_eq!(events, chrome["up"]["events"], "{case}, up");
        assert_eq!(is_open(&app, details), chrome["up"]["open"], "{case}, up");
        let scrolls = app.document().document_element().scroll_top().unwrap() > 0.0;
        assert_eq!(json!(scrolls), chrome["scroll"], "{case}, scroll");
    }
}

#[test]
fn one_details_of_a_group_is_open() {
    let oracle = oracle();
    let chrome = &oracle["results"]["details"];
    let (mut app, log) = page(&oracle["pages"]["group"]);
    let state = |app: &TestApp| {
        json!(["a", "b", "c", "d", "e"]
            .into_iter()
            .filter(|id| app.by_id(id).is_open().unwrap())
            .collect::<Vec<_>>())
    };
    assert_eq!(take(&mut app, &log), chrome["group"][0]["events"], "at first");
    assert_eq!(state(&app), chrome["group"][0]["open"], "at first");
    let steps = oracle["pages"]["group_steps"].as_array().unwrap();
    for (index, step) in steps.iter().enumerate() {
        for change in step.as_array().unwrap() {
            let element = app.by_id(change[0].as_str().unwrap());
            let name = change[1].as_str().unwrap();
            match change[2].as_str() {
                Some(value) => element.set_attribute(name, value).unwrap(),
                None => drop(element.remove_attribute(name).unwrap()),
            }
        }
        let expected = &chrome["group"][index + 1];
        assert_eq!(take(&mut app, &log), expected["events"], "{step}");
        assert_eq!(state(&app), expected["open"], "{step}");
    }
    let inserted = Element::create(app.document(), "details").unwrap();
    for (name, value) in [("id", "inserted"), ("name", "g"), ("open", "")] {
        inserted.set_attribute(name, value).unwrap();
    }
    app.document().body().append_child(&inserted).unwrap();
    assert_eq!(take(&mut app, &log), chrome["inserted"]["events"]);
    assert_eq!(json!(inserted.is_open().unwrap()), chrome["inserted"]["open"]);
}

/// The `img` elements in tree order.
fn images(parent: &Element) -> Vec<Element> {
    let mut found = Vec::new();
    let mut next = parent.first_child().unwrap();
    while let Some(child) = next {
        if child.local_name().unwrap().as_deref() == Some("img") {
            found.push(child.clone());
        }
        found.extend(images(&child));
        next = child.next_sibling().unwrap();
    }
    found
}

#[test]
fn an_image_takes_the_file_that_chromium_takes() {
    let oracle = oracle();
    let mut wrong = Vec::new();
    for (scale, cases) in oracle["results"]["sources"].as_object().unwrap() {
        for (name, rows) in oracle["pages"]["sources"].as_object().unwrap() {
            let (app, _) = page_at(rows, scale.parse().unwrap());
            let image = images(&app.document().body()).remove(0);
            let rect = image.bounding_rect().unwrap();
            let div = json!({
                "source": image.current_src().unwrap(),
                "natural": [image.natural_width().unwrap(), image.natural_height().unwrap()],
                "box": rect.map_or([0.0; 2], |rect| [rect.width, rect.height]),
                "complete": image.complete().unwrap(),
            });
            let chrome = &cases[name];
            let close = |axis: usize| {
                let value = |own: &Value| own["box"][axis].as_f64().unwrap();
                (value(&div) - value(chrome)).abs() < 0.02
            };
            if ["source", "natural", "complete"]
                .iter()
                .any(|key| div[key] != chrome[key])
                || !close(0)
                || !close(1)
            {
                wrong.push(format!("{name} at {scale}: {div}, in Chromium {chrome}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn lazy_images_load_at_chromiums_distance() {
    let chrome = &oracle()["results"]["lazy"];
    let mut rows = Vec::new();
    let image = |prefix: &str, top: i32, left: i32| {
        json!(["img", {
            "id": format!("{prefix}{top}"),
            "src": format!("w100.png?{prefix}{top}"),
            "loading": "lazy",
            "style": format!(
                "position: absolute; top: {top}px; left: {left}px; width: 10px; height: 10px"
            ),
        }, []])
    };
    rows.extend((0..=6000).step_by(50).map(|top| image("i", top, 0)));
    let nested: Vec<_> = (0..=6000)
        .step_by(50)
        .map(|top| image("n", top, 0))
        .collect();
    rows.push(json!(["div", {
        "style": "position: absolute; left: 100px; top: 0; width: 100px; height: 100px; overflow: auto"
    }, nested]));
    rows.push(json!(["img", {"id": "none", "src": "w50.png", "loading": "lazy", "style": "display: none"}, []]));
    rows.push(json!(["img", {"id": "unsized", "src": "w50.png", "loading": "lazy"}, []]));
    let (mut app, _) = page(&json!(rows));
    app.advance_frames(3, 16.0);
    let loaded: Vec<_> = images(&app.document().body())
        .into_iter()
        .filter(|image| image.complete().unwrap())
        .map(|image| image.get_attribute("id").unwrap().unwrap())
        .collect();
    assert_eq!(json!(loaded), chrome["loaded"]);
    app.by_id("i6000").set_attribute("loading", "eager").unwrap();
    app.by_id("none")
        .set_attribute("style", "display: inline")
        .unwrap();
    app.advance_frames(3, 16.0);
    let changed = ["i6000", "none"].map(|id| app.by_id(id).complete().unwrap());
    assert_eq!(json!(changed), chrome["changed"]);
}

#[test]
fn an_output_has_a_value_and_a_default() {
    let oracle = oracle();
    let chrome = &oracle["results"]["output"];
    let (app, _) = page(&oracle["pages"]["output"]);
    let (output, outside) = (app.by_id("output"), app.by_id("outside"));
    let state = || {
        json!([&output, &outside].map(|element| {
            [
                element.text_content().unwrap(),
                element.control_value().unwrap().unwrap(),
                element.default_value().unwrap(),
            ]
        }))
    };
    let form = app.by_id("form");
    let steps: [&dyn Fn(); 9] = [
        &|| output.set_control_value("one").unwrap(),
        &|| output.set_default_value("default").unwrap(),
        &|| output.set_control_value("two").unwrap(),
        &|| form.reset().unwrap(),
        &|| output.set_default_value("shown").unwrap(),
        &|| outside.set_text("typed").unwrap(),
        &|| form.reset().unwrap(),
        &|| outside.set_control_value("").unwrap(),
        &|| form.reset().unwrap(),
    ];
    assert_eq!(state(), chrome["steps"][0]);
    for (index, step) in steps.iter().enumerate() {
        step();
        assert_eq!(state(), chrome["steps"][index + 1], "step {index}");
    }
}

#[test]
fn a_hidden_input_has_no_box_with_any_preset() {
    let chrome = &oracle()["results"]["hidden"];
    for preset in [StylePreset::NONE, StylePreset::BROWSER] {
        for (case, style) in [
            ("plain", ""),
            ("block", "display: block"),
            ("important", "display: block !important"),
        ] {
            let app = TestApp::new(LogicalSize::new(200.0, 100.0)).style_preset(preset);
            let field = Element::create(app.document(), "input").unwrap();
            field.set_attribute("type", "hidden").unwrap();
            field.set_attribute("style", style).unwrap();
            app.document().body().append_child(&field).unwrap();
            let display = || format!("{:?}", field.computed_style().unwrap().display);
            assert_eq!(chrome[case], "none");
            assert_eq!(display(), "None", "{case}");
            assert_eq!(field.bounding_rect().unwrap(), None, "{case}");
            field.set_attribute("type", "text").unwrap();
            assert_ne!(chrome[format!("{case}_text")], "none");
            assert_ne!(display(), "None", "{case}");
        }
    }
}
