//! Ordinary child phases shared by fragment painting and input ordering.

use std::cell::{OnceCell, RefCell};

use div_dom::{Document, NodeId};
use div_geometry::PhysicalOffset;
use div_layout::Fragment;
use div_style::{AppliedTransform, ComputedStyle, Display, Float, Position, Transform2D};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum InFlowPaintPhase {
    BlockBackground,
    Float,
    Atomic,
    StackingContext,
}

/// The phase in which the box of `node_id` is painted among its siblings.
pub fn in_flow_paint_phase(node_id: NodeId, doc: &Document) -> InFlowPaintPhase {
    let style = &doc.node(node_id).style;
    if is_grid_item_with_z_index(node_id, doc)
        || style.position != Position::Static
        || has_stacking_effect(style)
    {
        InFlowPaintPhase::StackingContext
    } else if style.float != Float::None {
        InFlowPaintPhase::Float
    } else if style.display.is_inline_level() || style.display.is_flex() || style.display.is_grid()
    {
        InFlowPaintPhase::Atomic
    } else {
        InFlowPaintPhase::BlockBackground
    }
}

/// Whether an effect of the style makes the box a stacking context, whatever
/// its position is.
pub fn has_stacking_effect(style: &ComputedStyle) -> bool {
    style.opacity < 1.0
        || style.transform != Transform2D::IDENTITY
        || style.has_compositing_effect()
        || !style.perspective.is_none()
        || style.transform_style == div_style::TransformStyle::Preserve3d
        || style.filter_blur > 0.0
        || style.filter_grayscale > 0.0
        || style.has_clip_path()
        || style.has_mask()
        || style.has_paint_containment()
}

/// The children of `node` in the order in which they are painted: the items of
/// a flex container or a grid follow their `order`, and children with
/// `display: contents` are replaced by theirs. An absolutely positioned child
/// counts as `order: 0` (CSS Grid 2, section 6.3; CSS Flexbox 1, section 5.4).
pub fn source_children(doc: &Document, node: NodeId) -> Vec<NodeId> {
    let mut children = Vec::new();
    append_children(doc, node, &mut children);
    children
}

// During a walk, append to the pending stack itself. Only the new items
// belong to this node. Earlier siblings and ancestors keep their places.
fn append_children(doc: &Document, node: NodeId, children: &mut Vec<NodeId>) {
    fn flatten(doc: &Document, node: NodeId, output: &mut Vec<NodeId>) {
        for child in doc.children(node) {
            match doc.node(child).style.display {
                Display::None => {}
                Display::Contents => flatten(doc, child, output),
                _ => output.push(child),
            }
        }
    }
    let display = doc.node(node).style.display;
    if !display.is_flex() && !display.is_grid() {
        children.extend(doc.children(node));
        return;
    }
    let start = children.len();
    flatten(doc, node, children);
    children[start..].sort_by_key(|child| {
        let style = &doc.node(*child).style;
        if style.position.is_absolutely_positioned() {
            0
        } else {
            style.order
        }
    });
}

/// The position of each reachable node in paint order before z-index sorting.
/// The index of a node is only a lookup key. Links and flex and grid order
/// determine its rank. A detached node has no rank.
#[doc(hidden)]
pub struct SourceOrder(Positions);

enum Positions {
    Dense(Vec<u32>),
    Sparse(std::collections::HashMap<NodeId, u32>),
}

impl SourceOrder {
    pub fn new(doc: &Document) -> Self {
        // The same bound as NodeId. No real node has index u32::MAX.
        // After replacing a large page the arena can keep many free
        // indices. Avoid allocating for all of them on every repaint.
        let slots = doc.node_count();
        let mut ranks = if slots >= 4096 && slots - doc.reusable_node_count() <= slots / 8 {
            Positions::Sparse(std::collections::HashMap::new())
        } else {
            Positions::Dense(vec![u32::MAX; slots])
        };
        let mut pending = vec![doc.root()];
        let mut next = 0;
        while let Some(node) = pending.pop() {
            match &mut ranks {
                Positions::Dense(entries) => entries[node.index()] = next,
                Positions::Sparse(entries) => {
                    entries.insert(node, next);
                }
            }
            next += 1;
            let start = pending.len();
            append_children(doc, node, &mut pending);
            pending[start..].reverse();
        }
        Self(ranks)
    }

