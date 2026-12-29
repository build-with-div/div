//! A `details` element without a `summary` shows one of its own: the user
//! agent's `details::before` rule (divui `user_agent/html.css`) gives it a
//! line with a disclosure marker and "Details". As in pinned Windows
//! Chromium 147 (form-extras-v1, `details`), the element itself then takes
//! the focus, a press anywhere on that line opens or closes it, and the
//! line stays while the rest is hidden.
//!
//! With a `summary` of its own, a click anywhere in the first one opens or
//! closes the element, and so does Enter or Space while it has the focus
//! (HTML Standard, "The summary element").
use div_dom::ElementTag;
use div_style::selector::PseudoElement;

use crate::{Engine, EngineError, NodeHandle};

impl Engine {
    /// Whether `handle` is a `details` element with no `summary` child.
    pub fn is_summaryless_details(&self, handle: NodeHandle) -> bool {
        let Ok(node) = self.resolve(handle) else {
            return false;
        };
        self.document.node(node).tag == ElementTag::Details
            && !self
                .document
                .children(node)
                .any(|child| self.document.node(child).tag == ElementTag::Summary)
    }

    /// Whether a click on `handle` itself opens or closes a `details`: its
    /// first `summary`, or the element that shows a summary line of its own.
    /// The keyboard then presses it as it does a button.
    pub fn opens_details(&self, handle: NodeHandle) -> bool {
        self.is_summaryless_details(handle)
            || self
                .resolve(handle)
                .is_ok_and(|node| self.is_first_summary_of_details(node))
    }

    /// What Enter and Space click to open or close a `details` while `handle`
    /// has the focus: its first `summary`, also from an element inside it that
    /// does nothing with the keys itself, or the element that shows a summary
    /// line of its own.
    pub fn details_key_target(
        &self,
        handle: NodeHandle,
    ) -> Result<Option<NodeHandle>, EngineError> {
        if self.is_summaryless_details(handle) {
            return Ok(Some(handle));
        }
        self.clicked_summary(handle)
    }

    /// Open or close the `details` whose summary was clicked, on `target` or
    /// around it, and return it.
    pub(crate) fn toggle_details_from(
        &mut self,
        target: NodeHandle,
    ) -> Result<Option<NodeHandle>, EngineError> {
        let details = self.details_clicked_from(target)?;
        if let Some(details) = details {
            if self.attribute(details, "open")?.is_none() {
                self.set_attribute(details, "open", "")?;
            } else {
                self.remove_attribute(details, "open")?;
            }
        }
        Ok(details)
    }

    /// The `details` that a click on `target` opens or closes: the click is
    /// on its first `summary` or in it.
    pub fn details_clicked_from(
        &self,
        target: NodeHandle,
    ) -> Result<Option<NodeHandle>, EngineError> {
        match self.clicked_summary(target)? {
            Some(summary) => self.parent(summary),
            None => Ok(None),
        }
    }

    /// The first `summary` of a `details` that a click on `target` reaches.
    /// `None` also when something nearer to the target takes the click for
    /// itself, such as a link or a button in the summary: a click has one
    /// activation target (DOM Standard, "dispatch").
    fn clicked_summary(&self, target: NodeHandle) -> Result<Option<NodeHandle>, EngineError> {
        for node in self.path_to_root(target)? {
            if self.is_first_summary_of_details(self.resolve(node)?) {
                return Ok(Some(node));
            }
            if self.takes_its_clicks(node)? {
                return Ok(None);
            }
        }
        Ok(None)
    }

    /// Whether a click on the element or in it stays there: a link, a form
    /// control, or a label, also one without a control.
    fn takes_its_clicks(&self, handle: NodeHandle) -> Result<bool, EngineError> {
        Ok(self.is_link(handle)
            || matches!(
                self.element_tag(handle)?,
                ElementTag::Button | ElementTag::Input | ElementTag::Select | ElementTag::TextArea
            )
            || self.is_label(handle)?)
    }

    /// Whether a point, in CSS pixels, is on the summary line that a
    /// `details` without a `summary` shows.
    pub fn on_default_summary(
        &mut self,
        handle: NodeHandle,
        x: f32,
        y: f32,
    ) -> Result<bool, EngineError> {
        if !self.is_summaryless_details(handle) {
            return Ok(false);
        }
        let node = self.resolve(handle)?;
        self.update()?;
        let line = self.document.children(node).find(|child| {
            self.generated_box(*child)
                .is_some_and(|(_, pseudo)| pseudo == PseudoElement::Before)
        });
        let Some(line) = line else {
            return Ok(false);
        };
        let rects: Vec<_> = self
            .hit_map()
            .rects
            .get(&line)
            .into_iter()
            .flatten()
            .map(|rect| self.css_rect(*rect))
            .collect();
        Ok(rects.iter().any(|rect| {
            x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height
        }))
    }

    /// Whether `handle` is a live and open `details` element with this `name`.
    pub fn is_open_details_named(&self, handle: NodeHandle, name: &str) -> bool {
        self.element_tag(handle) == Ok(ElementTag::Details)
            && self.attribute(handle, "name") == Ok(Some(name))
            && matches!(self.attribute(handle, "open"), Ok(Some(_)))
    }

    /// The first of `others` that is in the same tree as `handle` and is not
    /// `handle` itself.
    pub fn in_the_tree_of(
        &self,
        handle: NodeHandle,
        others: &[NodeHandle],
    ) -> Result<Option<NodeHandle>, EngineError> {
        let root = self.tree_root(handle)?;
        for &other in others.iter().filter(|other| **other != handle) {
            if self.tree_root(other)? == root {
                return Ok(Some(other));
            }
        }
        Ok(None)
    }

    /// The open `details` elements with a `name` in the tree of `root`, in
    /// tree order.
    pub fn open_named_details(&self, root: NodeHandle) -> Result<Vec<NodeHandle>, EngineError> {
        let mut found = Vec::new();
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            if self.element_tag(node)? == ElementTag::Details
                && self
                    .attribute(node, "name")?
                    .is_some_and(|name| !name.is_empty())
                && self.attribute(node, "open")?.is_some()
            {
                found.push(node);
            }
            pending.extend(self.children(node)?.into_iter().rev());
        }
        Ok(found)
    }

    /// Whether `node` is a box a rule made inside its element, which a
    /// closed `details` keeps.
    pub(crate) fn is_generated_child(&self, node: div_dom::NodeId) -> bool {
        self.generated_box(node).is_some()
    }
}
