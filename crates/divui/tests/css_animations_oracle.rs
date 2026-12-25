//! The css-animations-v1 oracle: Div runs CSS transitions and CSS animations
//! as pinned Chromium 147 does.
//!
//! `tools/qualification/capture_css_animations_oracle.py` plays each case of
//! `tests/fidelity/fixtures/css-animations-v1/` on a clock and records
//! `getComputedStyle` at fixed times, and records the events of six more
//! cases. This test plays the same steps with `Document::begin_frame`.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use div::typed_style::stylesheet::StyleSheet;
use div::typed_style::{
    BoxShadow, Color, ContentPosition, RendererStyleValue, StyleProperty, StyleValue, Visibility,
};
use div::{stylesheet, ComputedStyle, Document, Element};
use serde_json::Value;

stylesheet!(
    animation_and_transition,
    "../../tests/fidelity/fixtures/css-animations-v1/animation-and-transition.css"
);
stylesheet!(
    animation_composition,
    "../../tests/fidelity/fixtures/css-animations-v1/animation-composition.css"
);
stylesheet!(
    animation_direction_fill,
    "../../tests/fidelity/fixtures/css-animations-v1/animation-direction-fill.css"
);
stylesheet!(
    animation_important,
    "../../tests/fidelity/fixtures/css-animations-v1/animation-important.css"
);
stylesheet!(
    animation_pulse,
    "../../tests/fidelity/fixtures/css-animations-v1/animation-pulse.css"
);
stylesheet!(
    animation_rename,
    "../../tests/fidelity/fixtures/css-animations-v1/animation-rename.css"
);
stylesheet!(
    animation_two,
    "../../tests/fidelity/fixtures/css-animations-v1/animation-two.css"
);
stylesheet!(
    animation_values,
    "../../tests/fidelity/fixtures/css-animations-v1/animation-values.css"
);
stylesheet!(
    animation_var_em_inherit,
    "../../tests/fidelity/fixtures/css-animations-v1/animation-var-em-inherit.css"
);
stylesheet!(
    display_none,
    "../../tests/fidelity/fixtures/css-animations-v1/display-none.css"
);
stylesheet!(
    linear_function,
    "../../tests/fidelity/fixtures/css-animations-v1/linear-function.css"
);
stylesheet!(
    transition_allow_discrete,
    "../../tests/fidelity/fixtures/css-animations-v1/transition-allow-discrete.css"
);
stylesheet!(
    transition_first_style,
    "../../tests/fidelity/fixtures/css-animations-v1/transition-first-style.css"
);
stylesheet!(
    transition_inherited,
    "../../tests/fidelity/fixtures/css-animations-v1/transition-inherited.css"
);
stylesheet!(
    transition_not_interpolable,
    "../../tests/fidelity/fixtures/css-animations-v1/transition-not-interpolable.css"
);
stylesheet!(
    transition_over_important,
    "../../tests/fidelity/fixtures/css-animations-v1/transition-over-important.css"
);
stylesheet!(
    transition_retargeted,
    "../../tests/fidelity/fixtures/css-animations-v1/transition-retargeted.css"
);
stylesheet!(
    transition_reversed,
    "../../tests/fidelity/fixtures/css-animations-v1/transition-reversed.css"
);
stylesheet!(
    transition_reversed_eased,
    "../../tests/fidelity/fixtures/css-animations-v1/transition-reversed-eased.css"
);
// `transition-shadow.css` without its `box-shadow` declarations, which
// `stylesheet!` does not read yet: `set_shadow` declares them.
stylesheet!(transition_shadow {
    #t {
        transition-duration: .2s;
        transition-timing-function: linear;
        transition-property: color, box-shadow, visibility;
        visibility: hidden;
    }
    #t.on { visibility: visible }
});
stylesheet!(
    transition_shorthand_names,
    "../../tests/fidelity/fixtures/css-animations-v1/transition-shorthand-names.css"
);
stylesheet!(
    transition_values,
    "../../tests/fidelity/fixtures/css-animations-v1/transition-values.css"
);
stylesheet!(event_transition {
    #t { width: 0px; height: 0px; padding: 0px;
        transition: width 200ms linear 50ms, height 100ms linear -20ms, padding 100ms linear }
    #t.on { width: 10px; height: 10px; padding: 5px }
});
stylesheet!(event_transition_corner {
    #t { border-radius: 0px; transition: border-radius 100ms linear }
    #t.on { border-radius: 9px }
});
stylesheet!(event_transition_cancel {
    #t { width: 0px; transition: width 400ms linear }
    #t.on { width: 10px }
    #t.off { display: none }
});
stylesheet!(event_transition_retarget {
    #t { width: 0px; transition: width 200ms linear }
    #t.a { width: 100px }
    #t.b { width: 300px }
});
stylesheet!(event_animation {
    @keyframes a { to { width: 9px } }
    #t.on { animation: a 200ms linear -50ms 3 alternate }
});
stylesheet!(event_animation_cancel {
    @keyframes a { to { width: 9px } }
    @keyframes empty { }
    #t.on { animation: a 1s linear, empty 100ms }
});

