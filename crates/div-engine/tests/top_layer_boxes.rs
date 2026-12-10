//! The top layer's boxes (RFC 0015 PR 3b): a modal dialog lays out from the
//! initial containing block, paints above the rest of the document whatever
//! its `z-index`, and ignores its ancestors' clip, opacity and transform, in
//! paint and in hit testing. The document's tree is unchanged afterwards.

use div_compositor::{Frame, SoftwareCompositor};
use div_dom::ElementTag;
use div_engine::{Engine, NodeHandle, ScrollIntoViewOptions};
use div_geometry::{Length, ViewportMetrics};
use div_style::{
    parse_literal, Border, BorderStyle, Color, Containment, Display, Overflow, Position,
    RendererStyleValue, StyleProperty, StyleValue, Transform2D,
};

fn green() -> Color {
    Color::from_rgba8(0, 255, 0, 255)
}

fn red() -> Color {
    Color::from_rgba8(255, 0, 0, 255)
}

fn engine() -> Engine {
    let mut engine =
        Engine::new(ViewportMetrics::from_logical_size(200.0, 200.0, 1.0).unwrap()).unwrap();
    let root = engine.root();
    engine
        .set_renderer_style(root, RendererStyleValue::Display(Display::Block))
        .unwrap();
    engine
}

fn styled(engine: &mut Engine, node: NodeHandle, values: &[RendererStyleValue]) {
    for value in values {
        engine.set_renderer_style(node, value.clone()).unwrap();
    }
}

fn block(engine: &mut Engine, parent: NodeHandle, values: &[RendererStyleValue]) -> NodeHandle {
    let node = engine.create_native_element(ElementTag::Div).unwrap();
    styled(engine, node, &[RendererStyleValue::Display(Display::Block)]);
    styled(engine, node, values);
    engine.append_child(parent, node).unwrap();
    node
}

/// A 40x40 green modal dialog under `parent`. The test sets all of its
/// geometry: fixed, centered by zero insets and auto margins, with 10px
/// padding and a 5px green border, so it is 70px square, at (65, 65) in the
/// 200x200 viewport.
fn green_modal(engine: &mut Engine, parent: NodeHandle) -> NodeHandle {
    let dialog = engine
        .create_native_element_named(ElementTag::Div, "dialog")
        .unwrap();
    for (property, literal) in [
        (StyleProperty::Width, "40px"),
        (StyleProperty::Height, "40px"),
        (StyleProperty::Position, "fixed"),
        (StyleProperty::Top, "0px"),
        (StyleProperty::Right, "0px"),
        (StyleProperty::Bottom, "0px"),
        (StyleProperty::Left, "0px"),
        (StyleProperty::Margin, "auto"),
        (StyleProperty::Padding, "10px"),
    ] {
        let value = parse_literal(property, literal).unwrap();
        engine.set_property(dialog, property, value).unwrap();
    }
    for (property, value) in [
        (
            StyleProperty::Border,
            StyleValue::from(Border {
                width: 5.0,
                style: BorderStyle::Solid,
                color: green(),
            }),
        ),
        (StyleProperty::BackgroundColor, StyleValue::from(green())),
    ] {
        engine.set_property(dialog, property, value).unwrap();
    }
    engine.append_child(parent, dialog).unwrap();
    engine.show_modal(dialog).unwrap();
    dialog
}

fn frame(engine: &mut Engine) -> Frame {
    let scene = engine.scene().unwrap();
    SoftwareCompositor::default().render(&scene).unwrap()
}

/// Whether the pixel at (x, y) is pure green. Channel 1 is green in both
/// RGBA and BGRA, and red and blue are 0 and 2 or 2 and 0.
fn is_green(frame: &Frame, x: u32, y: u32) -> bool {
    let i = y as usize * frame.stride + x as usize * 4;
    let pixel = &frame.pixels[i..i + 4];
    pixel[0] == 0 && pixel[1] == 255 && pixel[2] == 0
}

fn is_red(frame: &Frame, x: u32, y: u32) -> bool {
    let i = y as usize * frame.stride + x as usize * 4;
    let pixel = &frame.pixels[i..i + 4];
    pixel[1] == 0 && pixel[0].max(pixel[2]) == 255 && pixel[0].min(pixel[2]) == 0
}