    pub fn rank(&self, node: NodeId) -> Option<usize> {
        let rank = match &self.0 {
            Positions::Dense(entries) => *entries.get(node.index())?,
            Positions::Sparse(entries) => *entries.get(&node)?,
        };
        (rank != u32::MAX).then_some(rank as usize)
    }
}

type Walk = (u64, OnceCell<SourceOrder>);

thread_local! {
    static CURRENT: RefCell<Option<Walk>> = const { RefCell::new(None) };
}

/// Share the order within a single immutable paint walk. Nested walks
/// restore the outer one, even on unwind. Most pictures never request it.
pub(crate) struct OrderScope<'a> {
    _doc: &'a Document,
    outer: Option<Walk>,
}

impl<'a> OrderScope<'a> {
    pub(crate) fn start(doc: &'a Document) -> Self {
        let outer = CURRENT.replace(Some((doc.identity(), OnceCell::new())));
        Self { _doc: doc, outer }
    }
}

impl Drop for OrderScope<'_> {
    fn drop(&mut self) {
        CURRENT.replace(self.outer.take());
    }
}

pub(crate) fn with_order<T>(doc: &Document, f: impl FnOnce(&SourceOrder) -> T) -> T {
    CURRENT.with_borrow(|active| {
        if let Some((id, order)) = active {
            if *id == doc.identity() {
                return f(order.get_or_init(|| SourceOrder::new(doc)));
            }
        }
        // A standalone fragment or another document has its own ordering.
        f(&SourceOrder::new(doc))
    })
}

/// Whether the box is a grid item with a `z-index`. The item then takes part
/// in z-axis ordering and is a stacking context, even with `position: static`
/// (CSS Grid 2, section 6.5).
pub fn is_grid_item_with_z_index(node_id: NodeId, doc: &Document) -> bool {
    doc.node(node_id).style.z_index.is_some()
        && container(node_id, doc).is_some_and(Display::is_grid)
}

/// Whether the box is an item of a flex container or a grid with a `z-index`
/// (CSS Flexbox 1, section 5.4).
pub fn is_item_with_z_index(node_id: NodeId, doc: &Document) -> bool {
    doc.node(node_id).style.z_index.is_some()
        && container(node_id, doc).is_some_and(|display| display.is_grid() || display.is_flex())
}

/// The `display` of the box around `node_id`.
fn container(node_id: NodeId, doc: &Document) -> Option<Display> {
    let mut parent_id = doc.node(node_id).parent;
    while !parent_id.is_none() && doc.node(parent_id).style.display == Display::Contents {
        parent_id = doc.node(parent_id).parent;
    }
    (!parent_id.is_none()).then(|| doc.node(parent_id).style.display)
}

/// How near the centre of `child` is in the scene `parent` maps into, in
/// steps of 1/256 pixel; `around` is the corner its offset counts from. The
/// scene's planes are ordered by it, so two that cross are not cut apart.
pub fn scene_depth(parent: AppliedTransform, child: &Fragment, around: PhysicalOffset) -> i64 {
    let mut to_scene = parent.concat(AppliedTransform::translation(
        (around.left + child.offset.left).to_f32(),
        (around.top + child.offset.top).to_f32(),
    ));
    if let Some(transform) = &child.resolved_transform {
        to_scene = to_scene.concat(transform.local_applied);
    }
    let (x, y) = (
        child.size.width.to_f64() / 2.0,
        child.size.height.to_f64() / 2.0,
    );
    let m = &to_scene.matrix.0;
    let z = m[2] * x + m[6] * y + m[14];
    let w = m[3] * x + m[7] * y + m[15];
    (z / w * 256.0).round() as i64
}

#[cfg(test)]
mod source_order_tests {
    use super::*;
    use div_dom::ElementTag;

    fn child(doc: &mut Document, parent: NodeId) -> NodeId {
        let child = doc.create_node(ElementTag::Div);
        doc.append_child(parent, child);
        child
    }

