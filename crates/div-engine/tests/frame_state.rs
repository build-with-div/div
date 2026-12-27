//! State a frame depends on that is not in an element's own style: the
//! document element's font size, a `::backdrop`, a timeline's clock and the
//! key that presses a button.
use div_dom::ElementTag;
use div_engine::{
    AnimationTimeline, Engine, NodeHandle, PointerEventKind, ViewportMetrics, MOUSE_POINTER_ID,
};
use div_style::selector_parser::parse_selector_list;
use div_style::stylesheet::{CascadeOrigin, StyleRule, StyleSheet};
use div_style::{
    parse_style_attribute, AnimationOptions, Declaration, FillMode, Keyframes, LengthValue,
    PropertyKeyframes, Style, StyleProperty, TimelineAxis, TimelineRange,
};

fn viewport(scale: f64) -> ViewportMetrics {
    ViewportMetrics::from_logical_size(400.0, 300.0, scale).unwrap()
}

fn engine(scale: f64) -> Engine {
    Engine::new(viewport(scale)).unwrap()
}

fn child(e: &mut Engine, parent: NodeHandle, tag: ElementTag) -> NodeHandle {
    let node = e.create_native_element(tag).unwrap();
    e.append_child(parent, node).unwrap();
    node
}

fn style(text: &str) -> Style {
    let parsed = parse_style_attribute(text);
    assert!(parsed.dropped.is_empty(), "{:?}", parsed.dropped);
    parsed
        .declarations
        .into_iter()
        .map(|declaration| Declaration {
            property: declaration.property,
            value: declaration.value,
        })
        .collect()
}

fn declare(e: &mut Engine, node: NodeHandle, text: &str) {
    for declaration in style(text).declarations() {
        e.set_property(node, declaration.property, declaration.value.clone())
            .unwrap();
    }
}

fn animate(
    e: &mut Engine,
    node: NodeHandle,
    property: StyleProperty,
    from: LengthValue,
    to: LengthValue,
) {
    e.animate(
        node,
        PropertyKeyframes::typed(property, Keyframes::from_values(from, to)).unwrap(),
        AnimationOptions {
            duration_ms: 1000.0,
            fill: FillMode::Both,
            ..AnimationOptions::default()
        },
        AnimationTimeline::Document,
    )
    .unwrap();
}

/// CSS Values 4, "Font-relative lengths": on the document element, `rem` is
/// its own font size, except in `font-size`, where it is the initial value.
#[test]
fn rem_keyframes_on_the_document_element_use_its_font_size() {
    let mut e = engine(1.0);
    let root = e.root();
    let html = child(&mut e, root, ElementTag::Html);
    declare(&mut e, html, "font-size: 20px; padding-top: 2rem");
    let declared = e.computed_style(html).unwrap().padding_top.clone();
    animate(
        &mut e,
        html,
        StyleProperty::PaddingTop,
        LengthValue::px(0.0),
        LengthValue::Rem(2.0),
    );
    e.set_animation_time(1000.0).unwrap();
    assert_eq!(e.computed_style(html).unwrap().padding_top, declared);
    animate(
        &mut e,
        html,
        StyleProperty::FontSize,
        LengthValue::px(0.0),
        LengthValue::Rem(2.0),
    );
    e.set_animation_time(2000.0).unwrap();
    assert_eq!(e.computed_style(html).unwrap().font_size, 32.0);
}

