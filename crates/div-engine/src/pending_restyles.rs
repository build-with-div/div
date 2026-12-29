//! The restyles that wait for the next update.

use std::collections::HashSet;

use div_dom::NodeId;

use crate::rule_cascade::RestyleScope;

/// Nodes with what their change restyles, in the order of the changes. A page
/// can change for days without an update, as in a minimized window, so the
/// same restyle noted again is dropped from time to time.
#[derive(Default)]
pub(crate) struct PendingRestyles {
    entries: Vec<(NodeId, RestyleScope)>,
    /// The length at which repeated entries are dropped: twice what the last
    /// time left, so that many different ones cost no more each.
    tidy_at: usize,
}

impl PendingRestyles {
    pub(crate) fn push(&mut self, entry: (NodeId, RestyleScope)) {
        self.entries.push(entry);
        if self.entries.len() > self.tidy_at {
            let mut known = HashSet::new();
            self.entries.retain(|entry| known.insert(*entry));
            self.tidy_at = 2 * self.entries.len() + 64;
        }
    }

    pub(crate) fn extend(&mut self, entries: impl IntoIterator<Item = (NodeId, RestyleScope)>) {
        for entry in entries {
            self.push(entry);
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn take(&mut self) -> Vec<(NodeId, RestyleScope)> {
        std::mem::take(self).entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_dom::{Document, ElementTag};

    #[test]
    fn repeated_restyles_are_dropped_and_seldom_looked_for() {
        let mut document = Document::new();
        let nodes: Vec<_> = (0..10_001)
            .map(|_| document.create_node(ElementTag::Div))
            .collect();
        let (one, many) = nodes.split_last().unwrap();
        let element = |node: &NodeId| (*node, RestyleScope::Element);
        let mut pending = PendingRestyles::default();
        // Many elements that change once, then one that changes for long.
        pending.extend(many.iter().map(element));
        pending.extend([element(&many[3]), (many[3], RestyleScope::Subtree)]);
        let mut tidied = 0;
        for _ in 0..100_000 {
            let before = pending.len();
            pending.push(element(one));
            tidied += usize::from(pending.len() <= before);
        }
        assert!(pending.len() <= 2 * 10_002 + 64);
        assert!((1..=10).contains(&tidied), "{tidied}");
        // Each is still there, at its first place.
        let mut left = pending.take();
        assert_eq!(pending.len(), 0);
        let mut known = HashSet::new();
        left.retain(|entry| known.insert(*entry));
        let mut expected: Vec<_> = many.iter().map(element).collect();
        expected.extend([(many[3], RestyleScope::Subtree), element(one)]);
        assert!(left == expected);
    }
}
