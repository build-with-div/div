//! The `<dialog>` element's script API and its events (RFC 0015 PR 5).
//!
//! The engine opens and closes a dialog, keeps the top layer and runs the
//! focusing steps ([`div_engine::Engine::show_modal`] and its siblings).
//! This module adds what a page's script sees: the state checks and their
//! errors, the `beforetoggle`, `toggle`, `cancel` and `close` events, and
//! Escape as a close request for the topmost modal dialog.
//!
//! The behavior is the one recorded from pinned Chromium 147 in
//! `tests/fidelity/fixtures/dialog-v1/chromium-linux-x11.json`, which
//! `tests/dialog_events_oracle.rs` replays:
//!
//! - `beforetoggle` fires before a dialog opens, and can be cancelled then.
//!   It fires again, not cancelable, before an open dialog closes.
//! - `toggle` and `close` are queued and fire in the document's next turn of
//!   pending events ([`Document::dispatch_pending_events`], the first step of
//!   [`Document::begin_frame`]). A dialog that closes queues `close` and then
//!   `toggle`. A dialog that toggles again before its `toggle` fires has one
//!   `toggle`, which keeps the first old state and moves to the end of the
//!   queue.
//! - A close request (Escape, or [`Element::request_close`]) fires `cancel`
//!   first, and closes the dialog unless that is cancelled. Escape's
//!   `cancel` can be cancelled only while the document has a user
//!   activation that no cancelled `cancel` has used up; a script's request
//!   can always be cancelled. A dialog Escape closes gets an empty return
//!   value.
//!
//! Escape reaches the modal dialogs and popovers of the last close watcher
//! group (`popover_element.rs`): those opened since the last user
//! activation. Not modelled: the `closedby` attribute.

use crate::document::Document;
use crate::element::Element;
use crate::events::Event;
use crate::style::Error;
use div_engine::{Engine, EngineError, NodeHandle};
use std::cell::{Cell, RefCell};

// divui's own text for the three states that refuse to open a dialog.
const SHOW_WHILE_MODAL: &str = "show() cannot open a dialog that is already open as a modal";
const SHOW_MODAL_WHILE_OPEN: &str =
    "show_modal() cannot open a dialog that is already open non-modally";
const SHOW_MODAL_DISCONNECTED: &str = "show_modal() needs the dialog to be connected to a document";
const NOT_A_DIALOG: &str = "not a dialog";
const SHOW_MODAL_WHILE_POPOVER: &str =
    "show_modal() cannot open a dialog that is showing as a popover";

const OPEN: &str = "open";
const CLOSED: &str = "closed";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Queued {
    Toggle {
        old_state: &'static str,
        new_state: &'static str,
        /// A popover's source; a dialog has none.
        source: Option<NodeHandle>,
    },
    Close,
}

/// A document's queued dialog events and close-request state.
#[derive(Debug, Default)]
pub(crate) struct DialogEvents {
    queue: RefCell<Vec<(NodeHandle, Queued)>>,
    /// Set by a user activation (a press, or a key other than Escape) and
    /// cleared when a cancelled `cancel` uses it: Escape's `cancel` is
    /// cancelable only while it is set.
    history_action_activation: Cell<bool>,
    /// When the last user activation was (HTML's transient activation).
    last_activation: Cell<Option<std::time::Instant>>,
    /// True while a `cancel` event is being dispatched; a close request
    /// made then does nothing.
    running_cancel: Cell<bool>,
    /// The window's close watchers (`popover_element.rs`).
    pub(crate) close_watchers: RefCell<crate::popover_element::CloseWatchers>,
    /// Whether some `details` element has had a `name`, so that insertions
    /// have groups to look at (`details_element.rs`).
    pub(crate) named_details: Cell<bool>,
    /// The `details` elements that were open with a name, by that name. One
    /// can be closed, renamed or gone since.
    pub(crate) open_details: RefCell<std::collections::HashMap<String, Vec<NodeHandle>>>,
    /// Light dismiss's pointerdown target: `Some(None)` is a press outside
    /// every popover.
    pub(crate) popover_pointerdown_target: RefCell<Option<Option<NodeHandle>>>,
}

impl DialogEvents {
    pub(crate) fn is_pending(&self) -> Result<bool, Error> {
        Ok(!self
            .queue
            .try_borrow()
            .map_err(|_| Error::ReentrantMutation)?
            .is_empty())
    }

