//! Form submission and reset: the `submit` and `reset` events, implicit
//! submission with Enter, and the `<form>` methods.
//!
//! Div has no navigation. A `submit` event is where an application sends its
//! data; when no listener cancels it, the submission simply ends. The one
//! default action is that of `method="dialog"`, which closes the dialog
//! around the form with the submitter's value.
//!
//! The behavior is the one recorded from pinned Chromium 147 in
//! `tests/fidelity/fixtures/forms-activation-v1/chromium-linux.json`, which
//! `tests/forms_activation_oracle.rs` replays:
//!
//! - `submit` bubbles and can be cancelled. It fires after the submit
//!   button's `click`, on a form in the document only. While a form's
//!   `submit` runs, submitting that form again does nothing.
//! - Enter acts on its `keypress`. A text field fires `beforeinput`, then
//!   `change` when it holds an edit, and then the form's first submit button
//!   gets a `click`, even when it isn't rendered. A disabled first button
//!   submits nothing. A form without submit buttons submits, with no
//!   submitter, from its only text field.
//! - `reset` bubbles and can be cancelled. The controls change after it, and
//!   fire neither `input` nor `change`.
//!
//! An invalid form doesn't submit (`form_data.rs`).
//!
//! Not modelled: the `formdata` event, and the click position that an
//! `<input type="image">` gives as a dialog's return value.

use super::Document;
use crate::element::Element;
use crate::events::{Event, InputType, Modifiers};
use crate::style::Error;
use div_dom::ElementTag;
use div_engine::{Engine, EngineError, EnterKeyAction, ImplicitSubmission, NodeHandle};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

const NOT_A_FORM: &str = "not a form";
const NOT_A_SUBMIT_BUTTON: &str = "the submitter is not a submit button";
const NOT_THE_FORMS_SUBMITTER: &str = "the submitter belongs to another form or to none";

/// The forms whose `submit` or `reset` event is being dispatched.
#[derive(Debug, Default)]
pub(super) struct FormEvents {
    submitting: RefCell<HashSet<NodeHandle>>,
    resetting: RefCell<HashSet<NodeHandle>>,
    pub(super) reset_callbacks: super::form_data::ResetCallbacks,
    /// The defaults of the `output` elements that code gave a value
    /// (`output_element.rs`).
    pub(super) output_defaults: RefCell<HashMap<NodeHandle, String>>,
}

/// Keeps a form in one of [`FormEvents`]' sets, also through a panic.
struct FormEventScope<'a> {
    forms: &'a RefCell<HashSet<NodeHandle>>,
    form: NodeHandle,
}

impl<'a> FormEventScope<'a> {
    /// `None` when the form's event is already being dispatched.
    fn enter(forms: &'a RefCell<HashSet<NodeHandle>>, form: NodeHandle) -> Option<Self> {
        let entered = forms.borrow_mut().insert(form);
        entered.then(|| Self { forms, form })
    }
}

impl Drop for FormEventScope<'_> {
    fn drop(&mut self) {
        self.forms.borrow_mut().remove(&self.form);
    }
}

impl Document {
    /// Submit `form`: fire `submit`, and unless it is cancelled close the
    /// dialog that a `method="dialog"` submission is for.
    pub(super) fn submit_form(
        &self,
        form: NodeHandle,
        submitter: Option<NodeHandle>,
    ) -> Result<(), Error> {
        if !self.with_engine(|engine| engine.is_connected(form))?? {
            return Ok(());
        }
        let event = {
            let Some(_scope) = FormEventScope::enter(&self.inner.form_events.submitting, form)
            else {
                return Ok(());
            };
            if !self.submission_is_valid(form, submitter)? {
                return Ok(());
            }
            let event = Event::submit(
                submitter
                    .map(|submitter| Element::from_handle(self.clone(), submitter).downgrade()),
            );
            self.dispatch_to(form, &event)?;
            event
        };
        if event.default_prevented() || !self.target_is_live(form)? {
            return Ok(());
        }
        let submitter = match submitter {
            Some(submitter) if self.target_is_live(submitter)? => Some(submitter),
            _ => None,
        };
        let close = self.with_engine(|engine| dialog_submission(engine, form, submitter))??;
        let Some((dialog, return_value)) = close else {
            return Ok(());
        };
        Element::from_handle(self.clone(), dialog).close(return_value.as_deref())
    }

    /// Reset `form`: fire `reset`, and unless it is cancelled give its
    /// controls their defaults back.
    pub(super) fn reset_form(&self, form: NodeHandle) -> Result<(), Error> {
        let event = Event::new("reset", true, true);
        {
            let Some(_scope) = FormEventScope::enter(&self.inner.form_events.resetting, form)
            else {
                return Ok(());
            };
            self.dispatch_to(form, &event)?;
        }
        if event.default_prevented() || !self.target_is_live(form)? {
            return Ok(());
        }
        self.with_engine_mut(|engine| engine.reset_form_controls(form))?;
        self.reset_outputs(form)?;
        self.run_reset_callbacks(form)
    }

