//! When a removed node's arena entry can be used again.
//!
//! The retained layout, hit-test entries and client geometry name nodes by
//! arena index until the next layout replaces them. An entry they may name is
//! therefore released only after that layout, so nothing retained ever takes
//! a new node for the removed one. A node created since the last layout is in
//! none of them, and its entry is released at once: the entries that wait are
//! never more than the nodes of one layout, however long a document goes
//! without another.

use crate::Engine;
use div_dom::NodeId;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(crate) struct RemovedNodes {
    /// Removed nodes the retained layout may still name.
    awaiting_layout: Vec<NodeId>,
    /// The scroll-marker groups of each origin. A group is a sibling of its
    /// origin, so the origin's subtree does not contain it.
    marker_groups: HashMap<NodeId, Vec<NodeId>>,
    /// The origin of each scroll-marker group.
    marker_origins: HashMap<NodeId, NodeId>,
}

impl RemovedNodes {
    /// How many entries it holds, for tests that look for leaks.
    pub(crate) fn retained(&self) -> usize {
        self.awaiting_layout.len() + self.marker_groups.len() + self.marker_origins.len()
    }

    /// Forget a removed node, as an origin and as a group.
    fn forget_marker_groups(&mut self, node: NodeId) {
        for group in self.marker_groups.remove(&node).into_iter().flatten() {
            self.marker_origins.remove(&group);
        }
        let Some(origin) = self.marker_origins.remove(&node) else {
            return;
        };
        if let Some(groups) = self.marker_groups.get_mut(&origin) {
            groups.retain(|group| *group != node);
            if groups.is_empty() {
                self.marker_groups.remove(&origin);
            }
        }
    }
}

impl Engine {
    /// Whether the retained layout may name `node`. Call it before the node
    /// loses its handle slot.
    pub(crate) fn may_be_laid_out(&self, node: NodeId) -> bool {
        self.latest_fragment.is_some()
            && self.node_slots.get(&node).is_none_or(|index| {
                self.slots[*index as usize].created_at_layout != self.stats.layouts
            })
    }

    /// Release a removed, detached node without children, now or once the
    /// retained layout is replaced.
    pub(crate) fn release_removed_node(&mut self, node: NodeId, laid_out: bool) {
        self.removed_nodes.forget_marker_groups(node);
        if laid_out {
            self.removed_nodes.awaiting_layout.push(node);
        } else {
            self.release_node(node);
        }
    }

    /// Release the nodes that only the replaced layout named.
    pub(crate) fn release_nodes_of_replaced_layout(&mut self) {
        let removed = std::mem::take(&mut self.removed_nodes.awaiting_layout);
        if removed.is_empty() {
            return;
        }
        for &node in &removed {
            self.generated.forget(node);
        }
        self.document.release_nodes_after_layout(&removed);
        if removed.len() >= self.node_slots.len().max(64) {
            self.rule_set.discard_previous_styles();
            self.trim_vacant_handles();
            self.hits.discard_spare();
        }
    }

    // Keep every live index stable. After replacing a large page the
    // free list holds everything needed to restore a vacant slot. Reclaim
    // the tail when it accounts for at least half the allocated table.
    fn trim_vacant_handles(&mut self) {
        if self.slots.len() < 1024 || self.free_slots.len() < self.node_slots.len() {
            return;
        }
        let used = self
            .slots
            .iter()
            .rposition(|s| s.node.is_some())
            .map_or(0, |i| i + 1);
        if used <= self.slots.len() / 2 {
            self.slots.truncate(used);
            self.slots.shrink_to_fit();
        }
        if self.node_slots.capacity() > self.node_slots.len().saturating_mul(4).max(1024) {
            self.node_slots
                .shrink_to(self.node_slots.len().saturating_mul(2).max(64));
        }
    }

    fn release_node(&mut self, node: NodeId) {
        self.generated.forget(node);
        let released = self.document.release_detached_node(node);
        debug_assert!(released, "a removed node is detached and has no children");
    }

    pub(crate) fn note_marker_group(&mut self, origin: NodeId, group: NodeId) {
        self.removed_nodes
            .marker_groups
            .entry(origin)
            .or_default()
            .push(group);
        self.removed_nodes.marker_origins.insert(group, origin);
    }

