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

    /// Open or close the `details` whose summary was clicked, on `target` or
    /// around it, and return it. Nothing happens when something nearer to the
    /// target takes the click for itself, such as a link or a button in the
    /// summary: a click has one activation target (DOM Standard, "dispatch").
    pub(crate) fn toggle_details_from(
        &mut self,
        target: NodeHandle,
    ) -> Result<Option<NodeHandle>, EngineError> {
        for node in self.path_to_root(target)? {
            if self.is_first_summary_of_details(self.resolve(node)?) {
                let Some(details) = self.parent(node)? else {
                    return Ok(None);
                };
                if self.attribute(details, "open")?.is_none() {
                    self.set_attribute(details, "open", "")?;
                } else {
                    self.remove_attribute(details, "open")?;
                }
                return Ok(Some(details));
            }
            if self.takes_its_clicks(node)? {
                return Ok(None);
            }
        }
        Ok(None)
    }

    /// Whether a click on the element or in it does something of its own: a
    /// link, a form control, or a label with a control.
    fn takes_its_clicks(&self, handle: NodeHandle) -> Result<bool, EngineError> {
        Ok(self.is_link(handle)
            || matches!(
                self.element_tag(handle)?,
                ElementTag::Button | ElementTag::Input | ElementTag::Select | ElementTag::TextArea
            )
            || self.labeled_control(handle)?.is_some())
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

    /// Whether `node` is a box a rule made inside its element, which a
    /// closed `details` keeps.
    pub(crate) fn is_generated_child(&self, node: div_dom::NodeId) -> bool {
        self.generated_box(node).is_some()
    }
}