/// Every tree's `rem` follows the document element, however its font size
/// changes. In debug builds each sample is also checked against a full
/// cascade.
#[test]
fn a_new_document_element_font_size_restyles_every_tree() {
    let mut e = engine(1.0);
    let root = e.root();
    let html = child(&mut e, root, ElementTag::Html);
    let inside = child(&mut e, html, ElementTag::Div);
    let beside = child(&mut e, root, ElementTag::Div);
    let detached = e.create_native_element(ElementTag::Div).unwrap();
    let nested = child(&mut e, detached, ElementTag::Div);
    let all = [inside, beside, detached, nested];
    for node in all {
        declare(&mut e, node, "width: 2rem");
    }
    let check = |e: &Engine, expected: f32| {
        for (index, node) in all.into_iter().enumerate() {
            let width = &e.computed_style(node).unwrap().width;
            assert_eq!(width.value(), expected, "element {index}");
        }
    };
    check(&e, 32.0);
    declare(&mut e, html, "font-size: 10px");
    check(&e, 20.0);
    animate(
        &mut e,
        html,
        StyleProperty::FontSize,
        LengthValue::px(16.0),
        LengthValue::px(20.0),
    );
    check(&e, 32.0);
    e.set_animation_time(500.0).unwrap();
    check(&e, 36.0);
}

/// The root element's font metrics units are the document element's, in CSS
/// pixels at every scale (CSS Values 4: `rlh` is the root's line height).
#[test]
fn rlh_is_the_document_elements_line_height() {
    for scale in [1.0, 2.0] {
        let mut e = engine(scale);
        let root = e.root();
        let html = child(&mut e, root, ElementTag::Html);
        let node = child(&mut e, html, ElementTag::Div);
        declare(&mut e, html, "font-size: 20px; line-height: 2");
        declare(&mut e, node, "width: 3rlh");
        assert_eq!(
            e.computed_style(node).unwrap().width.value(),
            120.0,
            "{scale}"
        );
        declare(&mut e, html, "font-size: 10px");
        assert_eq!(
            e.computed_style(node).unwrap().width.value(),
            60.0,
            "{scale}"
        );
    }
}

fn modal(e: &mut Engine, parent: NodeHandle) -> NodeHandle {
    let dialog = e
        .create_native_element_named(ElementTag::Div, "dialog")
        .unwrap();
    e.append_child(parent, dialog).unwrap();
    declare(e, dialog, "width: 40px; height: 40px");
    e.show_modal(dialog).unwrap();
    dialog
}

/// A rule that only styles `::backdrop` changes no element's own style, but
/// it asks for a frame and moves the box that takes presses.
#[test]
fn a_backdrop_rule_that_starts_to_match_asks_for_a_frame() {
    let mut e = engine(1.0);
    let sheet = StyleSheet::new(CascadeOrigin::Author)
        .with_rule(StyleRule::new(
            parse_selector_list(".dim::backdrop", None).unwrap(),
            style("background-color: red"),
        ))
        .with_rule(StyleRule::new(
            parse_selector_list(".page .off::backdrop", None).unwrap(),
            style("pointer-events: none"),
        ));
    e.adopt_style_sheet(&sheet).unwrap();
    let root = e.root();
    let body = child(&mut e, root, ElementTag::Body);
    let dialog = modal(&mut e, body);
    e.set_attribute(dialog, "class", "off").unwrap();
    e.update().unwrap();
    let paints = e.dirty_generations().paint;
    e.set_attribute(dialog, "title", "no rule reads this")
        .unwrap();
    e.set_attribute(dialog, "class", "off other").unwrap();
    assert_eq!(e.dirty_generations().paint, paints);

    e.set_attribute(dialog, "class", "off dim").unwrap();
    assert!(e.dirty_generations().paint > paints);
    let red = div_style::Color::from_rgba8(255, 0, 0, 255);
    let backdrop = e.backdrop_style(dialog).unwrap().unwrap();
    assert_eq!(backdrop.background_color, red);

    assert_eq!(e.hit_test(5.0, 5.0).unwrap(), Some(dialog));
    let paints = e.dirty_generations().paint;
    e.set_attribute(body, "class", "page").unwrap();
    assert!(e.dirty_generations().paint > paints);
    assert_ne!(e.hit_test(5.0, 5.0).unwrap(), Some(dialog));
}

