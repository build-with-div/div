//! A positioned descendant with a `z-index` below a flex container is painted
//! once, in the stacking phase, and painting leaves nothing behind that a
//! later recording can read. The painter names hoisted fragments by address;
//! an address left over from one recording made it skip whatever fragment the
//! next layout put there, so single words went missing at random.
//!
//! The expected colors are CSS 2.2 Appendix E's paint order, 11.1.1's
//! clipping and plain source-over arithmetic.

// These tests draw with `skia_safe` directly.
div_paint::initialize_skia_at_load!();

use div_dom::{Document, ElementTag, NodeId};
use div_geometry::{Length, ViewportMetrics};
use div_layout::{block_layout, ConstraintSpace, Fragment};
use div_paint::{rasterize_picture, record_fragment};
use div_style::{
    BreakValue, Color, ColumnFill, ComputedStyleFields, Display, FlexDirection, FlexWrap,
    GridTrackBreadth, GridTrackComponent, GridTrackList, GridTrackSize, LengthValue, Overflow,
    Position, TransformList, TransformOperation,
};

const SIZE: i32 = 100;

struct Page {
    doc: Document,
    /// The container's items, 40 x 40 each, side by side.
    items: [NodeId; 2],
    /// An absolute box with `z-index: 1`, 60 x 20, in the first item.
    tip: NodeId,
}

fn add(
    doc: &mut Document,
    parent: NodeId,
    size: (f32, f32),
    edit: impl FnOnce(&mut ComputedStyleFields),
) -> NodeId {
    let node = doc.create_node(ElementTag::Div);
    let style = doc.node(node).style.derive(|style| {
        style.display = Display::Block;
        style.width = Length::px(size.0);
        style.height = Length::px(size.1);
        edit(style);
    });
    doc.node_mut(node).style = style;
    doc.append_child(parent, node);
    node
}

/// A clipping box that isn't a stacking context, a flex container in it, and
/// a tip that hangs out of the first item over the second.
fn page(tip_color: Color, item: impl Fn(&mut ComputedStyleFields)) -> Page {
    page_with_layout(Display::Flex, Display::Block, tip_color, 1, item)
}

fn page_with_layout(
    container: Display,
    nested: Display,
    tip_color: Color,
    z_index: i32,
    item: impl Fn(&mut ComputedStyleFields),
) -> Page {
    let mut doc = Document::new();
    let root = doc.root();
    let clip = add(&mut doc, root, (100.0, 100.0), |style| {
        style.overflow_x = Overflow::Hidden;
        style.overflow_y = Overflow::Hidden;
    });
    let container = add(&mut doc, clip, (100.0, 40.0), |style| {
        style.display = container;
        style.grid_template_columns = GridTrackList::Tracks(vec![
            GridTrackComponent::Track(
                GridTrackSize::Breadth(GridTrackBreadth::Length(Length::px(40.0),))
            );
            2
        ]);
    });
    let items = [0, 1].map(|index| {
        add(&mut doc, container, (40.0, 40.0), |style| {
            style.flex_shrink = 0.0;
            if index == 0 {
                item(style);
            } else {
                style.background_color = Color::from_rgba8(0, 0, 255, 255);
            }
        })
    });
    // The item's own positioned box, as a chart's plot is for its tooltip.
    let inner = if nested == Display::Block {
        items[0]
    } else {
        add(&mut doc, items[0], (40.0, 40.0), |style| {
            style.display = nested;
        })
    };
    let plot = add(&mut doc, inner, (40.0, 40.0), |style| {
        style.position = Position::Relative;
    });
    let tip = add(&mut doc, plot, (60.0, 20.0), |style| {
        style.position = Position::Absolute;
        style.left = Length::px(0.0);
        style.top = Length::px(0.0);
        style.z_index = Some(z_index);
        style.background_color = tip_color;
    });
    Page { doc, items, tip }
}

fn lay_out(doc: &Document) -> Fragment {
    let space = ConstraintSpace::for_root(
        div_geometry::LayoutUnit::from_i32(SIZE),
        div_geometry::LayoutUnit::from_i32(SIZE),
    );
    block_layout(doc, doc.root(), &space)
}

fn draw(doc: &Document, tree: &Fragment) -> impl Fn(i32, i32) -> [u8; 4] {
    let viewport = ViewportMetrics::from_logical_size(SIZE as f64, SIZE as f64, 1.0).unwrap();
    let recording = record_fragment(doc, tree, viewport).unwrap();
    let mut surface = rasterize_picture(&recording).unwrap();
    let info = skia_safe::ImageInfo::new(
        (SIZE, SIZE),
        skia_safe::ColorType::RGBA8888,
        skia_safe::AlphaType::Premul,
        None,
    );
    let stride = SIZE as usize * 4;
    let mut bytes = vec![0; stride * SIZE as usize];
    assert!(surface.read_pixels(&info, &mut bytes, stride, (0, 0)));
    move |x, y| {
        let at = y as usize * stride + x as usize * 4;
        bytes[at..at + 4].try_into().unwrap()
    }
}

