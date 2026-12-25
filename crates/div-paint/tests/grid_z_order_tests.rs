//! Z-axis ordering of grid items (CSS Grid 2, section 6.5): `z-index` applies
//! to an item that isn't positioned, and makes it a stacking context.

// These tests read pixels with `skia_safe` directly.
div_paint::initialize_skia_at_load!();

use div_dom::{Document, ElementTag, NodeId};
use div_geometry::{Length, ViewportMetrics};
use div_paint::render_to_surface;
use div_style::{Color, ComputedStyleFields, Display, GridLine, GridPlacement, Position};
use skia_safe::IPoint;

const SIZE: i32 = 40;

/// A box of the full size with a background.
fn add(
    doc: &mut Document,
    parent: NodeId,
    color: Color,
    style: impl FnOnce(&mut ComputedStyleFields),
) -> NodeId {
    let node = doc.create_node(ElementTag::Div);
    doc.update_resolved_style(node, |computed| {
        computed.display = Display::Block;
        computed.width = Length::px(SIZE as f32);
        computed.height = Length::px(SIZE as f32);
        computed.background_color = color;
        style(computed);
    });
    doc.append_child(parent, node);
    node
}

fn document() -> Document {
    let mut doc = Document::new();
    let root = doc.root();
    doc.update_resolved_style(root, |style| {
        style.display = Display::Block;
        style.background_color = Color::WHITE;
    });
    doc
}

/// Put the item in the first cell, over its siblings.
fn in_first_cell(style: &mut ComputedStyleFields) {
    let first = GridPlacement {
        start: GridLine::Line {
            index: 1,
            name: None,
        },
        end: GridLine::Auto,
    };
    style.grid_column = first.clone();
    style.grid_row = first;
}

fn item(doc: &mut Document, grid: NodeId, color: Color, z_index: Option<i32>) -> NodeId {
    add(doc, grid, color, |style| {
        in_first_cell(style);
        style.z_index = z_index;
    })
}

/// The colour of the one pixel that every box of the document covers.
fn top_color(doc: &Document) -> Color {
    let viewport = ViewportMetrics::from_logical_size(SIZE as f64, SIZE as f64, 1.0).unwrap();
    let mut surface = render_to_surface(doc, viewport).expect("render");
    let color = surface
        .image_snapshot()
        .peek_pixels()
        .expect("raster pixels")
        .get_color(IPoint::new(SIZE / 2, SIZE / 2));
    Color::from_rgba8(color.r(), color.g(), color.b(), color.a())
}

const GRID: Color = Color::BLACK;
const FIRST: Color = Color::GREEN;
const SECOND: Color = Color::RED;

fn grid(doc: &mut Document, style: impl FnOnce(&mut ComputedStyleFields)) -> NodeId {
    let root = doc.root();
    add(doc, root, GRID, |computed| {
        computed.display = Display::Grid;
        style(computed);
    })
}

#[test]
fn a_static_item_is_ordered_by_its_z_index() {
    for (first, second, top) in [
        (None, None, SECOND),
        (Some(1), None, FIRST),
        (Some(0), None, FIRST),
        (Some(2), Some(1), FIRST),
        (Some(1), Some(1), SECOND),
        (None, Some(-1), FIRST),
        (Some(-1), Some(-2), GRID),
    ] {
        let mut doc = document();
        let grid = grid(&mut doc, |_| {});
        item(&mut doc, grid, FIRST, first);
        item(&mut doc, grid, SECOND, second);
        assert_eq!(top_color(&doc), top, "{first:?} {second:?}");
    }
}

#[test]
fn a_negative_item_stays_above_a_grid_that_is_a_stacking_context() {
    let mut doc = document();
    let grid = grid(&mut doc, |style| {
        style.position = Position::Relative;
        style.z_index = Some(0);
    });
    item(&mut doc, grid, FIRST, Some(-1));
    assert_eq!(top_color(&doc), FIRST);
}

#[test]
fn an_item_with_a_z_index_is_a_stacking_context() {
    let raised = |style: &mut ComputedStyleFields| {
        style.position = Position::Relative;
        style.z_index = Some(10);
    };
    for (z_index, top) in [(Some(1), SECOND), (None, FIRST)] {
        let mut doc = document();
        let grid = grid(&mut doc, |_| {});
        let first = item(&mut doc, grid, Color::BLUE, z_index);
        add(&mut doc, first, FIRST, raised);
        item(&mut doc, grid, SECOND, Some(2));
        assert_eq!(top_color(&doc), top, "{z_index:?}");
    }
}

#[test]
fn an_item_in_a_box_without_a_box_is_still_a_grid_item() {
    let mut doc = document();
    let grid = grid(&mut doc, |_| {});
    let contents = add(&mut doc, grid, Color::BLUE, |style| {
        style.display = Display::Contents;
    });
    item(&mut doc, contents, FIRST, Some(1));
    item(&mut doc, grid, SECOND, None);
    assert_eq!(top_color(&doc), FIRST);
}

/// `z-index` applies to an item, not to the content of one.
#[test]
fn a_static_box_inside_an_item_ignores_its_z_index() {
    let mut doc = document();
    let grid = grid(&mut doc, |_| {});
    let first = item(&mut doc, grid, Color::BLUE, None);
    add(&mut doc, first, FIRST, |style| style.z_index = Some(5));
    item(&mut doc, grid, SECOND, None);
    assert_eq!(top_color(&doc), SECOND);
}

/// Positioned boxes without a `z-index` are painted in the order of the
/// document, also where the later one is inside a relatively positioned item
/// (the WPT test grid-items-relative-positioned-containing-block-003).
#[test]
fn a_positioned_box_in_a_later_item_covers_a_positioned_item() {
    let mut doc = document();
    let grid = grid(&mut doc, |_| {});
    add(&mut doc, grid, SECOND, |style| {
        in_first_cell(style);
        style.position = Position::Absolute;
    });
    let item = add(&mut doc, grid, Color::TRANSPARENT, |style| {
        in_first_cell(style);
        style.position = Position::Relative;
        style.width = Length::auto();
        style.height = Length::auto();
    });
    add(&mut doc, item, FIRST, |style| {
        style.position = Position::Absolute;
        style.width = Length::percent(100.0);
        style.height = Length::percent(100.0);
    });
    assert_eq!(top_color(&doc), FIRST);
}