#[test]
fn a_new_backdrop_style_moves_the_box_that_takes_presses() {
    let mut e = engine(1.0);
    let root = e.root();
    let dialog = modal(&mut e, root);
    assert_eq!(e.hit_test(5.0, 5.0).unwrap(), Some(dialog));
    e.set_backdrop_style(dialog, &style("left: 20px")).unwrap();
    assert_ne!(e.hit_test(5.0, 5.0).unwrap(), Some(dialog));
    assert_eq!(e.hit_test(25.0, 5.0).unwrap(), Some(dialog));
    e.set_backdrop_style(dialog, &style("pointer-events: none"))
        .unwrap();
    assert_ne!(e.hit_test(25.0, 5.0).unwrap(), Some(dialog));
}

/// The clock of a scroll timeline counts device pixels, so a time given
/// before the first frame at a new scale is converted at that scale.
#[test]
fn a_seek_right_after_a_scale_change_uses_the_new_scale() {
    let mut e = engine(1.0);
    let root = e.root();
    let source = child(&mut e, root, ElementTag::Div);
    declare(
        &mut e,
        source,
        "width: 100px; height: 80px; overflow: hidden",
    );
    let content = child(&mut e, source, ElementTag::Div);
    declare(&mut e, content, "width: 100px; height: 400px");
    let target = child(&mut e, root, ElementTag::Div);
    let id = e
        .animate(
            target,
            PropertyKeyframes::typed(
                StyleProperty::Opacity,
                Keyframes::from_values(0.0_f32, 1.0_f32),
            )
            .unwrap(),
            AnimationOptions {
                duration_ms: 1000.0,
                fill: FillMode::Both,
                ..AnimationOptions::default()
            },
            AnimationTimeline::Scroll {
                source,
                axis: TimelineAxis::Y,
                range: TimelineRange::new(0.0, 320.0).unwrap(),
            },
        )
        .unwrap();
    e.update().unwrap();
    e.seek_animation(id, 2.0).unwrap();
    let expected = e.animation_state(id).unwrap().current_time_ms;
    let opacity = e.computed_style(target).unwrap().opacity;
    assert!((expected - 2.0).abs() < 1e-9, "{expected}");
    assert!(opacity > 0.0 && opacity < 1.0, "{opacity}");
    e.set_viewport(viewport(2.0)).unwrap();
    e.seek_animation(id, 2.0).unwrap();
    let actual = e.animation_state(id).unwrap().current_time_ms;
    assert!((actual - expected).abs() < 1e-9, "{actual}");
    let sampled = e.computed_style(target).unwrap().opacity;
    assert!((sampled - opacity).abs() < 1e-5, "{sampled} {opacity}");
}

/// The window-focus capture ends the press of a focused button when its
/// window loses the focus (`button_held`), and shows the button a held Space
/// key presses as `:active` (`space_held`). The one does not stop the other.
#[test]
fn a_key_presses_a_button_after_the_window_was_away() {
    let mut e = engine(1.0);
    let root = e.root();
    let button = child(&mut e, root, ElementTag::Button);
    declare(
        &mut e,
        button,
        "position: absolute; left: 0px; top: 0px; width: 60px; height: 24px",
    );
    e.focus(button).unwrap();
    e.set_window_focus(false);
    e.set_window_focus(true);
    e.set_key_pressed(Some(button));
    assert!(e.is_active(button).unwrap());
    // The window goes away with the key held.
    e.set_window_focus(false);
    assert!(!e.is_active(button).unwrap());
    e.set_window_focus(true);
    assert!(!e.is_active(button).unwrap());

    // A key does not bring back the pointer's press.
    for kind in [PointerEventKind::Move, PointerEventKind::Down] {
        e.pointer_event(MOUSE_POINTER_ID, kind, 10.0, 10.0).unwrap();
    }
    assert!(e.is_active(button).unwrap());
    e.set_window_focus(false);
    e.set_window_focus(true);
    e.set_key_pressed(Some(button));
    assert!(e.is_active(button).unwrap());
    e.set_key_pressed(None);
    assert!(!e.is_active(button).unwrap());
}

