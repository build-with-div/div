//! Where an element stands among its siblings, for `:nth-child()`,
//! `:first-child`, `+` and their kind.
//!
//! Matching one element needs its place, and finding that walks the
//! siblings. A pass that computes the styles of a whole list would walk it
//! once for each row, so the pass keeps the places of each parent's children
//! while it runs: it only reads the tree.

use crate::{Engine, EngineError, NodeHandle};
use div_dom::Namespace;
use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

/// The places kept by the pass that runs, by parent.
#[derive(Default)]
pub(crate) struct SiblingIndex(RefCell<Option<HashMap<NodeHandle, Rc<Siblings>>>>);

/// The element children of a parent, in order.
#[derive(Default)]
struct Siblings {
    elements: Vec<NodeHandle>,
    /// Each element's index, if the pass keeps this.
    places: Option<HashMap<NodeHandle, usize>>,
    /// For each element, how many before and after it have its type.
    of_type: OnceCell<Vec<(usize, usize)>>,
}

/// An element among its siblings.
pub(crate) struct SiblingPlace {
    siblings: Rc<Siblings>,
    /// The element's index, or their number if it is not one of them.
    place: usize,
}

impl SiblingPlace {
    /// The elements before this one, nearest first.
    pub(crate) fn before(&self) -> impl ExactSizeIterator<Item = NodeHandle> + '_ {
        self.siblings.elements[..self.place].iter().rev().copied()
    }

    /// The elements after this one, nearest first.
    pub(crate) fn after(&self) -> impl ExactSizeIterator<Item = NodeHandle> + '_ {
        let after = self.siblings.elements.get(self.place + 1..);
        after.unwrap_or_default().iter().copied()
    }
}

/// Keeps places until it is dropped.
pub(crate) struct KeptPlaces<'a>(Option<&'a SiblingIndex>);

impl Drop for KeptPlaces<'_> {
    fn drop(&mut self) {
        if let Some(index) = self.0 {
            index.0.replace(None);
        }
    }
}

impl SiblingIndex {
    /// Keep places while the result lives. The tree must not change then,
    /// which a caller with a shared borrow of the engine guarantees.
    pub(crate) fn keep(&self) -> KeptPlaces<'_> {
        let mut kept = self.0.borrow_mut();
        if kept.is_some() {
            return KeptPlaces(None);
        }
        *kept = Some(HashMap::new());
        KeptPlaces(Some(self))
    }
}

impl Engine {
    /// The place of `element` among the element children of its parent. One
    /// without a parent has no siblings.
    pub(crate) fn sibling_place(&self, element: NodeHandle) -> Result<SiblingPlace, EngineError> {
        let Some(parent) = self.parent(element)? else {
            return Ok(SiblingPlace {
                siblings: Rc::default(),
                place: 0,
            });
        };
        let known = match &*self.sibling_index.0.borrow() {
            Some(kept) => kept.get(&parent).cloned(),
            None => None,
        };
        let siblings = match known {
            Some(siblings) => siblings,
            None => {
                let mut siblings = Siblings {
                    elements: self.child_elements(parent)?,
                    ..Siblings::default()
                };
                match &mut *self.sibling_index.0.borrow_mut() {
                    Some(kept) => {
                        let places = siblings.elements.iter().copied().zip(0..);
                        siblings.places = Some(places.collect());
                        let siblings = Rc::new(siblings);
                        kept.insert(parent, siblings.clone());
                        siblings
                    }
                    None => Rc::new(siblings),
                }
            }
        };
        let place = match &siblings.places {
            Some(places) => places.get(&element).copied(),
            None => siblings
                .elements
                .iter()
                .position(|sibling| *sibling == element),
        };
        let place = place.unwrap_or(siblings.elements.len());
        Ok(SiblingPlace { siblings, place })
    }

    /// How many siblings before and after an element have its namespace and
    /// local name.
    pub(crate) fn siblings_of_type(
        &self,
        at: &SiblingPlace,
    ) -> Result<(usize, usize), EngineError> {
        let siblings = &at.siblings;
        if siblings.of_type.get().is_none() {
            // Few types, so a list is enough.
            let mut types: Vec<((Namespace, Option<&str>), usize)> = Vec::new();
            let mut seen = Vec::with_capacity(siblings.elements.len());
            for element in &siblings.elements {
                let node = self.document.node(self.resolve(*element)?);
                let name = (node.namespace, node.local_name());
                let index = types.iter().position(|(known, _)| *known == name);
                let index = index.unwrap_or_else(|| {
                    types.push((name, 0));
                    types.len() - 1
                });
                seen.push((index, types[index].1));
                types[index].1 += 1;
            }
            let counts = seen
                .into_iter()
                .map(|(index, before)| (before, types[index].1 - before - 1));
            // Nothing else fills it in between.
            let _ = siblings.of_type.set(counts.collect());
        }
        let counts = siblings.of_type.get().and_then(|all| all.get(at.place));
        Ok(counts.copied().unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use crate::{ElementTag, Engine, ViewportMetrics};

    /// The places a pass keeps are those that a single match finds, and they
    /// are forgotten with the pass.
    #[test]
    fn kept_places_equal_walked_ones() {
        let viewport = ViewportMetrics::from_logical_size(320., 200., 1.).unwrap();
        let mut engine = Engine::new(viewport).unwrap();
        let parent = engine.create_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), parent).unwrap();
        let mut children = Vec::new();
        for tag in [
            ElementTag::Div,
            ElementTag::Text,
            ElementTag::Span,
            ElementTag::Div,
            ElementTag::Div,
        ] {
            let child = if tag == ElementTag::Text {
                engine.create_text("").unwrap()
            } else {
                engine.create_element(tag).unwrap()
            };
            engine.append_child(parent, child).unwrap();
            if tag != ElementTag::Text {
                children.push(child);
            }
        }
        let places = |engine: &Engine| -> Vec<_> {
            children
                .iter()
                .map(|child| {
                    let place = engine.sibling_place(*child).unwrap();
                    (
                        place.before().collect::<Vec<_>>(),
                        place.after().collect::<Vec<_>>(),
                        engine.siblings_of_type(&place).unwrap(),
                    )
                })
                .collect()
        };
        let walked = places(&engine);
        assert_eq!(walked[2].0, [children[1], children[0]]);
        assert_eq!(walked[2].1, [children[3]]);
        let of_type: Vec<_> = walked.iter().map(|place| place.2).collect();
        assert_eq!(of_type, [(0, 2), (0, 0), (1, 1), (2, 0)]);
        {
            let _kept = engine.sibling_index.keep();
            // A pass inside a pass does not end the outer one's.
            drop(engine.sibling_index.keep());
            assert_eq!(places(&engine), walked);
            assert!(engine.sibling_index.0.borrow().is_some());
        }
        assert!(engine.sibling_index.0.borrow().is_none());
    }
}