    /// Use up the user activation of the last five seconds, if there is one.
    pub(crate) fn consume_transient_activation(&self) -> bool {
        self.last_activation
            .take()
            .is_some_and(|last| last.elapsed() < std::time::Duration::from_secs(5))
    }

    /// A user activation: a press, or a key other than Escape.
    pub(crate) fn note_user_activation(&self) {
        self.history_action_activation.set(true);
        self.last_activation.set(Some(std::time::Instant::now()));
        if let Ok(mut watchers) = self.close_watchers.try_borrow_mut() {
            watchers.note_user_activation();
        }
    }

    /// Queue a popover's `toggle`, coalesced like a dialog's.
    pub(crate) fn push_popover_toggle(
        &self,
        target: NodeHandle,
        old_state: &'static str,
        new_state: &'static str,
        source: Option<NodeHandle>,
    ) -> Result<(), Error> {
        self.push(
            target,
            Queued::Toggle {
                old_state,
                new_state,
                source,
            },
        )
    }

    fn push(&self, target: NodeHandle, event: Queued) -> Result<(), Error> {
        let mut queue = self
            .queue
            .try_borrow_mut()
            .map_err(|_| Error::ReentrantMutation)?;
        let event = match event {
            Queued::Toggle {
                old_state,
                new_state,
                source,
            } => {
                // One `toggle` per dialog: a pending one gives its old state
                // and its place up to this one.
                let pending = queue.iter().position(|(queued, event)| {
                    *queued == target && matches!(event, Queued::Toggle { .. })
                });
                let old_state = match pending.map(|index| queue.remove(index)) {
                    Some((_, Queued::Toggle { old_state, .. })) => old_state,
                    _ => old_state,
                };
                Queued::Toggle {
                    old_state,
                    new_state,
                    source,
                }
            }
            Queued::Close => Queued::Close,
        };
        queue.push((target, event));
        Ok(())
    }

    fn take(&self) -> Result<Vec<(NodeHandle, Queued)>, Error> {
        Ok(std::mem::take(
            &mut *self
                .queue
                .try_borrow_mut()
                .map_err(|_| Error::ReentrantMutation)?,
        ))
    }
}

/// Which of `show` and `show_modal` a call is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    NonModal,
    Modal,
}

impl Document {
    fn require_dialog(&self, dialog: NodeHandle) -> Result<(), Error> {
        // The engine knows a dialog by its name alone.
        if self.with_engine(|engine| {
            Ok::<_, EngineError>(
                engine.is_dialog(dialog)?
                    && engine.namespace(dialog)? == Some(crate::Namespace::Html),
            )
        })?? {
            Ok(())
        } else {
            Err(Error::InvalidArgument(NOT_A_DIALOG))
        }
    }

    /// `(open, modal, connected)`.
    fn dialog_state(&self, dialog: NodeHandle) -> Result<(bool, bool, bool), Error> {
        Ok(self.with_engine(|engine| {
            Ok::<_, EngineError>((
                engine.is_dialog_open(dialog)?,
                engine.is_modal_dialog(dialog)?,
                engine.is_connected(dialog)?,
            ))
        })??)
    }

    /// The error a call in `mode` meets in the dialog's current state, if
    /// any; `Ok(false)` when the dialog is already open in that mode, which
    /// does nothing.
    fn check_open(&self, dialog: NodeHandle, mode: Mode) -> Result<bool, Error> {
        let (open, modal, connected) = self.dialog_state(dialog)?;
        match (mode, open) {
            (Mode::NonModal, true) if modal => Err(Error::InvalidState(SHOW_WHILE_MODAL)),
            (Mode::NonModal, true) => Ok(false),
            (Mode::Modal, true) if modal => Ok(false),
            (Mode::Modal, true) => Err(Error::InvalidState(SHOW_MODAL_WHILE_OPEN)),
            (Mode::Modal, false) if !connected => Err(Error::InvalidState(SHOW_MODAL_DISCONNECTED)),
            (Mode::Modal, false)
                if self.with_engine(|engine| engine.is_popover_showing(dialog))?? =>
            {
                Err(Error::InvalidState(SHOW_MODAL_WHILE_POPOVER))
            }
            (_, false) => Ok(true),
        }
    }

