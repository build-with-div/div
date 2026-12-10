//! The top layer's boxes (RFC 0015 PR 3b; CSS Position 4, "top layer").
//!
//! A top-layer element's box is a child of the initial containing block, as
//! in Blink, where it is a child of the `LayoutView` and its paint layer is
//! appended after the root's other layers. So none of its DOM ancestors'
//! containing blocks, clips, opacity, transforms, filters or overflow apply
//! to it. A `position` of `static` or `relative` computes to `absolute`, as
//! Blink's style adjuster makes it.
//!
//! Layout, paint and hit testing take the box tree from the document's tree.
//! For them, [`Engine::with_layout_view`] moves each rendered top-layer
//! element, with its owned scroll buttons, to the end of the root's
//! children, bottom to top, and moves it back afterwards, so that style,
//! selectors, the accessibility tree and every DOM query see the authored
//! tree. Paint and hit testing then put the root's top-layer children above
//! all its other children, whatever their `z-index`.
//!
//! Each move is journalled on the engine and undone in reverse, also when
//! the body panics, and each undo is checked against the links the node had
//! when it moved. With an empty top layer the window moves nothing.

use std::panic::{self, AssertUnwindSafe};

use div_dom::NodeId;
use div_style::{ComputedStyle, Display, Position};

use crate::{Engine, InvalidationClass, NativeDocument};

/// The top-layer rank that the fragment of `node`, a child of a fragment
/// of `parent`, stacks at under the root, bottom first. A top-layer box
/// has its own rank. So does a box under the root whose element is a
/// descendant of a top-layer element with a `z-index` of `auto` or not
/// negative: a fixed-position descendant, whose containing block is the
/// viewport but whose stacking context is that element's. It has the
/// element's rank, and comes after the element itself, as paint orders
/// them (`div_paint`'s `top_layer::descendant_stacking_key`). `None` for
/// any other fragment. Hit testing asks the fragment tree, not the
/// document's, since it also runs outside the window in which the
/// document's tree is lifted.
pub(crate) fn top_layer_stacking_rank(
    document: &NativeDocument,
    parent: NodeId,
    node: NodeId,
) -> Option<(usize, bool)> {
    let root = document.root();
    if node.is_none() || parent != root || document.top_layer().is_empty() {
        return None;
    }
    let rank = |element: NodeId| document.top_layer().iter().position(|e| *e == element);
    if let Some(rank) = rank(node) {
        return Some((rank, false));
    }
    if document.node(node).style.z_index.is_some_and(|z| z < 0) {
        return None;
    }
    let mut current = document.node(node).parent;
    while !current.is_none() && current != root {
        if let Some(rank) = rank(current) {
            return Some((rank, true));
        }
        current = document.node(current).parent;
    }
    None
}

/// The engine's journal of nodes moved for the layout view.
#[derive(Default)]
pub(crate) struct LayoutView {
    journal: Vec<MovedNode>,
    active: bool,
}

/// A node moved under the root, with the links it had just before it moved.
struct MovedNode {
    node: NodeId,
    parent: NodeId,
    prev_sibling: NodeId,
    next_sibling: NodeId,
}

impl Engine {
    /// The top layer changed, so its boxes follow: the document's copy of
    /// the top layer, which layout and paint read, is updated, and layout
    /// and paint are marked dirty. A top-layer box's containing block is the
    /// initial containing block, and the top layer paints after the
    /// document.
    ///
    /// The element's box leaves or joins its old parent's subtree, so the
    /// old ancestors' intrinsic sizes change as well as their layout. Div
    /// keeps intrinsic sizes only for the length of one layout pass
    /// (`div_layout::pass_cache`), so the engine-wide marks cover every box
    /// on the old parent chain and the root.
    pub(crate) fn note_top_layer_boxes(&mut self) {
        let nodes = self
            .top_layer
            .elements
            .iter()
            .filter_map(|element| self.resolve(*element).ok())
            .collect();
        self.document.set_top_layer(nodes);
        self.mark_dirty(InvalidationClass::Intrinsic);
        self.mark_dirty(InvalidationClass::Layout);
        self.mark_dirty(InvalidationClass::Paint);
    }