fn sheets() -> Vec<(&'static str, &'static StyleSheet)> {
    vec![
        (
            "animation-and-transition",
            &*animation_and_transition::SHEET,
        ),
        ("animation-composition", &*animation_composition::SHEET),
        (
            "animation-direction-fill",
            &*animation_direction_fill::SHEET,
        ),
        ("animation-important", &*animation_important::SHEET),
        ("animation-pulse", &*animation_pulse::SHEET),
        ("animation-rename", &*animation_rename::SHEET),
        ("animation-two", &*animation_two::SHEET),
        ("animation-values", &*animation_values::SHEET),
        (
            "animation-var-em-inherit",
            &*animation_var_em_inherit::SHEET,
        ),
        ("display-none", &*display_none::SHEET),
        ("linear-function", &*linear_function::SHEET),
        (
            "transition-allow-discrete",
            &*transition_allow_discrete::SHEET,
        ),
        ("transition-first-style", &*transition_first_style::SHEET),
        ("transition-inherited", &*transition_inherited::SHEET),
        (
            "transition-not-interpolable",
            &*transition_not_interpolable::SHEET,
        ),
        (
            "transition-over-important",
            &*transition_over_important::SHEET,
        ),
        ("transition-retargeted", &*transition_retargeted::SHEET),
        ("transition-reversed", &*transition_reversed::SHEET),
        (
            "transition-reversed-eased",
            &*transition_reversed_eased::SHEET,
        ),
        ("transition-shadow", &*transition_shadow::SHEET),
        (
            "transition-shorthand-names",
            &*transition_shorthand_names::SHEET,
        ),
        ("transition-values", &*transition_values::SHEET),
    ]
}

fn oracle() -> Value {
    serde_json::from_str(include_str!(
        "../../../tests/fidelity/fixtures/css-animations-v1/chromium-linux.json"
    ))
    .unwrap()
}

/// Six significant digits, as Chromium writes a computed number.
fn number(value: f64) -> String {
    if value == 0.0 {
        return "0".into();
    }
    let digits = 5 - value.abs().log10().floor() as i32;
    let text = format!("{value:.*}", digits.max(0) as usize);
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').into()
    } else {
        text
    }
}

fn px(value: f32) -> String {
    format!("{}px", number(value.into()))
}

/// A box's used size, in Chromium's sixty-fourths of a pixel.
fn used(value: f32) -> String {
    format!("{}px", number((f64::from(value) * 64.0).floor() / 64.0))
}

fn color(color: Color) -> String {
    let [r, g, b] = [color.r, color.g, color.b].map(|channel| (channel * 255.0).round());
    if color.a == 1.0 {
        format!("rgb({r}, {g}, {b})")
    } else {
        format!("rgba({r}, {g}, {b}, {})", number(f64::from(color.a)))
    }
}