    /// Run an engine call that may refuse with the engine's own
    /// `InvalidState`. That error is replaced by divui's, chosen from the
    /// dialog's state, so the engine's text never reaches the caller.
    fn engine_dialog_call(
        &self,
        dialog: NodeHandle,
        mode: Mode,
        call: impl FnOnce(&mut Engine) -> Result<(), EngineError>,
    ) -> Result<(), Error> {
        let mut refused = false;
        self.with_engine_mut(|engine| match call(engine) {
            Err(EngineError::InvalidState(_)) => {
                refused = true;
                Ok(())
            }
            result => result,
        })?;
        if refused {
            self.check_open(dialog, mode)?;
            // The engine refused a state divui accepts; report the mode's
            // first refusal rather than the engine's text. This runs only
            // if the engine refuses a state divui's own checks accept,
            // which nothing divui models today, so the message may not
            // describe the dialog's state.
            return Err(Error::InvalidState(match mode {
                Mode::NonModal => SHOW_WHILE_MODAL,
                Mode::Modal => SHOW_MODAL_WHILE_OPEN,
            }));
        }
        Ok(())
    }

    fn show_dialog_element(&self, dialog: NodeHandle, mode: Mode) -> Result<(), Error> {
        self.require_dialog(dialog)?;
        if !self.check_open(dialog, mode)? {
            return Ok(());
        }
        let beforetoggle = Event::toggle("beforetoggle", true, CLOSED, OPEN);
        self.dispatch_to(dialog, &beforetoggle)?;
        if beforetoggle.default_prevented() || !self.target_is_live(dialog)? {
            return Ok(());
        }
        // A listener may have opened the dialog or taken it out of the
        // document; then the call does nothing more.
        let (open, _, connected) = self.dialog_state(dialog)?;
        if open || (mode == Mode::Modal && !connected) {
            return Ok(());
        }
        let previous = self.with_engine(Engine::focused)?;
        self.engine_dialog_call(dialog, mode, |engine| match mode {
            Mode::NonModal => engine.show_dialog(dialog),
            Mode::Modal => engine.show_modal(dialog),
        })?;
        if mode == Mode::Modal {
            self.establish_dialog_close_watcher(dialog)?;
        }
        self.inner.dialog_events.push(
            dialog,
            Queued::Toggle {
                old_state: CLOSED,
                new_state: OPEN,
                source: None,
            },
        )?;
        let next = self.with_engine(Engine::focused)?;
        self.dispatch_focus_change(previous, next)
    }

    fn close_dialog_element(
        &self,
        dialog: NodeHandle,
        return_value: Option<&str>,
    ) -> Result<(), Error> {
        self.require_dialog(dialog)?;
        if !self.with_engine(|engine| engine.is_dialog_open(dialog))?? {
            return Ok(());
        }
        let beforetoggle = Event::toggle("beforetoggle", false, OPEN, CLOSED);
        self.dispatch_to(dialog, &beforetoggle)?;
        // A listener may have closed or destroyed the dialog.
        if !self.target_is_live(dialog)?
            || !self.with_engine(|engine| engine.is_dialog_open(dialog))??
        {
            return Ok(());
        }
        let previous = self.with_engine(Engine::focused)?;
        self.with_engine_mut(|engine| engine.close_dialog(dialog, return_value))?;
        // Measured order: `close` fires before the closing `toggle`.
        self.inner.dialog_events.push(dialog, Queued::Close)?;
        self.inner.dialog_events.push(
            dialog,
            Queued::Toggle {
                old_state: OPEN,
                new_state: CLOSED,
                source: None,
            },
        )?;
        let next = self.with_engine(Engine::focused)?;
        self.dispatch_focus_change(previous, next)
    }

    /// A close request: `cancel`, then, unless that is cancelled, close
    /// with `return_value`. Escape's request needs a user activation for
    /// its `cancel` to be cancelable; a script's does not.
    fn request_close_dialog_element(
        &self,
        dialog: NodeHandle,
        return_value: Option<&str>,
        from_escape: bool,
    ) -> Result<(), Error> {
        self.require_dialog(dialog)?;
        let events = &self.inner.dialog_events;
        if events.running_cancel.get()
            || !self.with_engine(|engine| engine.is_dialog_open(dialog))??
        {
            return Ok(());
        }
        let cancelable = !from_escape || events.history_action_activation.get();
        let cancel = Event::new("cancel", false, cancelable);
        events.running_cancel.set(true);
        let dispatched = self.dispatch_to(dialog, &cancel);
        events.running_cancel.set(false);
        dispatched?;
        if cancel.default_prevented() {
            events.history_action_activation.set(false);
            return Ok(());
        }
        if !self.target_is_live(dialog)? {
            return Ok(());
        }
        self.close_dialog_element(dialog, return_value)
    }

