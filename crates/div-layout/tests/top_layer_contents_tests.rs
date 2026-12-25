//! The root holds a top-layer box (CSS Position 4, "Top Layer") also when the
//! box's ancestor is a child of a `display: contents` element, which has no
//! box (CSS Display 3 §2.5).

use div_dom::{Document, ElementTag, NodeId, TopLayerBox};
use div_geometry::{LayoutUnit, Length};
use div_layout::{block_layout, ConstraintSpace};
use div_style::{Display, Float, Position};

fn append(doc: &mut Document, parent: NodeId, display: Display) -> NodeId {
    let node = doc.create_node(ElementTag::Div);
    doc.update_resolved_style(node, |style| style.display = display);
    doc.append_child(parent, node);
    node
}

/// The modal box's offset, in a child of a `display: contents` child of the
/// root.
fn modal_offset(float: Float) -> Option<(i32, i32)> {
    let mut doc = Document::new();
    let root = doc.root();
    let wrapper = append(&mut doc, root, Display::Contents);
    let block = append(&mut doc, wrapper, Display::Block);
    doc.update_resolved_style(block, |style| {
        style.float = float;
        style.margin_top = Length::px(30.0);
        style.width = Length::px(50.0);
        style.height = Length::px(50.0);
    });
    let modal = append(&mut doc, block, Display::Block);
    doc.update_resolved_style(modal, |style| {
        style.position = Position::Fixed;
        style.top = Length::px(7.0);
        style.left = Length::px(9.0);
        style.width = Length::px(20.0);
        style.height = Length::px(10.0);
    });
    let backdrop = doc.node(modal).style.clone();
    doc.set_top_layer(vec![TopLayerBox {
        node: modal,
        backdrop,
    }]);
    let space = ConstraintSpace::for_root(LayoutUnit::from_i32(800), LayoutUnit::from_i32(600));
    let fragment = block_layout(&doc, root, &space);
    fragment
        .children
        .iter()
        .find(|child| child.node_id == modal)
        .map(|child| (child.offset.left.to_i32(), child.offset.top.to_i32()))
}

#[test]
fn a_block_in_a_contents_element_passes_the_box_to_the_root() {
    assert_eq!(modal_offset(Float::None), Some((9, 7)));
}

#[test]
fn a_float_in_a_contents_element_passes_the_box_to_the_root() {
    assert_eq!(modal_offset(Float::Left), Some((9, 7)));
}