fn set_shadow(element: &Element) {
    let shadow = |spread_radius, offset_y, blur_radius, color| BoxShadow {
        offset_x: 0.0,
        offset_y,
        blur_radius,
        spread_radius,
        color,
        inset: false,
    };
    let shadows = vec![
        shadow(
            3.0,
            0.0,
            0.0,
            Color {
                r: 0.0,
                g: 0.0,
                b: 1.0,
                a: 0.5,
            },
        ),
        shadow(
            2.0,
            4.0,
            8.0,
            Color {
                r: 1.0,
                g: 0.0,
                b: 0.0,
                a: 1.0,
            },
        ),
    ];
    element
        .set_property(
            StyleProperty::BoxShadow,
            StyleValue::Renderer(RendererStyleValue::BoxShadow(shadows)),
        )
        .unwrap();
}

fn probe(style: &ComputedStyle, name: &str) -> String {
    match name {
        "background-color" => color(style.background_color),
        "color" => color(style.color),
        "border-top-color" => color(style.border_top_color.resolve(&style.color)),
        "border-left-color" => color(style.border_left_color.resolve(&style.color)),
        "border-top-left-radius" => px(style.border_top_left_radius.0),
        "width" => used(style.width.value()),
        "height" => used(style.height.value()),
        "margin-left" => px(style.margin_left.value()),
        "padding-top" => px(style.padding_top.value()),
        "padding-left" => px(style.padding_left.value()),
        "opacity" => number(style.opacity.into()),
        "justify-content" => match style.justify_content.position {
            ContentPosition::Center => "center",
            ContentPosition::FlexEnd => "flex-end",
            _ => "normal",
        }
        .into(),
        "visibility" => match style.visibility {
            Visibility::Visible => "visible",
            _ => "hidden",
        }
        .into(),
        "transform" => {
            let m = style.transform_for_reference_box(0.0, 0.0);
            let m = m.0;
            format!(
                "matrix({}, {}, {}, {}, {}, {})",
                number(m[0]),
                number(m[1]),
                number(m[4]),
                number(m[5]),
                number(m[12]),
                number(m[13])
            )
        }
        "box-shadow" => style
            .box_shadow
            .iter()
            .map(|shadow| {
                format!(
                    "{} {} {} {} {}",
                    color(shadow.color),
                    px(shadow.offset_x),
                    px(shadow.offset_y),
                    px(shadow.blur_radius),
                    px(shadow.spread_radius)
                )
            })
            .collect::<Vec<_>>()
            .join(", "),
        other => panic!("no probe for {other}"),
    }
}

