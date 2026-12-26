//! The event listeners of a document, found by node and by registration id.
//! Looking up and removing one scales with the listeners of its node, not
//! with the total number of listeners in the document.

use crate::document::RegisteredListener;
use crate::Error;
use div_engine::NodeHandle;
use std::collections::HashMap;

/// The listeners of one node, in registration order for each event type. A
/// node has few types, so they are searched.
type ByType = Vec<(String, Vec<RegisteredListener>)>;

#[derive(Default)]
pub(crate) struct ListenerStore {
    nodes: HashMap<NodeHandle, ByType>,
    /// The node each registration belongs to.
    ids: HashMap<u64, NodeHandle>,
}

fn allocation_error<E>(_: E) -> Error {
    crate::document::listener_allocation_error()
}

impl ListenerStore {
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn len(&self) -> usize {
        self.ids.len()
    }

    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.ids.is_empty() && self.nodes.is_empty()
    }

    /// The listeners of `node` for one event type, in registration order.
    pub(crate) fn get(&self, node: NodeHandle, event_type: &str) -> &[RegisteredListener] {
        self.nodes
            .get(&node)
            .and_then(|types| types.iter().find(|(name, _)| name == event_type))
            .map_or(&[], |(_, list)| list)
    }

    pub(crate) fn find(&self, id: u64) -> Option<&RegisteredListener> {
        self.nodes
            .get(self.ids.get(&id)?)?
            .iter()
            .flat_map(|(_, list)| list)
            .find(|listener| listener.id == id)
    }

    /// Add a listener after the node's others. `make` runs once the storage
    /// is there, so a failed allocation registers nothing.
    pub(crate) fn add(
        &mut self,
        node: NodeHandle,
        event_type: String,
        make: impl FnOnce() -> Result<RegisteredListener, Error>,
    ) -> Result<u64, Error> {
        self.ids.try_reserve(1).map_err(allocation_error)?;
        self.nodes.try_reserve(1).map_err(allocation_error)?;
        let types = self.nodes.entry(node).or_default();
        let position = types.iter().position(|(name, _)| *name == event_type);
        let mut fresh = Vec::new();
        let reserved = match position {
            Some(position) => types[position].1.try_reserve(1),
            None => types.try_reserve(1).and_then(|()| fresh.try_reserve(1)),
        };
        let listener = match reserved.map_err(allocation_error).and_then(|()| make()) {
            Ok(listener) => listener,
            Err(error) => {
                if types.is_empty() {
                    self.nodes.remove(&node);
                }
                return Err(error);
            }
        };
        let id = listener.id;
        match position {
            Some(position) => types[position].1.push(listener),
            None => {
                fresh.push(listener);
                types.push((event_type, fresh));
            }
        }
        self.ids.insert(id, node);
        Ok(id)
    }

    /// Take one listener out. The caller drops it after its borrow of the
    /// store ends, because what the callback captured can run `Drop`.
    pub(crate) fn remove(&mut self, id: u64) -> Option<RegisteredListener> {
        let node = self.ids.remove(&id)?;
        let types = self.nodes.get_mut(&node)?;
        let (at, position) = types.iter().enumerate().find_map(|(at, (_, list))| {
            let position = list.iter().position(|listener| listener.id == id)?;
            Some((at, position))
        })?;
        let removed = types[at].1.remove(position);
        if types[at].1.is_empty() {
            types.remove(at);
        }
        if types.is_empty() {
            self.nodes.remove(&node);
        }
        Some(removed)
    }

    /// Take out the listeners of `node` for one event type.
    pub(crate) fn remove_type(
        &mut self,
        node: NodeHandle,
        event_type: &str,
    ) -> Vec<RegisteredListener> {
        let Some(types) = self.nodes.get_mut(&node) else {
            return Vec::new();
        };
        let Some(at) = types.iter().position(|(name, _)| name == event_type) else {
            return Vec::new();
        };
        let (_, list) = types.remove(at);
        if types.is_empty() {
            self.nodes.remove(&node);
        }
        for listener in &list {
            self.ids.remove(&listener.id);
        }
        list
    }

    /// Whether any of `nodes` has a listener.
    pub(crate) fn has_any(&self, nodes: &[NodeHandle]) -> bool {
        !self.nodes.is_empty() && nodes.iter().any(|node| self.nodes.contains_key(node))
    }

    /// Take out every listener of `nodes`, as when they are removed.
    pub(crate) fn remove_nodes(&mut self, nodes: &[NodeHandle], removed: &mut Vec<ByType>) {
        for node in nodes {
            if let Some(types) = self.nodes.remove(node) {
                for listener in types.iter().flat_map(|(_, list)| list) {
                    self.ids.remove(&listener.id);
                }
                removed.push(types);
            }
        }
    }
}
