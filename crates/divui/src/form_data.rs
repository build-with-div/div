//! What a form sends, and whether its controls are valid: the DOM's
//! `FormData`, constraint validation, and a form's reset as its controls see
//! it.
//!
//! The entry list, the flags, the messages and the `invalid` events are the
//! ones recorded from pinned Chromium 147 in
//! `tests/fidelity/fixtures/form-data-v1/chromium-linux.json`, which
//! `tests/form_data_oracle.rs` replays.

use super::Document;
use crate::element::Element;
use crate::events::Event;
use crate::style::Error;
use div_dom::ElementTag;
use div_engine::{NodeHandle, Validity};
use std::cell::{Cell, RefCell};
use std::fmt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// A form's names and values, in the order of its controls, as the DOM's
/// `FormData`. One name can have several values.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FormData {
    entries: Vec<(String, String)>,
    files: Vec<(String, PathBuf)>,
}

impl FormData {
    /// The files chosen in the file inputs called `name`. Their entries in
    /// the form data have the files' names as values; a file input without a
    /// file has one empty entry.
    pub fn files<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Path> {
        self.files
            .iter()
            .filter(move |(entry, _)| entry == name)
            .map(|(_, file)| file.as_path())
    }

    /// The first value of `name`.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.iter()
            .find_map(|(entry, value)| (entry == name).then_some(value))
    }

    /// Every value of `name`.
    pub fn get_all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        self.iter()
            .filter_map(move |(entry, value)| (entry == name).then_some(value))
    }

    /// Whether `name` has a value. An unchecked box has none.
    pub fn has(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    /// Add a value after the others.
    pub fn append(&mut self, name: impl Into<String>, value: impl Into<String>) {
        self.entries.push((name.into(), value.into()));
    }

    /// The names and values in order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
    }
}

type ResetCallback = Rc<dyn Fn()>;

/// The controls that asked to hear of their form's reset.
#[derive(Default)]
pub(super) struct ResetCallbacks {
    registered: RefCell<Vec<(NodeHandle, ResetCallback)>>,
    /// How many to hold before those of dead controls are looked for.
    prune_at: Cell<usize>,
}

impl fmt::Debug for ResetCallbacks {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "ResetCallbacks({})",
            self.registered.borrow().len()
        )
    }
}

impl Document {
    /// Fire `invalid` on each control of `form` that breaks a constraint.
    /// Returns whether there was none, and the controls whose event no
    /// listener cancelled.
    fn check_form(&self, form: NodeHandle) -> Result<(bool, Vec<NodeHandle>), Error> {
        let invalid = self.with_engine(|engine| engine.invalid_controls(form))??;
        let mut unhandled = Vec::new();
        for &control in &invalid {
            // A listener may have destroyed a later control.
            if self.target_is_live(control)? && !self.fire_invalid(control)? {
                unhandled.push(control);
            }
        }
        Ok((invalid.is_empty(), unhandled))
    }

    /// Whether a listener cancelled the control's `invalid`.
    fn fire_invalid(&self, control: NodeHandle) -> Result<bool, Error> {
        let event = Event::new("invalid", false, true);
        self.dispatch_to(control, &event)?;
        Ok(event.default_prevented())
    }

    /// Focus the first of `controls` that can take the focus.
    fn report_invalid(&self, controls: &[NodeHandle]) -> Result<(), Error> {
        for &control in controls {
            if self.target_is_live(control)?
                && self.with_engine(|engine| engine.can_take_focus(control))?
            {
                return self.focus_element(control);
            }
        }
        Ok(())
    }

    /// Whether a submission of `form` may go on: validation is off, or every
    /// control is valid. If not, the first invalid control has the focus.
    pub(super) fn submission_is_valid(
        &self,
        form: NodeHandle,
        submitter: Option<NodeHandle>,
    ) -> Result<bool, Error> {
        if !self.with_engine(|engine| engine.submission_validates(form, submitter))?? {
            return Ok(true);
        }
        let (valid, unhandled) = self.check_form(form)?;
        if !valid {
            self.report_invalid(&unhandled)?;
        }
        Ok(valid)
    }

    /// Drop the callbacks of controls that are gone, once there may be as many
    /// as of live ones.
    fn forget_dead_reset_callbacks(&self) {
        let callbacks = &self.inner.form_events.reset_callbacks;
        let mut registered = callbacks.registered.borrow_mut();
        if registered.len() < callbacks.prune_at.get().max(64) {
            return;
        }
        let (live, dead): (Vec<_>, Vec<_>) = registered
            .drain(..)
            .partition(|(control, _)| self.target_is_live(*control).unwrap_or(true));
        callbacks.prune_at.set(live.len() * 2);
        *registered = live;
        // A capture's `Drop` may use the document.
        drop(registered);
        drop(dead);
    }

