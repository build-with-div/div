//! Where the boxes of the last layout are, by node. Every scrolled frame
//! and every layout fills these tables for the whole page.

use std::ops::Deref;

use div_dom::NodeId;

use crate::SceneRect;

/// Values by node. A document numbers its nodes from 0 on, so a list finds
/// one without a hash, and is filled from its start to its end.
#[derive(Debug)]
pub(crate) struct NodeTable<T>(Vec<Option<T>>);

impl<T> Default for NodeTable<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T> NodeTable<T> {
    /// The table without its values. The next ones take their room: a page
    /// has about as many boxes as in the frame before.
    pub(crate) fn emptied(mut self) -> Self {
        self.0.clear();
        self
    }

    pub(crate) fn get(&self, node: &NodeId) -> Option<&T> {
        self.0.get(node.index())?.as_ref()
    }

    pub(crate) fn contains_key(&self, node: &NodeId) -> bool {
        self.get(node).is_some()
    }

    /// How many nodes have a value, for tests that look for leaks.
    pub(crate) fn retained(&self) -> usize {
        self.0.iter().flatten().count()
    }

    /// The place of `node`'s value. `node` is one of the document's.
    pub(crate) fn place(&mut self, node: NodeId) -> &mut Option<T> {
        debug_assert!(!node.is_none());
        let index = node.index();
        if self.0.len() <= index {
            self.0.resize_with(index + 1, || None);
        }
        &mut self.0[index]
    }
}

/// The border boxes of a node, in layout order. Nearly every node has one.
#[derive(Debug)]
pub(crate) enum BoxRects {
    One([SceneRect; 1]),
    Any(Vec<SceneRect>),
}

impl BoxRects {
    /// Adds `rect` to the ones in `place`.
    pub(crate) fn add(place: &mut Option<Self>, rect: SceneRect) {
        *place = Some(match place.take() {
            None => Self::One([rect]),
            Some(Self::One([first])) => Self::Any(vec![first, rect]),
            Some(Self::Any(mut rects)) => {
                rects.push(rect);
                Self::Any(rects)
            }
        });
    }
}

impl Deref for BoxRects {
    type Target = [SceneRect];

    fn deref(&self) -> &[SceneRect] {
        match self {
            Self::One(rect) => rect,
            Self::Any(rects) => rects,
        }
    }
}

impl<'a> IntoIterator for &'a BoxRects {
    type Item = &'a SceneRect;
    type IntoIter = std::slice::Iter<'a, SceneRect>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_dom::{Document, ElementTag};

    fn rect(x: f32) -> SceneRect {
        SceneRect {
            x,
            y: 0.0,
            width: 1.0,
            height: 1.0,
        }
    }

    #[test]
    fn a_table_finds_the_nodes_it_was_given() {
        let mut document = Document::new();
        let [a, b, c] = [(); 3].map(|()| document.create_node(ElementTag::Div));
        let mut table = NodeTable::default();
        *table.place(b) = Some("b");
        assert_eq!(
            [a, b, c, NodeId::NONE].map(|node| table.get(&node).copied()),
            [None, Some("b"), None, None]
        );
        assert!(table.contains_key(&b) && !table.contains_key(&c));
        *table.place(c) = Some("c");
        assert_eq!(table.get(&b), Some(&"b"));
        assert_eq!(table.retained(), 2);
        assert!(!table.emptied().contains_key(&b));
    }

    #[test]
    fn the_boxes_of_a_node_keep_their_order() {
        let mut place = None;
        for count in 1..4 {
            BoxRects::add(&mut place, rect(count as f32));
            let xs: Vec<_> = place.iter().flatten().map(|rect| rect.x).collect();
            assert_eq!(xs, [1.0, 2.0, 3.0][..count]);
        }
    }
}
