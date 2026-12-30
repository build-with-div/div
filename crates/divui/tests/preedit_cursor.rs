//! Native preedit positions in the three kinds of editor, without a window.
#![cfg(any(
    all(feature = "windows", windows),
    all(feature = "linux", target_os = "linux")
))]
use div::{App, Element, StylePreset};
use div_platform::{PlatformApplication, PlatformEvent};
use std::{cell::RefCell, rc::Rc};

fn check(tag: &str) {
    let mut app = App::builder()
        .style_preset(StylePreset::BROWSER)
        .build()
        .unwrap();
    let doc = app.document().clone();
    let field = Element::create(&doc, tag).unwrap();
    field
        .set_attribute("style", "caret-color:red;color:black;outline:none")
        .unwrap();
    app.event(PlatformEvent::Focused(true)).unwrap();
    if tag == "div" {
        field.set_attribute("contenteditable", "true").unwrap();
    }
    doc.body().append_child(&field).unwrap();
    field.focus().unwrap();
    app.render(0.0).unwrap();
    // The system's input method opens for a caret, so an empty editor needs
    // one before the first key.
    let empty = app.text_input_area().unwrap();
    assert!(
        empty.is_some_and(|area| area.height > 0.0),
        "{tag}: {empty:?}"
    );
    let previews = Rc::new(RefCell::new(Vec::new()));
    let received = previews.clone();
    app.on_platform_event(move |event| {
        if let PlatformEvent::CompositionUpdate(text) = event {
            received.borrow_mut().push(text.clone());
        }
    });
    let log = Rc::new(RefCell::new(Vec::new()));
    for kind in [
        "compositionstart",
        "compositionupdate",
        "beforeinput",
        "input",
        "compositionend",
    ] {
        let events = log.clone();
        let target = field.clone();
        field
            .on(kind, move |e| {
                let value = target
                    .control_value()
                    .unwrap()
                    .unwrap_or_else(|| target.text_content().unwrap());
                if matches!(kind, "beforeinput" | "input") {
                    let info = e.input_info().unwrap();
                    assert!(!e.cancelable());
                    assert!(info.is_composing());
                    assert_eq!(info.input_type().as_str(), "insertCompositionText");
                }
                events.borrow_mut().push((kind, value));
            })
            .unwrap();
    }
    app.event(PlatformEvent::CompositionStart).unwrap();
    let mut areas = Vec::new();
    let mut images = Vec::new();
    for byte in [0, 3, 6] {
        app.preedit("日本".into(), Some((byte, byte))).unwrap();
        app.render(0.0).unwrap();
        areas.push(app.text_input_area().unwrap().unwrap());
        images.push(doc.render_to_bitmap().unwrap());
    }
    assert!(
        areas[0].x < areas[1].x && areas[1].x < areas[2].x,
        "{tag} {areas:?}"
    );
    for (i, area) in areas.iter().enumerate() {
        let other = (i + 1) % 3;
        let x = area.x.round() as usize;
        let red: Vec<_> = images[i]
            .pixels()
            .chunks_exact(4)
            .enumerate()
            .filter(|(_, p)| *p == [255, 0, 0, 255])
            .map(|(at, _)| at % images[i].width() as usize)
            .collect();
        assert!(
            !red.is_empty() && red.iter().all(|column| *column == x),
            "{tag} {area:?} {red:?}"
        );
        assert!(
            (area.y.ceil() as usize..(area.y + area.height).floor() as usize).any(|y| {
                let at = y * images[i].stride() + 4 * x;
                images[i].pixels()[at + 1] < images[other].pixels()[at + 1]
            }),
            "{tag} caret missing at {area:?}"
        );
    }
    app.event(PlatformEvent::CompositionEnd("本".into()))
        .unwrap();
    let value = field
        .control_value()
        .unwrap()
        .unwrap_or_else(|| field.text_content().unwrap());
    assert_eq!(value, "本");
    assert_eq!(previews.borrow().as_slice(), ["日本", "日本", "日本"]);
    let mut expected = vec![("compositionstart", String::new())];
    let mut before = "";
    for after in ["日本", "日本", "日本", "本"] {
        expected.extend([
            ("compositionupdate", before.to_owned()),
            ("beforeinput", before.to_owned()),
            ("input", after.to_owned()),
        ]);
        before = after;
    }
    expected.push(("compositionend", "本".to_owned()));
    assert_eq!(*log.borrow(), expected);
}

#[test]
fn preedit_input() {
    check("input");
}
#[test]
fn preedit_textarea() {
    check("textarea");
}
#[test]
fn preedit_editing_host() {
    check("div");
}

#[test]
fn preedit_range_is_relative_and_does_not_shorten_the_replacement() {
    for tag in ["input", "textarea", "div"] {
        let mut app = App::builder().build().unwrap();
        let doc = app.document().clone();
        let field = Element::create(&doc, tag).unwrap();
        if tag == "div" {
            field.set_attribute("contenteditable", "true").unwrap();
        }
        doc.body().append_child(&field).unwrap();
        field.focus().unwrap();
        doc.dispatch_text_input("before").unwrap();
        app.event(PlatformEvent::CompositionStart).unwrap();
        app.preedit("あ日本".into(), Some((3, 6))).unwrap();
        if tag == "div" {
            assert_eq!(doc.selection().text().unwrap(), "日");
        } else {
            assert_eq!(field.selection().unwrap(), Some((9, 12)));
        }
        app.preedit("に".into(), Some((0, 0))).unwrap();
        doc.dispatch_composition_cancel().unwrap();
        let value = field
            .control_value()
            .unwrap()
            .unwrap_or_else(|| field.text_content().unwrap());
        assert_eq!(value, "before");
    }
}