    /// Take every callback, for the caller to drop: the document ends.
    pub(crate) fn take_reset_callbacks(&self) -> Vec<(NodeHandle, Rc<dyn Fn()>)> {
        let callbacks = &self.inner.form_events.reset_callbacks;
        let registered = callbacks.registered.try_borrow_mut();
        registered
            .map(|mut registered| std::mem::take(&mut *registered))
            .unwrap_or_default()
    }

    /// Tell the controls of `form` that it was reset.
    pub(super) fn run_reset_callbacks(&self, form: NodeHandle) -> Result<(), Error> {
        let callbacks = {
            let mut registered = self
                .inner
                .form_events
                .reset_callbacks
                .registered
                .borrow_mut();
            let mut live = Vec::with_capacity(registered.len());
            for (control, callback) in registered.drain(..) {
                if self.target_is_live(control)? {
                    live.push((control, callback));
                }
            }
            *registered = live;
            registered.clone()
        };
        for (control, callback) in callbacks {
            if self.target_is_live(control)?
                && self.with_engine(|engine| engine.associated_form(control))?? == Some(form)
            {
                crate::with_document(self, || callback());
            }
        }
        Ok(())
    }
}

/// Form data and constraint validation. The methods that name a form return
/// `Err(Error::InvalidArgument("not a form"))` on another element, and the
/// others `EngineError::NotAControl` on one that isn't a form control.
impl Element {
    /// What submitting the form sends, as the DOM's
    /// `new FormData(form, submitter)`. Give a `submit` event's
    /// [`Event::submitter`] to include the button that was pressed.
    pub fn form_data(&self, submitter: Option<&Element>) -> Result<FormData, Error> {
        self.require_form()?;
        let submitter = self.require_submitter(submitter)?;
        Ok(FormData {
            entries: self
                .document
                .with_engine(|engine| engine.form_entries(self.handle, submitter))??,
            files: self
                .document
                .with_engine(|engine| engine.form_files(self.handle))??,
        })
    }

    /// Whether the control takes part in validation, as the DOM's
    /// `willValidate`. Disabled, read-only and hidden ones don't.
    pub fn will_validate(&self) -> Result<bool, Error> {
        Ok(self
            .document
            .with_engine(|engine| engine.will_validate(self.handle))??)
    }

    /// Which constraints the control breaks, as the DOM's `validity`.
    pub fn validity(&self) -> Result<Validity, Error> {
        Ok(self
            .document
            .with_engine(|engine| engine.validity(self.handle))??)
    }

    /// The message a browser would show for the control, as the DOM's
    /// `validationMessage`: Chromium's English text or the one given to
    /// [`Self::set_custom_validity`], and empty when the control is valid.
    pub fn validation_message(&self) -> Result<String, Error> {
        Ok(self
            .document
            .with_engine(|engine| engine.validation_message(self.handle))??)
    }

    /// Make the control invalid with a message of the application's own, as
    /// the DOM's `setCustomValidity`. An empty message makes it valid again,
    /// apart from its other constraints.
    pub fn set_custom_validity(&self, message: &str) -> Result<(), Error> {
        self.document
            .with_engine_mut(|engine| engine.set_custom_validity(self.handle, message))
    }

    /// Whether the control, or every control of the form, is valid, as the
    /// DOM's `checkValidity()`. Each one that isn't gets an `invalid` event.
    pub fn check_validity(&self) -> Result<bool, Error> {
        Ok(self.check()?.0)
    }

    /// As [`Self::check_validity`], and then focus the first invalid control
    /// whose `invalid` no listener cancelled, as the DOM's
    /// `reportValidity()`. Div shows no message; an application shows
    /// [`Self::validation_message`] where it fits.
    pub fn report_validity(&self) -> Result<bool, Error> {
        let (valid, unhandled) = self.check()?;
        self.document.report_invalid(&unhandled)?;
        Ok(valid)
    }

    fn check(&self) -> Result<(bool, Vec<NodeHandle>), Error> {
        if self.kind()? == ElementTag::Form {
            return self.document.check_form(self.handle);
        }
        if !self.will_validate()? || self.validity()?.valid() {
            return Ok((true, Vec::new()));
        }
        let handled = self.document.fire_invalid(self.handle)?;
        let unhandled = if handled {
            Vec::new()
        } else {
            vec![self.handle]
        };
        Ok((false, unhandled))
    }

    /// Run `callback` after each reset of the form that owns this control,
    /// when the controls have their defaults back, as a custom element's
    /// `formResetCallback`. A cancelled reset doesn't run it. It lasts as
    /// long as the control.
    pub fn on_form_reset(&self, callback: impl Fn() + 'static) -> Result<(), Error> {
        self.document
            .with_engine(|engine| engine.associated_form(self.handle))??;
        self.document.forget_dead_reset_callbacks();
        let callbacks = &self.document.inner.form_events.reset_callbacks;
        let mut registered = callbacks.registered.borrow_mut();
        registered.push((self.handle, Rc::new(callback)));
        Ok(())
    }
}
