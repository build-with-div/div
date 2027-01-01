//! RFC 0006 B: an animation tick restyles only the targets whose effect
//! changed and the descendants that inherit from them, and a start restyles
//! only the new target. In debug builds every targeted sample is also checked
//! against a full cascade of every root, which these tests exercise.
use div_dom::ElementTag;
use div_engine::{
    AnimationId, AnimationTimeline, Engine, NodeHandle, PointerEventKind, ViewportMetrics,
    MOUSE_POINTER_ID,
};
use div_style::selector_parser::parse_selector_list;
use div_style::stylesheet::{CascadeOrigin, StyleRule, StyleSheet};
use div_style::{
    parse_literal, AnimationOptions, Color, FillMode, Keyframes, LengthValue, PropertyKeyframes,
    Style, StyleProperty, StyleValue,
};

fn engine() -> Engine {
    Engine::new(ViewportMetrics::from_logical_size(160.0, 120.0, 1.0).unwrap()).unwrap()
}

fn child(e: &mut Engine, parent: NodeHandle) -> NodeHandle {
    let node = e.create_native_element(ElementTag::Div).unwrap();
    e.append_child(parent, node).unwrap();
    node
}

fn options(fill: FillMode) -> AnimationOptions {
    AnimationOptions {
        duration_ms: 1000.0,
        fill,
        ..AnimationOptions::default()
    }
}

fn animate_color(e: &mut Engine, node: NodeHandle, fill: FillMode) -> AnimationId {
    e.animate(
        node,
        PropertyKeyframes::typed(
            StyleProperty::Color,
            Keyframes::from_values(Color::RED, Color::BLUE),
        )
        .unwrap(),
        options(fill),
        AnimationTimeline::Document,
    )
    .unwrap()
}

fn animate_opacity(e: &mut Engine, node: NodeHandle) -> AnimationId {
    e.animate(
        node,
        PropertyKeyframes::typed(
            StyleProperty::Opacity,
            Keyframes::from_values(0.0_f32, 1.0_f32),
        )
        .unwrap(),
        options(FillMode::Both),
        AnimationTimeline::Document,
    )
    .unwrap()
}

fn restyled(e: &mut Engine) -> Vec<NodeHandle> {
    e.take_selector_restyles()
}

#[test]
fn a_tick_restyles_only_changed_targets_and_their_descendants() {
    let mut e = engine();
    let root = e.root();
    let a = child(&mut e, root);
    let a_child = child(&mut e, a);
    let b = child(&mut e, root);
    let still = child(&mut e, root);
    let still_child = child(&mut e, still);
    animate_color(&mut e, a, FillMode::Both);
    animate_opacity(&mut e, b);
    e.record_selector_restyles();
    e.set_animation_time(250.0).unwrap();
    let log = restyled(&mut e);
    assert_eq!(log, vec![a, a_child, b]);
    assert!(!log.contains(&still) && !log.contains(&still_child));
    let color = e.computed_style(a).unwrap().color;
    assert_ne!(color, Color::RED);
    assert_eq!(e.computed_style(a_child).unwrap().color, color);
    assert_eq!(e.computed_style(b).unwrap().opacity, 0.25);
    // An unchanged sample restyles nothing.
    e.set_animation_time(250.0).unwrap();
    assert!(restyled(&mut e).is_empty());
}

#[test]
fn nested_targets_restyle_the_outer_subtree_once() {
    let mut e = engine();
    let root = e.root();
    let outer = child(&mut e, root);
    let inner = child(&mut e, outer);
    let leaf = child(&mut e, inner);
    // The inner effect is older, so the outer target comes later in the
    // changed list and must still be staged before its descendants.
    animate_opacity(&mut e, inner);
    animate_color(&mut e, outer, FillMode::Both);
    e.record_selector_restyles();
    e.set_animation_time(500.0).unwrap();
    let log = restyled(&mut e);
    assert_eq!(log, vec![outer, inner, leaf]);
    let color = e.computed_style(outer).unwrap().color;
    assert_eq!(e.computed_style(inner).unwrap().color, color);
    assert_eq!(e.computed_style(leaf).unwrap().color, color);
    assert_eq!(e.computed_style(inner).unwrap().opacity, 0.5);
}

#[test]
fn a_start_restyles_only_the_new_target() {
    let mut e = engine();
    let root = e.root();
    let cells: Vec<_> = (0..4).map(|_| child(&mut e, root)).collect();
    let nested = child(&mut e, cells[3]);
    for cell in &cells[..3] {
        animate_opacity(&mut e, *cell);
    }
    e.set_animation_time(250.0).unwrap();
    e.drain_animation_events();
    e.record_selector_restyles();
    animate_color(&mut e, cells[3], FillMode::Both);
    assert_eq!(restyled(&mut e), vec![cells[3], nested]);
    // Starting an effect emits no event for the others.
    assert!(e
        .drain_animation_events()
        .iter()
        .all(|event| event.target == cells[3]));
    for cell in &cells[..3] {
        assert_eq!(e.computed_style(*cell).unwrap().opacity, 0.25);
    }
    assert_eq!(e.computed_style(nested).unwrap().color, Color::RED);
}

