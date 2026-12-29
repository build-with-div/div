//! Keep the two trees in traversal order while finding replacements.
//! Relations and focus still need random access by stable node ID.

use accesskit::{Node, NodeId};
use std::collections::hash_map::{Entry, HashMap};

#[derive(Default)]
pub(crate) struct Nodes {
    entries: Vec<(NodeId, Node)>,
    indices: HashMap<NodeId, usize>,
}

impl Nodes {
    pub fn with_capacity(count: usize) -> Self {
        Self {
            entries: Vec::with_capacity(count),
            indices: HashMap::with_capacity(count),
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn insert(&mut self, id: NodeId, node: Node) {
        match self.indices.entry(id) {
            Entry::Vacant(slot) => {
                slot.insert(self.entries.len());
                self.entries.push((id, node));
            }
            Entry::Occupied(slot) => self.entries[*slot.get()].1 = node,
        }
    }

    pub fn extend(&mut self, nodes: impl IntoIterator<Item = (NodeId, Node)>) {
        for (id, node) in nodes {
            self.insert(id, node);
        }
    }

    pub fn contains_key(&self, id: &NodeId) -> bool {
        self.indices.contains_key(id)
    }

    pub fn get(&self, id: &NodeId) -> Option<&Node> {
        Some(&self.entries[*self.indices.get(id)?].1)
    }

    pub fn get_mut(&mut self, id: &NodeId) -> Option<&mut Node> {
        Some(&mut self.entries[*self.indices.get(id)?].1)
    }

    pub fn into_node(mut self, id: &NodeId) -> Option<Node> {
        Some(self.entries.swap_remove(*self.indices.get(id)?).1)
    }

    pub fn into_sorted(mut self) -> Vec<(NodeId, Node)> {
        self.entries.sort_unstable_by_key(|(id, _)| id.0);
        self.entries
    }

    pub fn replacements(&self, previous: Option<&Self>) -> Vec<(NodeId, Node)> {
        let mut changes = Vec::new();
        for (index, entry @ (id, node)) in self.entries.iter().enumerate() {
            if let Some(old) = previous {
                // Insertion, removal and reparenting can all change the
                // order. Only use the corresponding slot if its ID agrees.
                let before = match old.entries.get(index) {
                    Some((other, value)) if other == id => Some(value),
                    _ => old.get(id),
                };
                if before == Some(node) {
                    continue;
                }
            }
            changes.push(entry);
        }
        // IDs are unique. Sort references before copying the owned values
        // into the platform update, which must be in ascending ID order.
        changes.sort_unstable_by_key(|(id, _)| id.0);
        changes.into_iter().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use accesskit::Role;

    fn label(id: u64, value: &str) -> (NodeId, Node) {
        let mut node = Node::new(Role::Label);
        node.set_value(value);
        (NodeId(id), node)
    }

    #[test]
    fn update_matches_by_id_after_moves_removal_and_slot_reuse() {
        let mut first = Nodes::default();
        let run = 1 << 63;
        let slot = 1 << 32;
        first.extend([
            label(run, "line"),
            label(9, "nine"),
            label(slot, "field"),
            label(7, "removed"),
            label(3, "three"),
        ]);
        let mut next = Nodes::default();
        next.extend([
            label(3, "three"),
            label(9, "new nine"),
            label(slot + 1, "field"),
            label(run, "line"),
        ]);
        next.get_mut(&NodeId(run)).unwrap().set_value("new line");
        next.insert(NodeId(9), label(9, "final nine").1);

        let changed = vec![
            label(9, "final nine"),
            label(slot + 1, "field"),
            label(run, "new line"),
        ];
        assert_eq!(next.replacements(Some(&first)), changed);
        assert!(next.replacements(Some(&next)).is_empty());
        let mut all = vec![label(3, "three")];
        all.extend(changed);
        assert_eq!(next.replacements(None), all);
        assert_eq!(next.into_sorted(), all);
        assert_eq!(first.into_node(&NodeId(run)), Some(label(run, "line").1));
    }
}
