//! `details` and its summary, the files an `img` chooses from, lazy images,
//! `output` and hidden inputs against pinned Windows Chromium 147:
//! `tests/fidelity/fixtures/details-and-sources-v1/chromium-windows.json`,
//! which `tools/qualification/capture_details_and_sources_oracle.py` records.
#![cfg(feature = "testing")]

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::prelude::*;
use div::testing::TestApp;
use div::{ColorScheme, Element, Key, LogicalSize, Modifiers, MouseButton, StylePreset};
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
            let file = url.split('.').next()?;
            Some(match (file, file.split_at(1)) {
                ("v100", _) => {
                    br#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50"/>"#.to_vec()
                }
                ("b100", _) => {
                    br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 50"/>"#.to_vec()
                }
                (_, ("p", size)) => {
                    let (width, height) = size.split_once('x')?;
                    png(width.parse().ok()?, height.parse().ok()?)
                }
                (_, ("w", width)) => {
                    let width = width.parse().ok()?;
                    png(width, width / 2)
                }
                _ => return None,
            })
        })
        .unwrap();
    let log: Log = Rc::default();
    for kind in [
        "click", "toggle", "load", "error", "input", "change", "reset",
    ] {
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
        let mut at = app.center_of(&target);
        if id == "summary" {
            // On the summary itself: its marker.
            at.x = 4.0;
        }
        app.pointer_move(at, Modifiers::NONE);
        app.pointer_down(at, MouseButton::Main, Modifiers::NONE);
        app.pointer_up(at, MouseButton::Main, Modifiers::NONE);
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
        let key = if key == "enter" {
            Key::Enter
        } else {
            Key::Space
        };
        app.key_down(Modifiers::NONE, key);
        let events = take(&mut app, &log);
        assert_eq!(events, chrome["down"]["events"], "{case}, down");
        assert_eq!(
            is_open(&app, details),
            chrome["down"]["open"],
            "{case}, down"
        );
        app.key_up(Modifiers::NONE, key);
        let events = take(&mut app, &log);
        assert_eq!(events, chrome["up"]["events"], "{case}, up");
        assert_eq!(is_open(&app, details), chrome["up"]["open"], "{case}, up");
        let scrolls = app.document().document_element().scroll_top().unwrap() > 0.0;
        assert_eq!(json!(scrolls), chrome["scroll"], "{case}, scroll");
    }
}

/// Enter breaks a line in an editable element of the summary, and a space is
/// typed there and opens the element too.
#[test]
fn keys_in_an_editable_element_of_a_summary_do_what_chromium_does() {
    let oracle = oracle();
    let chrome = &oracle["results"]["details"]["editable"];
    for (name, key) in [("enter", Key::Enter), ("space", Key::Space)] {
        let (mut app, log) = page(&oracle["pages"]["editable"]);
        let host = app.by_id("host");
        host.focus().unwrap();
        app.key_down(Modifiers::NONE, key.clone());
        app.key_up(Modifiers::NONE, key);
        take(&mut app, &log);
        assert_eq!(is_open(&app, "details"), chrome[name]["open"], "{name}");
        let nodes = host.child_nodes().unwrap().len();
        let edited = nodes != 1 || host.text_content().unwrap() != "ab";
        assert_eq!(json!(edited), chrome[name]["edited"], "{name}");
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
    assert_eq!(
        take(&mut app, &log),
        chrome["group"][0]["events"],
        "at first"
    );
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
    assert_eq!(
        json!(inserted.is_open().unwrap()),
        chrome["inserted"]["open"]
    );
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

/// What the capture reads of an image.
fn shown(image: &Element) -> Value {
    let rect = image.bounding_rect().unwrap();
    json!({
        "source": image.current_src().unwrap().split('?').next().unwrap(),
        "natural": [image.natural_width().unwrap(), image.natural_height().unwrap()],
        "box": rect.map_or([0.0; 2], |rect| [rect.width, rect.height]),
        "complete": image.complete().unwrap(),
    })
}

/// Whether two JSON values are the same, with `100` and `100.0` one number.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(key, a)| b.get(key).is_some_and(|b| same(a, b)))
        }
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        _ => a == b,
    }
}

