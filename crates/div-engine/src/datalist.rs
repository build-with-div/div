//! The suggestions a text field's `list` attribute names (HTML "The datalist
//! element"), and where the field's picker indicator is.

use div_dom::Namespace;

use crate::{Engine, EngineError, NodeHandle};

/// A suggestion of a `datalist`: an option's value, and its label when it
/// says something more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    pub value: String,
    pub label: String,
}

/// Whitespace collapsed, as an option's text is shown.
fn collapsed(text: &str) -> String {
    text.split_ascii_whitespace().collect::<Vec<_>>().join(" ")
}

impl Engine {
    fn is_html(&self, handle: NodeHandle, name: &str) -> Result<bool, EngineError> {
        Ok(self.namespace(handle)? == Some(Namespace::Html)
            && self.local_name(handle)? == Some(name))
    }

    /// Whether `handle` is inside a `datalist`, which bars a control from
    /// constraint validation.
    pub fn in_datalist(&self, handle: NodeHandle) -> Result<bool, EngineError> {
        let mut node = self.parent(handle)?;
        while let Some(current) = node {
            if self.is_html(current, "datalist")? {
                return Ok(true);
            }
            node = self.parent(current)?;
        }
        Ok(false)
    }

    /// The suggestions of a field that the user can edit and whose `list`
    /// names a `datalist`: its options that aren't disabled and have a
    /// value, in tree order, each value and label once.
    pub fn datalist_suggestions(&self, field: NodeHandle) -> Result<Vec<Suggestion>, EngineError> {
        let node = self.resolve(field)?;
        if !self.is_html(field, "input")?
            || !div_layout::spin_button::has_list_indicator(&self.document, node)
            || !self.can_edit_text(field)?
        {
            return Ok(Vec::new());
        }
        let Some(list) = self
            .attribute(field, "list")?
            .and_then(|id| self.element_by_id(id))
        else {
            return Ok(Vec::new());
        };
        if !self.is_html(list, "datalist")? {
            return Ok(Vec::new());
        }
        let mut found: Vec<Suggestion> = Vec::new();
        let mut stack = self.children(list)?;
        stack.reverse();
        while let Some(child) = stack.pop() {
            if self.is_html(child, "option")? {
                if self.attribute(child, "disabled")?.is_some() {
                    continue;
                }
                let text = collapsed(&self.text_content(child)?);
                let label = self.attribute(child, "label")?.map(str::to_owned);
                let (value, label) = match self.attribute(child, "value")? {
                    Some(value) => (value.to_owned(), label.unwrap_or(text)),
                    None => (text, label.unwrap_or_default()),
                };
                let label = if label == value { String::new() } else { label };
                let suggestion = Suggestion { value, label };
                if !suggestion.value.is_empty() && !found.contains(&suggestion) {
                    found.push(suggestion);
                }
                continue;
            }
            let mut children = self.children(child)?;
            children.reverse();
            stack.extend(children);
        }
        Ok(found)
    }

    /// Whether a point, in CSS pixels, is on the picker indicator of a field
    /// with a `list`.
    pub fn list_indicator_at(
        &mut self,
        handle: NodeHandle,
        x: f32,
        y: f32,
    ) -> Result<bool, EngineError> {
        let Some(bounds) = self.bounds(handle)? else {
            return Ok(false);
        };
        let node = self.resolve(handle)?;
        let indicator = self
            .reveal_fragment(node)
            .and_then(|fragment| div_layout::spin_button::list_indicator(&self.document, fragment));
        let Some(([left, top, right, bottom], _)) = indicator else {
            return Ok(false);
        };
        let css = |value: f32| self.css_px(f64::from(value)) as f32;
        let (across, down) = (x - bounds.x, y - bounds.y);
        Ok((css(left)..css(right)).contains(&across) && down >= css(top) && down < css(bottom))
    }
}
