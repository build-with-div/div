//! Plain text insertion through the document selection in an HTML editing host.

use crate::page_text::authored_children;
use crate::{Engine, EngineError, NodeHandle, PagePoint};
use div_dom::{Document, ElementTag, Namespace, NodeId};
use div_style::Display;

/// The element's explicit contenteditable state, not its inherited state.
pub(crate) fn editable_attribute(document: &Document, node: NodeId) -> Option<bool> {
    if document.node(node).namespace != Namespace::Html {
        return None;
    }
    let value = document.attribute(node, "contenteditable")?;
    if value.is_empty()
        || value.eq_ignore_ascii_case("true")
        || value.eq_ignore_ascii_case("plaintext-only")
    {
        Some(true)
    } else if value.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

impl Engine {
    /// The editing host that receives committed typing when this element is focused.
    /// Native text controls use their own editor instead.
    pub fn editing_host_for_typing(
        &self,
        focused: NodeHandle,
    ) -> Result<Option<NodeHandle>, EngineError> {
        let node = self.resolve(focused)?;
        if !self.is_focusable(focused) {
            return Ok(None);
        }
        Ok(self
            .editing_root(node)
            .and_then(|root| self.page_point((root, 0)))
            .map(|point| point.node))
    }

    fn editing_root(&self, mut node: NodeId) -> Option<NodeId> {
        let mut root = None;
        while !node.is_none() {
            let data = self.document.node(node);
            if data.form_control.is_some() || data.replaced.is_some() {
                return None;
            }
            match editable_attribute(&self.document, node) {
                Some(false) => break,
                Some(true) => root = Some(node),
                None => {}
            }
            node = data.parent;
        }
        root
    }

    fn first_editing_point(&self, root: NodeId) -> Option<PagePoint> {
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            let data = self.document.node(node);
            if data.style.display == Display::None
                || data.form_control.is_some()
                || data.replaced.is_some()
                || editable_attribute(&self.document, node) == Some(false)
            {
                continue;
            }
            if data.tag == ElementTag::Text {
                return self.page_point((node, 0));
            }
            let start = pending.len();
            pending.extend(authored_children(&self.document, node));
            pending[start..].reverse();
        }
        self.page_point((root, 0))
    }

    /// Insert committed text at the page caret, or replace a selection in one
    /// text node. A selection spanning nodes is left intact.
    pub fn type_in_editing_host(
        &mut self,
        host: NodeHandle,
        text: &str,
    ) -> Result<bool, EngineError> {
        if text.is_empty() {
            return Ok(false);
        }
        let root = self.resolve(host)?;
        let Some(focused) = self.focused() else {
            return Ok(false);
        };
        if self.editing_host_for_typing(focused)? != Some(host) {
            return Ok(false);
        }
        let inside = |point: PagePoint| {
            self.resolve(point.node)
                .is_ok_and(|node| self.editing_root(node) == Some(root))
        };
        let (point, end) = match self.page_selection() {
            Some(selection) if inside(selection.focus) || inside(selection.anchor) => {
                if selection.anchor.node != selection.focus.node {
                    return Ok(false);
                }
                let start = selection.anchor.offset.min(selection.focus.offset);
                let end = selection.anchor.offset.max(selection.focus.offset);
                (
                    PagePoint {
                        offset: start,
                        ..selection.focus
                    },
                    end,
                )
            }
            _ => {
                let Some(point) = self.first_editing_point(root) else {
                    return Ok(false);
                };
                (point, point.offset)
            }
        };
        let node = self.resolve(point.node)?;
        let caret = if self.document.node(node).tag == ElementTag::Text {
            let mut value = self.text_data(point.node)?.to_owned();
            value.replace_range(point.offset..end, text);
            self.set_text(point.node, value)?;
            PagePoint {
                offset: point.offset + text.len(),
                ..point
            }
        } else {
            if point.offset != end {
                return Ok(false);
            }
            let before = authored_children(&self.document, node)
                .nth(point.offset)
                .and_then(|child| self.page_point((child, 0)));
            let child = self.create_text(text)?;
            if let Some(before) = before {
                self.insert_before(point.node, child, before.node)?;
            } else {
                self.append_child(point.node, child)?;
            }
            PagePoint {
                node: child,
                offset: text.len(),
            }
        };
        self.set_page_selection(caret, caret)?;
        Ok(true)
    }
}
