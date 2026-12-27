//! What `:user-valid`, `:user-invalid`, `:in-range`, `:out-of-range`,
//! `:default` and `:dir()` ask of an element (HTML, "Pseudo-classes", and
//! "The dir attribute").

use div_dom::{ElementTag, Namespace, NodeId};
use div_style::Direction;
use div_text::{BidiParagraph, TextDirection};

use crate::{Engine, EngineError, NodeHandle};

/// The direction of the first character of `text` that has one. The
/// paragraph takes that of its first strong character, and left to right
/// without one, so a right-to-left mark at the end tells the two apart.
/// HTML's search goes into isolates, which a paragraph's passes over.
fn first_strong_direction(text: &str) -> Option<Direction> {
    let isolate = |one: &char| matches!(one, '\u{2066}'..='\u{2069}');
    let mut rest = text.chars().filter(|one| !isolate(one)).peekable();
    // The start says it for nearly every text, however long.
    while rest.peek().is_some() {
        let found = strong_direction(rest.by_ref().take(64).collect());
        if found.is_some() {
            return found;
        }
    }
    None
}

/// [`first_strong_direction`] of a text without isolates.
fn strong_direction(mut text: String) -> Option<Direction> {
    // Most text says it with its first letter.
    let may_have = |one: &char| one.is_ascii_alphabetic() || !one.is_ascii();
    if text.chars().find(may_have)?.is_ascii() {
        return Some(Direction::Ltr);
    }
    if BidiParagraph::new(&text, None).base_direction() == TextDirection::Rtl {
        return Some(Direction::Rtl);
    }
    text.push('\u{200F}');
    match BidiParagraph::new(&text, None).base_direction() {
        TextDirection::Rtl => None,
        TextDirection::Ltr => Some(Direction::Ltr),
    }
}

/// The states of the `dir` attribute.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DirState {
    Is(Direction),
    Auto,
}

impl Engine {
    /// Note that the user changed `control`'s value, or its checkedness or
    /// selection: from now on it is `:user-valid` or `:user-invalid`. Call it
    /// before the `change` event.
    pub fn note_user_change(&mut self, control: NodeHandle) -> Result<(), EngineError> {
        // Moving a slider and stepping a number don't count in Chrome 147
        // (`selectors-cascade-v1`). A number that the user types does, once
        // [`commit_text_edit`](Self::commit_text_edit) takes it.
        if !matches!(self.input_type(control)?, Some("range" | "number")) {
            self.set_user_validity(control, true);
        }
        Ok(())
    }

    /// Note that the user or a program submits `form`, valid or not: all its
    /// controls are `:user-valid` or `:user-invalid` from now on.
    pub fn note_submission(&mut self, form: NodeHandle) -> Result<(), EngineError> {
        for control in self.form_controls(form)? {
            self.set_user_validity(control, true);
        }
        Ok(())
    }

    pub(crate) fn set_user_validity(&mut self, control: NodeHandle, known: bool) {
        let Some(state) = self.controls.get_mut(&control.index) else {
            return;
        };
        if state.user_validity != known {
            state.user_validity = known;
            self.note_selector_state_change();
        }
    }

    /// Whether a field, box or select that the user has changed satisfies its
    /// constraints; `None` for any other element.
    pub(crate) fn user_validity(&self, element: NodeHandle) -> Result<Option<bool>, EngineError> {
        let changed = self
            .control(element)
            .is_some_and(|control| control.user_validity);
        let kind = matches!(
            self.element_tag(element)?,
            ElementTag::Input | ElementTag::TextArea | ElementTag::Select
        );
        if !changed || !kind || !self.will_validate(element)? {
            return Ok(None);
        }
        Ok(Some(self.validity(element)?.valid()))
    }

    /// Whether a field with a `min` or `max` holds a value between them, or
    /// none; `None` for any other element. A slider always has both, and its
    /// value is always between them.
    pub(crate) fn is_in_range(&self, element: NodeHandle) -> Result<Option<bool>, EngineError> {
        let Some(kind) = self.input_type(element)? else {
            return Ok(None);
        };
        let limited = match kind {
            "range" => true,
            "number" | "date" | "month" | "week" | "time" | "datetime-local" => {
                let (min, max, ..) = self.scale_limits(element, kind)?;
                min.is_some() || max.is_some()
            }
            _ => false,
        };
        if !limited || !self.will_validate(element)? {
            return Ok(None);
        }
        Ok(Some(!self.is_beyond_limits(element)?))
    }

