//! The suggestions of a text field with a `list` (HTML "The datalist
//! element"): a list below the field that typing filters, the arrows walk,
//! Enter or a click takes from, and Escape closes. Keys the list doesn't use
//! go on to the field. The field's picker indicator opens every suggestion.
//!
//! Pinned Windows Chromium 147 draws the indicator while the field is
//! hovered or focused (`tests/fidelity/fixtures/datalist-v1`); its headless
//! mode has no suggestion list, so the list's look and filtering are Div's
//! own (docs/progress/datalist-2026-12-25.md).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use div_engine::{NodeHandle, SelectionDirection, Suggestion, TextEntry};

use super::{After, Anchor, Closing, Content, Popup, PopupKey};
use crate::document::Document;
use crate::events::InputType;
use crate::pointer::PointerInputKind;
use crate::{Element, Error};

/// The most rows the list shows at once.
const ROWS: usize = 12;

/// The suggestions whose value or label holds `typed`, case aside; all of
/// them for an empty field.
fn matching(all: Vec<Suggestion>, typed: &str) -> Vec<Suggestion> {
    let typed = typed.to_lowercase();
    all.into_iter()
        .filter(|suggestion| {
            suggestion.value.to_lowercase().contains(&typed)
                || suggestion.label.to_lowercase().contains(&typed)
        })
        .collect()
}

/// An open list of suggestions.
struct SuggestionList {
    suggestions: Vec<Suggestion>,
    elements: RefCell<Vec<Element>>,
    /// The highlighted suggestion.
    at: Cell<Option<usize>>,
}

impl SuggestionList {
    fn highlight(&self, popup: &Popup, at: Option<usize>) -> Result<(), Error> {
        self.at.set(at);
        for (index, element) in self.elements.borrow().iter().enumerate() {
            if at == Some(index) {
                element.set_attribute("data-on", "")?;
                popup.reveal(element)?;
            } else {
                element.remove_attribute("data-on")?;
            }
        }
        Ok(())
    }
}

impl Content for SuggestionList {
    fn takes_key(&self, key: &PopupKey<'_>) -> bool {
        !key.alt()
            && (key.is(27, "Escape")
                || key.is(38, "ArrowUp")
                || key.is(40, "ArrowDown")
                || key.is(33, "PageUp")
                || key.is(34, "PageDown")
                || key.is(13, "Enter") && self.at.get().is_some())
    }

    fn key(&self, popup: &Popup, key: &PopupKey<'_>) -> Result<After, Error> {
        if key.is(27, "Escape") {
            return Ok(After::Close(Closing::Key));
        }
        if key.is(13, "Enter") {
            return Ok(After::Close(Closing::Chosen));
        }
        let last = self.suggestions.len().saturating_sub(1);
        let page = ROWS - 1;
        let at = self.at.get();
        // Up from the first goes back to what was typed.
        let to = if key.is(40, "ArrowDown") {
            Some(at.map_or(0, |at| (at + 1).min(last)))
        } else if key.is(38, "ArrowUp") {
            match at {
                None => Some(last),
                Some(0) => None,
                Some(at) => Some(at - 1),
            }
        } else if key.is(34, "PageDown") {
            Some(at.map_or(0, |at| (at + page).min(last)))
        } else {
            Some(at.map_or(0, |at| at.saturating_sub(page)))
        };
        self.highlight(popup, to)?;
        Ok(After::Stay)
    }

    fn pointer(
        &self,
        popup: &Popup,
        kind: PointerInputKind,
        part: Option<&str>,
        _at: (f32, f32),
    ) -> Result<After, Error> {
        let row = part
            .and_then(|part| part.parse::<usize>().ok())
            .filter(|row| *row < self.suggestions.len());
        if row.is_some() && row != self.at.get() {
            self.highlight(popup, row)?;
        }
        Ok(match (kind, row) {
            (PointerInputKind::Up, Some(_)) => After::Close(Closing::Chosen),
            _ => After::Stay,
        })
    }

    fn closed(&self, popup: &Popup, why: Closing) -> Result<(), Error> {
        let (Some(field), Some(at)) = (popup.owner, self.at.get()) else {
            return Ok(());
        };
        if why == Closing::Chosen && popup.page.target_is_live(field)? {
            popup
                .page
                .take_suggestion(field, &self.suggestions[at].value)?;
        }
        Ok(())
    }
}

impl Document {
    /// Whether the open popup is the suggestion list of `field`.
    fn suggestions_open(&self, field: NodeHandle) -> bool {
        self.top_popup()
            .is_some_and(|popup| popup.owner == Some(field))
    }

