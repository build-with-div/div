#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::prelude::*;
use div::{AccessibilityAction, AccessibilityRelation, KeyEventType, MouseEventType};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[path = "../../div-engine/tests/support/device_pixel_boxes.rs"]
mod recorded;

fn document() -> Document {
    Document::new(320, 240).unwrap()
}

fn child(document: &Document, tag: &str) -> Element {
    let element = Element::create(document, tag).unwrap();
    document.body().append_child(&element).unwrap();
    element
}

fn sized(element: &Element, width: f32, height: f32) {
    element.set_display(Display::Block).unwrap();
    element.set_width(LengthValue::px(width)).unwrap();
    element.set_height(LengthValue::px(height)).unwrap();
}

// Scroll operations need reachable content; empty boxes have zero range.
fn nested_scroll_fixture(document: &Document) -> Element {
    let scroller = child(document, "div");
    sized(&scroller, 100.0, 80.0);
    scroller.set_overflow(Overflow::Scroll).unwrap();
    scroller.set_scrollbar_width(ScrollbarWidth::None).unwrap();
    let content = Element::create(document, "div").unwrap();
    sized(&content, 300.0, 240.0);
    scroller.append_child(&content).unwrap();
    scroller
}

fn styled_scroll_button(origin: &Element, direction: ScrollButtonDirection) -> ScrollButton {
    let button = origin.create_scroll_button(direction).unwrap();
    button.set_native_appearance(false).unwrap();
    button
        .set_property(StyleProperty::Width, LengthValue::px(24.0).into())
        .unwrap();
    button
        .set_property(StyleProperty::Height, LengthValue::px(20.0).into())
        .unwrap();
    button
}

#[test]
fn native_scroll_buttons_share_pointer_key_and_accessibility_defaults() {
    let document = document();
    let scroller = nested_scroll_fixture(&document);
    scroller.set_id("scroll-origin").unwrap();
    let next = styled_scroll_button(&scroller, ScrollButtonDirection::Right);
    next.set_accessibility_label("Next page").unwrap();
    let clicks = Rc::new(Cell::new(0));
    let form_events = Rc::new(Cell::new(0));
    let cancel = Rc::new(Cell::new(false));
    let observed = clicks.clone();
    let canceled = cancel.clone();
    scroller
        .on("click", move |event| {
            assert_eq!(
                event
                    .target()
                    .unwrap()
                    .get_attribute("id")
                    .unwrap()
                    .as_deref(),
                Some("scroll-origin")
            );
            assert_eq!(
                event
                    .current_target()
                    .unwrap()
                    .get_attribute("id")
                    .unwrap()
                    .as_deref(),
                Some("scroll-origin")
            );
            observed.set(observed.get() + 1);
            if canceled.get() {
                event.prevent_default();
            }
        })
        .unwrap();
    for name in ["input", "change"] {
        let observed = form_events.clone();
        scroller
            .on(name, move |_| observed.set(observed.get() + 1))
            .unwrap();
    }
    // Creation has not painted yet; ordinary native activation must flush its
    // derived eligibility rather than observe the construction-time disabled flag.
    next.activate().unwrap();
    assert_eq!(scroller.scroll_left().unwrap(), 87.0);
    assert_eq!(clicks.get(), 1);
    scroller.scroll_to(0.0, 0.0).unwrap();
    cancel.set(true);
    next.perform_accessibility_action(AccessibilityAction::Click)
        .unwrap();
    assert_eq!(scroller.scroll_left().unwrap(), 0.0);
    cancel.set(false);
    let rect = next.bounding_rect().unwrap().unwrap();
    for event in [MouseEventType::Down, MouseEventType::Up] {
        document
            .dispatch_mouse_event(
                event,
                rect.x + 12.0,
                rect.y + 10.0,
                MouseButton::Main,
                Modifiers::NONE,
            )
            .unwrap();
    }
    assert_eq!(scroller.scroll_left().unwrap(), 87.0);
    assert_eq!(clicks.get(), 3);
    scroller.scroll_to(0.0, 0.0).unwrap();
    next.focus().unwrap();
    assert_eq!(
        document
            .focused_element()
            .unwrap()
            .unwrap()
            .get_attribute("id")
            .unwrap()
            .as_deref(),
        Some("scroll-origin")
    );
    assert!(scroller.has_focus().unwrap());
    document
        .dispatch_key_event(KeyEventType::Down, 32, Some(" "), Modifiers::NONE)
        .unwrap();
    assert_eq!(scroller.scroll_left().unwrap(), 87.0);
    document
        .dispatch_key_event(KeyEventType::Up, 32, Some(" "), Modifiers::NONE)
        .unwrap();
    assert_eq!(scroller.scroll_left().unwrap(), 87.0);
    document
        .dispatch_key_event(KeyEventType::Down, 13, Some("Enter"), Modifiers::NONE)
        .unwrap();
    assert_eq!(scroller.scroll_left().unwrap(), 174.0);
    assert_eq!(clicks.get(), 3, "keyboard defaults do not synthesize click");
    assert_eq!(form_events.get(), 0, "page scrolling is not a form edit");
    let id = next.accessibility_node_id().unwrap();
    let update = document.accessibility_update().unwrap();
    let node = &update.nodes.iter().find(|(node, _)| *node == id).unwrap().1;
    assert_eq!(node.role(), AccessibilityRole::Button);
    assert_eq!(node.label(), Some("Next page"));
}

#[test]
fn native_scroll_button_availability_tracks_resize_and_author_suppression() {
    let document = document();
    let scroller = nested_scroll_fixture(&document);
    let previous = styled_scroll_button(&scroller, ScrollButtonDirection::Left);
    let next = styled_scroll_button(&scroller, ScrollButtonDirection::Right);
    assert!(!previous.is_enabled().unwrap());
    assert!(next.is_enabled().unwrap());
    scroller.scroll_to(f64::MAX, 0.0).unwrap();
    assert_eq!(scroller.scroll_left().unwrap(), 200.0);
    assert!(previous.is_enabled().unwrap());
    assert_eq!(
        next.state().unwrap().availability,
        ScrollButtonAvailability::Boundary
    );
    previous.set_disabled(true).unwrap();
    assert_eq!(
        previous.state().unwrap().availability,
        ScrollButtonAvailability::AuthoredDisabled
    );
    previous.activate().unwrap();
    assert_eq!(scroller.scroll_left().unwrap(), 200.0);
    previous.set_disabled(false).unwrap();
    previous.activate().unwrap();
    assert_eq!(scroller.scroll_left().unwrap(), 113.0);
    let content = scroller.first_child().unwrap().unwrap();
    content.set_width(LengthValue::px(140.0)).unwrap();
    assert_eq!(next.state().unwrap().current_offset.0, 40.0);
    assert!(!next.is_enabled().unwrap());
    content.set_width(LengthValue::px(400.0)).unwrap();
    assert!(next.is_enabled().unwrap());
    scroller.set_display(Display::None).unwrap();
    assert_eq!(
        next.state().unwrap().availability,
        ScrollButtonAvailability::NoScrollport
    );
}

#[test]
fn native_scroll_button_lifetime_follows_the_origin() {
    let document = document();
    let scroller = nested_scroll_fixture(&document);
    let next = styled_scroll_button(&scroller, ScrollButtonDirection::InlineEnd);
    assert!(scroller
        .create_scroll_button(ScrollButtonDirection::InlineEnd)
        .is_err());
    assert!(next.is_enabled().unwrap());
    assert!(scroller
        .first_child()
        .unwrap()
        .unwrap()
        .next_sibling()
        .unwrap()
        .is_none());
    let clone = scroller.clone_subtree().unwrap();
    assert!(clone
        .scroll_button(ScrollButtonDirection::InlineEnd)
        .unwrap()
        .is_none());
    scroller.detach().unwrap();
    assert_eq!(
        next.state().unwrap().availability,
        ScrollButtonAvailability::NoScrollport
    );
    assert!(next.bounding_rect().unwrap().is_none());
    let container = child(&document, "div");
    container.append_child(&scroller).unwrap();
    assert!(next.is_enabled().unwrap());
    assert!(next.bounding_rect().unwrap().is_some());
    next.set_direction(ScrollButtonDirection::Right).unwrap();
    assert!(scroller
        .scroll_button(ScrollButtonDirection::InlineEnd)
        .unwrap()
        .is_none());
    let collision = styled_scroll_button(&scroller, ScrollButtonDirection::Left);
    assert!(next.set_direction(ScrollButtonDirection::Left).is_err());
    assert_eq!(next.direction().unwrap(), ScrollButtonDirection::Right);
    collision.remove().unwrap();
    scroller.remove().unwrap();
    assert!(next.state().is_err());
    assert!(next.activate().is_err());
}

#[test]
fn native_scroll_button_pages_choose_multiple_and_covering_snap_areas() {
    let document = document();
    let scroller = child(&document, "div");
    sized(&scroller, 80.0, 100.0);
    scroller.set_overflow(Overflow::Scroll).unwrap();
    scroller.set_scrollbar_width(ScrollbarWidth::None).unwrap();
    scroller.set_scroll_snap_axis(ScrollSnapAxis::Y).unwrap();
    scroller
        .set_scroll_snap_strictness(ScrollSnapStrictness::Mandatory)
        .unwrap();
    for _ in 0..3 {
        let area = Element::create(&document, "div").unwrap();
        sized(&area, 80.0, 60.0);
        area.set_scroll_snap_align(ScrollSnapAlign::Start).unwrap();
        scroller.append_child(&area).unwrap();
    }
    let next = styled_scroll_button(&scroller, ScrollButtonDirection::Down);
    assert_eq!(scroller.client_height().unwrap(), 100);
    assert_eq!(scroller.scroll_height().unwrap(), 180);
    // Chromium clips the last area's start120 to max80 before selecting the
    // nearest preferred position to page87:80 is closer than60.
    let clamped = next.state().unwrap();
    assert_eq!(clamped.target_offset.unwrap().1, 80.0);
    assert!(clamped.snap_targets[1].is_some());
    assert_ne!(clamped.snap_targets[1], clamped.current_snap_targets[1]);
    next.activate().unwrap();
    assert_eq!(scroller.scroll_top().unwrap(), 80.0);
    assert_eq!(
        next.state().unwrap().current_snap_targets[1],
        clamped.snap_targets[1]
    );

    // A nonsnapping tail makes the120px start reachable. The page selector
    // then chooses60 (27px from87), ahead of120 (33px from87).
    let tail = Element::create(&document, "div").unwrap();
    sized(&tail, 80.0, 60.0);
    scroller.append_child(&tail).unwrap();
    scroller.scroll_to(0.0, 0.0).unwrap();
    assert_eq!(scroller.scroll_height().unwrap(), 240);
    let reachable = next.state().unwrap();
    assert_eq!(reachable.target_offset.unwrap().1, 60.0);
    assert!(reachable.snap_targets[1].is_some());
    assert_ne!(reachable.snap_targets[1], clamped.snap_targets[1]);
    assert_ne!(reachable.snap_targets[1], clamped.current_snap_targets[1]);
    next.activate().unwrap();
    assert_eq!(scroller.scroll_top().unwrap(), 60.0);
    assert_eq!(
        next.state().unwrap().current_snap_targets[1],
        reachable.snap_targets[1]
    );
    // Replace several small targets with one oversized region: a page inside
    // it must be reachable instead of jumping to its aligned starting edge.
    scroller.set_text("").unwrap();
    let area = Element::create(&document, "div").unwrap();
    sized(&area, 80.0, 300.0);
    area.set_scroll_snap_align(ScrollSnapAlign::Start).unwrap();
    scroller.append_child(&area).unwrap();
    scroller.scroll_to(0.0, 0.0).unwrap();
    assert_eq!(next.state().unwrap().target_offset.unwrap().1, 87.0);
    next.activate().unwrap();
    assert_eq!(scroller.scroll_top().unwrap(), 87.0);
}

#[test]
fn native_scroll_button_logical_direction_and_scrollbar_page_geometry() {
    let document = document();
    let scroller = nested_scroll_fixture(&document);
    scroller
        .set_direction(div::typed_style::Direction::Rtl)
        .unwrap();
    let inline_end = styled_scroll_button(&scroller, ScrollButtonDirection::InlineEnd);
    let inline_start = styled_scroll_button(&scroller, ScrollButtonDirection::InlineStart);
    assert!(inline_end.is_enabled().unwrap());
    assert!(!inline_start.is_enabled().unwrap());
    inline_end.activate().unwrap();
    assert_eq!(scroller.scroll_left().unwrap(), -87.0);
    assert!(inline_start.is_enabled().unwrap());
    scroller
        .set_direction(div::typed_style::Direction::Ltr)
        .unwrap();
    scroller.scroll_to(0.0, 0.0).unwrap();
    scroller.set_scrollbar_width(ScrollbarWidth::Auto).unwrap();
    let metrics = scroller.scroll_metrics().unwrap().unwrap();
    assert_eq!((metrics.client_width, metrics.client_height), (85.0, 65.0));
    assert_eq!(inline_end.state().unwrap().target_offset.unwrap().0, 74.0);
    let down = styled_scroll_button(&scroller, ScrollButtonDirection::Down);
    assert_eq!(down.state().unwrap().target_offset.unwrap().1, 56.0);
}

