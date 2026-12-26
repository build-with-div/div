//! Which style changes ask for a new look at what is under a resting pointer
//! (`Engine::take_content_moved`), on every way a style can change.
//!
//! The answers are the recorded ones of
//! `tests/fidelity/fixtures/touch-and-caret-v1/hover.json`: at the next frame
//! after such a change pinned Chromium 147 moves the hover, or leaves it until
//! the mouse moves. `touch_and_caret_oracle.rs` replays them.
use div_dom::ElementTag;
use div_engine::{Engine, NodeHandle, ViewportMetrics};
use div_style::selector_parser::parse_selector_list;
use div_style::stylesheet::{CascadeOrigin, StyleRule, StyleSheet};
use div_style::{parse_style_attribute, Declaration, Style};

/// The recorded scenario, a property and a value, and whether hover follows.
/// `resize_inside` and `elsewhere_color` also set `pointer-events: none` there,
/// which shows whether Chromium looked again.
const CHANGES: [(&str, &str, &str, bool); 9] = [
    ("z_index", "z-index", "1", true),
    ("clip_path", "clip-path", "inset(60px)", true),
    ("transform", "transform", "translateX(150px)", true),
    ("move_away", "left", "150px", true),
    ("hide", "display", "none", true),
    ("resize_inside", "width", "60px", true),
    ("invisible", "visibility", "hidden", false),
    ("no_pointer", "pointer-events", "none", false),
    ("elsewhere_color", "background-color", "red", false),
];

const BOX: &str = "position: absolute; left: 0px; top: 0px; width: 100px; height: 100px";

fn style(text: &str) -> Style {
    let parsed = parse_style_attribute(text);
    assert!(parsed.dropped.is_empty(), "{:?}", parsed.dropped);
    let style = parsed
        .declarations
        .into_iter()
        .map(|declaration| Declaration {
            property: declaration.property,
            value: declaration.value,
        })
        .collect();
    parsed.custom.iter().fold(style, |style: Style, custom| {
        let custom = &custom.declaration;
        style.with_custom_property(custom.name().clone(), custom.value().clone())
    })
}

/// Two boxes at one place, and nothing left to look at.
fn page(sheet: &StyleSheet, second: &str) -> (Engine, NodeHandle) {
    let mut engine =
        Engine::new(ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap()).unwrap();
    engine.adopt_style_sheet(sheet).unwrap();
    let root = engine.root();
    let boxes = [BOX, second].map(|text| {
        let node = engine.create_native_element(ElementTag::Div).unwrap();
        engine.append_child(root, node).unwrap();
        engine.apply_style(node, &style(text)).unwrap();
        node
    });
    engine.update().unwrap();
    engine.take_content_moved();
    assert!(!engine.take_content_moved());

    (engine, boxes[1])
}

#[test]
fn hover_follows_a_style_change_on_every_way_a_style_can_change() {
    let mut wrong = Vec::new();
    for (scenario, property, value, follows) in CHANGES {
        let declaration = style(&format!("{property}: {value}"));
        let sheet = StyleSheet::new(CascadeOrigin::Author).with_rule(StyleRule::new(
            parse_selector_list(".on", None).unwrap(),
            declaration.clone(),
        ));
        // The rule has to win over the box's own declarations.
        let rule_box: String = BOX
            .split("; ")
            .filter(|own| !own.starts_with(property))
            .map(|own| format!("{own}; "))
            .collect();
        for way in ["property", "block", "rule"] {
            let own = if way == "rule" { &rule_box } else { BOX };
            let (mut engine, node) = page(&sheet, own);
            match way {
                "property" => {
                    for declaration in declaration.declarations() {
                        engine
                            .set_property(node, declaration.property, declaration.value.clone())
                            .unwrap();
                    }
                }
                "block" => assert!(engine.apply_style(node, &declaration).unwrap()),
                _ => engine.set_attribute(node, "class", "on").unwrap(),
            }
            engine.update().unwrap();
            if engine.take_content_moved() != follows {
                wrong.push(format!(
                    "{scenario}: {property}: {value} by {way}: recorded {follows}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// The same change through a custom property that the box's style reads.
#[test]
fn hover_follows_a_custom_property_that_orders_or_clips_a_box() {
    for (own, before, after) in [
        ("z-index: var(--change)", "--change: 0", "--change: 1"),
        (
            "clip-path: var(--change)",
            "--change: none",
            "--change: inset(60px)",
        ),
    ] {
        let sheet = StyleSheet::new(CascadeOrigin::Author);
        let (mut engine, node) = page(&sheet, &format!("{BOX}; {own}"));
        engine.apply_style(node, &style(before)).unwrap();
        engine.update().unwrap();
        engine.take_content_moved();
        engine.apply_style(node, &style(after)).unwrap();
        engine.update().unwrap();
        assert!(engine.take_content_moved(), "{own}");
    }
}
