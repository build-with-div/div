//! Floats that reach a formatting context through ordinary blocks are counted
//! once, however many such blocks follow each other.

use div_dom::{Document, ElementTag, NodeId};
use div_geometry::{LayoutUnit, Length};
use div_layout::{block_layout, ConstraintSpace, Fragment};
use div_style::{Display, Float};

fn block(doc: &mut Document, parent: NodeId) -> NodeId {
    let node = doc.create_node(ElementTag::Div);
    doc.update_resolved_style(node, |style| style.display = Display::Block);
    doc.append_child(parent, node);
    node
}

fn left_float(doc: &mut Document, parent: NodeId, width: f32) {
    let node = block(doc, parent);
    doc.update_resolved_style(node, |style| {
        style.float = Float::Left;
        style.width = Length::px(width);
        style.height = Length::px(8.0);
    });
}

/// `count` blocks, each 20px high and holding one container of two floats.
fn stacked_containers(count: usize) -> Fragment {
    let mut doc = Document::new();
    let root = doc.root();
    doc.update_resolved_style(root, |style| style.display = Display::Block);
    for _ in 0..count {
        let holder = block(&mut doc, root);
        doc.update_resolved_style(holder, |style| style.height = Length::px(20.0));
        let container = block(&mut doc, holder);
        left_float(&mut doc, container, 30.0);
        left_float(&mut doc, container, 50.0);
    }
    let size = LayoutUnit::from_i32(600);
    block_layout(&doc, root, &ConstraintSpace::for_root(size, size))
}

#[test]
fn a_block_propagates_only_its_own_floats() {
    let fragment = stacked_containers(6);
    assert_eq!(fragment.children.len(), 6);
    for holder in &fragment.children {
        assert_eq!(holder.float_exclusions.len(), 2);
        assert_eq!(holder.children[0].float_exclusions.len(), 2);
    }
}

/// Passing inherited floats back up doubled the list at every block, so a page
/// of a few dozen such blocks ran out of memory.
#[test]
fn many_blocks_of_floats_lay_out() {
    let count = 200;
    let fragment = stacked_containers(count);
    for (index, holder) in fragment.children.iter().enumerate() {
        assert_eq!(holder.offset.top, LayoutUnit::from_i32(20 * index as i32));
        let floats = &holder.children[0].children;
        assert_eq!(floats[0].offset.left, LayoutUnit::zero());
        assert_eq!(floats[1].offset.left, LayoutUnit::from_i32(30));
    }
}
