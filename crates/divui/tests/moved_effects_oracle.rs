//! The moved-effects-v1 oracle: what a move in the tree does to a transition
//! or an animation that is halfway, as pinned Chromium 147 does it. An
//! element that `append_child` or `insert_before` moves loses its effects and
//! has its new style at once; `move_before` lets them run on.

use div::{Document, Element, Node};
use div_style::stylesheet::StyleSheet;
use std::cell::RefCell;
use std::rc::Rc;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/moved-effects-v1/chromium-linux.json");

fn append(document: &Document, parent: &Element, id: &str) -> Element {
    let element = Element::create(document, "div").unwrap();
    element.set_attribute("id", id).unwrap();
    parent.append_child(&element).unwrap();
    element
}

#[test]
fn a_move_ends_or_keeps_the_effects_as_in_chromium() {
    let oracle: serde_json::Value = serde_json::from_str(ORACLE).unwrap();
    assert_eq!(oracle["chromium"], "147.0.7727.50");
    let mut different = Vec::new();
    for (name, case) in oracle["results"].as_object().unwrap() {
        let document = Document::new(640, 360).unwrap();
        let sheet = StyleSheet::parse(oracle["sheet"].as_str().unwrap()).unwrap();
        document.adopt_stylesheet(&sheet).unwrap();
        let (a, b) = (
            append(&document, &document.body(), "a"),
            append(&document, &document.body(), "b"),
        );
        let moved = append(&document, &a, "t");
        let inside = append(&document, &moved, "i");
        append(&document, &a, "last");
        let events = Rc::new(RefCell::new(Vec::new()));
        for kind in ["transition", "animation"] {
            for event in ["run", "start", "end", "cancel"] {
                let events = Rc::clone(&events);
                let kind = format!("{kind}{event}");
                if kind == "animationrun" {
                    continue;
                }
                let seen = kind.clone();
                document
                    .on(&kind, move |_| events.borrow_mut().push(seen.clone()))
                    .unwrap();
            }
        }
        let widths =
            || [&moved, &inside].map(|element| element.bounding_rect().unwrap().unwrap().width);
        document.begin_frame(0.0).unwrap();
        let effect = case["effect"].as_str().unwrap();
        moved.set_attribute("class", effect).unwrap();
        document.begin_frame(16.0).unwrap();
        document.begin_frame(66.0).unwrap();
        let before = widths();
        let parent = if case["parent"] == "a" { &a } else { &b };
        match case["method"].as_str().unwrap() {
            "appendChild" => parent.append_child(&moved).unwrap(),
            "insertBefore" => {
                parent.insert_node_before(&moved, None).unwrap();
            }
            "moveBefore" => parent.move_before(&moved, None::<&Node>).unwrap(),
            other => panic!("{other}"),
        }
        let after = widths();
        document.begin_frame(66.0).unwrap();
        let later = widths();
        for (part, div) in [("before", before), ("after", after), ("later", later)] {
            let chromium: [f32; 2] = serde_json::from_value(case[part].clone()).unwrap();
            if div != chromium {
                different.push(format!(
                    "{name}, {part}: Chromium {chromium:?}, Div {div:?}"
                ));
            }
        }
        let chromium: Vec<String> = serde_json::from_value(case["events"].clone()).unwrap();
        if *events.borrow() != chromium {
            let events = events.borrow();
            different.push(format!("{name}: Chromium {chromium:?}, Div {events:?}"));
        }
    }
    assert!(different.is_empty(), "{}", different.join("\n"));
}