fn assert_centered(engine: &mut Engine, dialog: NodeHandle) {
    let frame = frame(engine);
    for (x, y) in [(100, 100), (66, 66), (133, 133)] {
        let i = y as usize * frame.stride + x as usize * 4;
        assert!(
            is_green(&frame, x, y),
            "({x}, {y}) is {:?}, not the dialog's green; bounds {:?}",
            &frame.pixels[i..i + 4],
            engine.bounds(dialog).unwrap()
        );
    }
    let bounds = engine.bounds(dialog).unwrap().unwrap();
    assert_eq!(
        (bounds.x, bounds.y, bounds.width, bounds.height),
        (65.0, 65.0, 70.0, 70.0)
    );
    let hit = engine.hit_test(100.0, 100.0).unwrap();
    assert_eq!(hit, Some(dialog));
}

#[test]
fn an_ancestor_overflow_clip_does_not_clip_a_modal_dialog() {
    let mut engine = engine();
    let root = engine.root();
    let clip = block(
        &mut engine,
        root,
        &[
            RendererStyleValue::Position(Position::Absolute),
            RendererStyleValue::Left(Length::px(0.0)),
            RendererStyleValue::Top(Length::px(0.0)),
            RendererStyleValue::Width(Length::px(10.0)),
            RendererStyleValue::Height(Length::px(10.0)),
            RendererStyleValue::OverflowX(Overflow::Hidden),
            RendererStyleValue::OverflowY(Overflow::Hidden),
        ],
    );
    let dialog = green_modal(&mut engine, clip);
    assert_centered(&mut engine, dialog);
}

#[test]
fn an_ancestor_transform_neither_contains_nor_scales_a_modal_dialog() {
    let mut engine = engine();
    let root = engine.root();
    let scaled = block(
        &mut engine,
        root,
        &[
            RendererStyleValue::Width(Length::px(10.0)),
            RendererStyleValue::Height(Length::px(10.0)),
            RendererStyleValue::Transform(Transform2D {
                a: 0.1,
                d: 0.1,
                ..Transform2D::IDENTITY
            }),
        ],
    );
    let dialog = green_modal(&mut engine, scaled);
    assert_centered(&mut engine, dialog);
}

#[test]
fn an_ancestor_opacity_does_not_fade_a_modal_dialog() {
    let mut engine = engine();
    let root = engine.root();
    let faded = block(&mut engine, root, &[RendererStyleValue::Opacity(0.0)]);
    let dialog = green_modal(&mut engine, faded);
    assert_centered(&mut engine, dialog);
}

#[test]
fn a_modal_dialog_paints_above_any_z_index() {
    let mut engine = engine();
    let root = engine.root();
    let dialog = green_modal(&mut engine, root);
    // After the dialog in tree order, positioned, with a large z-index.
    block(
        &mut engine,
        root,
        &[
            RendererStyleValue::Position(Position::Absolute),
            RendererStyleValue::Left(Length::px(0.0)),
            RendererStyleValue::Top(Length::px(0.0)),
            RendererStyleValue::Width(Length::px(200.0)),
            RendererStyleValue::Height(Length::px(200.0)),
            RendererStyleValue::ZIndex(Some(1000)),
            RendererStyleValue::BackgroundColor(red()),
        ],
    );
    assert_centered(&mut engine, dialog);
    assert!(is_red(&frame(&mut engine), 10, 10));
}

#[test]
fn a_static_modal_dialog_computes_to_absolute_from_the_initial_containing_block() {
    let mut engine = engine();
    let root = engine.root();
    let parent = block(
        &mut engine,
        root,
        &[RendererStyleValue::Height(Length::px(150.0))],
    );
    let dialog = green_modal(&mut engine, parent);
    // A `static` position computes to `absolute` in the top layer, which
    // the dialog's zero insets and auto margins still center in the initial
    // containing block.
    engine
        .set_property(
            dialog,
            StyleProperty::Position,
            StyleValue::from(Position::Static),
        )
        .unwrap();
    assert_centered(&mut engine, dialog);
    assert_eq!(
        engine.computed_style(dialog).unwrap().position,
        Position::Absolute
    );
    engine.close_dialog(dialog, None).unwrap();
    engine.update().unwrap();
    assert_eq!(
        engine.computed_style(dialog).unwrap().position,
        Position::Static
    );
}