/// A style with its custom properties.
fn full_style(text: &str) -> Style {
    let parsed = parse_style_attribute(text);
    assert!(parsed.dropped.is_empty(), "{:?}", parsed.dropped);
    let custom = parsed.custom.clone();
    custom.into_iter().fold(style(text), |style, inline| {
        let custom = inline.declaration;
        style.with_custom_property(custom.name().clone(), custom.value().clone())
    })
}

fn author_rules(e: &mut Engine, rules: &[(&str, &str)]) {
    let sheet = rules.iter().fold(
        StyleSheet::new(CascadeOrigin::Author),
        |sheet, (selector, text)| {
            sheet.with_rule(StyleRule::new(
                parse_selector_list(selector, None).unwrap(),
                full_style(text),
            ))
        },
    );
    e.adopt_style_sheet(&sheet).unwrap();
}

/// CSS Variables 1: the cascade picks each custom property's winner before
/// any `var()` is replaced, so one rule's property reaches another rule.
#[test]
fn custom_properties_reach_every_rule_of_a_backdrop() {
    let mut e = engine(1.0);
    author_rules(
        &mut e,
        &[
            ("dialog::backdrop", "--dim: rgb(1, 2, 3); --late: 7px"),
            (
                ".strong::backdrop",
                "background-color: var(--dim); left: var(--late); top: var(--set)",
            ),
            (".plain::backdrop", "background-color: red"),
            (".strong.plain::backdrop", "background-color: revert"),
            ("dialog.last::backdrop", "--late: 9px"),
        ],
    );
    let root = e.root();
    let dialog = modal(&mut e, root);
    e.set_attribute(dialog, "class", "strong last").unwrap();
    e.set_backdrop_style(dialog, &full_style("--set: 11px"))
        .unwrap();
    let backdrop = e.backdrop_style(dialog).unwrap().unwrap();
    let rgb = |r, g, b, a| div_style::Color::from_rgba8(r, g, b, a);
    assert_eq!(backdrop.background_color, rgb(1, 2, 3, 255));
    assert_eq!(backdrop.left, div_geometry::Length::px(9.0));
    assert_eq!(backdrop.top, div_geometry::Length::px(11.0));

    // `revert` goes back to the user agent's dimming (CSS Cascade 5).
    e.set_attribute(dialog, "class", "strong plain").unwrap();
    let backdrop = e.backdrop_style(dialog).unwrap().unwrap();
    assert_eq!(backdrop.background_color, style_color("rgba(0, 0, 0, 0.1)"));
}

fn style_color(text: &str) -> div_style::Color {
    let style = style(&format!("background-color: {text}"));
    match &style.declarations()[0].value {
        div_style::StyleValue::Color(color) => *color,
        other => panic!("{other:?}"),
    }
}

/// A dialog that stays laid out while it is closed: opening it changes no
/// style that needs a layout. A press beside it still finds the backdrop.
#[test]
fn a_dialog_that_only_fades_in_takes_presses_beside_it() {
    let mut e = engine(1.0);
    author_rules(
        &mut e,
        &[
            (
                "dialog",
                "display: block; position: fixed; top: 0; right: 0; bottom: 0; left: 0; \
                 margin: auto; width: 40px; height: 40px; max-width: 90%; max-height: 80%; \
                 overflow: hidden",
            ),
            ("dialog:not([open])", "opacity: 0; pointer-events: none"),
        ],
    );
    let root = e.root();
    let dialog = e
        .create_native_element_named(ElementTag::Div, "dialog")
        .unwrap();
    e.append_child(root, dialog).unwrap();
    assert_ne!(e.hit_test(5.0, 5.0).unwrap(), Some(dialog));
    e.show_modal(dialog).unwrap();
    assert_eq!(e.hit_test(5.0, 5.0).unwrap(), Some(dialog));
    e.close_dialog(dialog, None).unwrap();
    assert_ne!(e.hit_test(5.0, 5.0).unwrap(), Some(dialog));
}

