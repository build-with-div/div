//! The authored tree as DOM nodes: elements and text, walked by sibling and
//! edited with the DOM Standard's validity checks.
//!
//! Generated pseudo-element nodes and scroll buttons live in the same arena
//! tree but are not nodes of the authored tree, so every walk skips them.

use super::*;
use div_dom::NodeData;

impl Engine {
    /// The handle of `node`, unless it is a generated node or a scroll button.
    pub(crate) fn authored_handle(&self, node: NodeId) -> Option<NodeHandle> {
        if self.document.node(node).pseudo_kind.is_some() {
            return None;
        }
        let handle = self.handle_for_slot(*self.node_slots.get(&node)?);
        (!self.scroll_buttons.bindings.contains_key(&handle)).then_some(handle)
    }

    /// The first authored node at or after `node`, following `link`.
    fn authored_from(&self, mut node: NodeId, link: fn(&NodeData) -> NodeId) -> Option<NodeHandle> {
        while !node.is_none() {
            if let Some(handle) = self.authored_handle(node) {
                return Some(handle);
            }
            node = link(self.document.node(node));
        }
        None
    }

    /// A sibling of an authored node. A generated node has none.
    fn authored_sibling(
        &self,
        handle: NodeHandle,
        link: fn(&NodeData) -> NodeId,
    ) -> Result<Option<NodeHandle>, EngineError> {
        let node = self.resolve(handle)?;
        if self.authored_handle(node).is_none() {
            return Ok(None);
        }
        Ok(self.authored_from(link(self.document.node(node)), link))
    }

    /// The node's first child, element or text (DOM `Node.firstChild`).
    pub fn first_child(&self, handle: NodeHandle) -> Result<Option<NodeHandle>, EngineError> {
        let node = self.document.node(self.resolve(handle)?);
        Ok(self.authored_from(node.first_child, |node| node.next_sibling))
    }

    /// The node's last child, element or text (DOM `Node.lastChild`).
    pub fn last_child(&self, handle: NodeHandle) -> Result<Option<NodeHandle>, EngineError> {
        let node = self.document.node(self.resolve(handle)?);
        Ok(self.authored_from(node.last_child, |node| node.prev_sibling))
    }

    /// The node after this one, element or text (DOM `Node.nextSibling`).
    /// It follows one link; it does not list the parent's children.
    pub fn next_sibling(&self, handle: NodeHandle) -> Result<Option<NodeHandle>, EngineError> {
        self.authored_sibling(handle, |node| node.next_sibling)
    }

    /// The node before this one, element or text (DOM `Node.previousSibling`).
    /// It follows one link; it does not list the parent's children.
    pub fn previous_sibling(&self, handle: NodeHandle) -> Result<Option<NodeHandle>, EngineError> {
        self.authored_sibling(handle, |node| node.prev_sibling)
    }

    /// The node's children in order, elements and text (DOM
    /// `Node.childNodes`), without generated nodes.
    pub fn child_nodes(&self, handle: NodeHandle) -> Result<Vec<NodeHandle>, EngineError> {
        let node = self.resolve(handle)?;
        Ok(self
            .document
            .children(node)
            .filter_map(|child| self.authored_handle(child))
            .collect())
    }

    /// Only an element can have children (DOM pre-insertion validity,
    /// step 1).
    fn validate_parent_kind(&self, parent: NodeHandle) -> Result<(), EngineError> {
        if self.document.node(self.resolve(parent)?).tag == ElementTag::Text {
            return Err(EngineError::Hierarchy("a text node cannot have children"));
        }
        Ok(())
    }

    /// The viewport stands for the document, which already has its one
    /// element and takes no text (DOM pre-insertion validity, steps 5 and 6).
    fn validate_not_document(&self, parent: NodeHandle) -> Result<(), EngineError> {
        if self.resolve(parent)? == self.document.root() {
            return Err(EngineError::Hierarchy(
                "the document takes no text and no second element",
            ));
        }
        Ok(())
    }