#[test]
fn layout_and_paint_leave_the_document_tree_as_it_was() {
    let mut engine = engine();
    let root = engine.root();
    let parent = block(&mut engine, root, &[]);
    let before = block(&mut engine, parent, &[]);
    let dialog = green_modal(&mut engine, parent);
    let after = block(&mut engine, parent, &[]);
    let nested_parent = block(&mut engine, dialog, &[]);
    let nested = green_modal(&mut engine, nested_parent);
    engine.scene().unwrap();
    assert_eq!(
        engine.children(parent).unwrap(),
        vec![before, dialog, after]
    );
    assert_eq!(engine.children(root).unwrap(), vec![parent]);
    assert_eq!(engine.parent(nested).unwrap(), Some(nested_parent));
    assert_eq!(engine.top_layer(), &[dialog, nested]);

    engine.close_dialog(nested, None).unwrap();
    engine.close_dialog(dialog, None).unwrap();
    engine.scene().unwrap();
    assert_eq!(
        engine.children(parent).unwrap(),
        vec![before, dialog, after]
    );
    assert_eq!(engine.parent(nested).unwrap(), Some(nested_parent));
}

#[test]
fn content_inside_a_modal_dialog_is_hit_through_an_ancestor_clip_and_inert_content_is_not() {
    let mut engine = engine();
    let root = engine.root();
    let inert = block(
        &mut engine,
        root,
        &[
            RendererStyleValue::Width(Length::px(200.0)),
            RendererStyleValue::Height(Length::px(30.0)),
        ],
    );
    let clip = block(
        &mut engine,
        root,
        &[
            RendererStyleValue::Width(Length::px(10.0)),
            RendererStyleValue::Height(Length::px(10.0)),
            RendererStyleValue::OverflowX(Overflow::Hidden),
            RendererStyleValue::OverflowY(Overflow::Hidden),
        ],
    );
    let dialog = green_modal(&mut engine, clip);
    let content = block(
        &mut engine,
        dialog,
        &[
            RendererStyleValue::Width(Length::px(40.0)),
            RendererStyleValue::Height(Length::px(40.0)),
        ],
    );
    engine.scene().unwrap();
    // The dialog's content box starts at 65 + 5 + 10 = 80.
    assert_eq!(engine.hit_test(100.0, 100.0).unwrap(), Some(content));
    assert_ne!(engine.hit_test(100.0, 10.0).unwrap(), Some(inert));
}

/// An absolutely positioned child of a modal dialog under `ancestor`: the
/// dialog is captured by the initial containing block, the child by the
/// dialog, at 5px inside its padding box (65 + 5 + 5 = 75).
fn assert_child_contained_by_the_dialog(ancestor: &[RendererStyleValue]) {
    let mut engine = engine();
    let root = engine.root();
    let mut values = vec![
        RendererStyleValue::Width(Length::px(10.0)),
        RendererStyleValue::Height(Length::px(10.0)),
    ];
    values.extend_from_slice(ancestor);
    let ancestor = block(&mut engine, root, &values);
    let dialog = green_modal(&mut engine, ancestor);
    let child = block(
        &mut engine,
        dialog,
        &[
            RendererStyleValue::Position(Position::Absolute),
            RendererStyleValue::Left(Length::px(5.0)),
            RendererStyleValue::Top(Length::px(5.0)),
            RendererStyleValue::Width(Length::px(10.0)),
            RendererStyleValue::Height(Length::px(10.0)),
        ],
    );
    engine.scene().unwrap();
    let dialog_bounds = engine.bounds(dialog).unwrap().unwrap();
    assert_eq!((dialog_bounds.x, dialog_bounds.y), (65.0, 65.0));
    let child_bounds = engine.bounds(child).unwrap().unwrap();
    assert_eq!(
        (
            child_bounds.x,
            child_bounds.y,
            child_bounds.width,
            child_bounds.height
        ),
        (75.0, 75.0, 10.0, 10.0)
    );
}

#[test]
fn an_absolute_child_of_a_modal_dialog_under_a_fixed_ancestor_is_contained_by_the_dialog() {
    assert_child_contained_by_the_dialog(&[
        RendererStyleValue::Position(Position::Fixed),
        RendererStyleValue::Left(Length::px(150.0)),
        RendererStyleValue::Top(Length::px(150.0)),
    ]);
}

#[test]
fn an_absolute_child_of_a_modal_dialog_under_a_transformed_ancestor_is_contained_by_the_dialog() {
    assert_child_contained_by_the_dialog(&[RendererStyleValue::Transform(Transform2D {
        a: 0.5,
        d: 0.5,
        e: 150.0,
        f: 150.0,
        ..Transform2D::IDENTITY
    })]);
}