fn native_snap_fixture(document: &Document) -> (Element, Element) {
    let scroller = child(document, "div");
    sized(&scroller, 100.0, 80.0);
    scroller.set_overflow(Overflow::Scroll).unwrap();
    scroller.set_scrollbar_width(ScrollbarWidth::None).unwrap();
    let content = Element::create(document, "div").unwrap();
    sized(&content, 400.0, 300.0);
    content.set_position(Position::Relative).unwrap();
    scroller.append_child(&content).unwrap();
    (scroller, content)
}

fn native_snap_area(document: &Document, content: &Element, x: f32, y: f32) -> Element {
    let area = Element::create(document, "div").unwrap();
    sized(&area, 20.0, 20.0);
    area.set_position(Position::Absolute).unwrap();
    area.set_left(Length::px(x)).unwrap();
    area.set_top(Length::px(y)).unwrap();
    area.set_scroll_snap_align(ScrollSnapAlign::Start).unwrap();
    content.append_child(&area).unwrap();
    area
}

#[test]
fn native_scroll_snap_initial_and_resnap_follow_retained_area_identity() {
    let document = document();
    let (scroller, content) = native_snap_fixture(&document);
    scroller.set_scroll_snap_axis(ScrollSnapAxis::X).unwrap();
    let first = native_snap_area(&document, &content, 40.0, 0.0);
    let second = native_snap_area(&document, &content, 200.0, 0.0);
    let next = styled_scroll_button(&scroller, ScrollButtonDirection::Right);
    // Initial mandatory snapping moves the actual retained offset; it is not
    // a paint-only translation or a value supplied by the application.
    assert_eq!(scroller.scroll_left().unwrap(), 40.0);
    let initial = next.state().unwrap().current_snap_targets[0].unwrap();
    let clone = scroller.clone_subtree().unwrap();
    document.body().append_child(&clone).unwrap();
    assert!(clone
        .scroll_button(ScrollButtonDirection::Right)
        .unwrap()
        .is_none());
    assert_eq!(clone.scroll_left().unwrap(), 40.0);
    next.activate().unwrap();
    assert_eq!(scroller.scroll_left().unwrap(), 200.0);
    let selected = next.state().unwrap().current_snap_targets[0].unwrap();
    assert_ne!(selected, initial);
    second.set_left(Length::px(250.0)).unwrap();
    assert_eq!(scroller.scroll_left().unwrap(), 250.0);
    assert_eq!(
        next.state().unwrap().current_snap_targets[0],
        Some(selected)
    );
    second.set_display(Display::None).unwrap();
    assert_eq!(scroller.scroll_left().unwrap(), 40.0);
    assert_eq!(next.state().unwrap().current_snap_targets[0], Some(initial));
    // Moving a live node out of the scroller clears both committed and preview
    // identities instead of returning an alias to an unrelated retained box.
    document.body().append_child(&first).unwrap();
    assert_eq!(next.state().unwrap().current_snap_targets, [None, None]);
    scroller.set_scroll_snap_axis(ScrollSnapAxis::None).unwrap();
    assert_eq!(next.state().unwrap().snap_targets, [None, None]);
}

#[test]
fn native_scroll_padding_and_margin_affect_pages_and_snap_geometry() {
    let document = document();
    let (scroller, content) = native_snap_fixture(&document);
    scroller
        .set_scroll_padding_left(LengthValue::percent(10.0))
        .unwrap();
    scroller
        .set_scroll_padding_right(LengthValue::px(10.0))
        .unwrap();
    let next = styled_scroll_button(&scroller, ScrollButtonDirection::Right);
    assert_eq!(next.state().unwrap().target_offset.unwrap().0, 70.0);
    scroller.set_width(LengthValue::px(150.0)).unwrap();
    assert_eq!(next.state().unwrap().target_offset.unwrap().0, 109.0);
    assert!(scroller
        .set_scroll_padding_right(LengthValue::px(-1.0))
        .is_err());
    scroller.set_width(LengthValue::px(100.0)).unwrap();
    let area = native_snap_area(&document, &content, 80.0, 0.0);
    area.set_scroll_margin_left(LengthValue::px(5.0)).unwrap();
    assert!(area
        .set_scroll_margin_left(LengthValue::percent(5.0))
        .is_err());
    scroller.set_scroll_snap_axis(ScrollSnapAxis::X).unwrap();
    assert_eq!(scroller.scroll_left().unwrap(), 65.0);
    assert!(next.state().unwrap().current_snap_targets[0].is_some());
    area.set_scroll_margin_left(LengthValue::px(10.0)).unwrap();
    assert_eq!(scroller.scroll_left().unwrap(), 60.0);
}

#[test]
fn native_scroll_snap_stop_and_proximity_share_page_selection() {
    let document = document();
    let (scroller, content) = native_snap_fixture(&document);
    scroller.set_scroll_snap_axis(ScrollSnapAxis::X).unwrap();
    let start = native_snap_area(&document, &content, 0.0, 0.0);
    let stop = native_snap_area(&document, &content, 40.0, 0.0);
    stop.set_scroll_snap_stop(ScrollSnapStop::Always).unwrap();
    let ordinary = native_snap_area(&document, &content, 90.0, 0.0);
    let next = styled_scroll_button(&scroller, ScrollButtonDirection::Right);
    assert_eq!(next.state().unwrap().target_offset.unwrap().0, 40.0);
    next.activate().unwrap();
    assert_eq!(scroller.scroll_left().unwrap(), 40.0);
    stop.remove().unwrap();
    ordinary.remove().unwrap();
    let far = native_snap_area(&document, &content, 180.0, 0.0);
    scroller
        .set_scroll_snap_strictness(ScrollSnapStrictness::Proximity)
        .unwrap();
    scroller.scroll_to(0.0, 0.0).unwrap();
    assert_eq!(next.state().unwrap().target_offset.unwrap().0, 87.0);
    assert_eq!(next.state().unwrap().snap_targets[0], None);
    next.activate().unwrap();
    assert_eq!(scroller.scroll_left().unwrap(), 87.0);
    // A native explicit end barrier does not invent a proximity match.
    assert!(!scroller.settle_native_scroll_snap().unwrap());
    assert_eq!(scroller.scroll_left().unwrap(), 87.0);
    far.remove().unwrap();
    start.remove().unwrap();
}

#[test]
fn native_scroll_snap_uses_split_alignment_and_transformed_area_bounds() {
    let document = document();
    let (scroller, content) = native_snap_fixture(&document);
    let area = native_snap_area(&document, &content, 40.0, 20.0);
    area.set_scroll_snap_alignment(ScrollSnapAlign::End, ScrollSnapAlign::Start)
        .unwrap();
    area.set_transform(TransformList(vec![TransformOperation::Translate(
        LengthValue::px(15.5),
        LengthValue::px(7.5),
    )]))
    .unwrap();
    scroller.set_scroll_snap_axis(ScrollSnapAxis::Both).unwrap();
    let next = styled_scroll_button(&scroller, ScrollButtonDirection::Right);
    assert_eq!(scroller.scroll_left().unwrap(), 56.0);
    assert_eq!(scroller.scroll_top().unwrap(), 0.0);
    // Repeating the single align declaration must override both logical
    // fields, even after the same value appeared earlier in authored order.
    area.set_scroll_snap_align(ScrollSnapAlign::Start).unwrap();
    assert_eq!(scroller.scroll_top().unwrap(), 28.0);
    let snapshot = next.state().unwrap();
    assert_eq!(
        snapshot.current_snap_targets[0],
        snapshot.current_snap_targets[1]
    );
    assert!(snapshot.current_snap_targets[0].is_some());
    area.set_transform(TransformList(vec![TransformOperation::Perspective(
        LengthValue::px(100.0),
    )]))
    .unwrap();
    assert!(matches!(
        next.state().unwrap().availability,
        ScrollButtonAvailability::Unsupported(_)
    ));
    assert_eq!(next.state().unwrap().current_snap_targets, [None, None]);
    assert!(next.activate().is_err());
}

#[test]
fn native_scroll_button_hidden_origin_suppresses_box_and_snap_aliases() {
    for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
        for rects_first in [false, true] {
            let document = Document::with_viewport_metrics(
                ViewportMetrics::from_logical_size(320.0, 240.0, scale).unwrap(),
            )
            .unwrap();
            let (scroller, content) = native_snap_fixture(&document);
            native_snap_area(&document, &content, 40.0, 0.0);
            scroller.set_scroll_snap_axis(ScrollSnapAxis::X).unwrap();
            let next = styled_scroll_button(&scroller, ScrollButtonDirection::Right);
            let identity = next.state().unwrap().current_snap_targets[0].unwrap();
            let original = next.bounding_rect().unwrap().unwrap();
            scroller.set_display(Display::None).unwrap();
            assert!(next.bounding_rect().unwrap().is_none());
            assert!(next.client_rects().unwrap().is_empty());
            assert_eq!(next.state().unwrap().current_snap_targets, [None, None]);
            assert_eq!(
                next.state().unwrap().availability,
                ScrollButtonAvailability::NoScrollport
            );
            scroller.set_display(Display::Block).unwrap();
            // This must be the first native barrier after show; state() would
            // hide a geometry reader that skipped layout while detached.
            if rects_first {
                assert_eq!(next.client_rects().unwrap(), [original]);
            } else {
                assert_eq!(next.bounding_rect().unwrap(), Some(original));
            }
            assert_eq!(
                next.state().unwrap().current_snap_targets[0],
                Some(identity)
            );

            // Authored suppression survives owner hide/show and is distinct
            // from the temporary absence of the external presentation box.
            next.set_property(StyleProperty::Display, Display::None.into())
                .unwrap();
            scroller.set_display(Display::None).unwrap();
            assert!(next.bounding_rect().unwrap().is_none());
            scroller.set_display(Display::Block).unwrap();
            assert!(next.bounding_rect().unwrap().is_none());
            next.set_property(StyleProperty::Display, Display::InlineBlock.into())
                .unwrap();
            assert_eq!(next.bounding_rect().unwrap(), Some(original));
            let foreign_document = Document::new(320, 240).unwrap();
            let foreign = child(&foreign_document, "div");
            assert!(scroller.set_scroll_snap_target(Some(&foreign)).is_err());
            assert_eq!(
                next.state().unwrap().current_snap_targets[0],
                Some(identity)
            );
        }
    }
}

fn animation_options(duration_ms: f64) -> AnimationOptions {
    AnimationOptions {
        duration_ms,
        fill: FillMode::Both,
        ..AnimationOptions::default()
    }
}

#[test]
fn static_headless_scene() {
    let document = document();
    let block = child(&document, "div");
    sized(&block, 80.0, 30.0);
    block.set_background_color(Color::RED).unwrap();
    let bitmap = document.render_to_bitmap().unwrap();
    assert_eq!((bitmap.width(), bitmap.height()), (320, 240));
}

#[test]
fn batched_tree_transaction() {
    let document = document();
    document
        .transaction(|document| {
            for value in 0..32 {
                child(document, "div").set_text(&value.to_string())?;
            }
            Ok(())
        })
        .unwrap();
    document.update_all().unwrap();
    assert!(document.body().first_child().unwrap().is_some());
}

#[test]
fn native_id_lookup_follows_attached_document_order() {
    let document = document();
    let first = child(&document, "div");
    first.set_id("container").unwrap();
    let nested = Element::create(&document, "button").unwrap();
    nested.set_id("action").unwrap();
    first.append_child(&nested).unwrap();
    let later = child(&document, "button");
    later.set_id("action").unwrap();

    let found = document.element_by_id("action").unwrap().unwrap();
    assert_eq!(
        found
            .parent()
            .unwrap()
            .unwrap()
            .get_attribute("id")
            .unwrap()
            .as_deref(),
        Some("container")
    );
    first.remove().unwrap();
    assert!(document.element_by_id("action").unwrap().is_some());
    later.remove().unwrap();
    assert!(document.element_by_id("action").unwrap().is_none());
}

