//! A `details` element without a `summary` shows one of its own: the user
//! agent's `details::before` rule (divui `user_agent/html.css`) gives it a
//! line with a disclosure marker and "Details". As in pinned Windows
//! Chromium 147 (form-extras-v1, `details`), the element itself then takes
//! the focus, a press anywhere on that line opens or closes it, and the
//! line stays while the rest is hidden.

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
            .fragment_rects
            .get(&line)
            .into_iter()
            .flatten()
            .map(|rect| self.css_rect(*rect))
            .collect();
        Ok(rects.iter().any(|rect| {
            x >= rect.x && x < rect.x + rect.width && y >= rect.y && y < rect.y + rect.height
        }))
    }

    /// The `details` element that `summary` opens and closes: its parent,
    /// when it is the first `summary` in there (HTML Standard, "The summary
    /// element").
    pub fn details_of_summary(&self, summary: NodeHandle) -> Result<Option<NodeHandle>, EngineError> {
        let node = self.resolve(summary)?;
        if self.document.node(node).tag == ElementTag::Summary
            && self.is_first_summary_of_details(node)
        {
            self.parent(summary)
        } else {
            Ok(None)
        }
    }

    /// Whether Enter and Space open or close a `details` element while
    /// `handle` has the focus.
    pub fn is_disclosure_control(&self, handle: NodeHandle) -> bool {
        self.is_summaryless_details(handle)
            || matches!(self.details_of_summary(handle), Ok(Some(_)))
    }

    /// Another open `details` element with the same `name` in the same tree.
    /// Only one element of such a group is open at a time (HTML Standard,
    /// "details name group").
    pub fn open_details_in_group(
        &self,
        details: NodeHandle,
    ) -> Result<Option<NodeHandle>, EngineError> {
        let name = self.attribute(details, "name")?.unwrap_or_default();
        if name.is_empty() || self.element_tag(details)? != ElementTag::Details {
            return Ok(None);
        }
        let mut pending = vec![self.tree_root(details)?];
        while let Some(node) = pending.pop() {
            if node != details
                && self.element_tag(node)? == ElementTag::Details
                && self.attribute(node, "name")? == Some(name)
                && self.attribute(node, "open")?.is_some()
            {
                return Ok(Some(node));
            }
            pending.extend(self.children(node)?.into_iter().rev());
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
                && self.attribute(node, "name")?.is_some_and(|name| !name.is_empty())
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

use div_dom::ElementTag;