fn slot(tree: &mut Fragment, node: NodeId) -> Option<&mut Fragment> {
    if tree.node_id == node {
        return Some(tree);
    }
    tree.children.iter_mut().find_map(|child| slot(child, node))
}

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 128, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];

/// What the allocator does by chance happens here every time: the next
/// recording's tree has another fragment where the hoisted one was.
#[test]
fn a_fragment_at_a_hoisted_fragments_old_address_is_painted() {
    let Page {
        mut doc,
        items,
        tip,
    } = page(Color::from_rgba8(255, 0, 0, 255), |_| {});
    let word = add(&mut doc, items[1], (30.0, 10.0), |style| {
        style.background_color = Color::from_rgba8(0, 128, 0, 255);
    });
    let mut tree = lay_out(&doc);
    assert_eq!(draw(&doc, &tree)(5, 30), WHITE);

    let mut word_fragment = slot(&mut tree, word).unwrap().clone();
    word_fragment.offset.top = div_geometry::LayoutUnit::from_i32(25);
    let place = slot(&mut tree, tip).unwrap();
    let before = place as *const Fragment;
    *place = word_fragment;
    assert!(std::ptr::eq(before, place));
    assert_eq!(draw(&doc, &tree)(5, 30), GREEN, "the word is missing");
}

/// Half-transparent black over white is mid gray; painted twice it is a
/// quarter.
#[test]
fn a_positioned_descendant_of_a_flex_item_is_painted_once() {
    let page = page(Color::from_rgba8(0, 0, 0, 128), |_| {});
    let pixel = draw(&page.doc, &lay_out(&page.doc));
    assert_eq!(pixel(5, 5), [127, 127, 127, 255]);
}

/// `z-index: 1` paints over the next item's background, though the item
/// follows it in the document.
#[test]
fn a_positioned_descendant_covers_the_next_flex_item() {
    let page = page(Color::from_rgba8(255, 0, 0, 255), |_| {});
    let pixel = draw(&page.doc, &lay_out(&page.doc));
    assert_eq!(pixel(50, 5), RED);
    assert_eq!(pixel(50, 30), BLUE);
}

/// The item clips its descendants, and the tip's containing block is inside
/// it: the flex container's stacking phase can't paint the tip outside it.
#[test]
fn a_flex_item_that_clips_keeps_its_positioned_descendants_inside() {
    let page = page(Color::from_rgba8(255, 0, 0, 255), |style| {
        style.overflow_x = Overflow::Hidden;
        style.overflow_y = Overflow::Hidden;
    });
    let pixel = draw(&page.doc, &lay_out(&page.doc));
    assert_eq!(pixel(5, 5), RED);
    assert_eq!(pixel(50, 5), BLUE);
}

/// A transformed item is a stacking context. It paints its descendants
/// itself, moved with it and nowhere else.
#[test]
fn a_transformed_flex_item_moves_its_positioned_descendants() {
    let page = page(Color::from_rgba8(255, 0, 0, 255), |style| {
        style.native_transform = Some(TransformList(vec![TransformOperation::Translate(
            LengthValue::px(0.0),
            LengthValue::px(50.0),
        )]));
    });
    let pixel = draw(&page.doc, &lay_out(&page.doc));
    assert_eq!(pixel(5, 55), RED);
    assert_eq!(pixel(5, 5), WHITE);
    assert_eq!(pixel(50, 5), BLUE);
}

/// A relative z:auto box doesn't isolate the tip from the next item, and
/// nested flex and grid painting steps don't each get a copy of the tip.
#[test]
fn positioned_descendants_of_nested_flex_and_grid_items_are_painted_once() {
    for (outer, inner) in [
        (Display::Grid, Display::Flex),
        (Display::Flex, Display::Grid),
    ] {
        let page = page_with_layout(outer, inner, Color::from_rgba8(0, 0, 0, 128), 1, |_| {});
        let pixel = draw(&page.doc, &lay_out(&page.doc));
        assert_eq!(pixel(5, 5), [127, 127, 127, 255], "{outer:?}/{inner:?}");
        assert_eq!(pixel(50, 5), [0, 0, 127, 255], "{outer:?}/{inner:?}");
    }
}

#[test]
fn a_transformed_grid_item_moves_its_positioned_descendants() {
    let page = page_with_layout(
        Display::Grid,
        Display::Block,
        Color::from_rgba8(255, 0, 0, 255),
        1,
        |style| {
            style.native_transform = Some(TransformList(vec![TransformOperation::Translate(
                LengthValue::px(0.0),
                LengthValue::px(50.0),
            )]));
        },
    );
    let pixel = draw(&page.doc, &lay_out(&page.doc));
    assert_eq!(pixel(5, 55), RED);
    assert_eq!(pixel(5, 5), WHITE);
    assert_eq!(pixel(50, 5), BLUE);
}