#[test]
fn an_ended_effect_without_fill_restores_its_target() {
    let mut e = engine();
    let root = e.root();
    e.set_property(
        root,
        StyleProperty::Color,
        Color::from_rgba8(0, 128, 0, 255).into(),
    )
    .unwrap();
    let node = child(&mut e, root);
    let leaf = child(&mut e, node);
    animate_color(&mut e, node, FillMode::None);
    e.set_animation_time(500.0).unwrap();
    assert_ne!(
        e.computed_style(leaf).unwrap().color,
        Color::from_rgba8(0, 128, 0, 255)
    );
    e.record_selector_restyles();
    e.set_animation_time(1500.0).unwrap();
    assert_eq!(restyled(&mut e), vec![node, leaf]);
    assert_eq!(
        e.computed_style(node).unwrap().color,
        Color::from_rgba8(0, 128, 0, 255)
    );
    assert_eq!(
        e.computed_style(leaf).unwrap().color,
        Color::from_rgba8(0, 128, 0, 255)
    );
}

#[test]
fn a_root_element_effect_restyles_every_tree() {
    let mut e = engine();
    let root = e.root();
    let attached = child(&mut e, root);
    let detached = e.create_native_element(ElementTag::Div).unwrap();
    let rem: StyleValue = LengthValue::Rem(2.0).into();
    e.set_property(attached, StyleProperty::FontSize, rem.clone())
        .unwrap();
    e.set_property(detached, StyleProperty::FontSize, rem)
        .unwrap();
    e.animate(
        root,
        PropertyKeyframes::typed(
            StyleProperty::FontSize,
            Keyframes::from_values(LengthValue::px(10.0), LengthValue::px(20.0)),
        )
        .unwrap(),
        options(FillMode::Both),
        AnimationTimeline::Document,
    )
    .unwrap();
    e.set_animation_time(500.0).unwrap();
    let root_font = e.computed_style(root).unwrap().font_size;
    assert_eq!(root_font, 15.0);
    assert_eq!(e.computed_style(attached).unwrap().font_size, 30.0);
    assert_eq!(e.computed_style(detached).unwrap().font_size, 30.0);
}

#[test]
fn a_root_without_children_still_sets_the_rem_of_a_detached_element() {
    let mut e = engine();
    let node = e.create_native_element(ElementTag::Div).unwrap();
    e.set_property(node, StyleProperty::FontSize, LengthValue::Rem(2.0).into())
        .unwrap();
    for px in [12.0, 19.0, 12.0] {
        e.set_property(
            e.root(),
            StyleProperty::FontSize,
            LengthValue::px(px).into(),
        )
        .unwrap();
        assert_eq!(e.computed_style(node).unwrap().font_size, px * 2.0);
    }
}

#[test]
fn a_detached_target_restyles_its_own_tree() {
    let mut e = engine();
    let detached = e.create_native_element(ElementTag::Div).unwrap();
    let leaf = child(&mut e, detached);
    animate_color(&mut e, detached, FillMode::Both);
    e.record_selector_restyles();
    e.set_animation_time(500.0).unwrap();
    assert_eq!(restyled(&mut e), vec![detached, leaf]);
    assert_eq!(
        e.computed_style(leaf).unwrap().color,
        e.computed_style(detached).unwrap().color
    );
}

/// `.a:hover ~ .b`, with `.a` animated and hovered, and `.b` its sibling.
/// Returns the engine, `.a` and `.b`, with the pointer over `.a` and the
/// hover restyle pending.
fn hovered_sibling_page(animate_first: bool) -> (Engine, NodeHandle, NodeHandle) {
    let mut e = engine();
    let root = e.root();
    let a = child(&mut e, root);
    let b = child(&mut e, root);
    e.set_attribute(a, "class", "a").unwrap();
    e.set_attribute(b, "class", "b").unwrap();
    for node in [a, b] {
        for property in [StyleProperty::Width, StyleProperty::Height] {
            let value = parse_literal(property, "40px").unwrap();
            e.set_property(node, property, value).unwrap();
        }
    }
    let rule = StyleRule::new(
        parse_selector_list(".a:hover ~ .b", None).unwrap(),
        Style::default().color(Color::RED),
    );
    e.adopt_style_sheet(&StyleSheet::new(CascadeOrigin::Author).with_rule(rule))
        .unwrap();
    if animate_first {
        animate_opacity(&mut e, a);
    }
    e.update().unwrap();
    assert_ne!(e.computed_style(b).unwrap().color, Color::RED);
    e.pointer_event(MOUSE_POINTER_ID, PointerEventKind::Move, 10.0, 10.0)
        .unwrap();
    (e, a, b)
}