    /// Add the scroll-marker groups that go away with `removed` nodes.
    pub(crate) fn collect_marker_groups(&self, removed: &mut Vec<NodeId>) {
        if self.removed_nodes.marker_groups.is_empty() {
            return;
        }
        let mut index = 0;
        let mut known: HashSet<NodeId> = removed.iter().copied().collect();
        while index < removed.len() {
            let groups = self.removed_nodes.marker_groups.get(&removed[index]);
            for group in groups.into_iter().flatten() {
                let mut subtree = Vec::new();
                self.collect_subtree(*group, &mut subtree);
                for node in subtree {
                    if known.insert(node) {
                        removed.push(node);
                    }
                }
            }
            index += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EngineError, NodeHandle, ViewportMetrics};
    use div_dom::{ElementTag, PseudoElementKind};
    use div_style::{parse_literal, StyleProperty};

    fn engine() -> Engine {
        Engine::new(ViewportMetrics::from_logical_size(200.0, 200.0, 1.0).unwrap()).unwrap()
    }

    fn sized(engine: &mut Engine, width: u32) -> NodeHandle {
        let node = engine.create_element(ElementTag::Div).unwrap();
        for (property, value) in [
            (StyleProperty::Display, "block"),
            (StyleProperty::Width, &format!("{width}px")),
            (StyleProperty::Height, "10px"),
        ] {
            let value = parse_literal(property, value).unwrap();
            engine.set_property(node, property, value).unwrap();
        }
        node
    }

    #[test]
    fn a_laid_out_node_keeps_its_entry_until_the_layout_is_replaced() {
        let mut engine = engine();
        let root = engine.root();
        let old = sized(&mut engine, 50);
        engine.append_child(root, old).unwrap();
        engine.update().unwrap();
        let old_node = engine.resolve(old).unwrap();
        engine.remove(old).unwrap();
        assert!(matches!(engine.resolve(old), Err(EngineError::StaleHandle)));
        assert_eq!(engine.document.reusable_node_count(), 0);

        // The replacement is a different node from the one the retained
        // layout still names, so it has no geometry before its own layout.
        let new = sized(&mut engine, 70);
        engine.append_child(root, new).unwrap();
        let new_node = engine.resolve(new).unwrap();
        assert_ne!(new_node, old_node);
        assert!(engine.hit_map().rects.contains_key(&old_node));
        assert!(engine.node_bounds(new_node).is_none());

        engine.update().unwrap();
        assert_eq!(engine.document.reusable_node_count(), 1);
        assert!(!engine.hit_map().rects.contains_key(&old_node));
        assert_eq!(engine.bounds(new).unwrap().unwrap().width, 70.0);
        let reused = sized(&mut engine, 90);
        assert_eq!(engine.resolve(reused).unwrap(), old_node);
    }

    #[test]
    fn a_node_created_since_the_last_layout_is_released_at_once() {
        let mut engine = engine();
        let root = engine.root();
        engine.update().unwrap();
        let before = engine.document.node_count();
        for _ in 0..100 {
            let node = sized(&mut engine, 50);
            engine.append_child(root, node).unwrap();
            engine.remove(node).unwrap();
        }
        assert_eq!(engine.document.node_count(), before + 1);
        assert!(engine.removed_nodes.awaiting_layout.is_empty());
    }

    #[test]
    fn a_marker_group_goes_away_with_its_origin() {
        let mut engine = engine();
        let root = engine.root();
        let origin = sized(&mut engine, 50);
        let after = sized(&mut engine, 60);
        engine.append_child(root, origin).unwrap();
        engine.append_child(root, after).unwrap();
        let group = engine
            .insert_renderer_pseudo(origin, PseudoElementKind::ScrollMarkerGroup)
            .unwrap();
        assert_eq!(engine.children(root).unwrap(), [origin, group, after]);
        engine.remove(origin).unwrap();
        assert!(matches!(
            engine.resolve(group),
            Err(EngineError::StaleHandle)
        ));
        assert_eq!(engine.children(root).unwrap(), [after]);
        assert!(engine.removed_nodes.marker_groups.is_empty());
        assert!(engine.removed_nodes.marker_origins.is_empty());
        assert_eq!(engine.document.reusable_node_count(), 2);
    }

    #[test]
    fn a_marker_group_can_be_removed_alone() {
        let mut engine = engine();
        let root = engine.root();
        let origin = sized(&mut engine, 50);
        engine.append_child(root, origin).unwrap();
        let group = engine
            .insert_renderer_pseudo(origin, PseudoElementKind::ScrollMarkerGroup)
            .unwrap();
        engine.remove(group).unwrap();
        assert!(engine.removed_nodes.marker_groups.is_empty());
        assert!(engine.removed_nodes.marker_origins.is_empty());
        engine.remove(origin).unwrap();
        assert_eq!(engine.document.reusable_node_count(), 2);
    }

    #[test]
    fn removing_other_nodes_keeps_the_marker_groups_of_the_rest() {
        let mut engine = engine();
        let root = engine.root();
        let mut origins = Vec::new();
        for _ in 0..3 {
            let origin = sized(&mut engine, 50);
            engine.append_child(root, origin).unwrap();
            let groups = [(); 2].map(|()| {
                engine
                    .insert_renderer_pseudo(origin, PseudoElementKind::ScrollMarkerGroup)
                    .unwrap()
            });
            origins.push((origin, groups));
        }
        let plain = sized(&mut engine, 60);
        engine.append_child(root, plain).unwrap();
        let counts = |engine: &Engine| {
            let nodes = &engine.removed_nodes;
            (nodes.marker_groups.len(), nodes.marker_origins.len())
        };
        engine.remove(plain).unwrap();
        assert_eq!(counts(&engine), (3, 6));
        engine.remove(origins[0].1[0]).unwrap();
        assert_eq!(counts(&engine), (3, 5));
        assert!(engine.resolve(origins[0].1[1]).is_ok());
        engine.remove(origins[0].0).unwrap();
        assert_eq!(counts(&engine), (2, 4));
        assert!(engine.resolve(origins[0].1[1]).is_err());
        engine.remove(origins[1].0).unwrap();
        engine.remove(origins[2].0).unwrap();
        assert_eq!(counts(&engine), (0, 0));
        assert_eq!(engine.children(root).unwrap(), []);
    }
}

#[cfg(test)]
mod compact_handle_tests {
    use super::Engine;
    use crate::{EngineError, ViewportMetrics};
    use div_dom::ElementTag;