/// CSS Position 4: the viewport is a top-layer element's containing block,
/// whatever its ancestors establish. The element moves there and back even
/// when none of its own styles change.
#[test]
fn a_laid_out_element_moves_to_the_viewport_when_it_enters_the_top_layer() {
    for popover in [false, true] {
        let mut e = engine(1.0);
        author_rules(
            &mut e,
            &[(
                ".box",
                "display: block; position: fixed; top: 0; right: auto; bottom: auto; left: 0; \
                 margin: 0; width: 40px; height: 40px; max-width: 90%; max-height: 80%; \
                 overflow: hidden",
            )],
        );
        let root = e.root();
        let moved = child(&mut e, root, ElementTag::Div);
        declare(
            &mut e,
            moved,
            "width: 200px; height: 200px; transform: translate(100px, 50px)",
        );
        let name = if popover { "div" } else { "dialog" };
        let node = e
            .create_native_element_named(ElementTag::Div, name)
            .unwrap();
        e.append_child(moved, node).unwrap();
        e.set_attribute(node, "class", "box").unwrap();
        if popover {
            e.set_attribute(node, "popover", "manual").unwrap();
        }
        let origin = |e: &mut Engine| {
            let rect = e.client_rects(node).unwrap()[0];
            (rect.x, rect.y)
        };
        assert_eq!(origin(&mut e), (100.0, 50.0));
        if popover {
            e.enter_popover(node, None, None).unwrap();
        } else {
            e.show_modal(node).unwrap();
        }
        assert_eq!(origin(&mut e), (0.0, 0.0), "popover {popover}");
        if popover {
            e.leave_popover(node);
        } else {
            e.close_dialog(node, None).unwrap();
        }
        assert_eq!(origin(&mut e), (100.0, 50.0), "popover {popover}");
    }
}

/// HTML, "the input element": while the dirty value flag is false, a changed
/// or removed `value` attribute sets the value, to the empty string when it
/// is gone. A range then has its midpoint, and an edited value stays.
#[test]
fn a_removed_value_attribute_empties_an_untouched_control() {
    let mut e = engine(1.0);
    author_rules(&mut e, &[("input:placeholder-shown", "left: 5px")]);
    let root = e.root();
    let value = |e: &Engine, node| e.control_state(node).unwrap().unwrap().value.clone();

    let input = child(&mut e, root, ElementTag::Input);
    e.set_attribute(input, "placeholder", "name").unwrap();
    e.update().unwrap();
    let left = |e: &mut Engine, node| {
        e.update().unwrap();
        e.computed_style(node).unwrap().left
    };
    let placed = div_geometry::Length::px(5.0);
    assert_eq!(left(&mut e, input), placed);
    let paints = |e: &Engine| {
        let marks = e.dirty_generations();
        marks.paint + marks.layout + marks.intrinsic + marks.tree
    };
    let before = paints(&e);
    e.set_attribute(input, "value", "a").unwrap();
    assert!(paints(&e) > before, "a new value asks for a frame");
    assert_ne!(left(&mut e, input), placed);
    let before = paints(&e);
    e.remove_attribute(input, "value").unwrap();
    assert!(paints(&e) > before, "a removed value asks for a frame");
    assert_eq!(value(&e, input), "");
    assert_eq!(left(&mut e, input), placed);

    e.set_control_value(input, "kept").unwrap();
    e.set_attribute(input, "value", "b").unwrap();
    e.remove_attribute(input, "value").unwrap();
    assert_eq!(value(&e, input), "kept");

    let range = child(&mut e, root, ElementTag::Input);
    e.set_attribute(range, "type", "range").unwrap();
    e.set_attribute(range, "value", "10").unwrap();
    assert_eq!(value(&e, range), "10");
    e.remove_attribute(range, "value").unwrap();
    assert_eq!(value(&e, range), "50");
}