#[test]
fn native_detach_preserves_subtree_handles_and_listeners_for_reattachment() {
    let document = document();
    let container = child(&document, "div");
    container.set_id("container").unwrap();
    let button = Element::create(&document, "button").unwrap();
    button.set_id("action").unwrap();
    container.append_child(&button).unwrap();
    let clicks = Rc::new(Cell::new(0));
    let seen = clicks.clone();
    button
        .on("click", move |_| seen.set(seen.get() + 1))
        .unwrap();
    button.focus().unwrap();
    assert!(document.focused_element().unwrap().is_some());

    container.detach().unwrap();
    assert!(container.parent().unwrap().is_none());
    assert!(document.element_by_id("action").unwrap().is_none());
    assert!(document.focused_element().unwrap().is_none());
    assert_eq!(
        button.parent().unwrap().unwrap().kind().unwrap(),
        ElementTag::Div
    );

    container.set_width(LengthValue::px(70.0)).unwrap();
    document.body().append_child(&container).unwrap();
    assert!(document.element_by_id("action").unwrap().is_some());
    button.click().unwrap();
    assert_eq!(clicks.get(), 1);
    container.remove().unwrap();
    assert!(button.kind().is_err());
}

#[test]
fn native_layout_read_then_id_style_mutation_updates_the_same_document() {
    let document = document();
    let target = child(&document, "div");
    target.set_id("target").unwrap();
    sized(&target, 80.0, 20.0);

    // A Chromium fixture can use a layout read before changing an element's
    // width. Applications perform both operations through retained Rust APIs.
    assert!(document.body().bounding_rect().unwrap().is_some());
    assert_eq!(target.bounding_rect().unwrap().unwrap().width, 80.0);
    let found = document.element_by_id("target").unwrap().unwrap();
    found.set_width(LengthValue::px(50.0)).unwrap();
    assert_eq!(target.bounding_rect().unwrap().unwrap().width, 50.0);
}

#[test]
fn native_geometry_includes_all_column_fragments() {
    let document = document();
    let columns = child(&document, "div");
    columns.set_display(Display::Block).unwrap();
    columns.set_width(LengthValue::px(300.0)).unwrap();
    columns.set_column_count(Some(3)).unwrap();
    columns.set_column_gap(LengthValue::px(24.0)).unwrap();
    let wrapper = Element::create(&document, "div").unwrap();
    wrapper.set_display(Display::Block).unwrap();
    wrapper.set_max_height(LengthValue::px(160.0)).unwrap();
    wrapper.set_id("constrained wrapper").unwrap();
    wrapper
        .set_accessibility_label("constrained wrapper")
        .unwrap();
    columns.append_child(&wrapper).unwrap();
    let target = Element::create(&document, "div").unwrap();
    sized(&target, 50.0, 200.0);
    target
        .set_border(Border {
            width: 3.0,
            style: BorderStyle::Solid,
            color: Color::BLACK,
        })
        .unwrap();
    wrapper.append_child(&target).unwrap();
    target.set_id("overflowing child").unwrap();
    target.set_accessibility_label("column target").unwrap();

    let bounds = target.bounding_rect().unwrap().unwrap();
    assert_eq!(bounds.x, 0.0);
    assert_eq!(bounds.y, 0.0);
    assert_eq!(bounds.width, 272.0);
    assert_eq!(bounds.height, 68.671875);
    assert_eq!(target.width().unwrap(), 272.0);
    assert_eq!(target.height().unwrap(), 68.671875);
    let tree = document.accessibility_update().unwrap();
    let accessible = tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("column target"))
        .unwrap();
    let accessible_bounds = accessible.1.bounds().unwrap();
    assert_eq!(
        (
            accessible_bounds.x0,
            accessible_bounds.y0,
            accessible_bounds.x1,
            accessible_bounds.y1
        ),
        (0.0, 0.0, 272.0, 68.671875)
    );
    let rects = target.client_rects().unwrap();
    assert_eq!(rects.len(), 3);
    assert_eq!(
        rects
            .iter()
            .map(|rect| (rect.x, rect.y, rect.width, rect.height))
            .collect::<Vec<_>>(),
        [
            (0.0, 0.0, 56.0, 68.671875),
            (108.0, 0.0, 56.0, 68.671875),
            (216.0, 0.0, 56.0, 68.65625)
        ]
    );
    // The constrained wrapper owns only 160px of source border box, while
    // its taller child continues through the last column as visible overflow.
    assert_eq!(
        wrapper
            .client_rects()
            .unwrap()
            .iter()
            .map(|rect| (rect.x, rect.y, rect.width, rect.height))
            .collect::<Vec<_>>(),
        [
            (0.0, 0.0, 84.0, 68.671875),
            (108.0, 0.0, 84.0, 68.671875),
            (216.0, 0.0, 84.0, 22.65625)
        ]
    );

    let hit_id = |x, y| {
        document
            .hit_test(x, y)
            .unwrap()
            .and_then(|element| element.get_attribute("id").unwrap())
    };
    assert_eq!(hit_id(280.0, 10.0).as_deref(), Some("constrained wrapper"));
    assert_ne!(hit_id(280.0, 40.0).as_deref(), Some("constrained wrapper"));
    assert_eq!(hit_id(230.0, 40.0).as_deref(), Some("overflowing child"));

    // Shortening the box does not shorten its overflowing child's fragments.
    // Empty continuations remain in client_rects but do not enlarge bounds.
    let owned_rects = wrapper.client_rects().unwrap();
    let child_rects = target.client_rects().unwrap();
    wrapper.set_max_height(LengthValue::px(120.0)).unwrap();
    let shortened = wrapper.client_rects().unwrap();
    assert_eq!(shortened[1].height, 51.328125);
    assert_eq!(shortened[2].height, 0.0);
    assert_eq!(wrapper.bounding_rect().unwrap().unwrap().width, 192.0);
    assert_eq!(owned_rects[2].height, 22.65625);
    assert_eq!(target.client_rects().unwrap(), child_rects);
    assert_eq!(hit_id(230.0, 40.0).as_deref(), Some("overflowing child"));
    assert_ne!(hit_id(280.0, 10.0).as_deref(), Some("constrained wrapper"));
    let tree = document.accessibility_update().unwrap();
    let accessible = tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("constrained wrapper"))
        .unwrap();
    let bounds = accessible.1.bounds().unwrap();
    assert_eq!(
        (bounds.x0, bounds.y0, bounds.x1, bounds.y1),
        (0.0, 0.0, 192.0, 68.671875)
    );

    wrapper.set_max_height(LengthValue::px(0.0)).unwrap();
    let empty_rects = wrapper.client_rects().unwrap();
    assert_eq!(
        empty_rects
            .iter()
            .map(|rect| (rect.x, rect.y, rect.width, rect.height))
            .collect::<Vec<_>>(),
        [
            (0.0, 0.0, 84.0, 0.0),
            (108.0, 0.0, 84.0, 0.0),
            (216.0, 0.0, 84.0, 0.0)
        ]
    );
    let empty = wrapper.bounding_rect().unwrap().unwrap();
    // Pinned Chromium's rectangle union keeps the final all-empty fragment.
    assert_eq!(
        (empty.x, empty.y, empty.width, empty.height),
        (216.0, 0.0, 84.0, 0.0)
    );
    let tree = document.accessibility_update().unwrap();
    let accessible = tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("constrained wrapper"))
        .unwrap();
    let bounds = accessible.1.bounds().unwrap();
    assert_eq!(
        (bounds.x0, bounds.y0, bounds.x1, bounds.y1),
        (216.0, 0.0, 300.0, 0.0)
    );
    assert_eq!(target.client_rects().unwrap(), child_rects);
    wrapper.set_max_height(LengthValue::px(160.0)).unwrap();
    wrapper.set_min_height(LengthValue::px(180.0)).unwrap();
    assert_eq!(wrapper.client_rects().unwrap()[2].height, 42.65625);
    assert_eq!(hit_id(280.0, 40.0).as_deref(), Some("constrained wrapper"));

    // A clipping descendant must not turn the containing box's own end
    // into an authored overflow clip. Its visible child remains interactive
    // through the larger continuation extent carried by the fragmentainer.
    wrapper.set_min_height(LengthValue::px(0.0)).unwrap();
    let clipped_descendant = Element::create(&document, "div").unwrap();
    sized(&clipped_descendant, 20.0, 20.0);
    clipped_descendant.set_overflow(Overflow::Hidden).unwrap();
    target.append_child(&clipped_descendant).unwrap();
    assert_eq!(wrapper.client_rects().unwrap()[2].height, 22.65625);
    assert_eq!(hit_id(230.0, 40.0).as_deref(), Some("overflowing child"));
    assert_eq!(target.client_rects().unwrap(), child_rects);
    // A small atomic child does not move its ancestors' decorations outside
    // their column clips or extend the wrapper's own background into child flow.
    document.body().set_background_color(Color::WHITE).unwrap();
    columns
        .set_background_color(Color::from_rgba8(128, 128, 128, 255))
        .unwrap();
    wrapper
        .set_background_color(Color::from_rgba8(255, 255, 0, 255))
        .unwrap();
    let bitmap = document.render_to_bitmap().unwrap();
    let pixel = |x: usize, y: usize| {
        let offset = y * bitmap.stride() + x * 4;
        &bitmap.pixels()[offset..offset + 4]
    };
    assert_eq!(pixel(0, 100), [255, 255, 255, 255]);
    assert_eq!(pixel(60, 100), [255, 255, 255, 255]);
    assert_eq!(pixel(280, 40), [128, 128, 128, 255]);
    wrapper.set_max_height(LengthValue::px(120.0)).unwrap();
    assert_eq!(wrapper.client_rects().unwrap()[1].height, 51.328125);
    assert_eq!(hit_id(122.0, 60.0).as_deref(), Some("overflowing child"));
    assert_ne!(hit_id(170.0, 60.0).as_deref(), Some("constrained wrapper"));
    // Atomic contents establish a minimum feasible balanced column size.
    // All columns share that size; an independently sized parent keeps its
    // own final decoration after the contents end.
    wrapper.set_max_height(LengthValue::px(160.0)).unwrap();
    for (height, column_height, child_heights, wrapper_heights) in [
        (68.0, 71.0, vec![71.0, 71.0, 64.0], vec![71.0, 71.0, 18.0]),
        (69.0, 72.0, vec![72.0, 72.0, 62.0], vec![72.0, 72.0, 16.0]),
        (90.0, 93.0, vec![93.0, 93.0, 20.0], vec![93.0, 67.0, 0.0]),
        (200.0, 206.0, vec![206.0], vec![160.0]),
        (300.0, 300.0, vec![206.0], vec![160.0]),
    ] {
        clipped_descendant
            .set_height(LengthValue::px(height))
            .unwrap();
        assert_eq!(columns.height().unwrap(), column_height, "child {height}");
        assert_eq!(
            target
                .client_rects()
                .unwrap()
                .iter()
                .map(|r| r.height)
                .collect::<Vec<_>>(),
            child_heights,
            "child {height}"
        );
        assert_eq!(
            wrapper
                .client_rects()
                .unwrap()
                .iter()
                .map(|r| r.height)
                .collect::<Vec<_>>(),
            wrapper_heights,
            "child {height}"
        );
    }
    // A capped fragmentainer must defer an atomic child that cannot fit
    // after the first border. The containing boxes keep their own fragments.
    columns.set_max_height(LengthValue::px(80.0)).unwrap();
    for (height, child_heights, wrapper_heights) in [
        (90.0, vec![80.0, 90.0, 36.0], vec![80.0, 80.0, 0.0]),
        (200.0, vec![80.0, 126.0], vec![80.0, 80.0]),
        (300.0, vec![80.0, 126.0], vec![80.0, 80.0]),
    ] {
        clipped_descendant
            .set_height(LengthValue::px(height))
            .unwrap();
        assert_eq!(columns.height().unwrap(), 80.0, "capped child {height}");
        assert_eq!(
            target
                .client_rects()
                .unwrap()
                .iter()
                .map(|r| r.height)
                .collect::<Vec<_>>(),
            child_heights,
            "capped child {height}"
        );
        assert_eq!(
            wrapper
                .client_rects()
                .unwrap()
                .iter()
                .map(|r| r.height)
                .collect::<Vec<_>>(),
            wrapper_heights,
            "capped child {height}"
        );
        let bitmap = document.render_to_bitmap().unwrap();
        let pixel = |x: usize, y: usize| {
            let offset = y * bitmap.stride() + x * 4;
            &bitmap.pixels()[offset..offset + 4]
        };
        assert_eq!(
            pixel(0, 40),
            [0, 0, 0, 255],
            "first border for child {height}"
        );
        assert_eq!(
            pixel(55, 40),
            [0, 0, 0, 255],
            "first border for child {height}"
        );
        assert_eq!(
            pixel(170, 100),
            [255, 255, 255, 255],
            "own background for child {height}"
        );
    }
    // The break uses the column's source coordinates through nested padding.
    wrapper.set_padding_top(LengthValue::px(10.0)).unwrap();
    for (height, child_heights, wrapper_heights) in [
        (90.0, vec![70.0, 90.0, 46.0], vec![80.0, 90.0, 0.0]),
        (200.0, vec![70.0, 136.0], vec![80.0, 90.0]),
        (300.0, vec![70.0, 136.0], vec![80.0, 90.0]),
    ] {
        clipped_descendant
            .set_height(LengthValue::px(height))
            .unwrap();
        let rects = target.client_rects().unwrap();
        assert_eq!(rects[0].y, 10.0, "padded child {height}");
        assert_eq!(rects[1].y, 0.0, "padded child {height}");
        assert_eq!(
            rects.iter().map(|r| r.height).collect::<Vec<_>>(),
            child_heights,
            "padded child {height}"
        );
        assert_eq!(
            wrapper
                .client_rects()
                .unwrap()
                .iter()
                .map(|r| r.height)
                .collect::<Vec<_>>(),
            wrapper_heights,
            "padded child {height}"
        );
    }
    // Vertical writing uses maximum width as the containing block's bound.
    // Its visible child still contributes all 206 block-axis pixels to balance.
    for mode in [WritingMode::VerticalLr, WritingMode::VerticalRl] {
        let vertical_document = Document::new(320, 240).unwrap();
        let columns = child(&vertical_document, "div");
        columns.set_display(Display::Block).unwrap();
        columns.set_height(LengthValue::px(300.0)).unwrap();
        columns
            .set_property(
                StyleProperty::WritingMode,
                StyleValue::Renderer(RendererStyleValue::WritingMode(mode)),
            )
            .unwrap();
        columns.set_column_count(Some(3)).unwrap();
        columns.set_column_gap(LengthValue::px(24.0)).unwrap();
        let wrapper = Element::create(&vertical_document, "div").unwrap();
        wrapper.set_display(Display::Block).unwrap();
        wrapper
            .set_property(
                StyleProperty::WritingMode,
                StyleValue::Renderer(RendererStyleValue::WritingMode(mode)),
            )
            .unwrap();
        wrapper.set_max_width(LengthValue::px(160.0)).unwrap();
        columns.append_child(&wrapper).unwrap();
        let target = Element::create(&vertical_document, "div").unwrap();
        sized(&target, 200.0, 50.0);
        target
            .set_border(Border {
                width: 3.0,
                style: BorderStyle::Solid,
                color: Color::BLACK,
            })
            .unwrap();
        target.set_id("vertical overflowing child").unwrap();
        wrapper.append_child(&target).unwrap();
        assert_eq!(columns.width().unwrap(), 68.671875, "{mode:?}");
        let parent_rects = wrapper.client_rects().unwrap();
        let child_rects = target.client_rects().unwrap();
        assert_eq!(
            parent_rects
                .iter()
                .map(|r| (r.y, r.width, r.height))
                .collect::<Vec<_>>(),
            [
                (0.0, 68.671875, 84.0),
                (108.0, 68.671875, 84.0),
                (216.0, 22.65625, 84.0)
            ],
            "{mode:?}"
        );
        assert_eq!(
            child_rects
                .iter()
                .map(|r| (r.y, r.width, r.height))
                .collect::<Vec<_>>(),
            [
                (0.0, 68.671875, 56.0),
                (108.0, 68.671875, 56.0),
                (216.0, 68.65625, 56.0)
            ],
            "{mode:?}"
        );
        assert_eq!(
            parent_rects[2].x,
            if mode == WritingMode::VerticalRl {
                46.015625
            } else {
                0.0
            }
        );
        let point = if mode == WritingMode::VerticalRl {
            20.0
        } else {
            40.0
        };
        let hit = vertical_document.hit_test(point, 230.0).unwrap().unwrap();
        assert_eq!(
            hit.get_attribute("id").unwrap().as_deref(),
            Some("vertical overflowing child")
        );
    }
}