    /// The suggestions of `field` for what it holds.
    fn suggestions_for(&self, field: NodeHandle, all: bool) -> Result<Vec<Suggestion>, Error> {
        let (suggestions, typed) = self.with_engine(|engine| {
            Ok::<_, div_engine::EngineError>((
                engine.datalist_suggestions(field)?,
                engine.control_value(field)?.unwrap_or_default(),
            ))
        })??;
        Ok(if all {
            suggestions
        } else {
            matching(suggestions, &typed)
        })
    }

    /// The user edited `field`: show the suggestions for its new text, or
    /// none for an empty field.
    pub(crate) fn refresh_suggestions(&self, field: NodeHandle) -> Result<(), Error> {
        let open = self.suggestions_open(field);
        let typed = self.with_engine(|engine| engine.control_value(field))??;
        let suggestions = if typed.as_deref().unwrap_or_default().is_empty() {
            Vec::new()
        } else {
            self.suggestions_for(field, false)?
        };
        if open {
            self.close_popups(Closing::Dismissed)?;
        }
        if !suggestions.is_empty() {
            self.open_suggestions(field, suggestions)?;
        }
        Ok(())
    }

    /// ArrowDown or ArrowUp in a focused field with suggestions opens them,
    /// after its keydown. Returns whether it did.
    pub(crate) fn suggestions_key(&self, key: &str) -> Result<bool, Error> {
        if key != "ArrowDown" && key != "ArrowUp" {
            return Ok(false);
        }
        let Some(field) = self.with_engine(|engine| engine.focused())? else {
            return Ok(false);
        };
        let suggestions = self.suggestions_for(field, false)?;
        if suggestions.is_empty() {
            return Ok(false);
        }
        self.open_suggestions(field, suggestions)?;
        Ok(true)
    }

    /// A press on the picker indicator of a field opens all its suggestions.
    pub(crate) fn press_list_indicator(
        &self,
        field: NodeHandle,
        (x, y): (f32, f32),
    ) -> Result<(), Error> {
        if !self.with_engine_mut(|engine| engine.list_indicator_at(field, x, y))?
            || self.closed_by_this_press(field)
        {
            return Ok(());
        }
        let suggestions = self.suggestions_for(field, true)?;
        if !suggestions.is_empty() {
            self.open_suggestions(field, suggestions)?;
        }
        Ok(())
    }

    fn open_suggestions(
        &self,
        field: NodeHandle,
        suggestions: Vec<Suggestion>,
    ) -> Result<(), Error> {
        self.update_all()?;
        let Some(anchor) = self
            .with_engine_mut(|engine| engine.client_rects(field))?
            .first()
            .copied()
        else {
            return Ok(());
        };
        let dark = self.with_engine(|engine| engine.is_dark(field))??;
        let list = Rc::new(SuggestionList {
            suggestions,
            elements: RefCell::default(),
            at: Cell::new(None),
        });
        let content: Rc<dyn Content> = list.clone();
        self.open_popup(Some(field), Anchor::Below(anchor), dark, content, |popup| {
            let mut elements = Vec::with_capacity(list.suggestions.len());
            for (index, suggestion) in list.suggestions.iter().enumerate() {
                let row = popup.part("row suggestion", "", &index.to_string())?;
                let value = popup.element("value", &format!("{}\u{200b}", suggestion.value))?;
                row.append_child(&value)?;
                if !suggestion.label.is_empty() {
                    row.append_child(&popup.element("hint", &suggestion.label)?)?;
                }
                elements.push(row);
            }
            popup.show(&elements)?;
            if elements.len() > ROWS {
                popup.document.update_all()?;
                if let [Some(first), Some(after)] = [
                    elements[0].bounding_rect()?,
                    elements[ROWS].bounding_rect()?,
                ] {
                    popup.most_height.set(after.y - first.y + 2.0);
                }
            }
            *list.elements.borrow_mut() = elements;
            Ok(())
        })?;
        Ok(())
    }

    /// Put a suggestion in its field as the user's edit: `beforeinput` and
    /// `input` of the kind `insertReplacementText`.
    fn take_suggestion(&self, field: NodeHandle, value: &str) -> Result<(), Error> {
        let input_type = InputType::InsertReplacementText;
        if !self.before_edit(field, input_type, Some(value), false)? {
            return Ok(());
        }
        let edit = self.mutate_control(field, false, |engine| {
            // All of the text that shows: the value of an email field leaves
            // the spaces around it out.
            let length = engine
                .control_state(field)?
                .map_or(0, |state| state.value.len());
            engine.set_selection_range(field, 0, length, SelectionDirection::Forward)?;
            engine.enter_text(field, value, TextEntry::Typed)
        })?;
        if edit.edited {
            self.after_edit(field, input_type, Some(value), false)?;
        }
        Ok(())
    }
}