    #[test]
    fn sparse_reuse_keeps_each_generation_through_page_replacements() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(300., 200., 1.).unwrap()).unwrap();
        let root = engine.root();
        let keep = engine.create_native_element(ElementTag::Span).unwrap();
        engine.append_child(root, keep).unwrap();
        let mut old = Vec::new();
        for _ in 0..3 {
            let list = engine.create_native_element(ElementTag::Div).unwrap();
            engine.append_child(root, list).unwrap();
            let mut current = vec![list];
            for _ in 0..1024 {
                let h = engine.create_native_element(ElementTag::Div).unwrap();
                engine.append_child(list, h).unwrap();
                current.push(h);
            }
            // Give two entries extra reuses before retiring the list.
            for at in [1, 71] {
                let gone = current[at];
                old.push(gone);
                engine.remove(gone).unwrap();
                let h = engine.create_native_element(ElementTag::Span).unwrap();
                assert_eq!(h.index, gone.index);
                assert_ne!(h.generation, gone.generation);
                engine.append_child(list, h).unwrap();
                current[at] = h;
            }
            engine.scene().unwrap();
            assert_eq!(engine.object_counts().handle_slots, 1027);
            for &h in &old {
                assert!(matches!(engine.resolve(h), Err(EngineError::StaleHandle)));
            }
            engine.remove(list).unwrap();
            engine.scene().unwrap();
            old.extend(current);
            assert!(engine.resolve(keep).is_ok());
            assert_eq!(engine.slots.len(), 2);
            let counts = engine.object_counts();
            assert_eq!(counts.handle_slots, 1027);
            assert_eq!(counts.vacant_handle_slots, 1025);
            for &h in &old {
                assert!(matches!(engine.resolve(h), Err(EngineError::StaleHandle)));
            }
        }
    }
}
