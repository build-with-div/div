//! Styles in trees that aren't in the document yet.
//!
//! A component sets a dozen properties on an element and appends its
//! children before the element has a place. Nothing shows a style of such
//! a tree, so the edits of [`Engine::build`] only note the tree. The first
//! call that could read a style resolves all of it, once.

use crate::{Engine, EngineError, NodeId};
use std::collections::HashSet;

#[derive(Default)]
pub(crate) struct Unplaced {
    /// Whether the edit that runs may leave its restyle for later.
    building: bool,
    /// Nodes whose trees wait, in the order of the edits.
    nodes: Vec<NodeId>,
    known: HashSet<NodeId>,
}

impl Engine {
    /// Run an edit that reads no styles afterwards. The caller resolves what
    /// it left with [`Self::settle_unplaced`] before anything else.
    pub fn build<T>(&mut self, edit: impl FnOnce(&mut Self) -> T) -> T {
        self.unplaced.building = true;
        let result = edit(self);
        self.unplaced.building = false;
        result
    }

    /// Whether a tree outside the document waits for its styles.
    pub fn has_unplaced_styles(&self) -> bool {
        !self.unplaced.nodes.is_empty()
    }

    /// Resolve the styles that [`Self::build`] left.
    pub fn settle_unplaced(&mut self) -> Result<(), EngineError> {
        self.unplaced.building = false;
        if self.unplaced.nodes.is_empty() {
            return Ok(());
        }
        let Unplaced { nodes, .. } = std::mem::take(&mut self.unplaced);
        let mut tops = HashSet::new();
        for node in nodes {
            if self.node_slots.contains_key(&node) {
                let top = self.top_of(node);
                if tops.insert(top) {
                    self.publish_native_cascade(top)?;
                }
            }
        }
        Ok(())
    }

    /// Note a restyle of `node`, or of something its tree decides, for
    /// later. False if it can't wait.
    pub(crate) fn styles_wait(&mut self, node: NodeId) -> bool {
        if !self.unplaced.building
            || !self.scroll_buttons.bindings.is_empty()
            || !self.node_slots.contains_key(&node)
        {
            return false;
        }
        let top = self.top_of(node);
        if top == self.document.root() {
            return false;
        }
        if self.unplaced.known.insert(top) {
            self.unplaced.nodes.push(top);
        }
        true
    }

    /// Whether appending `child` to `parent` only joins trees outside the
    /// document.
    pub fn builds_a_tree(&self, parent: crate::NodeHandle, child: crate::NodeHandle) -> bool {
        let (Ok(parent), Ok(child)) = (self.resolve(parent), self.resolve(child)) else {
            return false;
        };
        self.document.node(child).parent.is_none() && self.top_of(parent) != self.document.root()
    }

    fn top_of(&self, node: NodeId) -> NodeId {
        let mut top = node;
        loop {
            let parent = self.document.node(top).parent;
            if parent.is_none() {
                return top;
            }
            top = parent;
        }
    }
}