    /// Run `body` on the layout view of the tree: each rendered top-layer
    /// element moved under the root. The tree is back as authored when this
    /// returns, or before a panic in `body` continues to unwind.
    pub(crate) fn with_layout_view<T>(&mut self, body: impl FnOnce(&mut Self) -> T) -> T {
        debug_assert!(!self.layout_view.active, "the layout view does not nest");
        self.restore_top_layer();
        // The window is open from the first move to the last move back.
        self.layout_view.active = true;
        self.lift_top_layer();
        let this = &mut *self;
        let result = panic::catch_unwind(AssertUnwindSafe(move || body(this)));
        self.restore_top_layer();
        self.layout_view.active = false;
        result.unwrap_or_else(|payload| panic::resume_unwind(payload))
    }

    /// No accessibility rebuild, event dispatch or observer delivery runs
    /// while the window is open: each must see the authored tree.
    pub(crate) fn debug_assert_outside_layout_view(&self, what: &str) {
        debug_assert!(
            !self.layout_view.active,
            "{what} while the top layer is lifted"
        );
    }

    /// Outside the window, the tree is as authored.
    pub(crate) fn debug_assert_authored_tree(&self) {
        debug_assert!(
            self.layout_view.active || self.layout_view.journal.is_empty(),
            "the top layer was left lifted outside the layout view"
        );
    }

    /// Move each rendered top-layer element, bottom to top, to the end of
    /// the root's children, followed by its owned scroll buttons, which
    /// `relocate_owned_scroll_buttons` keeps right after it. An element that
    /// is not connected, or that has no box because it or an ancestor is
    /// `display: none`, stays where it is: it renders nothing either way.
    fn lift_top_layer(&mut self) {
        debug_assert!(self.layout_view.journal.is_empty());
        for element in self.document.top_layer().to_vec() {
            if !self.top_layer_element_renders(element) {
                continue;
            }
            let buttons = self.owned_buttons(element);
            self.move_to_root(element);
            for button in buttons {
                if !self.document.node(button).parent.is_none() {
                    self.move_to_root(button);
                }
            }
        }
    }

    fn move_to_root(&mut self, node: NodeId) {
        let data = self.document.node(node);
        let moved = MovedNode {
            node,
            parent: data.parent,
            prev_sibling: data.prev_sibling,
            next_sibling: data.next_sibling,
        };
        self.document.detach(node);
        let root = self.document.root();
        self.document.append_child(root, node);
        self.layout_view.journal.push(moved);
    }

    /// Undo every move in exactly the reverse order, so each node goes back
    /// into the tree it left, and check its links and its neighbours' links
    /// against those it had when it moved.
    fn restore_top_layer(&mut self) {
        let journal = std::mem::take(&mut self.layout_view.journal);
        for moved in journal.iter().rev() {
            self.document.detach(moved.node);
            if moved.next_sibling.is_none() {
                self.document.append_child(moved.parent, moved.node);
            } else {
                self.document.insert_before(moved.next_sibling, moved.node);
            }
            if cfg!(debug_assertions) {
                self.assert_restored(moved);
            }
        }
    }

    fn assert_restored(&self, moved: &MovedNode) {
        let data = self.document.node(moved.node);
        assert_eq!(
            (data.parent, data.prev_sibling, data.next_sibling),
            (moved.parent, moved.prev_sibling, moved.next_sibling),
            "a top-layer move was not undone exactly"
        );
        let parent = self.document.node(moved.parent);
        if moved.prev_sibling.is_none() {
            assert_eq!(parent.first_child, moved.node);
        } else {
            assert_eq!(
                self.document.node(moved.prev_sibling).next_sibling,
                moved.node
            );
        }
        if moved.next_sibling.is_none() {
            assert_eq!(parent.last_child, moved.node);
        } else {
            assert_eq!(
                self.document.node(moved.next_sibling).prev_sibling,
                moved.node
            );
        }
    }

    /// The node whose box contains `node`'s box, read outside the window:
    /// the root for a rendered top-layer element, else its DOM parent.
    /// Geometry and scrolling that walk up from a box use this, so that they
    /// do not pass through a top-layer element's authored ancestors.
    pub(crate) fn box_parent(&self, node: NodeId) -> NodeId {
        if self.is_lifted_top_layer_element(node) {
            self.document.root()
        } else {
            self.document.node(node).parent
        }
    }