#[test]
fn computed_values_at_fixed_times_match_chromium() {
    let oracle = oracle();
    let cases: Value = serde_json::from_str(include_str!(
        "../../../tests/fidelity/fixtures/css-animations-v1/cases.json"
    ))
    .unwrap();
    let mut wrong = Vec::new();
    let mut compared = 0;
    for (name, sheet) in sheets() {
        let case = &cases[name];
        let document = Document::new(400, 300).unwrap();
        document.adopt_stylesheet(sheet).unwrap();
        let mut elements: BTreeMap<String, Element> = BTreeMap::new();
        for node in case["nodes"].as_array().unwrap() {
            let element = Element::create(&document, "div").unwrap();
            let id = node[0].as_str().unwrap();
            element.set_attribute("id", id).unwrap();
            match node[1].as_str() {
                Some(parent) => elements[parent].append_child(&element).unwrap(),
                None => document.body().append_child(&element).unwrap(),
            }
            elements.insert(id.into(), element);
        }
        document.begin_frame(0.0).unwrap();
        let mut records = oracle["cases"][name].as_array().unwrap().iter();
        for step in case["steps"].as_array().unwrap() {
            let at = step["at"].as_f64().unwrap();
            document.begin_frame(at).unwrap();
            for (id, class) in step["class"].as_object().into_iter().flatten() {
                elements[id]
                    .set_attribute("class", class.as_str().unwrap())
                    .unwrap();
                if name == "transition-shadow" {
                    set_shadow(&elements[id]);
                }
            }
            document.begin_frame(at).unwrap();
            if step["read"].is_null() {
                continue;
            }
            let record = records.next().unwrap();
            for (id, element) in &elements {
                let style = element.computed_style().unwrap();
                for property in case["probes"].as_array().unwrap() {
                    let property = property.as_str().unwrap();
                    let expected = record["values"][id][property].as_str().unwrap();
                    // The used size of `auto`, which no case animates.
                    if id == "p" && matches!(property, "width" | "height") {
                        continue;
                    }
                    let actual = probe(&style, property);
                    compared += 1;
                    if actual != expected {
                        wrong.push(format!(
                            "{name} at {at} #{id} {property}: {actual}, Chromium {expected}"
                        ));
                    }
                }
            }
        }
        assert!(records.next().is_none(), "{name}");
    }
    assert!(
        wrong.is_empty(),
        "{} of {compared} differ:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

#[test]
fn events_match_chromium() {
    let oracle = oracle();
    let cases: [(&str, &StyleSheet); 6] = [
        ("transition", &event_transition::SHEET),
        ("transition-corner", &event_transition_corner::SHEET),
        ("transition-cancel", &event_transition_cancel::SHEET),
        ("transition-retarget", &event_transition_retarget::SHEET),
        ("animation", &event_animation::SHEET),
        ("animation-cancel", &event_animation_cancel::SHEET),
    ];
    let types = [
        "transitionrun",
        "transitionstart",
        "transitionend",
        "transitioncancel",
        "animationstart",
        "animationiteration",
        "animationend",
        "animationcancel",
    ];
    for (name, sheet) in cases {
        let document = Document::new(400, 300).unwrap();
        document.adopt_stylesheet(sheet).unwrap();
        let element = Element::create(&document, "div").unwrap();
        element.set_attribute("id", "t").unwrap();
        document.body().append_child(&element).unwrap();
        let log = Rc::new(RefCell::new(Vec::new()));
        for event_type in types {
            let log = log.clone();
            element
                .on(event_type, move |event| {
                    let info = event.animation_info().unwrap();
                    let cancel = event.event_type.ends_with("cancel");
                    log.borrow_mut().push(serde_json::json!([
                        event.event_type,
                        "t",
                        format!("{}{}", info.property_name, info.animation_name),
                        (!cancel).then(|| (info.elapsed_time * 1e6).round() / 1e6),
                        event.bubbles(),
                        event.cancelable(),
                    ]));
                })
                .unwrap();
        }
        let mut now = 0.0;
        document.begin_frame(now).unwrap();
        for step in oracle["event_cases"][name]["steps"].as_array().unwrap() {
            if step[0] == "class" {
                element
                    .set_attribute("class", step[2].as_str().unwrap())
                    .unwrap();
                continue;
            }
            let end = now + step[1].as_f64().unwrap();
            while now < end {
                now += 10.0;
                document.begin_frame(now).unwrap();
            }
        }
        let expected: Vec<Value> = oracle["events"][name]
            .as_array()
            .unwrap()
            .iter()
            .map(|event| {
                let mut event = event.clone();
                if let Some(time) = event[3].as_f64() {
                    event[3] = serde_json::json!((time * 1e6).round() / 1e6);
                }
                event
            })
            .collect();
        assert_eq!(*log.borrow(), expected, "{name}");
        assert_eq!(
            document.is_animating().unwrap(),
            false,
            "{name}: still asks for frames"
        );
    }
}

#[test]
fn the_same_values_are_valid_as_in_chromium() {
    let oracle = oracle();
    for (declaration, valid) in oracle["syntax"].as_object().unwrap() {
        let parsed = div::typed_style::parse_style_attribute(declaration);
        assert_eq!(
            parsed.dropped.is_empty(),
            valid.as_bool().unwrap(),
            "{declaration}"
        );
    }
}
