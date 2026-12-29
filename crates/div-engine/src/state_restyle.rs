//! Which elements a changed state can restyle.
//!
//! Most states are those of one element or follow from much of the page, so
//! after a change all elements are compared with the states their styles were
//! made for. A pointer that moves changes nothing but `:hover`, and only
//! where it came in or went out.

use std::collections::HashSet;

use div_dom::NodeId;

use crate::{Engine, EngineError, NodeHandle};

/// So many crossed elements are kept at most. Pointers can move on for long
/// without an update; after that, comparing all elements costs less.
const MOST_CROSSED: usize = 4096;

/// Whether elements may need other styles at the next update, and which.
#[derive(Debug, Default)]
pub(crate) enum StateRestyle {
    #[default]
    Settled,
    /// Pointers went into or out of these elements, and nothing else changed.
    Crossed(Vec<NodeHandle>),
    /// Any element's state may have changed.
    Any,
}

impl StateRestyle {
    pub(crate) fn is_pending(&self) -> bool {
        !matches!(self, Self::Settled)
    }

    fn cross(&mut self, elements: impl Iterator<Item = NodeHandle>) {
        match self {
            Self::Settled => *self = Self::Crossed(elements.collect()),
            Self::Crossed(crossed) => crossed.extend(elements),
            Self::Any => {}
        }
        if self.retained() > MOST_CROSSED {
            *self = Self::Any;
        }
    }

    /// How many elements it holds, for tests that look for leaks.
    pub(crate) fn retained(&self) -> usize {
        match self {
            Self::Crossed(crossed) => crossed.len(),
            Self::Settled | Self::Any => 0,
        }
    }
}

impl Engine {
    /// A pointer went into or out of `elements`. That changes their `:hover`
    /// and that of the controls the labels among them name. They restyle at
    /// the next `update()`, which draws the page again only if a style changed.
    pub(crate) fn note_crossed_elements(&mut self, elements: impl Iterator<Item = NodeHandle>) {
        if self.rule_set.reads_states() {
            self.state_restyle.cross(elements);
        }
    }

    /// The nodes in the tree whose state can have changed, ancestors first.
    pub(crate) fn nodes_to_compare(
        &self,
        restyle: &StateRestyle,
    ) -> Result<Vec<NodeId>, EngineError> {
        let crossed = match restyle {
            StateRestyle::Settled => return Ok(Vec::new()),
            StateRestyle::Any => return Ok(self.nodes_in_tree()),
            StateRestyle::Crossed(crossed) => crossed,
        };
        let mut found = HashSet::new();
        let mut nodes = Vec::new();
        for &element in crossed {
            // It can be gone since, and what is new was styled as it is.
            let Ok(node) = self.resolve(element) else {
                continue;
            };
            let control = self.labeled_control(element)?;
            let control = control.map(|control| self.resolve(control)).transpose()?;
            for node in std::iter::once(node).chain(control) {
                if found.insert(node) {
                    let mut above = 0_usize;
                    let mut root = node;
                    while !self.document.node(root).parent.is_none() {
                        root = self.document.node(root).parent;
                        above += 1;
                    }
                    if root == self.document.root() {
                        nodes.push((above, node));
                    }
                }
            }
        }
        nodes.sort_by_key(|(above, _)| *above);
        let nodes: Vec<_> = nodes.into_iter().map(|(_, node)| node).collect();
        if div_layout::CHECKS_KEPT_RESULTS {
            for node in self.nodes_in_tree() {
                if !nodes.contains(&node) {
                    self.assert_state_is_known(node);
                }
            }
        }
        Ok(nodes)
    }

    fn nodes_in_tree(&self) -> Vec<NodeId> {
        let mut nodes = Vec::with_capacity(self.document.node_count());
        let mut stack = vec![self.document.root()];
        while let Some(node) = stack.pop() {
            nodes.push(node);
            stack.extend(self.document.children(node));
        }
        nodes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_dom::ElementTag;

    #[test]
    fn pointers_that_move_without_an_update_are_not_remembered_for_ever() {
        let viewport = crate::ViewportMetrics::from_logical_size(200.0, 100.0, 1.0).unwrap();
        let mut engine = Engine::new(viewport).unwrap();
        let element = engine.create_element(ElementTag::Div).unwrap();
        let mut restyle = StateRestyle::default();
        for _ in 0..MOST_CROSSED {
            restyle.cross([element].into_iter());
            assert!(matches!(&restyle, StateRestyle::Crossed(_)));
        }
        for _ in 0..3 {
            restyle.cross([element].into_iter());
            assert!(matches!(&restyle, StateRestyle::Any));
        }
        assert_eq!(restyle.retained(), 0);
    }
}