    /// The DOM Standard's pre-insertion validity: whether `node` can go into
    /// `parent` before its child `before`, or last. `replace` has the same
    /// checks, with the replaced child as `before`. Nothing changes.
    ///
    /// [`EngineError::Hierarchy`] and [`EngineError::Cycle`] are the DOM's
    /// `HierarchyRequestError`, [`EngineError::InvalidSibling`] is its
    /// `NotFoundError`, and they come in the standard's order.
    pub fn validate_node_insertion(
        &self,
        parent: NodeHandle,
        node: NodeHandle,
        before: Option<NodeHandle>,
    ) -> Result<(), EngineError> {
        self.validate_parent_kind(parent)?;
        match before {
            Some(before) => self.validate_insert_before(parent, node, before)?,
            None => self.validate_append_or_move_child(parent, node)?,
        }
        self.validate_not_document(parent)
    }

    /// Replace `child`, a child of `parent`, with `node` (DOM "replace").
    /// `child` stays usable as a detached tree. Replacing a node with itself
    /// removes and inserts it, as the standard's steps do.
    pub fn replace_child(
        &mut self,
        parent: NodeHandle,
        node: NodeHandle,
        child: NodeHandle,
    ) -> Result<(), EngineError> {
        self.validate_node_insertion(parent, node, Some(child))?;
        if node == child {
            return self.insert_before(parent, node, node);
        }
        let mut before = self.next_sibling(child)?;
        if before == Some(node) {
            before = self.next_sibling(node)?;
        }
        self.detach(child)?;
        match before {
            Some(before) => self.insert_before(parent, node, before),
            None => self.append_or_move_child(parent, node),
        }
    }

    /// Move `node` before `parent`'s child `before`, or last, and keep its
    /// state (DOM `ParentNode.moveBefore`): focus, scroll offsets, running
    /// animations and an open modal dialog stay as they are, where
    /// [`Self::insert_before`] removes the node and inserts it again.
    ///
    /// The checks are the standard's pre-move validity, in its order. Both
    /// operands must be in the same tree: a detached node cannot be moved
    /// into the document, or the reverse ([`EngineError::Hierarchy`]).
    pub fn move_before(
        &mut self,
        parent: NodeHandle,
        node: NodeHandle,
        before: Option<NodeHandle>,
    ) -> Result<(), EngineError> {
        self.validate_parent_kind(parent)?;
        self.validate_owned_scroll_button_move(node)?;
        if self.tree_root(parent)? != self.tree_root(node)? {
            return Err(EngineError::Hierarchy(
                "a node moves only within its own tree",
            ));
        }
        self.validate_node_insertion(parent, node, before)?;
        let parent_node = self.resolve(parent)?;
        let moved = self.resolve(node)?;
        let next = self.next_sibling(node)?;
        let before = if before == Some(node) { next } else { before };
        if self.document.node(moved).parent == parent_node && before == next {
            self.move_selection_for_removal(moved);
            self.move_selection_for_insertion(moved);
            return Ok(());
        }
        let before = before.map_or(Ok(NodeId::NONE), |before| self.resolve(before))?;
        self.place_child(parent_node, moved, before, true)
    }

    /// Put nodes in their places in `parent`: each `(node, before)` in turn,
    /// as [`Self::move_before`] does for a child of `parent` and
    /// [`Self::insert_before`] for another node. Styles are computed once,
    /// after the last. At the first place that is refused it stops.
    pub fn place_children(
        &mut self,
        parent: NodeHandle,
        places: &[(NodeHandle, Option<NodeHandle>)],
    ) -> Result<(), EngineError> {
        self.edit_children(|engine| {
            for &(node, before) in places {
                if engine.parent(node)? == Some(parent) {
                    engine.move_before(parent, node, before)?;
                    continue;
                }
                engine.validate_node_insertion(parent, node, before)?;
                match before {
                    Some(before) => engine.insert_before(parent, node, before)?,
                    None => engine.append_or_move_child(parent, node)?,
                }
            }
            Ok(())
        })
    }

    /// Remove and destroy several nodes as [`Self::remove`] does, and
    /// compute styles once, after the last. A node that went with an earlier
    /// one, as its descendant, is skipped.
    pub fn remove_nodes(&mut self, nodes: &[NodeHandle]) -> Result<(), EngineError> {
        for node in nodes {
            self.resolve(*node)?;
        }
        self.edit_children(|engine| {
            for node in nodes {
                if engine.resolve(*node).is_ok() {
                    engine.remove(*node)?;
                }
            }
            Ok(())
        })
    }