/// The negative stacking step runs inside the item's effects, not before
/// the outer container's background in the untransformed coordinate space.
#[test]
fn a_nested_negative_descendant_keeps_its_items_transform_opacity_and_clip() {
    for (outer, inner) in [
        (Display::Flex, Display::Grid),
        (Display::Grid, Display::Flex),
    ] {
        let effects = |style: &mut ComputedStyleFields| {
            style.opacity = 0.5;
            style.overflow_x = Overflow::Hidden;
            style.overflow_y = Overflow::Hidden;
            style.native_transform = Some(TransformList(vec![TransformOperation::Translate(
                LengthValue::px(0.0),
                LengthValue::px(50.0),
            )]));
        };
        // No other content overlaps the tip inside the effect group, so its
        // z-index does not change the group's output (CSS Compositing §8).
        let control = page_with_layout(outer, inner, Color::BLACK, 1, effects);
        let half_opacity = draw(&control.doc, &lay_out(&control.doc))(5, 55);
        assert!(half_opacity[0] > 0 && half_opacity[0] < 255);
        let page = page_with_layout(outer, inner, Color::BLACK, -1, effects);
        let pixel = draw(&page.doc, &lay_out(&page.doc));
        assert_eq!(pixel(5, 5), WHITE, "{outer:?}/{inner:?}");
        assert_eq!(pixel(5, 55), half_opacity, "{outer:?}/{inner:?}");
        assert_eq!(pixel(50, 55), WHITE, "{outer:?}/{inner:?}");
    }
}

/// `css-break/table/break-before-second-row.html`: a negative box in a column
/// is painted below the background of the box that has the columns.
#[test]
fn a_negative_box_in_a_column_is_below_the_background_around_the_columns() {
    let mut doc = Document::new();
    let root = doc.root();
    let columns = add(&mut doc, root, (100.0, 100.0), |style| {
        style.column_count = Some(2);
        style.column_gap = Some(Length::px(0.0));
        style.column_fill = ColumnFill::Auto;
        style.background_color = Color::from_rgba8(0, 128, 0, 255);
    });
    add(&mut doc, columns, (50.0, 150.0), |style| {
        style.position = Position::Relative;
        style.z_index = Some(-1);
        style.background_color = Color::from_rgba8(255, 0, 0, 255);
    });
    let tree = lay_out(&doc);
    let pixel = draw(&doc, &tree);
    for x in [25, 75] {
        assert_eq!(pixel(x, 25), [0, 128, 0, 255], "{x}");
    }
}

/// `css-break/out-of-flow-in-multicolumn-104.html`: an opaque background covers
/// a negative box inside its box, although the box clips its overflow.
#[test]
fn a_negative_box_is_below_the_background_of_a_box_that_clips() {
    let mut doc = Document::new();
    let root = doc.root();
    let around = add(&mut doc, root, (100.0, 100.0), |_| {});
    let clip = add(&mut doc, around, (60.0, 60.0), |style| {
        style.position = Position::Relative;
        style.overflow_x = Overflow::Clip;
        style.overflow_y = Overflow::Clip;
        style.background_color = Color::from_rgba8(0, 128, 0, 255);
    });
    add(&mut doc, clip, (500.0, 60.0), |style| {
        style.position = Position::Absolute;
        style.z_index = Some(-1);
        style.background_color = Color::from_rgba8(255, 0, 0, 255);
    });
    let tree = lay_out(&doc);
    let pixel = draw(&doc, &tree);
    assert_eq!(pixel(30, 30), [0, 128, 0, 255]);
    assert_ne!(pixel(80, 30), [255, 0, 0, 255]);
}

/// `css-break/flexbox/multi-line-column-flex-fragmentation-032.html`: a
/// positioned flex container in columns stays inside the clip of each column.
#[test]
fn a_positioned_flex_container_stays_inside_its_columns() {
    let mut doc = Document::new();
    let root = doc.root();
    let columns = add(&mut doc, root, (50.0, 50.0), |style| {
        style.column_count = Some(5);
        style.column_gap = Some(Length::px(0.0));
        style.column_fill = ColumnFill::Auto;
        style.position = Position::Relative;
        style.z_index = Some(-1);
    });
    let flex = add(&mut doc, columns, (10.0, 250.0), |style| {
        style.display = Display::Flex;
        style.flex_direction = FlexDirection::Column;
        style.flex_wrap = FlexWrap::Wrap;
        style.position = Position::Relative;
    });
    for (height, breaks) in [(75.0, false), (175.0, true), (75.0, false), (150.0, true)] {
        add(&mut doc, flex, (5.0, height), |style| {
            style.background_color = Color::from_rgba8(0, 128, 0, 255);
            if breaks {
                style.break_before = BreakValue::Column;
            }
        });
    }
    let tree = lay_out(&doc);
    let pixel = draw(&doc, &tree);
    assert_eq!(pixel(2, 25), [0, 128, 0, 255]);
    for x in 0..50 {
        for y in 51..100 {
            assert_ne!(pixel(x, y), [0, 128, 0, 255], "{x}, {y}");
        }
    }
}