#[test]
fn native_geometry_is_independent_of_pointer_and_visibility() {
    let document = document();
    let target = child(&document, "div");
    sized(&target, 80.0, 30.0);
    let initial = target.bounding_rect().unwrap().unwrap();
    target.set_pointer_events(PointerEvents::None).unwrap();
    assert_eq!(target.bounding_rect().unwrap(), Some(initial));
    assert_eq!(target.client_rects().unwrap(), [initial]);
    target.set_visibility(Visibility::Hidden).unwrap();
    assert_eq!(target.bounding_rect().unwrap(), Some(initial));
    target.set_display(Display::None).unwrap();
    assert!(target.bounding_rect().unwrap().is_none());
    assert!(target.client_rects().unwrap().is_empty());
}

#[test]
fn native_geometry_preserves_empty_and_singular_boxes() {
    let document = document();
    let target = child(&document, "div");
    target.set_id("collapsed").unwrap();
    sized(&target, 0.0, 30.0);
    let bounds = target.bounding_rect().unwrap().unwrap();
    assert_eq!((bounds.width, bounds.height), (0.0, 30.0));
    assert_eq!(target.client_rects().unwrap(), [bounds]);
    sized(&target, 80.0, 30.0);
    target
        .set_transform(TransformList(vec![TransformOperation::Scale(0.0, 1.0)]))
        .unwrap();
    let bounds = target.bounding_rect().unwrap().unwrap();
    assert_eq!(
        (bounds.x, bounds.y, bounds.width, bounds.height),
        (40.0, 0.0, 0.0, 30.0)
    );
    assert_eq!(target.client_rects().unwrap(), [bounds]);
    assert!(!document
        .hit_test(40.0, 5.0)
        .unwrap()
        .is_some_and(|hit| { hit.get_attribute("id").unwrap().as_deref() == Some("collapsed") }));
}

#[test]
fn native_geometry_updates_after_scroll_transform_and_detachment() {
    for scale in [1.0, 1.25, 1.5, 2.0, 3.0] {
        let document = Document::with_viewport_metrics(
            ViewportMetrics::from_logical_size(320.0, 240.0, scale).unwrap(),
        )
        .unwrap();
        let scroller = child(&document, "div");
        sized(&scroller, 80.0, 50.0);
        scroller.set_overflow(Overflow::Hidden).unwrap();
        let target = Element::create(&document, "div").unwrap();
        sized(&target, 120.0, 100.0);
        scroller.append_child(&target).unwrap();
        let original = target.client_rects().unwrap();
        assert_eq!(
            [
                original[0].x,
                original[0].y,
                original[0].width,
                original[0].height
            ],
            recorded::bounds(scale, "scrolled", "original")
        );

        scroller.scroll_to(20.0, 30.0).unwrap();
        let scrolled = target.bounding_rect().unwrap().unwrap();
        assert_eq!(
            [scrolled.x, scrolled.y, scrolled.width, scrolled.height],
            recorded::bounds(scale, "scrolled", "scrolled")
        );
        target
            .set_transform(TransformList(vec![TransformOperation::Translate(
                LengthValue::px(15.0),
                LengthValue::px(7.0),
            )]))
            .unwrap();
        let transformed = target.bounding_rect().unwrap().unwrap();
        assert_eq!(
            [
                transformed.x,
                transformed.y,
                transformed.width,
                transformed.height
            ],
            recorded::bounds(scale, "scrolled", "transformed")
        );
        assert_eq!((original[0].x, original[0].y), (0.0, 0.0));

        target.detach().unwrap();
        assert!(target.client_rects().unwrap().is_empty());
        assert!(target.bounding_rect().unwrap().is_none());
        scroller.append_child(&target).unwrap();
        assert_eq!(target.client_rects().unwrap(), [transformed]);

        // A detached query skips unrelated layout; an attached query is a
        // layout barrier and clamps the parent's now-empty scrolling range.
        target.detach().unwrap();
        assert!(target.client_rects().unwrap().is_empty());
        assert!(target.bounding_rect().unwrap().is_none());
        assert!(target.scroll_metrics().unwrap().is_none());
        let empty = scroller.scroll_metrics().unwrap().unwrap();
        assert_eq!((empty.scroll_width, empty.scroll_height), (80.0, 50.0));
        assert_eq!(
            (
                scroller.scroll_left().unwrap(),
                scroller.scroll_top().unwrap()
            ),
            (0.0, 0.0)
        );
        scroller.append_child(&target).unwrap();
        let after_barrier = target.bounding_rect().unwrap().unwrap();
        assert_eq!(
            (
                after_barrier.x,
                after_barrier.y,
                after_barrier.width,
                after_barrier.height
            ),
            (15.0, 7.0, 120.0, 100.0)
        );
        assert_eq!((original[0].x, original[0].y), (0.0, 0.0));
        target.remove().unwrap();
        assert!(target.client_rects().is_err());
    }
}

#[test]
fn native_table_helpers_preserve_owned_geometry_and_single_effects() {
    for scale in [1.0, 1.25, 1.5, 2.0, 3.0] {
        let document = Document::with_viewport_metrics(
            ViewportMetrics::from_logical_size(320.0, 240.0, scale).unwrap(),
        )
        .unwrap();
        let table = child(&document, "div");
        table.set_display(Display::Table).unwrap();
        table.set_width(LengthValue::px(120.0)).unwrap();
        table
            .set_border_spacing((Length::px(0.0), Length::px(0.0)))
            .unwrap();
        let caption = Element::create(&document, "div").unwrap();
        caption.set_display(Display::TableCaption).unwrap();
        caption.set_height(LengthValue::px(16.0)).unwrap();
        table.append_child(&caption).unwrap();
        let group = Element::create(&document, "div").unwrap();
        group.set_display(Display::TableRowGroup).unwrap();
        table.append_child(&group).unwrap();
        let cell = Element::create(&document, "div").unwrap();
        cell.set_display(Display::TableCell).unwrap();
        cell.set_width(LengthValue::px(120.0)).unwrap();
        cell.set_height(LengthValue::px(24.0)).unwrap();
        cell.set_id("owned table cell").unwrap();
        group.append_child(&cell).unwrap();
        let original = table.client_rects().unwrap();
        assert_eq!(original.len(), 1);
        assert_eq!(
            (
                original[0].x,
                original[0].y,
                original[0].width,
                original[0].height
            ),
            (0.0, 0.0, 120.0, 40.0)
        );
        assert_eq!(group.client_rects().unwrap().len(), 1);
        table
            .set_transform(TransformList(vec![TransformOperation::Translate(
                LengthValue::px(13.0),
                LengthValue::px(7.0),
            )]))
            .unwrap();
        group
            .set_transform(TransformList(vec![TransformOperation::Translate(
                LengthValue::px(4.0),
                LengthValue::px(3.0),
            )]))
            .unwrap();
        let expected = cell.bounding_rect().unwrap().unwrap();
        assert_eq!(
            (expected.x, expected.y, expected.width, expected.height),
            (17.0, 26.0, 120.0, 24.0)
        );
        assert_eq!(cell.client_rects().unwrap(), [expected]);
        assert_eq!(group.client_rects().unwrap(), [expected]);
        assert_eq!(table.client_rects().unwrap().len(), 1);
        assert_eq!(
            document
                .hit_test(20.0, 29.0)
                .unwrap()
                .unwrap()
                .get_attribute("id")
                .unwrap()
                .as_deref(),
            Some("owned table cell")
        );
        group.set_pointer_events(PointerEvents::None).unwrap();
        group.set_visibility(Visibility::Hidden).unwrap();
        assert_eq!(group.client_rects().unwrap(), [expected]);
        assert_eq!(table.client_rects().unwrap().len(), 1);
        assert_eq!((original[0].x, original[0].y), (0.0, 0.0));
    }
}

#[test]
fn native_class_lookup_tracks_event_driven_updates_and_detachment() {
    let document = document();
    let first = child(&document, "div");
    first.set_id("first").unwrap();
    first.set_class(" active\tprimary ").unwrap();
    let second = child(&document, "div");
    second.set_id("second").unwrap();
    let button = child(&document, "button");
    let second_for_callback = second.clone();
    button
        .on("click", move |_| {
            assert!(second_for_callback.add_class("active").unwrap());
        })
        .unwrap();

    assert!(first.has_class("active").unwrap());
    assert!(!second.has_class("active").unwrap());
    button.click().unwrap();
    assert!(!second.add_class("active").unwrap());
    let ids: Vec<_> = document
        .elements_with_class("active")
        .unwrap()
        .into_iter()
        .map(|element| element.get_attribute("id").unwrap().unwrap())
        .collect();
    assert_eq!(ids, ["first", "second"]);

    assert!(second.remove_class("active").unwrap());
    assert!(!second.remove_class("active").unwrap());
    assert!(document.elements_with_class("active token").is_err());
    first.remove().unwrap();
    assert!(document.elements_with_class("active").unwrap().is_empty());
}

