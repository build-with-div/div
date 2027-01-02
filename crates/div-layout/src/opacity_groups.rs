//! Out-of-flow boxes inside a translucent one.
//!
//! `opacity` below 1 makes a box a stacking context, which draws what is in
//! it as one group, but no containing block (CSS Color 4, `opacity`; CSS
//! Positioned Layout 3, section 2.1). So the box that places an absolutely
//! positioned descendant can be further out than the one that draws it.
//! Fragments are drawn where they are in the tree: once the containing block
//! has laid the descendant out, its fragment moves into the translucent box's.

use std::collections::{HashMap, HashSet};

use div_dom::NodeId;
use div_geometry::{PhysicalOffset, PhysicalRect};
use div_style::Position;

use crate::layout_context::LayoutDocument;
use crate::multicol::ColumnLayoutAlgorithm;
use crate::{Fragment, FragmentKind};

/// Whether an ancestor of `node` lays its contents out in columns. Of the
/// boxes further out than its parent, a box may ask no more than this: kept
/// layout results depend on it.
fn is_in_columns(doc: &dyn LayoutDocument, node: NodeId) -> bool {
    std::iter::successors(Some(doc.node(node).parent), |&around| {
        (!around.is_none()).then(|| doc.node(around).parent)
    })
    .take_while(|around| !around.is_none())
    .any(|around| ColumnLayoutAlgorithm::from_style(&doc.node(around).style).is_some())
}

/// Whether `node` is a translucent box that places the absolutely positioned
/// boxes in it itself. Inside columns it still does: columns split a box
/// together with what it holds, and can't yet split one group whose parts
/// belong to different containing blocks.
pub(crate) fn hold_in_columns(doc: &dyn LayoutDocument, node: NodeId) -> bool {
    doc.node(node).style.opacity < 1.0 && is_in_columns(doc, node)
}

/// Moves the absolutely positioned boxes that `container` has laid out into
/// the innermost translucent box around each of them, if there is one between
/// them and `container`. No box changes its place on the page.
///
/// Boxes that need the initial containing block stay: fixed boxes, which
/// don't scroll with what is around them, and those of the top layer, which
/// belong to no group.
pub(crate) fn regroup(doc: &dyn LayoutDocument, container: &mut Fragment) {
    let holder = container.node_id;
    if holder.is_none() {
        return;
    }
    // The translucent boxes around each absolutely positioned child, from the
    // inside out, and all boxes on the way to one.
    let mut children: Vec<(usize, Vec<NodeId>)> = Vec::new();
    let mut around = HashSet::new();
    for (index, child) in container.children.iter().enumerate() {
        if child.node_id.is_none()
            || !child.owns_element_box()
            || doc.node(child.node_id).style.position != Position::Absolute
            || crate::out_of_flow::is_in_top_layer(doc, child.node_id)
        {
            continue;
        }
        let mut way = Vec::new();
        let mut ancestor = doc.node(child.node_id).parent;
        while !ancestor.is_none() && ancestor != holder {
            way.push(ancestor);
            ancestor = doc.node(ancestor).parent;
        }
        if ancestor != holder {
            continue;
        }
        let groups: Vec<NodeId> = way
            .iter()
            .copied()
            .filter(|&node| doc.node(node).style.opacity < 1.0 && !is_in_columns(doc, node))
            .collect();
        if !groups.is_empty() {
            around.extend(way);
            children.push((index, groups));
        }
    }
    if children.is_empty() {
        return;
    }

    around.insert(holder);
    let wanted = children.iter().flat_map(|(_, groups)| groups).copied();
    let mut search = Search {
        wanted: wanted.collect(),
        around,
        path: Vec::new(),
        found: HashMap::new(),
    };
    search.visit(container);
    let mut moved = HashSet::new();
    for (index, groups) in children {
        // An inline box has a fragment on each line and no single group.
        let Some(path) = groups.iter().find_map(|group| search.found.get(group)) else {
            continue;
        };
        let child = container.children[index].clone();
        insert(container, path, child);
        moved.insert(index);
    }
    if !moved.is_empty() {
        let mut index = 0;
        container.children.retain(|_| {
            index += 1;
            !moved.contains(&(index - 1))
        });
    }
}

/// Looks for the first fragment of each of some boxes.
struct Search {
    wanted: HashSet<NodeId>,
    /// The boxes that can hold a wanted one.
    around: HashSet<NodeId>,
    /// The index of each fragment in the one around it, from the container in.
    path: Vec<usize>,
    found: HashMap<NodeId, Vec<usize>>,
}

impl Search {
    fn visit(&mut self, fragment: &Fragment) {
        for (index, child) in fragment.children.iter().enumerate() {
            let node = child.node_id;
            // Lines and other anonymous boxes can hold any box.
            if child.kind == FragmentKind::ColumnBox
                || !node.is_none() && !self.around.contains(&node)
            {
                continue;
            }
            self.path.push(index);
            if self.wanted.contains(&node)
                && child.owns_element_box()
                && !child.is_inline_box_fragment
            {
                self.found.entry(node).or_insert_with(|| self.path.clone());
            }
            self.visit(child);
            self.path.pop();
        }
    }
}

/// Puts `child`, which is placed in `parent`, at the end of the fragment that
/// `path` leads to. Returns what the child adds to the overflow of `parent`.
fn insert(parent: &mut Fragment, path: &[usize], mut child: Fragment) -> Option<PhysicalRect> {
    let added = if let [next, rest @ ..] = path {
        let inner = &mut parent.children[*next];
        let offset = inner.offset;
        child.offset.left -= offset.left;
        child.offset.top -= offset.top;
        let added = insert(inner, rest, child)?;
        moved_by(added, offset)
    } else {
        let mut bounds = PhysicalRect::new(child.offset, child.size);
        if let Some(overflow) = child.overflow_rect.filter(|_| !child.has_overflow_clip) {
            bounds = bounds.unite(&moved_by(overflow, child.offset));
        }
        parent.children.push(child);
        bounds
    };
    let before = parent.scrollable_overflow();
    let after = before.unite(&added);
    if after != before {
        parent.overflow_rect = Some(after);
    }
    (!parent.has_overflow_clip).then_some(after)
}

fn moved_by(rect: PhysicalRect, offset: PhysicalOffset) -> PhysicalRect {
    PhysicalRect::new(
        PhysicalOffset::new(rect.offset.left + offset.left, rect.offset.top + offset.top),
        rect.size,
    )
}
