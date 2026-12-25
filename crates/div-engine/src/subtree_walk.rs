//! Stack-safe preorder traversal of engine descendants and their generated controls.

use crate::{Engine, NodeId};
use std::collections::HashSet;

impl Engine {
    pub(crate) fn collect_subtree(&self, node: NodeId, out: &mut Vec<NodeId>) {
        let mut pending = vec![node];
        let mut seen = HashSet::new();
        while let Some(node) = pending.pop() {
            if !seen.insert(node) {
                continue;
            }
            out.push(node);
            let start = pending.len();
            pending.extend(self.document.children(node));
            pending.extend(self.owned_buttons(node));
            pending[start..].reverse();
        }
    }
}