#[test]
fn native_kind_lookup_tracks_tree_order_and_detachment() {
    let document = document();
    let first = child(&document, "div");
    first.set_id("first").unwrap();
    let nested = Element::create(&document, "textarea").unwrap();
    first.append_child(&nested).unwrap();
    let later = child(&document, "div");
    later.set_id("later").unwrap();
    let detached = Element::create(&document, "div").unwrap();
    let _text = first.create_text_child("not an element").unwrap();

    assert_eq!(nested.kind().unwrap(), ElementTag::TextArea);
    let ids: Vec<_> = document
        .elements_of_kind(ElementTag::Div)
        .unwrap()
        .into_iter()
        .map(|element| element.get_attribute("id").unwrap().unwrap())
        .collect();
    assert_eq!(ids, ["first", "later"]);
    assert!(document
        .elements_of_kind(ElementTag::Text)
        .unwrap()
        .is_empty());
    assert_eq!(
        document
            .elements_of_kind(ElementTag::TextArea)
            .unwrap()
            .len(),
        1
    );

    first.remove().unwrap();
    assert_eq!(
        document
            .elements_of_kind(ElementTag::TextArea)
            .unwrap()
            .len(),
        0
    );
    assert_eq!(document.elements_of_kind(ElementTag::Div).unwrap().len(), 1);
    assert!(nested.kind().is_err());
    assert_eq!(detached.kind().unwrap(), ElementTag::Div);
}

#[test]
fn native_text_nodes_attach_move_and_keep_element_traversal_typed() {
    let document = document();
    let container = child(&document, "div");
    let first = Element::create(&document, "span").unwrap();
    first.set_id("first").unwrap();
    container.append_child(&first).unwrap();
    let second = Element::create(&document, "span").unwrap();
    second.set_id("second").unwrap();
    container.append_child(&second).unwrap();

    let leading_text = document.create_text_node("before").unwrap();
    container.insert_text_before(&leading_text, &first).unwrap();
    let mut middle_text = document.create_text_node("middle").unwrap();
    container.insert_text_before(&middle_text, &second).unwrap();
    assert_eq!(leading_text.data().unwrap(), "before");
    assert_eq!(container.text_content().unwrap(), "beforemiddle");
    assert_eq!(
        container
            .first_child()
            .unwrap()
            .unwrap()
            .get_attribute("id")
            .unwrap()
            .as_deref(),
        Some("first")
    );
    assert_eq!(
        first
            .next_sibling()
            .unwrap()
            .unwrap()
            .get_attribute("id")
            .unwrap()
            .as_deref(),
        Some("second")
    );
    assert!(second.next_sibling().unwrap().is_none());

    let before = document.render_to_bitmap().unwrap();
    leading_text.set_data("a longer native text node").unwrap();
    assert_eq!(
        container.text_content().unwrap(),
        "a longer native text nodemiddle"
    );
    assert_ne!(
        before.pixels(),
        document.render_to_bitmap().unwrap().pixels()
    );

    let other = child(&document, "div");
    other.set_id("text-parent").unwrap();
    other.append_text_child(&middle_text).unwrap();
    assert_eq!(middle_text.data().unwrap(), "middle");
    assert_eq!(other.text_content().unwrap(), "middle");
    assert!(other.first_child().unwrap().is_none());
    assert_eq!(
        middle_text
            .parent()
            .unwrap()
            .unwrap()
            .get_attribute("id")
            .unwrap()
            .as_deref(),
        Some("text-parent")
    );
    middle_text.detach().unwrap();
    assert!(middle_text.parent().unwrap().is_none());
    assert_eq!(other.text_content().unwrap(), "");
    middle_text.set_data("reattached").unwrap();
    container.append_text_child(&middle_text).unwrap();
    assert_eq!(
        container.text_content().unwrap(),
        "a longer native text nodereattached"
    );
    let foreign_document = Document::new(320, 240).unwrap();
    let foreign = foreign_document.create_text_node("foreign").unwrap();
    assert!(container.append_text_child(&foreign).is_err());
}

#[test]
fn computed_style_is_an_owned_native_snapshot() {
    let document = document();
    let element = child(&document, "div");
    element.set_width(LengthValue::px(42.0)).unwrap();
    let original = element.computed_style().unwrap();

    element.set_width(LengthValue::px(84.0)).unwrap();
    let updated = element.computed_style().unwrap();
    assert_ne!(original.width, updated.width);
    assert_eq!(original.width, Length::px(42.0));
    assert_eq!(updated.width, Length::px(84.0));

    element.remove().unwrap();
    assert!(element.computed_style().is_err());
}

#[test]
fn removed_weak_handle_expires() {
    let document = document();
    let element = child(&document, "div");
    let weak = element.downgrade();
    element.remove().unwrap();
    assert!(weak.upgrade().is_none());
}

#[test]
fn cross_document_ownership_is_rejected() {
    let first = document();
    let second = document();
    let foreign = child(&second, "div");
    assert!(first.body().append_child(&foreign).is_err());
}

#[test]
fn large_list_updates_remain_mutable() {
    let document = document();
    let list = child(&document, "div");
    for value in 0..256 {
        let row = Element::create(&document, "span").unwrap();
        row.set_text(&format!("row {value}")).unwrap();
        list.append_child(&row).unwrap();
    }
    list.remove_all_children().unwrap();
    assert!(list.first_child().unwrap().is_none());
}

#[test]
fn button_pointer_activation_dispatches_click() {
    let document = document();
    let button = child(&document, "button");
    sized(&button, 80.0, 40.0);
    let clicked = Rc::new(Cell::new(false));
    let observed = clicked.clone();
    button.on("click", move |_| observed.set(true)).unwrap();
    document.update_all().unwrap();
    document
        .dispatch_mouse_event(
            MouseEventType::Down,
            10.0,
            10.0,
            MouseButton::Main,
            Modifiers::NONE,
        )
        .unwrap();
    document
        .dispatch_mouse_event(
            MouseEventType::Up,
            10.0,
            10.0,
            MouseButton::Main,
            Modifiers::NONE,
        )
        .unwrap();
    assert!(clicked.get());
}

#[test]
fn checkbox_keyboard_activation_toggles() {
    let document = document();
    let checkbox = child(&document, "input");
    checkbox.set_attribute("type", "checkbox").unwrap();
    checkbox.focus().unwrap();
    let events = Rc::new(RefCell::new(Vec::new()));
    for kind in ["keydown", "keyup", "click", "input", "change"] {
        let events = events.clone();
        checkbox
            .on(kind, move |_| events.borrow_mut().push(kind))
            .unwrap();
    }
    document
        .dispatch_key_event(KeyEventType::Down, 32, Some(" "), Modifiers::NONE)
        .unwrap();
    assert!(!checkbox.is_checked().unwrap());
    assert_eq!(events.borrow().as_slice(), ["keydown"]);
    document
        .dispatch_key_event(KeyEventType::Up, 32, Some(" "), Modifiers::NONE)
        .unwrap();
    assert!(checkbox.is_checked().unwrap());
    assert_eq!(
        events.borrow().as_slice(),
        ["keydown", "keyup", "click", "input", "change"]
    );
}

#[test]
fn named_radio_group_is_exclusive() {
    let document = document();
    let first = child(&document, "input");
    let second = child(&document, "input");
    for radio in [&first, &second] {
        radio.set_attribute("type", "radio").unwrap();
        radio.set_attribute("name", "choice").unwrap();
    }
    first.set_checked(true).unwrap();
    second.set_checked(true).unwrap();
    assert!(!first.is_checked().unwrap());
    assert!(second.is_checked().unwrap());
}

#[test]
fn unicode_grapheme_editing() {
    let document = document();
    let input = child(&document, "input");
    input.set_control_value("a👨‍👩‍👧‍👦").unwrap();
    input.focus().unwrap();
    input.set_selection("a👨‍👩‍👧‍👦".len(), "a👨‍👩‍👧‍👦".len()).unwrap();
    document
        .dispatch_key_event(KeyEventType::Down, 8, Some("Backspace"), Modifiers::NONE)
        .unwrap();
    assert_eq!(input.control_value().unwrap().as_deref(), Some("a"));
}

#[test]
fn textarea_accepts_multiline_text() {
    let document = document();
    let textarea = child(&document, "textarea");
    textarea.focus().unwrap();
    document.dispatch_text_input("one\ntwo").unwrap();
    assert_eq!(
        textarea.control_value().unwrap().as_deref(),
        Some("one\ntwo")
    );

    textarea.set_control_value("é👍z").unwrap();
    textarea.set_selection(2, 6).unwrap();
    let edits = Rc::new(RefCell::new(Vec::new()));
    for event_type in ["beforeinput", "input"] {
        let edits = edits.clone();
        textarea
            .on(event_type, move |event| {
                edits
                    .borrow_mut()
                    .push((event.event_type.clone(), event.key_text.clone()));
            })
            .unwrap();
    }
    let clicks = Rc::new(Cell::new(0));
    let seen_clicks = clicks.clone();
    textarea
        .on("click", move |_| seen_clicks.set(seen_clicks.get() + 1))
        .unwrap();
    document
        .dispatch_key_input(
            KeyEventType::Down,
            13,
            Some("Enter"),
            Some("\r"),
            Modifiers::NONE,
        )
        .unwrap();
    assert_eq!(textarea.control_value().unwrap().as_deref(), Some("é\nz"));
    assert_eq!(textarea.selection().unwrap(), Some((3, 3)));
    assert_eq!(
        &*edits.borrow(),
        &[
            ("beforeinput".to_owned(), "\n".to_owned()),
            ("input".to_owned(), "\n".to_owned())
        ]
    );
    assert_eq!(clicks.get(), 0);

    for (kind, code, key, text, modifiers) in [
        (KeyEventType::Up, 13, "Enter", "\r", Modifiers::NONE),
        (KeyEventType::Down, 81, "q", "\r", Modifiers::NONE),
        (KeyEventType::Down, 81, "q", "q", Modifiers::CTRL),
        (KeyEventType::Down, 81, "q", "q", Modifiers::META),
    ] {
        document
            .dispatch_key_input(kind, code, Some(key), Some(text), modifiers)
            .unwrap();
        assert_eq!(textarea.control_value().unwrap().as_deref(), Some("é\nz"));
        assert_eq!(edits.borrow().len(), 2);
    }

    document
        .dispatch_key_event(KeyEventType::Down, 90, Some("z"), Modifiers::CTRL)
        .unwrap();
    assert_eq!(textarea.control_value().unwrap().as_deref(), Some("é👍z"));
    textarea
        .on("keydown", |event| event.prevent_default())
        .unwrap();
    let event_count = edits.borrow().len();
    document
        .dispatch_key_event(KeyEventType::Down, 13, Some("Enter"), Modifiers::NONE)
        .unwrap();
    assert_eq!(textarea.control_value().unwrap().as_deref(), Some("é👍z"));
    assert_eq!(edits.borrow().len(), event_count);
    textarea.remove_event("keydown").unwrap();
    textarea
        .on("beforeinput", |event| event.prevent_default())
        .unwrap();
    document
        .dispatch_key_event(KeyEventType::Down, 13, Some("Enter"), Modifiers::NONE)
        .unwrap();
    assert_eq!(textarea.control_value().unwrap().as_deref(), Some("é👍z"));
    assert_eq!(edits.borrow().len(), event_count + 1);
    textarea.remove_event("beforeinput").unwrap();

    let input = child(&document, "input");
    let callback_input = input.clone();
    textarea
        .on("keydown", move |_| callback_input.focus().unwrap())
        .unwrap();
    document
        .dispatch_key_event(KeyEventType::Down, 13, Some("Enter"), Modifiers::NONE)
        .unwrap();
    assert_eq!(input.control_value().unwrap().as_deref(), Some(""));
    assert_eq!(textarea.control_value().unwrap().as_deref(), Some("é👍z"));
    textarea.remove_event("keydown").unwrap();
    input.focus().unwrap();
    let seen_clicks = clicks.clone();
    input
        .on("click", move |_| seen_clicks.set(seen_clicks.get() + 1))
        .unwrap();
    for (code, text) in [(13, "Enter"), (32, " ")] {
        document
            .dispatch_key_event(KeyEventType::Down, code, Some(text), Modifiers::NONE)
            .unwrap();
    }
    assert_eq!(input.control_value().unwrap().as_deref(), Some(""));
    assert_eq!(clicks.get(), 0);
}