    /// Where scrollIntoView bubbles from a rendered top-layer element: its
    /// containing block, the initial containing block, or nowhere when it is
    /// fixed to the viewport. `None` for any other node.
    pub(crate) fn top_layer_reveal_parent(&self, node: NodeId) -> Option<Option<NodeId>> {
        self.is_lifted_top_layer_element(node).then(|| {
            (self.document.node(node).style.position != Position::Fixed)
                .then(|| self.document.root())
        })
    }

    fn is_lifted_top_layer_element(&self, node: NodeId) -> bool {
        node != self.document.root()
            && self.document.top_layer().contains(&node)
            && self.top_layer_element_renders(node)
    }

    /// Whether `node` is connected and neither it nor an ancestor is
    /// `display: none`.
    fn top_layer_element_renders(&self, node: NodeId) -> bool {
        let root = self.document.root();
        let mut current = node;
        loop {
            if current == root {
                return true;
            }
            let data = self.document.node(current);
            if data.parent.is_none() || data.style.display == Display::None {
                return false;
            }
            current = data.parent;
        }
    }

    /// Blink's `StyleAdjuster` for an element in the top layer: a
    /// `position` of `static` or `relative` computes to `absolute`. The
    /// element is restyled whenever it enters or leaves the top layer,
    /// since `:modal` follows the top layer.
    pub(crate) fn adjust_top_layer_style(&self, node: NodeId, style: &mut ComputedStyle) {
        if !matches!(style.position, Position::Static | Position::Relative)
            || !self.document.top_layer().contains(&node)
        {
            return;
        }
        style.update_derived(|style| style.position = Position::Absolute);
    }
}

#[cfg(test)]
mod tests {
    use std::panic::{self, AssertUnwindSafe};

    use div_dom::{ElementTag, NodeId, ScrollButtonDirection};
    use div_geometry::ViewportMetrics;

    use crate::{Engine, NodeHandle};

    fn engine() -> Engine {
        Engine::new(ViewportMetrics::from_logical_size(200.0, 200.0, 1.0).unwrap()).unwrap()
    }

    fn element(engine: &mut Engine, parent: NodeHandle, name: Option<&str>) -> NodeHandle {
        let node = match name {
            Some(name) => engine
                .create_native_element_named(ElementTag::Div, name)
                .unwrap(),
            None => engine.create_native_element(ElementTag::Div).unwrap(),
        };
        engine.append_child(parent, node).unwrap();
        node
    }

    /// The document's copy of the top layer is the engine's, element for
    /// element: `note_top_layer_change` is its only writer.
    fn assert_synchronized(engine: &Engine) {
        let engine_ids: Vec<NodeId> = engine
            .top_layer()
            .iter()
            .map(|handle| engine.resolve(*handle).unwrap())
            .collect();
        assert_eq!(engine.document.top_layer(), engine_ids.as_slice());
    }

    #[test]
    fn the_document_top_layer_follows_every_engine_change() {
        let mut engine = engine();
        let root = engine.root();
        let wrapper = element(&mut engine, root, None);
        let first = element(&mut engine, wrapper, Some("dialog"));
        let second = element(&mut engine, wrapper, Some("dialog"));
        assert_synchronized(&engine);

        engine.show_dialog(first).unwrap();
        assert!(engine.top_layer().is_empty());
        assert_synchronized(&engine);

        engine.show_modal(second).unwrap();
        assert_eq!(engine.top_layer(), &[second]);
        assert_synchronized(&engine);

        engine.close_dialog(first, None).unwrap();
        engine.show_modal(first).unwrap();
        assert_eq!(engine.top_layer(), &[second, first]);
        assert_synchronized(&engine);

        engine.close_dialog(second, None).unwrap();
        assert_eq!(engine.top_layer(), &[first]);
        assert_synchronized(&engine);

        // Removing an ancestor of a modal dialog takes it out.
        engine.show_modal(second).unwrap();
        engine.remove(wrapper).unwrap();
        assert!(engine.top_layer().is_empty());
        assert_synchronized(&engine);

        // So does moving it.
        let other = element(&mut engine, root, None);
        let moved = element(&mut engine, other, Some("dialog"));
        engine.show_modal(moved).unwrap();
        assert_synchronized(&engine);
        engine.append_or_move_child(root, moved).unwrap();
        assert!(engine.top_layer().is_empty());
        assert_synchronized(&engine);
    }

