//! A search field's clear button, Escape and Enter, as pinned Windows
//! Chromium 147 handles them (`tests/fidelity/fixtures/form-extras-v1`,
//! `search`):
//!
//! - A press that starts on the clear button, which shows while the field
//!   has a value and is hovered or focused, empties it after its `click`, then
//!   sends `input` and `search`. The press focuses the field first, so a
//!   field without the focus clears too.
//! - Escape empties a field with a value and sends `input` and `search`.
//! - Enter sends `search`.
//!
//! `search` bubbles and can't be cancelled.

use div_engine::NodeHandle;

use crate::{Document, Error, Event, Modifiers};

impl Document {
    /// The main button went down at `(x, y)` on `target`: remember a press
    /// on a search field's clear button.
    pub(crate) fn press_search_cancel(
        &self,
        target: NodeHandle,
        (x, y): (f32, f32),
    ) -> Result<(), Error> {
        let on = self.with_engine_mut(|engine| engine.search_cancel_at(target, x, y))?;
        self.inner.search_cancel_press.set(on.then_some(target));
        Ok(())
    }

    /// After the `click` of a press that began on the clear button and ends
    /// on it: empty the field.
    pub(crate) fn click_search_cancel(
        &self,
        target: NodeHandle,
        click: &Event,
    ) -> Result<bool, Error> {
        if self.inner.search_cancel_press.take() != Some(target) {
            return Ok(false);
        }
        let (x, y) = (click.mouse_x, click.mouse_y);
        if !self.with_engine_mut(|engine| engine.search_cancel_at(target, x, y))? {
            return Ok(false);
        }
        self.clear_search(target)?;
        Ok(true)
    }

    /// Escape and Enter in the focused search field, after their keydown.
    /// Returns whether the key did something.
    pub(crate) fn search_field_key(&self, key: &str) -> Result<bool, Error> {
        let Some(field) = self.with_engine(|engine| engine.focused())? else {
            return Ok(false);
        };
        if self.with_engine(|engine| engine.input_kind(field))?? != Some("search") {
            return Ok(false);
        }
        match key {
            "Escape" => {
                let clears = self.with_engine(|engine| {
                    Ok::<_, div_engine::EngineError>(
                        engine.is_changeable(field)?
                            && !engine.control_value(field)?.unwrap_or_default().is_empty(),
                    )
                })??;
                if clears {
                    self.clear_search(field)?;
                }
                Ok(clears)
            }
            "Enter" => {
                self.dispatch_search(field)?;
                Ok(false)
            }
            _ => Ok(false),
        }
    }

    fn clear_search(&self, field: NodeHandle) -> Result<(), Error> {
        self.set_control_value(field, "")?;
        self.dispatch_to(field, &Event::keyboard("input", 0, None, Modifiers::NONE))?;
        self.dispatch_search(field)
    }

    fn dispatch_search(&self, field: NodeHandle) -> Result<(), Error> {
        if self.target_is_live(field)? {
            self.dispatch_to(field, &Event::keyboard("search", 0, None, Modifiers::NONE))?;
        }
        Ok(())
    }
}