#[test]
fn read_only_text_controls_keep_selection_and_reject_native_edits() {
    for tag in ["input", "textarea"] {
        let document = document();
        let target = child(&document, tag);
        target.set_control_value("original").unwrap();
        target.set_selection(0, 8).unwrap();
        target.set_attribute("readonly", "").unwrap();
        target.set_accessibility_label("readonly target").unwrap();
        target.focus().unwrap();
        let input_events = Rc::new(RefCell::new(Vec::new()));
        for event_type in ["beforeinput", "input"] {
            let seen = input_events.clone();
            target
                .on(event_type, move |event| {
                    seen.borrow_mut()
                        .push((event.event_type.clone(), event.key_text.clone()))
                })
                .unwrap();
        }
        document.dispatch_text_input("replacement").unwrap();
        document
            .dispatch_key_event(KeyEventType::Char, 0, Some("typed"), Modifiers::NONE)
            .unwrap();
        document
            .dispatch_key_event(KeyEventType::Down, 8, Some("Backspace"), Modifiers::NONE)
            .unwrap();
        document
            .dispatch_key_event(KeyEventType::Down, 13, Some("Enter"), Modifiers::NONE)
            .unwrap();
        document.dispatch_composition_start().unwrap();
        document.dispatch_composition_update("preview").unwrap();
        document.dispatch_composition_end("committed").unwrap();
        assert_eq!(target.control_value().unwrap().as_deref(), Some("original"));
        assert!(
            input_events.borrow().is_empty(),
            "{tag}: {:?}",
            input_events.borrow()
        );
        assert!(target
            .perform_accessibility_action(AccessibilityAction::SetValue("blocked".into()))
            .is_err());
        assert!(target
            .perform_accessibility_action(AccessibilityAction::ReplaceSelectedText(
                "blocked".into()
            ))
            .is_err());
        assert_eq!(target.control_value().unwrap().as_deref(), Some("original"));
        let tree = document.accessibility_update().unwrap();
        let node = &tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("readonly target"))
            .unwrap()
            .1;
        assert!(node.is_read_only());
        assert!(!node.supports_action(div::AccessibilityPlatformAction::SetValue));
        assert!(!node.supports_action(div::AccessibilityPlatformAction::ReplaceSelectedText));
        assert!(node.supports_action(div::AccessibilityPlatformAction::SetTextSelection));
        document
            .dispatch_key_event(KeyEventType::Down, 65, Some("a"), Modifiers::CTRL)
            .unwrap();
        assert_eq!(target.selection().unwrap(), Some((0, 8)));

        // Explicit native application writes remain available in read-only mode.
        target.set_control_value("application").unwrap();
        assert_eq!(
            target.control_value().unwrap().as_deref(),
            Some("application")
        );
        target.set_selection(11, 11).unwrap();
        target.remove_attribute("readonly").unwrap();
        document
            .dispatch_key_input(
                KeyEventType::Down,
                81,
                Some("q"),
                Some("!"),
                Modifiers::NONE,
            )
            .unwrap();
        assert_eq!(
            target.control_value().unwrap().as_deref(),
            Some("application!")
        );
        assert_eq!(input_events.borrow().len(), 2);
    }
}

#[test]
fn ime_composition_commits_once() {
    let document = document();
    let input = child(&document, "input");
    input.focus().unwrap();
    document.dispatch_composition_start().unwrap();
    document.dispatch_composition_update("かな").unwrap();
    document.dispatch_composition_end("かな").unwrap();
    assert_eq!(input.control_value().unwrap().as_deref(), Some("かな"));
}

#[test]
fn ime_commits_final_text_after_platform_clears_preview_as_one_undo_step() {
    let document = document();
    let input = child(&document, "input");
    input.set_control_value("leftかなright").unwrap();
    input.set_selection(4, 10).unwrap();
    input.focus().unwrap();
    let events = Rc::new(RefCell::new(Vec::new()));
    for name in ["beforeinput", "compositionend", "input"] {
        let observed = events.clone();
        let retained = input.clone();
        input
            .on(name, move |event| {
                // Native callbacks can inspect and mutate this same document.
                retained.set_attribute("data-last-event", name).unwrap();
                observed.borrow_mut().push((
                    event.event_type.clone(),
                    event.key_text.clone(),
                    retained.control_value().unwrap().unwrap(),
                ));
            })
            .unwrap();
    }
    document.dispatch_composition_start().unwrap();
    document.dispatch_composition_update("ka").unwrap();
    document.dispatch_composition_update("kanji").unwrap();
    // An input method can clear its preview before the final commit.
    document.dispatch_composition_update("").unwrap();
    document.dispatch_composition_end("漢字").unwrap();
    assert_eq!(
        input.control_value().unwrap().as_deref(),
        Some("left漢字right")
    );
    assert_eq!(
        events.borrow().as_slice(),
        // Previews are edits too, and `input` comes before `compositionend`:
        // the `max_compose_*` scenarios of the text-entry-v1 capture. The
        // cleared preview is announced, which Chrome 147 does as well.
        [
            ("beforeinput", "ka", "leftかなright"),
            ("input", "ka", "leftkaright"),
            ("beforeinput", "kanji", "leftkaright"),
            ("input", "kanji", "leftkanjiright"),
            ("beforeinput", "", "leftkanjiright"),
            ("beforeinput", "漢字", "leftright"),
            ("input", "漢字", "left漢字right"),
            ("compositionend", "漢字", "left漢字right"),
        ]
        .map(|(name, text, value)| (name.to_owned(), text.to_owned(), value.to_owned()))
    );
    assert_eq!(input.selection().unwrap(), Some((10, 10)));
    assert!(input
        .get_attribute("data-divui-composition-start")
        .unwrap()
        .is_none());
    document
        .dispatch_key_event(KeyEventType::Down, 90, Some("z"), Modifiers::CTRL)
        .unwrap();
    assert_eq!(
        input.control_value().unwrap().as_deref(),
        Some("leftかなright")
    );
    document
        .dispatch_key_event(
            KeyEventType::Down,
            90,
            Some("z"),
            Modifiers::CTRL | Modifiers::SHIFT,
        )
        .unwrap();
    assert_eq!(
        input.control_value().unwrap().as_deref(),
        Some("left漢字right")
    );
    for name in ["beforeinput", "compositionend", "input"] {
        input.remove_event(name).unwrap();
    }
}

#[test]
fn ime_cancel_restores_selection_pixels_and_existing_redo() {
    let document = document();
    let input = child(&document, "input");
    input.set_control_value("original").unwrap();
    input.focus().unwrap();
    document.dispatch_text_input("!").unwrap();
    document
        .dispatch_key_event(KeyEventType::Down, 90, Some("z"), Modifiers::CTRL)
        .unwrap();
    input.set_selection(6, 2).unwrap();
    let before = document.render_to_bitmap().unwrap();
    let inputs = Rc::new(Cell::new(0));
    let observed = inputs.clone();
    input
        .on("input", move |_| observed.set(observed.get() + 1))
        .unwrap();
    document.dispatch_composition_start().unwrap();
    document.dispatch_composition_update("仮").unwrap();
    document.dispatch_composition_update("preview").unwrap();
    document.dispatch_composition_cancel().unwrap();
    assert_eq!(input.control_value().unwrap().as_deref(), Some("original"));
    assert_eq!(input.selection().unwrap(), Some((2, 6)));
    // One for each preview, none for the cancellation.
    assert_eq!(inputs.get(), 2);
    assert!(input
        .get_attribute("data-divui-composition-start")
        .unwrap()
        .is_none());
    assert_eq!(
        before.pixels(),
        document.render_to_bitmap().unwrap().pixels()
    );
    document
        .dispatch_key_event(
            KeyEventType::Down,
            90,
            Some("z"),
            Modifiers::CTRL | Modifiers::SHIFT,
        )
        .unwrap();
    assert_eq!(input.control_value().unwrap().as_deref(), Some("original!"));
}

#[test]
fn ime_ignores_noneditable_controls_and_cancels_when_disabled() {
    let document = document();
    let button = child(&document, "button");
    button.focus().unwrap();
    document.dispatch_composition_start().unwrap();
    document.dispatch_composition_update("preview").unwrap();
    document.dispatch_composition_end("committed").unwrap();
    let input = child(&document, "input");
    input.set_control_value("kept").unwrap();
    input.focus().unwrap();
    document.dispatch_composition_start().unwrap();
    document.dispatch_composition_update("preview").unwrap();
    input.set_attribute("disabled", "").unwrap();
    document.dispatch_composition_end("committed").unwrap();
    assert_eq!(input.control_value().unwrap().as_deref(), Some("kept"));
}

#[test]
fn ime_edits_cannot_be_canceled_by_callbacks() {
    // `compose_cancel_*` and `commit_cancel_*` in the text-entry-v1 capture:
    // cancelling a composition's events changes nothing in Chromium.
    for name in ["beforeinput", "compositionstart", "compositionupdate"] {
        let document = document();
        let input = child(&document, "input");
        input.set_control_value("kept").unwrap();
        input.set_selection(0, 4).unwrap();
        input.focus().unwrap();
        input.on(name, |event| event.prevent_default()).unwrap();
        let inputs = Rc::new(Cell::new(0));
        let observed = inputs.clone();
        input
            .on("input", move |_| observed.set(observed.get() + 1))
            .unwrap();
        document.dispatch_composition_start().unwrap();
        document.dispatch_composition_update("preview").unwrap();
        assert_eq!(input.control_value().unwrap().as_deref(), Some("preview"));
        document.dispatch_composition_end("committed").unwrap();
        assert_eq!(input.control_value().unwrap().as_deref(), Some("committed"));
        assert_eq!(input.selection().unwrap(), Some((9, 9)));
        assert_eq!(inputs.get(), 2);
        input.remove_event(name).unwrap();
        input.remove_event("input").unwrap();
    }
}

#[test]
fn ime_callbacks_cannot_redirect_an_edit_to_a_different_focused_control() {
    let document = document();
    let first = child(&document, "input");
    let second = child(&document, "input");
    first.set_control_value("first").unwrap();
    second.set_control_value("second").unwrap();
    first.focus().unwrap();
    document.dispatch_composition_start().unwrap();
    document.dispatch_composition_update("preview").unwrap();
    let next = second.clone();
    first
        .on("beforeinput", move |_| next.focus().unwrap())
        .unwrap();
    document.dispatch_composition_end("committed").unwrap();
    document
        .dispatch_composition_update("late preview")
        .unwrap();
    document.dispatch_composition_end("late commit").unwrap();
    // The preview stays: `commit_blur_in_beforeinput` in the text-entry-v1
    // capture.
    assert_eq!(
        first.control_value().unwrap().as_deref(),
        Some("firstpreview")
    );
    assert_eq!(second.control_value().unwrap().as_deref(), Some("second"));
    first.remove_event("beforeinput").unwrap();
}

#[test]
fn ime_callback_restarting_the_same_control_keeps_the_new_edit() {
    let document = document();
    let input = child(&document, "input");
    input.focus().unwrap();
    document.dispatch_composition_start().unwrap();
    document.dispatch_composition_update("old preview").unwrap();
    let restarted = Rc::new(Cell::new(false));
    let once = restarted.clone();
    let retained = document.clone();
    input
        .on("beforeinput", move |_| {
            if !once.replace(true) {
                retained.dispatch_composition_start().unwrap();
                retained.dispatch_composition_update("new preview").unwrap();
            }
        })
        .unwrap();
    document.dispatch_composition_end("old commit").unwrap();
    assert!(restarted.get());
    assert_eq!(
        input.control_value().unwrap().as_deref(),
        Some("new preview")
    );
    document.dispatch_composition_end("new commit").unwrap();
    assert_eq!(
        input.control_value().unwrap().as_deref(),
        Some("new commit")
    );
    input.remove_event("beforeinput").unwrap();
}

#[test]
fn ime_callbacks_may_remove_the_target_without_terminating_input_dispatch() {
    let document = document();
    let input = child(&document, "input");
    input.focus().unwrap();
    document.dispatch_composition_start().unwrap();
    document.dispatch_composition_update("preview").unwrap();
    let removed = input.clone();
    input
        .on("beforeinput", move |_| removed.remove().unwrap())
        .unwrap();
    document.dispatch_composition_end("committed").unwrap();
    assert!(document.focused_element().unwrap().is_none());

    let input = child(&document, "input");
    input.focus().unwrap();
    document.dispatch_composition_start().unwrap();
    let removed = input.clone();
    input
        .on("compositionend", move |_| removed.remove().unwrap())
        .unwrap();
    document.dispatch_composition_end("committed").unwrap();
    assert!(document.focused_element().unwrap().is_none());
}

