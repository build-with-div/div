//! A point hits the grid item that is painted on top: `z-index` orders grid
//! items without `position` too (CSS Grid 2, section 6.5).

use div_dom::ElementTag;
use div_engine::{Engine, NodeHandle, ViewportMetrics};
use div_style::{
    Display, GridLine, GridPlacement, LengthValue, RendererStyleValue, StyleProperty, StyleValue,
};

fn add(engine: &mut Engine, parent: NodeHandle, z_index: Option<i32>) -> NodeHandle {
    let node = engine.create_native_element(ElementTag::Div).unwrap();
    engine.append_child(parent, node).unwrap();
    for property in [StyleProperty::Width, StyleProperty::Height] {
        engine
            .set_property(node, property, LengthValue::px(40.0).into())
            .unwrap();
    }
    if z_index.is_some() {
        engine
            .set_property(
                node,
                StyleProperty::ZIndex,
                StyleValue::Renderer(RendererStyleValue::ZIndex(z_index)),
            )
            .unwrap();
    }
    node
}

/// Two items in the first cell of a grid; which of them, if any, a point in
/// the cell hits.
fn top_item(first: Option<i32>, second: Option<i32>, in_contents: bool) -> Option<usize> {
    let mut engine =
        Engine::new(ViewportMetrics::from_logical_size(100.0, 100.0, 1.0).unwrap()).unwrap();
    let root = engine.root();
    let grid = add(&mut engine, root, None);
    engine
        .set_property(grid, StyleProperty::Display, Display::Grid.into())
        .unwrap();
    let parent = if in_contents {
        let contents = add(&mut engine, grid, None);
        engine
            .set_property(contents, StyleProperty::Display, Display::Contents.into())
            .unwrap();
        contents
    } else {
        grid
    };
    let items = [
        add(&mut engine, parent, first),
        add(&mut engine, grid, second),
    ];
    let cell = GridPlacement {
        start: GridLine::Line {
            index: 1,
            name: None,
        },
        end: GridLine::Auto,
    };
    for item in items {
        for (property, value) in [
            (
                StyleProperty::GridColumn,
                RendererStyleValue::GridColumn(cell.clone()),
            ),
            (
                StyleProperty::GridRow,
                RendererStyleValue::GridRow(cell.clone()),
            ),
        ] {
            engine
                .set_property(item, property, StyleValue::Renderer(value))
                .unwrap();
        }
    }
    let hit = engine.hit_test(20.0, 20.0).unwrap();
    items.iter().position(|item| Some(*item) == hit)
}

/// The same pairs as `a_static_item_is_ordered_by_its_z_index` in `div-paint`,
/// which checks the painted order.
#[test]
fn a_point_hits_the_item_painted_on_top() {
    for (first, second, top) in [
        (None, None, Some(1)),
        (Some(0), None, Some(0)),
        (Some(1), None, Some(0)),
        (Some(1), Some(1), Some(1)),
        (Some(1), Some(0), Some(0)),
        (None, Some(-1), Some(0)),
        (None, Some(0), Some(1)),
    ] {
        for in_contents in [false, true] {
            assert_eq!(
                top_item(first, second, in_contents),
                top,
                "{first:?} {second:?} contents {in_contents}"
            );
        }
    }
}