#[test]
fn an_absolute_child_of_a_modal_dialog_under_paint_containment_is_contained_by_the_dialog() {
    assert_child_contained_by_the_dialog(&[RendererStyleValue::Contain(Containment::PAINT)]);
}

#[test]
fn a_hit_test_rebuild_without_layout_keeps_the_top_layer_geometry() {
    let mut engine = engine();
    let root = engine.root();
    let clip = block(
        &mut engine,
        root,
        &[
            RendererStyleValue::Width(Length::px(10.0)),
            RendererStyleValue::Height(Length::px(10.0)),
            RendererStyleValue::OverflowX(Overflow::Hidden),
            RendererStyleValue::OverflowY(Overflow::Hidden),
            RendererStyleValue::Transform(Transform2D {
                a: 0.1,
                d: 0.1,
                ..Transform2D::IDENTITY
            }),
        ],
    );
    let dialog = green_modal(&mut engine, clip);
    assert_centered(&mut engine, dialog);
    // A paint-only change rebuilds hit testing from the retained fragments,
    // without a layout, while the dialog is still in the top layer.
    let layouts = engine.stats().layouts;
    styled(
        &mut engine,
        clip,
        &[RendererStyleValue::BackgroundColor(red())],
    );
    assert_centered(&mut engine, dialog);
    assert_eq!(engine.stats().layouts, layouts);
}

#[test]
fn scroll_into_view_inside_a_modal_dialog_leaves_an_authored_ancestor_scroller() {
    let mut engine = engine();
    let root = engine.root();
    let scroller = block(
        &mut engine,
        root,
        &[
            RendererStyleValue::Width(Length::px(100.0)),
            RendererStyleValue::Height(Length::px(100.0)),
            RendererStyleValue::OverflowX(Overflow::Scroll),
            RendererStyleValue::OverflowY(Overflow::Scroll),
        ],
    );
    block(
        &mut engine,
        scroller,
        &[RendererStyleValue::Height(Length::px(400.0))],
    );
    let dialog = green_modal(&mut engine, scroller);
    let content = block(
        &mut engine,
        dialog,
        &[RendererStyleValue::Height(Length::px(10.0))],
    );
    assert_centered(&mut engine, dialog);
    engine
        .scroll_into_view(content, ScrollIntoViewOptions::default())
        .unwrap();
    // The dialog's box is a child of the initial containing block, outside
    // the scroller's, so revealing it scrolls nothing.
    assert_eq!(engine.scroll_offset(scroller).unwrap(), (0.0, 0.0));
}

/// A 10x10 red fixed-position child of `dialog` at (70, 70) in the
/// viewport, inside the dialog's box (65..135). Its containing block is the
/// viewport, so its box is the root's child, but its stacking context is the
/// dialog's.
fn red_fixed_child(engine: &mut Engine, dialog: NodeHandle) -> NodeHandle {
    block(
        engine,
        dialog,
        &[
            RendererStyleValue::Position(Position::Fixed),
            RendererStyleValue::Left(Length::px(70.0)),
            RendererStyleValue::Top(Length::px(70.0)),
            RendererStyleValue::Width(Length::px(10.0)),
            RendererStyleValue::Height(Length::px(10.0)),
            RendererStyleValue::BackgroundColor(red()),
        ],
    )
}

#[test]
fn a_fixed_child_of_a_modal_dialog_paints_and_hits_above_the_dialog() {
    let mut engine = engine();
    let root = engine.root();
    let dialog = green_modal(&mut engine, root);
    let child = red_fixed_child(&mut engine, dialog);
    let frame = frame(&mut engine);
    assert!(is_red(&frame, 75, 75));
    assert!(is_green(&frame, 100, 100));
    assert_eq!(engine.hit_test(75.0, 75.0).unwrap(), Some(child));
}

#[test]
fn a_fixed_child_of_a_lower_modal_dialog_stays_below_a_higher_one() {
    let mut engine = engine();
    let root = engine.root();
    let lower = green_modal(&mut engine, root);
    let child = red_fixed_child(&mut engine, lower);
    let upper = green_modal(&mut engine, root);
    let frame = frame(&mut engine);
    assert!(is_green(&frame, 75, 75));
    let hit = engine.hit_test(75.0, 75.0).unwrap();
    assert_ne!(hit, Some(child));
    assert_eq!(hit, Some(upper));
}