#[test]
fn clipboard_copy_and_paste() {
    let document = document();
    let input = child(&document, "input");
    input.set_control_value("copy").unwrap();
    input.set_selection(0, 4).unwrap();
    input.focus().unwrap();
    document
        .dispatch_key_event(KeyEventType::Down, 0, Some("c"), Modifiers::CTRL)
        .unwrap();
    assert_eq!(document.clipboard_text().unwrap(), "copy");
    input.set_selection(4, 4).unwrap();
    document
        .dispatch_key_event(KeyEventType::Down, 0, Some("v"), Modifiers::CTRL)
        .unwrap();
    assert_eq!(input.control_value().unwrap().as_deref(), Some("copycopy"));
}

#[test]
fn editing_undo_and_redo() {
    let document = document();
    let input = child(&document, "input");
    input.focus().unwrap();
    document.dispatch_text_input("x").unwrap();
    document
        .dispatch_key_event(KeyEventType::Down, 0, Some("z"), Modifiers::CTRL)
        .unwrap();
    assert_eq!(input.control_value().unwrap().as_deref(), Some(""));
    document
        .dispatch_key_event(KeyEventType::Down, 0, Some("y"), Modifiers::CTRL)
        .unwrap();
    assert_eq!(input.control_value().unwrap().as_deref(), Some("x"));
}

#[test]
fn tab_focus_order_skips_disabled() {
    let document = document();
    let disabled = child(&document, "button");
    disabled.set_attribute("disabled", "").unwrap();
    let enabled = child(&document, "button");
    document.advance_focus(1).unwrap();
    assert!(enabled.has_focus().unwrap());
}

#[test]
fn modal_focus_is_contained_and_restored() {
    let document = document();
    let outside = child(&document, "button");
    let modal = child(&document, "div");
    let inside = Element::create(&document, "button").unwrap();
    modal.append_child(&inside).unwrap();
    outside.focus().unwrap();
    document.set_modal_root(Some(&modal)).unwrap();
    document.advance_focus(1).unwrap();
    assert!(inside.has_focus().unwrap());
    document.set_modal_root(None).unwrap();
    assert!(outside.has_focus().unwrap());
}

#[test]
fn pointer_capture_lifecycle_is_validated() {
    let document = document();
    let element = child(&document, "div");
    sized(&element, 80.0, 40.0);
    document.update_all().unwrap();
    // An inactive pointer cannot capture (RFC 0007 section 4).
    assert!(matches!(
        element.set_pointer_capture(PointerId(7)),
        Err(div::Error::Engine(div::EngineError::PointerNotFound))
    ));
    assert!(matches!(
        element.release_pointer_capture(PointerId(7)),
        Err(div::Error::Engine(div::EngineError::PointerNotFound))
    ));
    document
        .dispatch_pointer_input(PointerInput::mouse(PointerInputKind::Down, 10.0, 10.0))
        .unwrap();
    element.set_pointer_capture(PointerId::MOUSE).unwrap();
    assert!(element.has_pointer_capture(PointerId::MOUSE).unwrap());
    element.release_pointer_capture(PointerId::MOUSE).unwrap();
    assert!(!element.has_pointer_capture(PointerId::MOUSE).unwrap());
}

#[test]
fn hover_and_active_state_follow_pointer() {
    let document = document();
    let element = child(&document, "button");
    sized(&element, 80.0, 40.0);
    document.update_all().unwrap();
    document
        .dispatch_mouse_event(
            MouseEventType::Move,
            10.0,
            10.0,
            MouseButton::Main,
            Modifiers::NONE,
        )
        .unwrap();
    assert!(element.is_hovered().unwrap());
    document
        .dispatch_mouse_event(
            MouseEventType::Down,
            10.0,
            10.0,
            MouseButton::Main,
            Modifiers::NONE,
        )
        .unwrap();
    assert!(element.is_active().unwrap());
}

#[test]
fn nested_scroll_container_consumes_wheel() {
    let document = document();
    let scroller = nested_scroll_fixture(&document);
    document.update_all().unwrap();
    document
        .dispatch_wheel_event(10.0, 10.0, 4.0, 12.0, Modifiers::NONE)
        .unwrap();
    assert_eq!(
        (
            scroller.scroll_left().unwrap(),
            scroller.scroll_top().unwrap()
        ),
        (4.0, 12.0)
    );
}

fn overflowing_viewport(document: &Document) -> Element {
    let content = child(document, "div");
    sized(&content, 300.0, 224.0);
    content.set_position(Position::Absolute).unwrap();
    content.set_left(Length::px(27.0)).unwrap();
    content.set_top(Length::px(22.0)).unwrap();
    content
}

#[test]
fn viewport_native_scroll_clamps_extremes_and_resolves_pending_layout() {
    let document = document();
    let content = overflowing_viewport(&document);
    // The scrolling element: its offsets and overflow are the viewport's.
    let root = document.document_element();
    root.scroll_to(f64::MAX, f64::MAX).unwrap();
    // Repeated Chromium queries: both 15px bars leave a 305x225 client.
    assert_eq!(
        (root.scroll_left().unwrap(), root.scroll_top().unwrap()),
        (22.0, 21.0)
    );
    let rect = content.bounding_rect().unwrap().unwrap();
    assert_eq!((rect.x, rect.y), (5.0, 1.0));
    root.scroll_to(-1000.0, -1000.0).unwrap();
    assert_eq!(
        (root.scroll_left().unwrap(), root.scroll_top().unwrap()),
        (0.0, 0.0)
    );
    root.scroll_to(1000.0, 1000.0).unwrap();
    root.set_overflow(Overflow::Hidden).unwrap();
    // Changing overflow removes both gutters and clamps the previous offset.
    root.scroll_by(-1.0, -1.0).unwrap();
    assert_eq!(
        (root.scroll_left().unwrap(), root.scroll_top().unwrap()),
        (6.0, 5.0)
    );
    content.set_width(LengthValue::px(80.0)).unwrap();
    content.set_height(LengthValue::px(40.0)).unwrap();
    assert_eq!(
        (root.scroll_left().unwrap(), root.scroll_top().unwrap()),
        (0.0, 0.0)
    );
    assert!(root.scroll_to(f64::INFINITY, 0.0).is_err());
}

#[test]
fn viewport_wheel_uses_the_same_limits_and_respects_cancelation() {
    let document = document();
    let content = overflowing_viewport(&document);
    // The scrolling element: its offsets and overflow are the viewport's.
    let root = document.document_element();
    document
        .dispatch_wheel_event(30.0, 30.0, 1000.0, 1000.0, Modifiers::NONE)
        .unwrap();
    assert_eq!(
        (root.scroll_left().unwrap(), root.scroll_top().unwrap()),
        (22.0, 21.0)
    );
    root.scroll_to(0.0, 0.0).unwrap();
    content
        .on("wheel", |event| event.prevent_default())
        .unwrap();
    document
        .dispatch_wheel_event(30.0, 30.0, 1000.0, 1000.0, Modifiers::NONE)
        .unwrap();
    assert_eq!(
        (root.scroll_left().unwrap(), root.scroll_top().unwrap()),
        (0.0, 0.0)
    );
    // Authored hidden and clip viewport overflow still allow Rust scroll calls.
    for overflow in [Overflow::Hidden, Overflow::Clip] {
        let document = Document::new(320, 240).unwrap();
        let _content = overflowing_viewport(&document);
        let root = document.document_element();
        root.set_overflow(overflow).unwrap();
        root.scroll_to(1000.0, 1000.0).unwrap();
        assert_eq!(
            (root.scroll_left().unwrap(), root.scroll_top().unwrap()),
            (7.0, 6.0)
        );
        root.scroll_to(0.0, 0.0).unwrap();
        document
            .dispatch_wheel_event(30.0, 30.0, 1000.0, 1000.0, Modifiers::NONE)
            .unwrap();
        assert_eq!(
            (root.scroll_left().unwrap(), root.scroll_top().unwrap()),
            (0.0, 0.0)
        );
    }
}

#[test]
fn viewport_smooth_scroll_clamps_its_target_and_tracks_content_shrink() {
    let document = document();
    let content = overflowing_viewport(&document);
    // The scrolling element: its offsets and overflow are the viewport's.
    let root = document.document_element();
    root.smooth_scroll_to(1000.0, 1000.0, 100.0, Easing::Linear)
        .unwrap();
    document.advance_time(50.0).unwrap();
    assert_eq!(
        (root.scroll_left().unwrap(), root.scroll_top().unwrap()),
        (11.0, 10.5)
    );
    document.advance_time(100.0).unwrap();
    assert_eq!(
        (root.scroll_left().unwrap(), root.scroll_top().unwrap()),
        (22.0, 21.0)
    );
    content.set_width(LengthValue::px(80.0)).unwrap();
    content.set_height(LengthValue::px(40.0)).unwrap();
    assert_eq!(
        (root.scroll_left().unwrap(), root.scroll_top().unwrap()),
        (0.0, 0.0)
    );
    assert!(!document.is_animating().unwrap());
}

#[test]
fn smooth_scroll_uses_manual_clock() {
    let document = document();
    let scroller = nested_scroll_fixture(&document);
    scroller
        .smooth_scroll_to(100.0, 50.0, 100.0, Easing::Linear)
        .unwrap();
    document.advance_time(50.0).unwrap();
    assert_eq!(
        (
            scroller.scroll_left().unwrap(),
            scroller.scroll_top().unwrap()
        ),
        (50.0, 25.0)
    );
}

#[test]
fn scroll_snap_selects_nearest_point() {
    let document = document();
    let scroller = nested_scroll_fixture(&document);
    scroller.scroll_to(70.0, 0.0).unwrap();
    scroller
        .settle_scroll_snap(&[0.0, 100.0], &[], 100.0, Easing::Linear)
        .unwrap();
    document.advance_time(100.0).unwrap();
    assert_eq!(scroller.scroll_left().unwrap(), 100.0);
}

#[test]
fn typed_transition_retains_target() {
    let document = document();
    let element = child(&document, "div");
    element.set_opacity(0.0).unwrap();
    element
        .transition(StyleProperty::Opacity, 1.0_f32, animation_options(100.0))
        .unwrap();
    document.advance_time(100.0).unwrap();
    assert!(!document.is_animating().unwrap());
}

#[test]
fn keyframe_animation_dispatches_end() {
    let document = document();
    let element = child(&document, "div");
    let ended = Rc::new(Cell::new(false));
    let observed = ended.clone();
    element
        .on("animationend", move |_| observed.set(true))
        .unwrap();
    element
        .animate(
            StyleProperty::Opacity,
            Keyframes::from_values(0.0_f32, 1.0_f32),
            animation_options(20.0),
        )
        .unwrap();
    document.advance_time(20.0).unwrap();
    assert!(ended.get());
}

#[test]
fn animation_cancel_restores_underlying_value() {
    let document = document();
    let element = child(&document, "div");
    element.set_opacity(0.75).unwrap();
    let animation = element
        .animate(
            StyleProperty::Opacity,
            Keyframes::from_values(0.0_f32, 1.0_f32),
            animation_options(100.0),
        )
        .unwrap();
    document.advance_time(50.0).unwrap();
    document.cancel_animation(animation).unwrap();
    assert_eq!(
        document
            .drain_animation_events()
            .unwrap()
            .last()
            .unwrap()
            .kind,
        div::AnimationEventKind::Cancel
    );
}

#[test]
fn reduced_motion_finishes_animation() {
    let document = document();
    document.set_prefers_reduced_motion(true).unwrap();
    let element = child(&document, "div");
    element
        .animate(
            StyleProperty::Opacity,
            Keyframes::from_values(0.0_f32, 1.0_f32),
            animation_options(1000.0),
        )
        .unwrap();
    assert!(!document.is_animating().unwrap());
}

#[test]
fn scroll_timeline_samples_from_offset() {
    let document = document();
    let scroller = nested_scroll_fixture(&document);
    let target = child(&document, "div");
    target
        .animate_on_scroll(
            StyleProperty::Opacity,
            Keyframes::from_values(0.0_f32, 1.0_f32),
            animation_options(100.0),
            &scroller,
            TimelineAxis::Y,
            TimelineRange::new(0.0, 100.0).unwrap(),
        )
        .unwrap();
    scroller.scroll_to(0.0, 50.0).unwrap();
    assert_eq!(target.computed_style().unwrap().opacity, 0.5);
    document.advance_time(1.0).unwrap();
    assert!(!document.is_animating().unwrap());
}

#[test]
fn view_timeline_uses_retained_geometry() {
    let document = document();
    let target = child(&document, "div");
    sized(&target, 30.0, 30.0);
    document.update_all().unwrap();
    target
        .animate_on_view(
            StyleProperty::Opacity,
            Keyframes::from_values(0.0_f32, 1.0_f32),
            animation_options(100.0),
            &target,
            TimelineAxis::Y,
            TimelineRange::new(0.0, 240.0).unwrap(),
        )
        .unwrap();
}