    /// Escape's default action: a close request for the last group of close
    /// watchers, modal dialogs and popovers. Returns whether there was one.
    ///
    /// A dialog Escape closes gets an empty return value, as the oracle
    /// measured (`return_value`); [`Element::request_close`] with `None`
    /// keeps it, as [`Element::close`] does.
    pub(crate) fn escape_close_request(&self) -> Result<bool, Error> {
        self.process_close_watchers()
    }

    /// Escape's close request for one modal dialog, from its close watcher.
    pub(crate) fn escape_close_dialog(&self, dialog: NodeHandle) -> Result<(), Error> {
        self.request_close_dialog_element(dialog, Some(""), true)
    }

    /// Fire the dialog events queued before this turn; those their
    /// listeners queue wait for the next turn.
    pub(crate) fn dispatch_dialog_events(&self) -> Result<(), Error> {
        for (dialog, queued) in self.inner.dialog_events.take()? {
            if !self.target_is_live(dialog)? {
                continue;
            }
            let event = match queued {
                Queued::Toggle {
                    old_state,
                    new_state,
                    source: None,
                } => Event::toggle("toggle", false, old_state, new_state),
                Queued::Toggle {
                    old_state,
                    new_state,
                    source: Some(source),
                } => Event::popover_toggle(
                    "toggle",
                    false,
                    old_state,
                    new_state,
                    Some(Element::from_handle(self.clone(), source).downgrade()),
                ),
                Queued::Close => Event::new("close", false, false),
            };
            self.dispatch_to(dialog, &event)?;
        }
        Ok(())
    }
}

/// The `<dialog>` methods, as the DOM's `HTMLDialogElement`. Each returns
/// `Err(Error::InvalidArgument("not a dialog"))` on any other element.
impl Element {
    /// Whether this element is a dialog opened with
    /// [`show_modal`](Self::show_modal), as `matches(":modal")` tells.
    pub fn is_modal(&self) -> Result<bool, Error> {
        self.document
            .with_engine(|engine| engine.is_modal_dialog(self.handle))?
            .map_err(Into::into)
    }

    /// Open the dialog as a modal dialog, as the DOM's `showModal()`: it
    /// goes to the top of the top layer, everything outside it becomes
    /// inert, and focus moves into it. `beforetoggle` fires first and can
    /// stop the open; `toggle` follows in the next turn.
    ///
    /// A modal dialog that is already open is left as it is. A dialog open
    /// as a non-modal dialog, or not in the document, returns
    /// [`Error::InvalidState`].
    pub fn show_modal(&self) -> Result<(), Error> {
        self.document.show_dialog_element(self.handle, Mode::Modal)
    }

    /// Open the dialog as a non-modal dialog, as the DOM's `show()`, and
    /// move focus into it. `beforetoggle` fires first and can stop the
    /// open; `toggle` follows in the next turn.
    ///
    /// An open non-modal dialog is left as it is. A dialog open as a modal
    /// dialog returns [`Error::InvalidState`].
    pub fn show(&self) -> Result<(), Error> {
        self.document
            .show_dialog_element(self.handle, Mode::NonModal)
    }

    /// Close the dialog, as the DOM's `close()`, setting its return value
    /// when `return_value` is given. Focus goes back to the element focused
    /// before it opened. `beforetoggle` fires first; `close` and then
    /// `toggle` follow in the next turn. A closed dialog is left as it is.
    pub fn close(&self, return_value: Option<&str>) -> Result<(), Error> {
        self.document
            .close_dialog_element(self.handle, return_value)
    }

    /// Ask the dialog to close, as the DOM's `requestClose()`: `cancel`
    /// fires, and unless a listener cancels it the dialog closes as
    /// [`Self::close`] does. A closed dialog is left as it is.
    pub fn request_close(&self, return_value: Option<&str>) -> Result<(), Error> {
        self.document
            .request_close_dialog_element(self.handle, return_value, false)
    }

    /// The dialog's return value, as the DOM's `returnValue`.
    pub fn return_value(&self) -> Result<String, Error> {
        self.document.require_dialog(self.handle)?;
        Ok(self
            .document
            .with_engine(|engine| engine.dialog_return_value(self.handle).map(str::to_owned))??)
    }

    /// Set the dialog's return value.
    pub fn set_return_value(&self, value: &str) -> Result<(), Error> {
        self.document.require_dialog(self.handle)?;
        self.document
            .with_engine_mut(|engine| engine.set_dialog_return_value(self.handle, value))
    }
}
