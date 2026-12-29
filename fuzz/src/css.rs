//! Style sheets, selectors, colors and property values.

use crate::input::utf8;
use div_dom::ElementTag;
use div_engine::{Engine, NodeHandle, ViewportMetrics};
use div_style::selector::SelectorList;
use div_style::selector_parser::{parse_selector_list, parse_selector_list_forgiving};
use div_style::stylesheet::StyleSheet;
use div_style::{
    parse_css_color, parse_css_color_in_space, parse_style_attribute, parse_value, StyleProperty,
};

/// A page that sheets and selectors can match in many ways.
fn page() -> (Engine, Vec<NodeHandle>) {
    let mut engine =
        Engine::new(ViewportMetrics::from_logical_size(96.0, 64.0, 1.0).unwrap()).unwrap();
    let mut elements = Vec::new();
    let mut parents = vec![engine.root()];
    for (depth, tag, name, attributes) in [
        (
            0,
            ElementTag::Div,
            "main",
            &[("id", "a"), ("class", "x y")][..],
        ),
        (
            1,
            ElementTag::Div,
            "ul",
            &[("class", "list"), ("dir", "rtl")],
        ),
        (2, ElementTag::Div, "li", &[("lang", "en-GB")]),
        (
            3,
            ElementTag::Span,
            "a",
            &[("href", "#a"), ("title", "One Two")],
        ),
        (2, ElementTag::Div, "li", &[("class", "x")]),
        (2, ElementTag::Div, "li", &[]),
        (
            1,
            ElementTag::Input,
            "input",
            &[("type", "checkbox"), ("checked", "")],
        ),
        (1, ElementTag::Button, "button", &[("disabled", "")]),
        (1, ElementTag::Div, "p", &[("data-x", "1")]),
    ] {
        let element = engine.create_native_element_named(tag, name).unwrap();
        for (attribute, value) in attributes {
            engine.set_attribute(element, *attribute, *value).unwrap();
        }
        parents.truncate(depth + 1);
        engine.append_child(parents[depth], element).unwrap();
        parents.push(element);
        elements.push(element);
    }
    for element in [elements[3], elements[8]] {
        let text = engine.create_text("Some text").unwrap();
        engine.append_child(element, text).unwrap();
    }
    (engine, elements)
}

/// Read a sheet both ways, let it style a page, and take it away again.
pub fn stylesheets(data: &[u8]) {
    let Some(text) = utf8(data) else { return };
    let (sheet, report) = StyleSheet::from_css(text);
    for item in &report.items {
        assert!(item.line >= 1 && item.column >= 1, "{item:?}");
        let _ = item.to_string();
    }
    if StyleSheet::parse(text).is_ok() {
        assert!(
            report.is_empty(),
            "a sheet with nothing wrong in it loses rules: {report}"
        );
    }
    let (mut engine, _) = page();
    engine.update().unwrap();
    let Ok(id) = engine.adopt_style_sheet(&sheet) else {
        return;
    };
    let _ = engine.take_font_face_problems();
    let _ = engine.update();
    let _ = engine.set_animation_time(40.0);
    let _ = engine.update();
    engine.remove_style_sheet(id).unwrap();
    engine.update().unwrap();
}

/// Read a selector list, alone and nested, and match it.
pub fn selectors(data: &[u8]) {
    let Some(text) = utf8(data) else { return };
    let strict = parse_selector_list(text, None);
    let forgiving = parse_selector_list_forgiving(text, None);
    if let Err(error) = &strict {
        assert!(error.source.start <= error.source.end, "{error:?}");
        assert!(error.source.end <= text.len(), "{error:?}");
    }
    let mut lists = Vec::new();
    if let Ok(list) = strict {
        let (kept, dropped) = forgiving
            .clone()
            .unwrap_or_else(|error| panic!("only the forgiving parser refuses it: {error:?}"));
        assert_eq!(list, kept, "the two parsers disagree");
        assert!(dropped.is_empty(), "{dropped:?}");
        if let Ok(nested) = parse_selector_list(text, Some(&SelectorList::new(list))) {
            lists.push(nested);
        }
    }
    let parent = SelectorList::new(parse_selector_list("#a > .x, li", None).unwrap());
    if let Ok((nested, _)) = parse_selector_list_forgiving(text, Some(&parent)) {
        lists.push(nested);
    }
    if let Ok((list, _)) = forgiving {
        lists.push(list);
    }
    let (engine, elements) = page();
    for list in &lists {
        for selector in list {
            let _ = selector.specificity();
        }
        for element in &elements {
            let whole = engine.matches_selector_list(*element, list);
            let mut any = Ok(false);
            for selector in list {
                match engine.matches_selector(*element, selector) {
                    Ok(false) => continue,
                    other => any = other,
                }
                break;
            }
            assert_eq!(whole.is_ok(), any.is_ok());
            if let (Ok(whole), Ok(any)) = (whole, any) {
                assert_eq!(whole, any, "a list matches as its selectors do");
            }
        }
    }
}

/// Properties whose values are colors, images or lists of them.
const PAINTED: &[StyleProperty] = &[
    StyleProperty::Color,
    StyleProperty::BackgroundColor,
    StyleProperty::BackgroundImages,
    StyleProperty::BackgroundLayers,
    StyleProperty::MaskImage,
    StyleProperty::BoxShadow,
    StyleProperty::Filter,
];

/// Read one color, gradient or list with colors in it.
pub fn colors_and_gradients(data: &[u8]) {
    let Some(text) = utf8(data) else { return };
    let current = parse_css_color("rebeccapurple");
    assert!(current.is_some());
    let _ = parse_css_color_in_space(text, None);
    let _ = parse_css_color_in_space(text, current);
    if let Some(color) = parse_css_color(text) {
        let channels = color.to_sk_color4f();
        assert!(
            channels.iter().all(|channel| !channel.is_nan()),
            "{text:?} reads as {channels:?}"
        );
    }
    for property in PAINTED {
        let _ = parse_value(*property, text);
    }
    // Paint what it reads: a gradient's stops are resolved only then.
    let declarations = format!("width: 24px; height: 16px; color: {text}; background: {text}");
    let (mut engine, elements) = page();
    let _ = engine.set_attribute(elements[0], "style", declarations);
    let _ = engine.scene();
}

/// Read `property: value`, a declaration list, a media query and a container
/// condition.
pub fn css_values(data: &[u8]) {
    let Some(text) = utf8(data) else { return };
    let parsed = parse_style_attribute(text);
    let _ = div_style::declaration_block::parse_declaration_block(text);
    for part in text.split(';').take(8) {
        let Some((name, value)) = part.split_once(':') else {
            continue;
        };
        if let Some(property) = StyleProperty::from_css_name(name.trim()) {
            let _ = parse_value(property, value.trim());
            let _ = div_style::parse_presentation_attribute(property, value.trim());
        }
    }
    let _ = div_style::media_query::parse_media_query_list(text);
    let _ = div_style::container_query::parse_container_condition(text);
    let _ = div_style::parse_keyframe_selectors(text);
    let _ = div_style::parse_easing(text);
    if !parsed.declarations.is_empty() || !parsed.custom.is_empty() {
        let (mut engine, elements) = page();
        for element in [elements[0], elements[3], elements[6]] {
            let _ = engine.set_attribute(element, "style", text);
        }
        let _ = engine.scene();
    }
}
