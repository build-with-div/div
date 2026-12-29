//! What `:default` and `:dir()` learn from other elements than the one they
//! ask about, kept while a pass asks it of every element.
//!
//! A form's default button is the first of its submit buttons in the
//! document, and `dir=auto` takes the direction of the first letter in the
//! element. Without the answers, a pass over a table with a button in each
//! row, or with numbers alone under `dir=auto`, would walk the document again
//! for each of them.

use crate::{Engine, EngineError, NodeHandle};
use div_style::Direction;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// The answers kept by the pass that runs.
#[derive(Default)]
pub(crate) struct TreeAnswers(Rc<RefCell<Option<Answers>>>);

#[derive(Default)]
struct Answers {
    /// By the root of the tree.
    buttons: HashMap<NodeHandle, ButtonSearch>,
    /// By the element with `dir=auto`.
    directions: HashMap<NodeHandle, Direction>,
}

/// A walk of a tree that stops at each answer and goes on from there.
struct ButtonSearch {
    /// The first submit button of each form, as far as the walk has come.
    first: HashMap<NodeHandle, NodeHandle>,
    /// The nodes still to look at, the next one last.
    rest: Vec<NodeHandle>,
}

/// Keeps answers until it is dropped.
pub(crate) struct KeptAnswers(Option<Rc<RefCell<Option<Answers>>>>);

impl Drop for KeptAnswers {
    fn drop(&mut self) {
        if let Some(answers) = &self.0 {
            answers.replace(None);
        }
    }
}

impl TreeAnswers {
    /// Keep answers while the result lives. Elements, their attributes, text
    /// and values must not change then without a call of
    /// [`forget`](Self::forget).
    pub(crate) fn keep(&self) -> KeptAnswers {
        let mut kept = self.0.borrow_mut();
        if kept.is_some() {
            return KeptAnswers(None);
        }
        *kept = Some(Answers::default());
        KeptAnswers(Some(self.0.clone()))
    }

    /// The tree or the state of a control changed.
    pub(crate) fn forget(&self) {
        if let Some(answers) = &mut *self.0.borrow_mut() {
            *answers = Answers::default();
        }
    }

    pub(crate) fn direction(&self, element: NodeHandle) -> Option<Direction> {
        let kept = self.0.borrow();
        kept.as_ref()?.directions.get(&element).copied()
    }

    pub(crate) fn keep_direction(&self, element: NodeHandle, direction: Direction) {
        if let Some(answers) = &mut *self.0.borrow_mut() {
            answers.directions.insert(element, direction);
        }
    }
}

impl Engine {
    /// The first submit button that `form` owns, in tree order.
    pub(crate) fn default_button(
        &self,
        form: NodeHandle,
    ) -> Result<Option<NodeHandle>, EngineError> {
        let root = self.tree_root(form)?;
        let known = match &mut *self.tree_answers.0.borrow_mut() {
            Some(answers) => answers.buttons.remove(&root),
            None => None,
        };
        let mut search = known.unwrap_or_else(|| ButtonSearch {
            first: HashMap::new(),
            rest: vec![root],
        });
        while !search.first.contains_key(&form) {
            let Some(node) = search.rest.pop() else {
                break;
            };
            search.rest.extend(self.children(node)?.into_iter().rev());
            if self.controls.contains_key(&node.index) && self.is_submit_button(node)? {
                if let Some(owner) = self.associated_form(node)? {
                    search.first.entry(owner).or_insert(node);
                }
            }
        }
        let found = search.first.get(&form).copied();
        if let Some(answers) = &mut *self.tree_answers.0.borrow_mut() {
            answers.buttons.insert(root, search);
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ViewportMetrics;
    use div_dom::ElementTag;

    #[test]
    fn one_walk_answers_for_every_form() {
        let viewport = ViewportMetrics::from_logical_size(200.0, 100.0, 1.0).unwrap();
        let mut engine = Engine::new(viewport).unwrap();
        let add = |engine: &mut Engine, parent, tag| {
            let one = engine.create_element(tag).unwrap();
            engine.append_child(parent, one).unwrap();
            one
        };
        let body = engine.root();
        let mut forms = Vec::new();
        for _ in 0..3 {
            let form = add(&mut engine, body, ElementTag::Form);
            let first = add(&mut engine, form, ElementTag::Button);
            add(&mut engine, form, ElementTag::Button);
            forms.push((form, first));
        }
        let empty = add(&mut engine, body, ElementTag::Form);
        let left = |engine: &Engine| -> Option<usize> {
            let kept = engine.tree_answers.0.borrow();
            Some(kept.as_ref()?.buttons.values().next()?.rest.len())
        };
        let kept = engine.tree_answers.keep();
        for (form, first) in &forms {
            assert_eq!(engine.default_button(*form), Ok(Some(*first)));
        }
        // The later forms' answers cost no second walk.
        assert!(left(&engine).unwrap() > 0);
        assert_eq!(engine.default_button(empty), Ok(None));
        assert_eq!(left(&engine), Some(0));
        assert_eq!(engine.default_button(forms[0].0), Ok(Some(forms[0].1)));
        // A pass in the pass doesn't end it; the outer one does.
        drop(engine.tree_answers.keep());
        assert_eq!(left(&engine), Some(0));
        engine.tree_answers.forget();
        assert_eq!(left(&engine), None);
        drop(kept);
        assert!(engine.tree_answers.0.borrow().is_none());
        assert_eq!(engine.default_button(forms[2].0), Ok(Some(forms[2].1)));
    }
}