#[test]
fn an_image_takes_the_file_that_chromium_takes() {
    let oracle = oracle();
    let mut wrong = Vec::new();
    for (scale, cases) in oracle["results"]["sources"].as_object().unwrap() {
        for (name, rows) in oracle["pages"]["sources"].as_object().unwrap() {
            let (app, _) = page_at(rows, scale.parse().unwrap());
            let div = shown(&images(&app.document().body())[0]);
            if !same(&div, &cases[name]) {
                wrong.push(format!(
                    "{name} at {scale}: {div}, in Chromium {}",
                    cases[name]
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_density_is_chosen_and_makes_the_size_as_in_chromium() {
    let oracle = oracle();
    let pages = &oracle["pages"];
    let densities = |list: &Value| -> Vec<f64> {
        let list = list.as_array().unwrap().iter();
        list.map(|density| density.as_f64().unwrap()).collect()
    };
    let mut wrong = Vec::new();
    for (scale, chrome) in oracle["results"]["densities"].as_object().unwrap() {
        let mut rows = Vec::new();
        for (index, list) in pages["densities"].as_array().unwrap().iter().enumerate() {
            let entries: Vec<_> = densities(list)
                .into_iter()
                .map(|density| format!("w100.png?{index}={density} {density}x"))
                .collect();
            rows.push(json!(["img", {"srcset": entries.join(", ")}, []]));
        }
        let lists = rows.len();
        for file in pages["sizes"]["files"].as_array().unwrap() {
            for density in densities(&pages["sizes"]["densities"]) {
                let srcset = format!("p{}x{}.png?{density} {density}x", file[0], file[1]);
                rows.push(json!(["img", {"srcset": srcset, "style": "display: block"}, []]));
            }
        }
        let (app, _) = page_at(&json!(rows), scale.parse().unwrap());
        let images = images(&app.document().body());
        for (index, image) in images[..lists].iter().enumerate() {
            let source = image.current_src().unwrap();
            let density: f64 = source.split('=').nth(1).unwrap().parse().unwrap();
            if Some(density) != chrome["chosen"][index].as_f64() {
                wrong.push(format!(
                    "{} at {scale}: {density}",
                    pages["densities"][index]
                ));
            }
        }
        for (index, image) in images[lists..].iter().enumerate() {
            let div = shown(image);
            let chrome = &chrome["sizes"][index];
            if !same(&json!([div["natural"], div["box"]]), chrome) {
                let source = image.current_src().unwrap();
                wrong.push(format!("{source} at {scale}: {div}, in Chromium {chrome}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_source_counts_with_the_types_that_chromium_takes() {
    for (kind, taken) in oracle()["results"]["types"].as_object().unwrap() {
        let rows = json!([["picture", {}, [
            ["source", {"srcset": "w200.png", "type": kind}, []],
            ["img", {"src": "w100.png"}, []],
        ]]]);
        let (app, _) = page(&rows);
        let source = images(&app.document().body())[0].current_src().unwrap();
        assert_eq!(json!(source == "w200.png"), *taken, "{kind:?}");
    }
}

/// `auto` is the width of the content box, whatever is around it and however
/// it is drawn.
#[test]
fn auto_sizes_are_chromiums() {
    let oracle = oracle();
    let styles = oracle["pages"]["auto"].as_array().unwrap();
    for (style, chrome) in styles
        .iter()
        .zip(oracle["results"]["auto"].as_array().unwrap())
    {
        let style = style.as_str().unwrap();
        let (app, _) = page(&json!([["img", {
            "loading": "lazy",
            "sizes": "auto",
            "srcset": "w100.png 100w, w200.png 200w, w300.png 300w, w400.png 400w",
            "style": format!("width: 100px; height: 50px; {style}"),
        }, []]]));
        let image = &images(&app.document().body())[0];
        let div = json!([image.current_src().unwrap(), image.natural_width().unwrap()]);
        assert_eq!(div, *chrome, "{style:?}");
    }
}

#[test]
fn a_new_color_scheme_chooses_again() {
    let oracle = oracle();
    let mut rows = oracle["pages"]["sources"]["scheme"].clone();
    rows[0][2][0][1]["id"] = json!("source");
    rows[0][2][1][1]["id"] = json!("image");
    let (mut app, log) = page(&rows);
    let (source, image) = (app.by_id("source"), app.by_id("image"));
    let mut chrome = oracle["results"]["scheme_change"]
        .as_array()
        .unwrap()
        .iter();
    for file in ["w150.png", "missing.png"] {
        source.set_attribute("srcset", file).unwrap();
        take(&mut app, &log);
        for scheme in [ColorScheme::Dark, ColorScheme::Light] {
            app.document().set_color_scheme(scheme).unwrap();
            let events = take(&mut app, &log);
            let mut div = shown(&image);
            div.as_object_mut().unwrap().remove("box");
            div["events"] = events;
            let chrome = chrome.next().unwrap();
            assert!(same(&div, chrome), "{file}, {scheme:?}: {div}, {chrome}");
        }
    }
}

#[test]
fn a_new_window_size_chooses_again() {
    let oracle = oracle();
    let (mut app, log) = page(&oracle["pages"]["resized"]);
    take(&mut app, &log);
    let chrome = oracle["results"]["resized"].as_array().unwrap();
    let widths = oracle["pages"]["resized_widths"].as_array().unwrap();
    let mut widths: Vec<_> = widths.iter().map(|width| width.as_f64().unwrap()).collect();
    widths.insert(0, 800.0);
    for (width, chrome) in widths.into_iter().zip(chrome) {
        app.resize(LogicalSize::new(width, 600.0));
        let mut events = take(&mut app, &log);
        let events = events.as_array_mut().unwrap();
        events.sort_by_key(Value::to_string);
        let images: Vec<_> = images(&app.document().body())
            .iter()
            .map(|image| {
                let image = shown(image);
                json!([image["source"], image["natural"][0], image["natural"][1]])
            })
            .collect();
        assert_eq!(json!(images), chrome["images"], "{width}");
        assert_eq!(json!(events), chrome["events"], "{width}");
    }
}

/// The page of a case of `pages.lazy`, as the capture builds it.
fn lazy_rows(case: &Value) -> Value {
    let side = case[1].as_str().unwrap();
    let other = if side == "top" { "left" } else { "top" };
    let mut places: Vec<u64> = Vec::new();
    for range in case[3].as_array().unwrap() {
        let [start, stop, step] = [0, 1, 2].map(|index| range[index].as_u64().unwrap());
        places.extend((start..stop).step_by(step as usize));
    }
    places.sort_unstable();
    places.dedup();
    let images: Vec<_> = places
        .into_iter()
        .map(|at| {
            let style = format!(
                "position: absolute; {side}: {at}px; {other}: 0; width: {}px; height: {}px",
                case[2][0], case[2][1]
            );
            json!(["img", {
                "id": format!("i{at}"),
                "src": format!("w100.png?{at}"),
                "loading": "lazy",
                "style": style,
            }, []])
        })
        .collect();
    json!([["div", {"style": case[0]}, images]])
}

/// The numbers of the images that are there.
fn loaded(app: &TestApp) -> Value {
    json!(images(&app.document().body())
        .into_iter()
        .filter(|image| image.complete().unwrap())
        .map(|image| image.get_attribute("id").unwrap().unwrap()[1..]
            .parse()
            .unwrap())
        .collect::<Vec<u64>>())
}

#[test]
fn lazy_images_load_at_chromiums_distance() {
    let oracle = oracle();
    let chrome = &oracle["results"]["lazy"];
    for (name, case) in oracle["pages"]["lazy"].as_object().unwrap() {
        let (app, _) = page(&lazy_rows(case));
        assert_eq!(loaded(&app), chrome[name], "{name}");
    }

    let (mut app, _) = page(&lazy_rows(&json!(["", "top", [10, 10], [[0, 9000, 100]]])));
    app.document()
        .document_element()
        .scroll_to(0.0, 5000.0)
        .unwrap();
    app.advance_frames(3, 16.0);
    assert_eq!(loaded(&app), chrome["scrolled"]);
    let last = app.by_id("i8900");
    last.set_attribute("loading", "eager").unwrap();
    app.advance_frames(3, 16.0);
    assert_eq!(json!(last.complete().unwrap()), chrome["eager"]);

    let (mut app, _) = page(&json!([
        ["img", {"id": "i0", "src": "w50.png", "loading": "lazy", "style": "display: none"}, []],
        ["img", {"id": "i1", "src": "w100.png", "loading": "lazy"}, []],
    ]));
    assert_eq!(loaded(&app), chrome["unsized"]);
    app.by_id("i0")
        .set_attribute("style", "display: inline")
        .unwrap();
    app.advance_frames(3, 16.0);
    assert_eq!(loaded(&app), chrome["shown"]);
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
fn a_reset_leaves_an_output_that_code_gave_no_value() {
    let oracle = oracle();
    let (app, _) = page(&oracle["pages"]["output_kept"]);
    app.by_id("form").reset().unwrap();
    let nodes = app.by_id("output").child_nodes().unwrap();
    let names: Vec<_> = nodes
        .iter()
        .map(|node| match node.as_element() {
            Some(element) => element.local_name().unwrap().unwrap(),
            None => "#text".to_owned(),
        })
        .collect();
    assert_eq!(json!(names), oracle["results"]["output"]["kept"]);
}

/// Text that a signal gives goes on after a reset.
#[test]
fn dynamic_text_in_an_output_goes_on_after_a_reset() {
    let slot = Rc::new(RefCell::new(None));
    let kept = slot.clone();
    let mut app = TestApp::new(LogicalSize::new(200.0, 100.0)).mount(move || {
        let percent = create_signal(1);
        *kept.borrow_mut() = Some(percent);
        view! { <form id="form"><output id="output">{percent.get()}</output></form> }
    });
    let percent = slot.borrow().unwrap();
    percent.set(2);
    app.advance_frame(16.0);
    app.by_id("form").reset().unwrap();
    percent.set(3);
    app.advance_frame(16.0);
    assert_eq!(app.by_id("output").text_content().unwrap(), "3");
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