/// A pending selector restyle finds the elements whose state changed by
/// comparing it with the state they were last resolved with. A tick that
/// restyled only the hovered target would record its new state first, so
/// the next `update()` would never restyle the sibling `.b` (Tailwind's
/// `peer-hover:`). While a selector restyle is pending, a tick restyles
/// every root instead.
#[test]
fn a_tick_keeps_a_pending_hover_restyle_of_a_sibling() {
    let (mut e, _, b) = hovered_sibling_page(true);
    e.set_animation_time(250.0).unwrap();
    e.update().unwrap();
    assert_eq!(e.computed_style(b).unwrap().color, Color::RED);
}

/// The same for a start: starting an effect on the hovered element while
/// its hover restyle is pending must not hide the change from `.b`.
#[test]
fn a_start_keeps_a_pending_hover_restyle_of_a_sibling() {
    let (mut e, a, b) = hovered_sibling_page(false);
    animate_opacity(&mut e, a);
    e.update().unwrap();
    assert_eq!(e.computed_style(b).unwrap().color, Color::RED);
}

/// A tick with a hover restyle pending runs that restyle incrementally:
/// `.b` turns red, and an element outside the hovered element's parent,
/// whose state didn't change and which isn't animated, isn't restyled (it used to restyle every
/// root, 50 ms a frame on the components gallery after a click).
#[test]
fn a_tick_with_a_pending_hover_restyles_only_what_changed() {
    let mut e = engine();
    let root = e.root();
    let wrap = child(&mut e, root);
    let a = child(&mut e, wrap);
    let b = child(&mut e, wrap);
    let still = child(&mut e, root);
    e.set_attribute(a, "class", "a").unwrap();
    e.set_attribute(b, "class", "b").unwrap();
    for node in [a, b, still] {
        for property in [StyleProperty::Width, StyleProperty::Height] {
            let value = parse_literal(property, "40px").unwrap();
            e.set_property(node, property, value).unwrap();
        }
    }
    let rule = StyleRule::new(
        parse_selector_list(".a:hover ~ .b", None).unwrap(),
        Style::default().color(Color::RED),
    );
    e.adopt_style_sheet(&StyleSheet::new(CascadeOrigin::Author).with_rule(rule))
        .unwrap();
    animate_opacity(&mut e, a);
    // The pointer is over the wrapper beside `.a` first, so moving onto `.a`
    // changes the hover state of `.a` alone, as a click on a page under the
    // pointer changes only the control's state.
    e.pointer_event(MOUSE_POINTER_ID, PointerEventKind::Move, 120.0, 10.0)
        .unwrap();
    e.update().unwrap();
    e.pointer_event(MOUSE_POINTER_ID, PointerEventKind::Move, 10.0, 10.0)
        .unwrap();
    e.record_selector_restyles();
    e.set_animation_time(250.0).unwrap();
    let log = restyled(&mut e);
    assert!(log.contains(&a), "the animated target is restyled: {log:?}");
    assert!(
        !log.contains(&still),
        "an unrelated element is restyled: {log:?}"
    );
    e.update().unwrap();
    assert_eq!(e.computed_style(b).unwrap().color, Color::RED);
    assert_eq!(e.computed_style(a).unwrap().opacity, 0.25);
}

#[test]
fn indexed_effects_keep_composite_order_and_drop_removed_targets() {
    // Web Animations §5.4: replace effects compose in order; a canceled
    // effect no longer contributes its value to the effect stack.
    let mut e = engine();
    let root = e.root();
    let a = child(&mut e, root);
    let b = child(&mut e, root);
    animate_opacity(&mut e, a);
    let b_animation = animate_opacity(&mut e, b);
    let upper = e
        .animate(
            a,
            PropertyKeyframes::typed(
                StyleProperty::Opacity,
                Keyframes::from_values(0.75_f32, 0.75_f32),
            )
            .unwrap(),
            options(FillMode::Both),
            AnimationTimeline::Document,
        )
        .unwrap();
    e.set_animation_time(250.0).unwrap();
    assert_eq!(e.computed_style(a).unwrap().opacity, 0.75);
    assert_eq!(e.computed_style(b).unwrap().opacity, 0.25);
    e.cancel_animation(upper).unwrap();
    assert_eq!(e.computed_style(a).unwrap().opacity, 0.25);
    e.remove(b).unwrap();
    let replacement = child(&mut e, root);
    assert!(e.animation_state(b_animation).is_err());
    assert_eq!(e.active_animation_count(), 1);
    assert_eq!(e.computed_style(replacement).unwrap().opacity, 1.0);
}

#[test]
fn indexed_effects_start_with_one_pending_document_restyle() {
    let (mut e, a, b) = hovered_sibling_page(false);
    e.record_selector_restyles();
    animate_opacity(&mut e, a);
    assert_eq!(
        restyled(&mut e)
            .iter()
            .filter(|handle| **handle == a)
            .count(),
        1
    );
    assert_eq!(e.computed_style(b).unwrap().color, Color::RED);
}
