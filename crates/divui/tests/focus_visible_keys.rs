//! Pointer focus followed by a named key, including the key's own modifier bit.

use div::prelude::*;
use div::{Key, PointerInput, PointerInputKind};
use serde_json::Value;

div::stylesheet!(states {
    :focus-visible { flex-shrink: 7 }
});

fn clicked(kind: &str) -> (Document, Element) {
    let doc = Document::new(400, 300).unwrap();
    doc.adopt_stylesheet(&states::SHEET).unwrap();
    let tag = match kind {
        "button" => "button",
        "link" => "a",
        "tabindex-div" => "div",
        "checkbox" => "input",
        _ => unreachable!(),
    };
    let target = Element::create(&doc, tag).unwrap();
    match kind {
        "link" => {
            target.set_attribute("href", "#nowhere").unwrap();
            target.set_text("a link").unwrap();
            target.on("click", |e| e.prevent_default()).unwrap();
        }
        "tabindex-div" => target.set_attribute("tabindex", "0").unwrap(),
        "checkbox" => target.set_attribute("type", "checkbox").unwrap(),
        _ => {}
    }
    target
        .apply_style(&style! {
            position: absolute; left: 20px; top: 20px; width: 100px; height: 30px;
        })
        .unwrap();
    doc.body().append_child(&target).unwrap();
    doc.update_all().unwrap();
    for phase in [PointerInputKind::Down, PointerInputKind::Up] {
        doc.dispatch_pointer_input(PointerInput::mouse(phase, 30.0, 35.0))
            .unwrap();
    }
    doc.update_all().unwrap();
    assert!(target.has_focus().unwrap(), "{kind}");
    assert!(!visible(&target), "{kind}");
    (doc, target)
}

fn visible(target: &Element) -> bool {
    target.computed_style().unwrap().flex_shrink == 7.0
}

#[test]
fn click_then_key_matches_the_recorded_matrix() {
    let matrix: Value = serde_json::from_str(include_str!(
        "../../../tests/fidelity/fixtures/focus-visible-matrix-v1/chromium-linux.json"
    ))
    .unwrap();
    let mut differences = Vec::new();
    for kind in ["button", "link", "tabindex-div", "checkbox"] {
        for (name, key) in [
            ("Control", Key::Control),
            ("Alt", Key::Alt),
            ("Meta", Key::Meta),
            ("Shift", Key::Shift),
            ("a", Key::Char('a')),
        ] {
            let name = format!("{kind}/click-then-{name}");
            let case = matrix["cases"]
                .as_array()
                .unwrap()
                .iter()
                .find(|case| case["name"] == name)
                .unwrap();
            let (doc, target) = clicked(kind);
            for phase in [KeyEventType::Down, KeyEventType::Up] {
                doc.dispatch_key(phase, key, Modifiers::NONE, false)
                    .unwrap();
            }
            doc.update_all().unwrap();
            assert!(target.has_focus().unwrap(), "{name}");
            if visible(&target) != case["states"][2][1].as_bool().unwrap() {
                differences.push(name);
            }
        }
    }
    assert!(differences.is_empty(), "{differences:?}");
}

#[test]
fn shortcut_keeps_pointer_focus_until_an_unmodified_key() {
    for modifier in [Modifiers::CTRL, Modifiers::ALT, Modifiers::META] {
        let (doc, target) = clicked("button");
        for flags in [modifier | Modifiers::SHIFT, Modifiers::NONE, modifier] {
            for phase in [KeyEventType::Down, KeyEventType::Up] {
                doc.dispatch_key(phase, Key::Char('a'), flags, false)
                    .unwrap();
            }
            doc.update_all().unwrap();
            assert_eq!(visible(&target), flags != (modifier | Modifiers::SHIFT));
        }
    }
}