    /// Whether the element is its form's default button, or a box or option
    /// whose markup checks or selects it.
    pub(crate) fn is_default_control(&self, element: NodeHandle) -> Result<bool, EngineError> {
        if self.namespace(element)? != Some(Namespace::Html) {
            return Ok(false);
        }
        if self.element_tag(element)? == ElementTag::Option {
            return Ok(self
                .control(element)
                .is_some_and(|option| option.default_selected));
        }
        if matches!(self.input_type(element)?, Some("checkbox" | "radio")) {
            return Ok(self.attribute(element, "checked")?.is_some());
        }
        if !self.is_submit_button(element)? {
            return Ok(false);
        }
        let Some(form) = self.associated_form(element)? else {
            return Ok(false);
        };
        Ok(self.default_button(form)? == Some(element))
    }

    fn dir_state(&self, node: NodeId) -> Option<DirState> {
        let data = self.document.node(node);
        if data.namespace != Namespace::Html {
            return None;
        }
        let value = data.plain_attribute("dir")?;
        if value.eq_ignore_ascii_case("ltr") {
            Some(DirState::Is(Direction::Ltr))
        } else if value.eq_ignore_ascii_case("rtl") {
            Some(DirState::Is(Direction::Rtl))
        } else if value.eq_ignore_ascii_case("auto") {
            Some(DirState::Auto)
        } else {
            None
        }
    }

    /// The element's directionality, which comes from `dir` attributes and
    /// not from the `direction` property.
    pub(crate) fn directionality(&self, element: NodeHandle) -> Result<Direction, EngineError> {
        let mut current = Some(element);
        while let Some(handle) = current {
            let node = self.resolve(handle)?;
            let data = self.document.node(node);
            let is_html = data.namespace == Namespace::Html;
            match self.dir_state(node) {
                Some(DirState::Is(direction)) => return Ok(direction),
                Some(DirState::Auto) => return self.auto_direction(handle),
                None if is_html && data.local_name() == Some("bdi") => {
                    return self.auto_direction(handle)
                }
                None if self.input_type(handle)? == Some("tel") => return Ok(Direction::Ltr),
                None => current = self.parent(handle)?,
            }
        }
        Ok(Direction::Ltr)
    }

    /// `dir=auto`: the direction of a field's value, or of the element's
    /// text; left to right when neither has one.
    fn auto_direction(&self, element: NodeHandle) -> Result<Direction, EngineError> {
        if let Some(known) = self.tree_answers.direction(element) {
            return Ok(known);
        }
        let is_field = match self.input_type(element)? {
            Some(kind) => matches!(
                kind,
                "text"
                    | "search"
                    | "tel"
                    | "url"
                    | "email"
                    | "password"
                    | "submit"
                    | "reset"
                    | "button"
                    | "hidden"
            ),
            None => self.element_tag(element)? == ElementTag::TextArea,
        };
        let found = if is_field {
            first_strong_direction(&self.control_value(element)?.unwrap_or_default())
        } else {
            self.text_direction(self.resolve(element)?)
        };
        let found = found.unwrap_or(Direction::Ltr);
        self.tree_answers.keep_direction(element, found);
        Ok(found)
    }

    /// The direction of the first text in `parent` that has one. `dir=auto`
    /// there looks at all text but that of an element with a direction of its
    /// own, of code and of a text box.
    fn text_direction(&self, parent: NodeId) -> Option<Direction> {
        let mut rest = vec![self.document.children(parent)];
        while let Some(children) = rest.last_mut() {
            let Some(child) = children.next() else {
                rest.pop();
                continue;
            };
            let data = self.document.node(child);
            if data.pseudo_kind.is_some() {
                continue;
            }
            if data.tag == ElementTag::Text {
                match first_strong_direction(data.text.as_deref().unwrap_or_default()) {
                    None => continue,
                    found => return found,
                }
            }
            let apart = data.namespace == Namespace::Html
                && (matches!(
                    data.local_name(),
                    Some("bdi" | "script" | "style" | "textarea")
                ) || self.dir_state(child).is_some());
            if !apart {
                rest.push(self.document.children(child));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_letter_with_a_direction_decides() {
        assert_eq!(first_strong_direction("12 abc"), Some(Direction::Ltr));
        assert_eq!(
            first_strong_direction("12 \u{5D0} abc"),
            Some(Direction::Rtl)
        );
        assert_eq!(first_strong_direction("12 !"), None);
        assert_eq!(first_strong_direction(""), None);
        assert_eq!(
            first_strong_direction("\n\u{2068}\u{5D0}\u{2069} \u{E9}"),
            Some(Direction::Rtl)
        );
        assert_eq!(
            first_strong_direction("\u{E9}t\u{E9}"),
            Some(Direction::Ltr)
        );
        assert_eq!(first_strong_direction("\u{200F}abc"), Some(Direction::Rtl));
        let late = format!("{}\u{5D0} abc", "1 \u{2013} ".repeat(100));
        assert_eq!(first_strong_direction(&late), Some(Direction::Rtl));
    }
}
