//! An absolutely positioned box whose height is `min-content`,
//! `max-content` or `fit-content` sizes to its content, and a percentage
//! height inside it resolves against an indefinite size, so it behaves as
//! `auto` (CSS Sizing 3 §5.2.1; CSS Position 3 §5.1). The trees are the WPT
//! pages css/css-sizing/abspos-auto-sizing-fit-content-percentage-005, -007
//! and -008, where a percentage resolved against the 50px containing block
//! leaves half of the 100px square uncovered.

use div_dom::{Document, ElementTag, NodeId};
use div_geometry::{LayoutUnit, Length};
use div_layout::{block_layout, ConstraintSpace};
use div_style::{Display, Position};

fn block(doc: &mut Document, parent: NodeId) -> NodeId {
    let node = doc.create_node(ElementTag::Div);
    doc.update_resolved_style(node, |style| style.display = Display::Block);
    doc.append_child(parent, node);
    node
}

/// Returns the heights of the abspos box and of its percentage child.
fn layout(height: Length) -> (i32, i32) {
    let mut doc = Document::new();
    let viewport = doc.root();
    let background = block(&mut doc, viewport);
    doc.update_resolved_style(background, |style| {
        style.width = Length::px(100.0);
        style.height = Length::px(100.0);
    });
    let container = block(&mut doc, background);
    doc.update_resolved_style(container, |style| {
        style.position = Position::Relative;
        style.width = Length::px(100.0);
        style.height = Length::px(50.0);
    });
    let abs = block(&mut doc, container);
    doc.update_resolved_style(abs, |style| {
        style.position = Position::Absolute;
        style.top = Length::px(0.0);
        style.left = Length::px(0.0);
        style.width = Length::px(100.0);
        style.height = height;
    });
    let child = block(&mut doc, abs);
    doc.update_resolved_style(child, |style| style.height = Length::percent(100.0));
    let content = block(&mut doc, child);
    doc.update_resolved_style(content, |style| style.height = Length::px(100.0));

    let space = ConstraintSpace::for_root(LayoutUnit::from_i32(800), LayoutUnit::from_i32(600));
    let fragment = block_layout(&doc, viewport, &space);
    let abs_fragment = &fragment.children[0].children[0].children[0];
    (
        abs_fragment.size.height.to_i32(),
        abs_fragment.children[0].size.height.to_i32(),
    )
}

#[test]
fn fit_content_height_treats_a_percentage_child_as_auto() {
    assert_eq!(layout(Length::fit_content()), (100, 100));
}

#[test]
fn min_content_height_treats_a_percentage_child_as_auto() {
    assert_eq!(layout(Length::min_content()), (100, 100));
}

#[test]
fn max_content_height_treats_a_percentage_child_as_auto() {
    assert_eq!(layout(Length::max_content()), (100, 100));
}