    /// Forget the scroll offsets of a tree that leaves its place. Chromium
    /// 147 reads zero for them from then on, and sends no `scroll` event for
    /// the change (`tests/fidelity/fixtures/dom-nodes-v1`).
    pub(crate) fn reset_subtree_scroll(&mut self, root: NodeId) {
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            pending.extend(self.document.children(node));
            let Some(&index) = self.node_slots.get(&node) else {
                continue;
            };
            let handle = self.handle_for_slot(index);
            self.scroll_animations
                .retain(|_, animation| animation.target != handle);
            self.scroll_buttons.pending_end_axes.remove(&handle);
            self.scroll_buttons.snap_targets.remove(&handle);
            let data = self.document.node_mut(node);
            data.scroll_left = 0.0;
            data.scroll_top = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> (Engine, NodeHandle) {
        let viewport = ViewportMetrics::from_logical_size(320., 200., 1.).unwrap();
        let mut engine = Engine::new(viewport).unwrap();
        let parent = engine.create_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), parent).unwrap();
        (engine, parent)
    }

    /// A scroller's buttons are its siblings in the arena tree, and never
    /// its siblings as nodes.
    #[test]
    fn walks_skip_scroll_buttons() {
        let (mut engine, parent) = engine();
        let text = engine.create_text("text").unwrap();
        let scroller = engine.create_element(ElementTag::Div).unwrap();
        for child in [scroller, text] {
            engine.append_child(parent, child).unwrap();
        }
        let button = engine
            .create_scroll_button(scroller, ScrollButtonDirection::Down)
            .unwrap();
        let arena = engine.document.node(engine.resolve(scroller).unwrap());
        assert_eq!(arena.next_sibling, engine.resolve(button).unwrap());
        assert_eq!(engine.child_nodes(parent).unwrap(), [scroller, text]);
        assert_eq!(engine.next_sibling(scroller).unwrap(), Some(text));
        assert_eq!(engine.previous_sibling(text).unwrap(), Some(scroller));
        assert_eq!(engine.next_sibling(button).unwrap(), None);
        // The scroller goes last, before its own button.
        engine.move_before(parent, scroller, None).unwrap();
        assert_eq!(engine.child_nodes(parent).unwrap(), [text, scroller]);
        assert_eq!(engine.last_child(parent).unwrap(), Some(scroller));
        assert_eq!(engine.next_sibling(scroller).unwrap(), None);
    }

    /// The first check of the pre-insertion validity, before the reference
    /// node's: `HierarchyRequestError` in the capture's `insert_errors` and
    /// `replace_errors`.
    #[test]
    fn text_takes_no_children() {
        let (mut engine, parent) = engine();
        let text = engine.create_text("text").unwrap();
        let child = engine.create_text("child").unwrap();
        engine.append_child(parent, text).unwrap();
        for before in [None, Some(parent)] {
            assert!(matches!(
                engine.validate_node_insertion(text, child, before),
                Err(EngineError::Hierarchy(_))
            ));
            assert!(matches!(
                engine.move_before(text, child, before),
                Err(EngineError::Hierarchy(_))
            ));
        }
        assert_eq!(engine.first_child(text).unwrap(), None);
    }

    /// A move to the node's own place leaves layout clean.
    #[test]
    fn a_move_in_place_changes_nothing() {
        let (mut engine, parent) = engine();
        let [first, last] = [(); 2].map(|()| engine.create_element(ElementTag::Div).unwrap());
        for child in [first, last] {
            engine.append_child(parent, child).unwrap();
        }
        engine.update().unwrap();
        for (node, before) in [(first, Some(first)), (first, Some(last)), (last, None)] {
            engine.move_before(parent, node, before).unwrap();
            assert!(!engine.dirty.layout);
        }
        engine.move_before(parent, first, None).unwrap();
        assert!(engine.dirty.layout);
        assert_eq!(engine.child_nodes(parent).unwrap(), [last, first]);
    }
}