#[test]
fn accessibility_tree_has_stable_nodes() {
    let document = document();
    let button = child(&document, "button");
    button.set_accessibility_label("Save").unwrap();
    let initial = document.accessibility_update().unwrap();
    assert!(initial.tree.is_some());
    assert!(!initial.nodes.is_empty());
    assert!(document.accessibility_update().unwrap().nodes.is_empty());
}

#[test]
fn accessibility_action_uses_control_pipeline() {
    let document = document();
    let checkbox = child(&document, "input");
    checkbox.set_attribute("type", "checkbox").unwrap();
    checkbox
        .perform_accessibility_action(AccessibilityAction::Click)
        .unwrap();
    assert!(checkbox.is_checked().unwrap());
}

#[test]
fn accessibility_relations_reject_cross_document_targets() {
    let first = document();
    let second = document();
    let control = child(&first, "input");
    let foreign_label = child(&second, "label");
    assert!(control
        .set_accessibility_relation(AccessibilityRelation::LabelledBy, &[foreign_label])
        .is_err());
}

#[test]
fn responsive_viewport_reflows_geometry() {
    let document = document();
    let element = child(&document, "div");
    element.set_display(Display::Block).unwrap();
    element.set_width(LengthValue::percent(100.0)).unwrap();
    element.set_height(LengthValue::px(10.0)).unwrap();
    document.update_all().unwrap();
    let before = element.width().unwrap();
    document
        .set_viewport(div::ViewportMetrics::from_logical_size(640.0, 240.0, 1.0).unwrap())
        .unwrap();
    document.update_all().unwrap();
    let after = element.width().unwrap();
    assert!(
        after > before,
        "viewport resize left width at {after} (before {before})"
    );
}

#[test]
fn synchronous_resource_provider_is_deterministic() {
    let document = document();
    document
        .set_resource_provider(|source| (source == "asset").then(|| vec![1, 2, 3]))
        .unwrap();
    assert!(document
        .load_image_resource("asset", "application/octet-stream", "sha256:test")
        .unwrap()
        .is_some());
    assert!(document
        .load_image_resource("missing", "application/octet-stream", "sha256:none")
        .unwrap()
        .is_none());
}

#[test]
fn repeated_headless_frames_are_byte_identical() {
    let document = document();
    let element = child(&document, "div");
    sized(&element, 60.0, 20.0);
    element.set_background_color(Color::BLUE).unwrap();
    let first = document.render_to_bitmap().unwrap();
    let second = document.render_to_bitmap().unwrap();
    assert_eq!(first, second);
}

#[test]
fn flex_dashboard_layout_has_geometry() {
    let document = document();
    let dashboard = child(&document, "div");
    dashboard.set_display(Display::Flex).unwrap();
    dashboard.set_width(LengthValue::px(300.0)).unwrap();
    for _ in 0..3 {
        let card = Element::create(&document, "div").unwrap();
        sized(&card, 80.0, 40.0);
        dashboard.append_child(&card).unwrap();
    }
    document.update_all().unwrap();
    assert_eq!(dashboard.width().unwrap(), 300.0);
}

#[test]
fn table_application_fixture_lays_out() {
    let document = document();
    let table = child(&document, "table");
    let row = Element::create(&document, "tr").unwrap();
    let cell = Element::create(&document, "td").unwrap();
    cell.set_text("value").unwrap();
    row.append_child(&cell).unwrap();
    table.append_child(&row).unwrap();
    document.update_all().unwrap();
    assert!(table.bounding_rect().unwrap().is_some());
}

#[test]
fn emoji_and_bidi_text_render_without_loss() {
    let document = document();
    let text = child(&document, "div");
    text.set_text("שלום 👩🏽‍💻 مرحبا").unwrap();
    assert!(!document.render_to_png_buffer().unwrap().is_empty());
}

#[test]
fn independent_documents_keep_focus_isolated() {
    let first = document();
    let second = document();
    let first_button = child(&first, "button");
    let second_button = child(&second, "button");
    first_button.focus().unwrap();
    assert!(first_button.has_focus().unwrap());
    assert!(!second_button.has_focus().unwrap());
}

#[test]
fn native_table_span_attributes_share_typed_reflection_and_callback_layout() {
    let document = document();
    let table = child(&document, "table");
    let row = Element::create(&document, "tr").unwrap();
    let cell = Element::create(&document, "td").unwrap();
    table.append_child(&row).unwrap();
    row.append_child(&cell).unwrap();
    cell.set_height(LengthValue::px(10.0)).unwrap();
    cell.set_width(LengthValue::px(10.0)).unwrap();
    let before = cell.client_rects().unwrap();
    let callbacks = Rc::new(Cell::new(0));
    let count = callbacks.clone();
    let weak = cell.downgrade();
    cell.on("click", move |_| {
        let cell = weak.upgrade().unwrap();
        cell.set_table_column_span(2).unwrap();
        cell.set_attribute("rowspan", "-0tail").unwrap();
        count.set(count.get() + 1);
    })
    .unwrap();
    cell.click().unwrap();
    assert_eq!(callbacks.get(), 1);
    assert_eq!(cell.column_span().unwrap(), 2);
    assert_eq!(cell.row_span().unwrap(), 0);
    assert_eq!(cell.get_attribute("colspan").unwrap().as_deref(), Some("2"));
    assert!(!cell.client_rects().unwrap().is_empty());
    cell.remove_attribute("colspan").unwrap();
    cell.remove_attribute("rowspan").unwrap();
    assert_eq!(cell.column_span().unwrap(), 1);
    assert_eq!(cell.row_span().unwrap(), 1);
    assert_eq!(cell.client_rects().unwrap(), before);
}

fn integer_dimensions(element: &Element) -> (i32, i32, i32, i32) {
    (
        element.client_width().unwrap(),
        element.client_height().unwrap(),
        element.scroll_width().unwrap(),
        element.scroll_height().unwrap(),
    )
}

#[test]
fn native_integer_dimensions_round_layout_and_preserve_fractional_scroll_metrics() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let document = Document::with_viewport_metrics(
            ViewportMetrics::from_logical_size(320.0, 240.0, scale).unwrap(),
        )
        .unwrap();
        let scroller = child(&document, "div");
        sized(&scroller, 100.5, 80.5);
        scroller
            .set_border(Border {
                width: 2.0,
                style: BorderStyle::Solid,
                color: Color::BLACK,
            })
            .unwrap();
        scroller.set_overflow(Overflow::Scroll).unwrap();
        scroller.set_scrollbar_width(ScrollbarWidth::Auto).unwrap();
        let content = Element::create(&document, "div").unwrap();
        sized(&content, 200.5, 160.5);
        scroller.append_child(&content).unwrap();
        let dimensions = |step| {
            let list = recorded::values(scale, "integer", step);
            (
                list[0] as i32,
                list[1] as i32,
                list[2] as i32,
                list[3] as i32,
            )
        };
        let size = |step| {
            let [_, _, width, height] = recorded::bounds(scale, "integer", step);
            (width, height)
        };
        assert_eq!(integer_dimensions(&scroller), dimensions("dims"));
        let raw = scroller.scroll_metrics().unwrap().unwrap();
        // No web API reports these without rounding, so nothing is recorded
        // for the scales where a scrollbar isn't 15 CSS pixels.
        if scale.fract() == 0.0 {
            assert_eq!(
                (
                    raw.client_width,
                    raw.client_height,
                    raw.scroll_width,
                    raw.scroll_height
                ),
                (85.5, 65.5, 200.5, 160.5)
            );
        }
        assert_eq!(
            (scroller.width().unwrap(), scroller.height().unwrap()),
            size("bounds")
        );
        scroller
            .set_transform(TransformList(vec![TransformOperation::Scale(2.0, 3.0)]))
            .unwrap();
        assert_eq!(
            (scroller.width().unwrap(), scroller.height().unwrap()),
            size("transformed_bounds")
        );
        assert_eq!(
            integer_dimensions(&scroller),
            dimensions("transformed_dims")
        );
        assert_eq!(scroller.scroll_metrics().unwrap().unwrap(), raw);
        scroller.set_overflow(Overflow::Hidden).unwrap();
        assert_eq!(integer_dimensions(&scroller), dimensions("hidden_dims"));
        assert_eq!(
            scroller.scroll_metrics().unwrap().unwrap().client_width,
            100.5
        );
    }
}

#[test]
fn native_integer_dimensions_distinguish_inline_no_box_and_owned_lifecycle() {
    let document = document();
    // The scrolling element's client and scroll sizes are the viewport's.
    assert_eq!(
        integer_dimensions(&document.document_element()),
        (320, 240, 320, 240)
    );
    let inline = child(&document, "span");
    inline.set_text("inline").unwrap();
    inline.set_padding_top(LengthValue::px(4.0)).unwrap();
    inline.set_padding_bottom(LengthValue::px(4.0)).unwrap();
    assert!(!inline.client_rects().unwrap().is_empty());
    assert_eq!(integer_dimensions(&inline), (0, 0, 0, 0));
    inline.set_display(Display::InlineBlock).unwrap();
    inline.set_text("").unwrap();
    inline.set_width(LengthValue::px(40.5)).unwrap();
    inline.set_height(LengthValue::px(10.5)).unwrap();
    assert_eq!(integer_dimensions(&inline), (41, 19, 41, 19));
    let contents = child(&document, "div");
    contents.set_display(Display::Contents).unwrap();
    let visible = Element::create(&document, "div").unwrap();
    sized(&visible, 60.0, 20.0);
    contents.append_child(&visible).unwrap();
    assert_eq!(integer_dimensions(&contents), (0, 0, 0, 0));
    assert_eq!(integer_dimensions(&visible), (60, 20, 60, 20));
    visible.detach().unwrap();
    assert_eq!(integer_dimensions(&visible), (0, 0, 0, 0));
    assert!(visible.scroll_metrics().unwrap().is_none());
    document.body().append_child(&visible).unwrap();
    assert_eq!(integer_dimensions(&visible), (60, 20, 60, 20));
    visible.set_display(Display::None).unwrap();
    assert_eq!(integer_dimensions(&visible), (0, 0, 0, 0));
    visible.remove().unwrap();
    assert!(visible.client_width().is_err());
    assert!(visible.client_height().is_err());
    assert!(visible.scroll_width().is_err());
    assert!(visible.scroll_height().is_err());
}

#[test]
fn native_integer_dimensions_use_captioned_table_grid_borders_and_real_parts() {
    let document = document();
    let table = child(&document, "table");
    table.set_width(LengthValue::px(120.0)).unwrap();
    table.set_box_sizing(BoxSizing::BorderBox).unwrap();
    table
        .set_border_spacing((Length::px(0.0), Length::px(0.0)))
        .unwrap();
    table
        .set_border(Border {
            width: 2.0,
            style: BorderStyle::Solid,
            color: Color::BLACK,
        })
        .unwrap();
    let caption = Element::create(&document, "caption").unwrap();
    caption.set_height(LengthValue::px(12.0)).unwrap();
    table.append_child(&caption).unwrap();
    let group = Element::create(&document, "tbody").unwrap();
    let row = Element::create(&document, "tr").unwrap();
    let cell = Element::create(&document, "td").unwrap();
    cell.set_height(LengthValue::px(20.0)).unwrap();
    table.append_child(&group).unwrap();
    group.append_child(&row).unwrap();
    row.append_child(&cell).unwrap();
    assert_eq!(integer_dimensions(&table), (120, 36, 118, 32));
    assert_eq!(integer_dimensions(&caption), (120, 12, 120, 12));
    for part in [&group, &row, &cell] {
        assert_eq!(integer_dimensions(part), (116, 20, 116, 20));
    }
    let raw = table.scroll_metrics().unwrap().unwrap();
    assert_eq!(
        (
            raw.client_width,
            raw.client_height,
            raw.scroll_width,
            raw.scroll_height
        ),
        (116.0, 32.0, 118.0, 32.0)
    );
    table
        .set_transform(TransformList(vec![TransformOperation::Translate(
            LengthValue::px(20.0),
            LengthValue::px(7.0),
        )]))
        .unwrap();
    assert_eq!(integer_dimensions(&table), (120, 36, 118, 32));
    assert_eq!(table.scroll_metrics().unwrap().unwrap(), raw);
    caption.remove().unwrap();
    assert_eq!(integer_dimensions(&table), (120, 24, 116, 20));
    table.set_border_collapse(BorderCollapse::Collapse).unwrap();
    assert_eq!(table.client_width().unwrap(), 120);
    assert_eq!(cell.client_height().unwrap(), 20);
}