    fn ordered(doc: &Document, nodes: &[NodeId]) {
        with_order(doc, |order| {
            for (rank, &node) in nodes.iter().enumerate() {
                assert_eq!(order.rank(node), Some(rank));
            }
        });
    }

    #[test]
    fn nested_flex_and_grid_only_sort_their_own_children() {
        let mut doc = Document::new();
        let root = doc.root();
        let left = child(&mut doc, root);
        let right = child(&mut doc, root);
        let last = child(&mut doc, root);
        let nested = child(&mut doc, left);
        let first = child(&mut doc, left);
        let flat = child(&mut doc, nested);
        let skip = child(&mut doc, flat);
        let later = child(&mut doc, flat);
        let positioned = child(&mut doc, flat);
        let earlier = child(&mut doc, nested);
        doc.update_resolved_style(left, |s| s.display = Display::Flex);
        doc.update_resolved_style(first, |s| s.order = -1);
        doc.update_resolved_style(nested, |s| s.display = Display::Grid);
        doc.update_resolved_style(flat, |s| s.display = Display::Contents);
        doc.update_resolved_style(skip, |s| s.display = Display::None);
        doc.update_resolved_style(later, |s| s.order = 2);
        doc.update_resolved_style(positioned, |s| {
            s.position = Position::Absolute;
            s.order = -2;
        });
        doc.update_resolved_style(earlier, |s| s.order = -1);
        let _scope = OrderScope::start(&doc);
        ordered(
            &doc,
            &[
                root, left, first, nested, earlier, positioned, later, right, last,
            ],
        );
        with_order(&doc, |order| {
            for node in [NodeId::NONE, skip, flat, earlier.anonymous_box()] {
                assert_eq!(order.rank(node), None);
            }
        });
    }

    #[test]
    fn a_small_replacement_keeps_ranks_only_for_its_reachable_nodes() {
        let mut doc = Document::new();
        let root = doc.root();
        let first = child(&mut doc, root);
        let free: Vec<_> = (0..5000)
            .map(|_| doc.create_node(ElementTag::Div))
            .collect();
        let last = child(&mut doc, root);
        for &id in &free {
            assert!(doc.release_detached_node(id));
        }
        let middle = child(&mut doc, first);
        let order = SourceOrder::new(&doc);
        assert!(matches!(&order.0, Positions::Sparse(entries) if entries.len()==4));
        assert_eq!(order.rank(root), Some(0));
        assert_eq!(order.rank(first), Some(1));
        assert_eq!(order.rank(middle), Some(2));
        assert_eq!(order.rank(last), Some(3));
        assert_eq!(order.rank(free[12]), None);
        assert_eq!(order.rank(NodeId::NONE), None);
    }

    #[test]
    fn a_walk_is_lazy_and_ends_before_a_source_link_can_change() {
        let mut doc = Document::new();
        let root = doc.root();
        let a = child(&mut doc, root);
        let b = child(&mut doc, root);
        {
            let _scope = OrderScope::start(&doc);
            CURRENT.with_borrow(|active| assert!(active.as_ref().unwrap().1.get().is_none()));
            ordered(&doc, &[root, a, b]);
            let outer = with_order(&doc, |order| match &order.0 {
                Positions::Dense(entries) => entries.as_ptr(),
                Positions::Sparse(_) => panic!("ordinary page uses dense ranks"),
            });
            let mut other = doc.clone();
            assert!(other.detach(a));
            ordered(&other, &[root, b]);
            {
                let _nested = OrderScope::start(&other);
                ordered(&other, &[root, b]);
                with_order(&other, |order| assert_eq!(order.rank(a), None));
            }
            assert_eq!(
                outer,
                with_order(&doc, |order| match &order.0 {
                    Positions::Dense(entries) => entries.as_ptr(),
                    Positions::Sparse(_) => panic!("ordinary page uses dense ranks"),
                })
            );
        }
        CURRENT.with_borrow(|active| assert!(active.is_none()));
        assert!(doc.detach(a));
        doc.append_child(root, a);
        let _scope = OrderScope::start(&doc);
        ordered(&doc, &[root, b, a]);
    }
}