    /// Each node's parent and sibling links, and its first and last child.
    fn links(engine: &Engine, nodes: &[NodeHandle]) -> Vec<[NodeId; 5]> {
        nodes
            .iter()
            .map(|handle| {
                let data = engine.document.node(engine.resolve(*handle).unwrap());
                [
                    data.parent,
                    data.prev_sibling,
                    data.next_sibling,
                    data.first_child,
                    data.last_child,
                ]
            })
            .collect()
    }

    /// The root's children, and three modal dialogs in it: two siblings with
    /// an element between them, the second with a scroll button, and one
    /// nested in the first.
    struct Fixture {
        engine: Engine,
        nodes: Vec<NodeHandle>,
        dialogs: [NodeHandle; 3],
        button: NodeHandle,
    }

    fn fixture() -> Fixture {
        let mut engine = engine();
        let root = engine.root();
        let before = element(&mut engine, root, None);
        let wrapper = element(&mut engine, root, None);
        let first = element(&mut engine, wrapper, Some("dialog"));
        let between = element(&mut engine, wrapper, None);
        let second = element(&mut engine, wrapper, Some("dialog"));
        let after = element(&mut engine, wrapper, None);
        let nested = element(&mut engine, first, Some("dialog"));
        let last = element(&mut engine, root, None);
        for dialog in [first, second, nested] {
            engine.show_modal(dialog).unwrap();
        }
        engine.update().unwrap();
        let button = engine
            .create_scroll_button(second, ScrollButtonDirection::Down)
            .unwrap();
        engine.update().unwrap();
        let nodes = vec![
            root, before, wrapper, first, between, second, button, after, nested, last,
        ];
        Fixture {
            engine,
            nodes,
            dialogs: [first, second, nested],
            button,
        }
    }

    #[test]
    fn the_layout_view_lifts_the_top_layer_and_restores_every_link() {
        let Fixture {
            mut engine,
            nodes,
            dialogs: [first, second, nested],
            button,
        } = fixture();
        let authored = links(&engine, &nodes);
        assert_eq!(
            engine
                .document
                .node(engine.resolve(button).unwrap())
                .prev_sibling,
            engine.resolve(second).unwrap(),
            "the scroll button follows its origin"
        );
        let lifted = engine.with_layout_view(|engine| {
            let root = engine.document.root();
            let children: Vec<NodeId> = engine.document.children(root).collect();
            (children, engine.layout_view.journal.len())
        });
        let expected: Vec<NodeId> = [first, second, button, nested]
            .iter()
            .map(|handle| engine.resolve(*handle).unwrap())
            .collect();
        assert_eq!(lifted.0[lifted.0.len() - 4..], expected[..]);
        assert_eq!(lifted.1, 4);
        assert_eq!(links(&engine, &nodes), authored);
        assert!(engine.layout_view.journal.is_empty());
    }

    #[test]
    fn the_layout_view_restores_the_tree_when_its_body_panics() {
        let Fixture {
            mut engine, nodes, ..
        } = fixture();
        let authored = links(&engine, &nodes);
        let unwound = panic::catch_unwind(AssertUnwindSafe(|| {
            engine.with_layout_view(|_| panic!("a panic inside the layout view"))
        }));
        assert!(unwound.is_err());
        assert!(engine.layout_view.journal.is_empty());
        assert!(!engine.layout_view.active);
        assert_eq!(links(&engine, &nodes), authored);
        // The next render lifts and restores again.
        engine.mark_dirty(div_style::InvalidationClass::Layout);
        engine.update().unwrap();
        assert_eq!(links(&engine, &nodes), authored);
    }

    #[test]
    fn the_layout_view_moves_nothing_for_an_empty_top_layer() {
        let mut engine = engine();
        let root = engine.root();
        let dialog = element(&mut engine, root, Some("dialog"));
        engine.show_dialog(dialog).unwrap();
        engine.update().unwrap();
        let moved = engine.with_layout_view(|engine| engine.layout_view.journal.len());
        assert_eq!(moved, 0);
    }
}