    /// The default action of Enter's `keypress` in the focused `target`.
    pub(super) fn enter_key_default(
        &self,
        target: NodeHandle,
        key_code: i32,
        key_text: Option<&str>,
        modifiers: Modifiers,
    ) -> Result<(), Error> {
        if !self.target_is_live(target)? || self.with_engine(Engine::focused)? != Some(target) {
            return Ok(());
        }
        // Ctrl+Enter edits nothing, but it still submits.
        let edits = !modifiers.contains(Modifiers::CTRL);
        match self.with_engine(|engine| engine.enter_key_action(target))?? {
            EnterKeyAction::None => Ok(()),
            EnterKeyAction::Click => self.dispatch_keyboard_click(target, modifiers),
            EnterKeyAction::OpenDetails { summary } => {
                self.dispatch_keyboard_click(summary, modifiers)
            }
            EnterKeyAction::LineBreak if edits => self.enter_line_break(),
            EnterKeyAction::LineBreak => Ok(()),
            EnterKeyAction::Submit { text_field } => {
                if text_field && edits && self.is_editable_target(target)? {
                    let before = Event::input(
                        "beforeinput",
                        key_code,
                        key_text,
                        modifiers,
                        InputType::InsertLineBreak,
                        None,
                        false,
                    );
                    self.dispatch_to(target, &before)?;
                    if before.default_prevented() || !self.target_is_live(target)? {
                        return Ok(());
                    }
                }
                self.commit_text_edit(target)?;
                // A `change` listener may have moved the field to another
                // form or destroyed it.
                if !self.target_is_live(target)? {
                    return Ok(());
                }
                match self.with_engine(|engine| engine.implicit_submission(target))?? {
                    None => Ok(()),
                    Some(ImplicitSubmission::Click(button)) => {
                        self.dispatch_keyboard_click(button, modifiers)
                    }
                    Some(ImplicitSubmission::Submit(form)) => self.submit_form(form, None),
                }
            }
        }
    }
}

/// The open dialog that submitting `form` closes, with its return value: the
/// nearest one around the form, when the submitter's `formmethod`, or
/// without that the form's `method`, is `dialog`.
fn dialog_submission(
    engine: &Engine,
    form: NodeHandle,
    submitter: Option<NodeHandle>,
) -> Result<Option<(NodeHandle, Option<String>)>, EngineError> {
    let mut method = None;
    let mut return_value = None;
    if let Some(submitter) = submitter {
        method = engine.attribute(submitter, "formmethod")?;
        return_value = engine.attribute(submitter, "value")?.map(str::to_owned);
    }
    if method.is_none() {
        method = engine.attribute(form, "method")?;
    }
    if !method.is_some_and(|method| method.eq_ignore_ascii_case("dialog")) {
        return Ok(None);
    }
    let mut ancestor = engine.parent(form)?;
    while let Some(node) = ancestor {
        if engine.is_dialog(node)? {
            return Ok(engine.is_dialog_open(node)?.then_some((node, return_value)));
        }
        ancestor = engine.parent(node)?;
    }
    Ok(None)
}

/// The `<form>` methods, as the DOM's `HTMLFormElement`. Each returns
/// `Err(Error::InvalidArgument("not a form"))` on any other element.
impl Element {
    pub(super) fn require_form(&self) -> Result<(), Error> {
        if self.kind()? == ElementTag::Form {
            Ok(())
        } else {
            Err(Error::InvalidArgument(NOT_A_FORM))
        }
    }

    /// The handle of `submitter`, which must be a submit button this form owns.
    pub(super) fn require_submitter(
        &self,
        submitter: Option<&Element>,
    ) -> Result<Option<NodeHandle>, Error> {
        if let Some(submitter) = submitter {
            if !Rc::ptr_eq(&self.document.inner, &submitter.document.inner) {
                return Err(EngineError::WrongDocument.into());
            }
            let (is_submit_button, form) = self.document.with_engine(|engine| {
                Ok::<_, EngineError>((
                    engine.is_submit_button(submitter.handle)?,
                    engine.associated_form(submitter.handle)?,
                ))
            })??;
            if !is_submit_button {
                return Err(Error::InvalidArgument(NOT_A_SUBMIT_BUTTON));
            }
            if form != Some(self.handle) {
                return Err(Error::InvalidState(NOT_THE_FORMS_SUBMITTER));
            }
        }
        Ok(submitter.map(|submitter| submitter.handle))
    }

    /// Submit the form as its submit button does, as the DOM's
    /// `requestSubmit()`: `submit` fires, with `submitter` as its
    /// [`Event::submitter`]. A form outside the document, or whose `submit`
    /// is being dispatched, is left as it is.
    ///
    /// Div has no navigation, so nothing follows a `submit` that no listener
    /// cancels, except that a form with `method="dialog"` closes the dialog
    /// around it.
    ///
    /// A `submitter` that isn't a submit button returns
    /// [`Error::InvalidArgument`], and one that this form doesn't own returns
    /// [`Error::InvalidState`]. A disabled one is accepted.
    pub fn request_submit(&self, submitter: Option<&Element>) -> Result<(), Error> {
        self.require_form()?;
        let submitter = self.require_submitter(submitter)?;
        self.document.submit_form(self.handle, submitter)
    }

    /// Reset the form, as the DOM's `reset()`: `reset` fires, and unless a
    /// listener cancels it every control the form owns gets its default
    /// state back. This includes the textarea's child text, the input's `value`
    /// last set as an attribute, and the `checked` and `selected`
    /// attributes. The controls fire neither `input` nor `change`.
    pub fn reset(&self) -> Result<(), Error> {
        self.require_form()?;
        self.document.reset_form(self.handle)
    }
}
