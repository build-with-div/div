//! CSS 2 §10.5, §10.7 and CSS Sizing 3 §5.1: an in-flow percentage
//! block size needs a definite basis. Flexbox §7.2.3 also requires an
//! unresolved percentage flex-basis to fall back to content.

use div_dom::{Document, ElementTag, NodeId};
use div_geometry::{LayoutUnit, Length};
use div_layout::{block_layout, ConstraintSpace, Fragment};
use div_style::{ComputedStyleFields, Display, FlexDirection, Overflow, Position};

fn add(doc: &mut Document, parent: NodeId, style: impl FnOnce(&mut ComputedStyleFields)) -> NodeId {
    let node = doc.create_node(ElementTag::Div);
    doc.update_resolved_style(node, |computed| {
        computed.display = Display::Block;
        style(computed);
    });
    doc.append_child(parent, node);
    node
}

fn layout(doc: &Document) -> Fragment {
    block_layout(
        doc,
        doc.root(),
        &ConstraintSpace::for_root(LayoutUnit::from_i32(200), LayoutUnit::from_i32(200)),
    )
}

fn height(fragment: &Fragment, node: NodeId) -> Option<LayoutUnit> {
    if fragment.node_id == node {
        Some(fragment.height())
    } else {
        fragment
            .children
            .iter()
            .find_map(|child| height(child, node))
    }
}

#[test]
fn preferred_minimum_and_maximum_percentage_block_sizes() {
    for (display, direction) in [
        (Display::Flex, FlexDirection::Column),
        (Display::Flex, FlexDirection::Row),
        (Display::Grid, FlexDirection::Row),
        (Display::Block, FlexDirection::Row),
    ] {
        for property in ["height", "min-height", "max-height"] {
            // For a definite 60px parent: height overrides content, min-height
            // raises the used size, and max-height caps overflowing content.
            let content = if property == "max-height" { 80 } else { 24 };
            for (basis, expected) in [(None, content), (Some(60.0), 60)] {
                let mut doc = Document::new();
                let root = doc.root();
                let parent = add(&mut doc, root, |style| {
                    if let Some(basis) = basis {
                        style.height = Length::px(basis);
                    }
                });
                let container = add(&mut doc, parent, |style| {
                    style.display = display;
                    style.flex_direction = direction;
                    *match property {
                        "height" => &mut style.height,
                        "min-height" => &mut style.min_height,
                        _ => &mut style.max_height,
                    } = Length::percent(100.0);
                });
                add(&mut doc, container, |style| {
                    style.height = Length::px(content as f32);
                });
                assert_eq!(
                    height(&layout(&doc), container),
                    Some(LayoutUnit::from_i32(expected)),
                    "{display:?} {direction:?}, {property}, basis {basis:?}"
                );
            }
        }
    }
}

#[test]
fn nested_columns_in_an_auto_height_absolute_box_keep_their_content() {
    for overflow in [Overflow::Auto, Overflow::Hidden] {
        let mut doc = Document::new();
        let root = doc.root();
        let parent = add(&mut doc, root, |style| {
            style.position = Position::Relative;
            style.height = Length::px(100.0);
        });
        let abs = add(&mut doc, parent, |style| {
            style.position = Position::Absolute;
            style.top = Length::px(0.0);
            style.width = Length::px(80.0);
        });
        let column = |style: &mut ComputedStyleFields| {
            style.display = Display::Flex;
            style.flex_direction = FlexDirection::Column;
            style.height = Length::percent(100.0);
        };
        let outer = add(&mut doc, abs, column);
        let inner = add(&mut doc, outer, column);
        let item = add(&mut doc, inner, |style| {
            style.flex_grow = 1.0;
            style.flex_shrink = 1.0;
            style.flex_basis = Length::percent(0.0);
            style.overflow_x = overflow;
            style.overflow_y = overflow;
        });
        add(&mut doc, item, |style| style.height = Length::px(24.0));
        let fragment = layout(&doc);
        for (name, node) in [
            ("absolute box", abs),
            ("outer column", outer),
            ("inner column", inner),
            ("item", item),
        ] {
            assert_eq!(
                height(&fragment, node),
                Some(LayoutUnit::from_i32(24)),
                "{name} with {overflow:?}"
            );
        }
    }
}
