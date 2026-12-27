//! The `popover` attribute's script API and events: `show_popover`,
//! `hide_popover` and `toggle_popover`, `beforetoggle` and `toggle` with
//! their source, `popovertarget` buttons, light dismiss, and Escape through
//! close watchers.
//!
//! The algorithms are the HTML Standard's ("The popover attribute",
//! <https://html.spec.whatwg.org/multipage/popover.html>, and "Close
//! requests and close watchers" in
//! <https://html.spec.whatwg.org/multipage/interaction.html>; © WHATWG,
//! CC BY 4.0, as last updated 21 December 2026). The engine keeps the
//! popover state and the top layer (`div_engine`'s `popover.rs`). The
//! behavior is the one recorded from pinned Chromium 147 in
//! `tests/fidelity/fixtures/popover-v1/chromium-windows.json`, which
//! `tests/popover_oracle.rs` replays:
//!
//! - `beforetoggle` fires synchronously and can stop a show; `toggle` is
//!   queued like a dialog's and coalesces the same way.
//! - Showing an auto popover hides the auto popovers that are not its
//!   ancestors, through the tree or through the button that opened it.
//! - Light dismiss runs as a press's `pointerup` is about to be dispatched,
//!   after `pointerdown`, `mousedown` and its focus change: a press and
//!   release outside every popover hide all auto popovers, a press in one
//!   hides those above it.
//! - Escape closes the last group of close watchers: the popovers and modal
//!   dialogs opened since the last user activation, topmost first.
//!
//! Not modelled: the `closedby` attribute, a non-modal dialog's close
//! watcher, `interestfor`, popover animations that keep an element in the
//! top layer while it transitions out, and a dialog popover's dialog
//! focusing steps (it focuses its `autofocus` element like any popover).

use crate::document::Document;
use crate::element::Element;
use crate::events::Event;
use crate::style::Error;
use div_engine::{
    Engine, EngineError, NodeHandle, PopoverMode, PopoverState, PopoverTargetAction,
    PopoverValidity,
};

const OPEN: &str = "open";
const CLOSED: &str = "closed";

// divui's own text for the popover errors (`NotSupportedError` and
// `InvalidStateError` in the DOM).
const NOT_A_POPOVER: &str = "not a popover";
const POPOVER_INVALID_STATE: &str =
    "the popover is not in the document, or is a modal dialog, or changed type while showing";

/// What a close watcher closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Watched {
    ModalDialog(NodeHandle),
    Popover(NodeHandle),
}

/// A window's close watcher manager.
#[derive(Debug)]
pub(crate) struct CloseWatchers {
    groups: Vec<Vec<Watched>>,
    allowed_groups: usize,
    next_user_interaction_allows_new_group: bool,
}

impl Default for CloseWatchers {
    fn default() -> Self {
        Self {
            groups: Vec::new(),
            allowed_groups: 1,
            next_user_interaction_allows_new_group: true,
        }
    }
}

impl CloseWatchers {
    /// "Notify the close watcher manager about user activation".
    pub(crate) fn note_user_activation(&mut self) {
        if self.next_user_interaction_allows_new_group {
            self.allowed_groups += 1;
        }
        self.next_user_interaction_allows_new_group = false;
    }

    fn establish(&mut self, watched: Watched) {
        if self.groups.len() < self.allowed_groups {
            self.groups.push(vec![watched]);
        } else if let Some(last) = self.groups.last_mut() {
            last.push(watched);
        }
        self.next_user_interaction_allows_new_group = true;
    }

    fn destroy(&mut self, watched: Watched) {
        for group in &mut self.groups {
            group.retain(|item| *item != watched);
        }
        self.groups.retain(|group| !group.is_empty());
    }

    fn is_active(&self, watched: Watched) -> bool {
        self.groups.iter().any(|group| group.contains(&watched))
    }
}

/// The state of a hide or show of one popover.
#[derive(Debug, Clone, Copy)]
struct HideSteps {
    focus_previous: bool,
    fire_events: bool,
    throw: bool,
    source: Option<NodeHandle>,
}

impl Document {
    fn close_watchers(&self) -> Result<std::cell::RefMut<'_, CloseWatchers>, Error> {
        self.inner
            .dialog_events
            .close_watchers
            .try_borrow_mut()
            .map_err(|_| Error::ReentrantMutation)
    }

    /// A modal dialog opened: it gets a close watcher.
    pub(crate) fn establish_dialog_close_watcher(&self, dialog: NodeHandle) -> Result<(), Error> {
        self.prune_close_watchers()?;
        self.close_watchers()?
            .establish(Watched::ModalDialog(dialog));
        Ok(())
    }

    /// Destroy the watchers of modal dialogs that closed and popovers that
    /// hid without this module, such as by removal from the document.
    fn prune_close_watchers(&self) -> Result<(), Error> {
        let watched: Vec<Watched> = self
            .close_watchers()?
            .groups
            .iter()
            .flatten()
            .copied()
            .collect();
        let gone: Vec<Watched> = self.with_engine(|engine| {
            watched
                .into_iter()
                .filter(|item| match item {
                    Watched::ModalDialog(dialog) => {
                        !engine.is_modal_dialog(*dialog).unwrap_or(false)
                    }
                    Watched::Popover(popover) => {
                        !engine.is_popover_showing(*popover).unwrap_or(false)
                    }
                })
                .collect()
        })?;
        let mut watchers = self.close_watchers()?;
        for item in gone {
            watchers.destroy(item);
        }
        Ok(())
    }

    /// "Process close watchers" for Escape: close the last group's
    /// watchers, topmost first. Returns whether there was one.
    pub(crate) fn process_close_watchers(&self) -> Result<bool, Error> {
        self.prune_close_watchers()?;
        let group = self.close_watchers()?.groups.last().cloned();
        let mut processed = false;
        if let Some(group) = group {
            for watched in group.into_iter().rev() {
                if !self.close_watchers()?.is_active(watched) {
                    continue;
                }
                processed = true;
                let proceed = match watched {
                    Watched::ModalDialog(dialog) => {
                        self.escape_close_dialog(dialog)?;
                        let still_open =
                            self.with_engine(|engine| engine.is_modal_dialog(dialog))??;
                        !still_open
                    }
                    // A popover's cancel action never stops the close.
                    Watched::Popover(popover) => {
                        self.close_watchers()?.destroy(watched);
                        self.hide_popover_steps(
                            popover,
                            HideSteps {
                                focus_previous: true,
                                fire_events: true,
                                throw: false,
                                source: None,
                            },
                        )?;
                        true
                    }
                };
                if !proceed {
                    break;
                }
                self.prune_close_watchers()?;
            }
        }
        let mut watchers = self.close_watchers()?;
        if watchers.allowed_groups > 1 {
            watchers.allowed_groups -= 1;
        }
        Ok(processed)
    }

    /// "Check popover validity", with its errors when `throw` is set.
    fn check_popover(
        &self,
        popover: NodeHandle,
        expected_showing: bool,
        throw: bool,
    ) -> Result<bool, Error> {
        if !self.target_is_live(popover)? {
            return Ok(false);
        }
        let validity =
            self.with_engine(|engine| engine.check_popover_validity(popover, expected_showing))??;
        match validity {
            PopoverValidity::Valid => Ok(true),
            PopoverValidity::AlreadyInState => Ok(false),
            PopoverValidity::NotAPopover if throw => Err(Error::InvalidArgument(NOT_A_POPOVER)),
            PopoverValidity::InvalidState if throw => {
                Err(Error::InvalidState(POPOVER_INVALID_STATE))
            }
            PopoverValidity::NotAPopover | PopoverValidity::InvalidState => Ok(false),
        }
    }

    fn source_weak(&self, source: Option<NodeHandle>) -> Option<crate::element::WeakElement> {
        source.map(|source| Element::from_handle(self.clone(), source).downgrade())
    }

    /// The "show popover" algorithm.
    pub(crate) fn show_popover_steps(
        &self,
        popover: NodeHandle,
        throw: bool,
        source: Option<NodeHandle>,
    ) -> Result<(), Error> {
        if !self.check_popover(popover, false, throw)? {
            return Ok(());
        }
        let nested =
            self.with_engine_mut(|engine| Ok(engine.begin_popover_show_or_hide(popover)))?;
        let result = self.show_popover_guarded(popover, throw, source);
        self.with_engine_mut(|engine| {
            engine.end_popover_show_or_hide(popover, nested);
            Ok(())
        })?;
        result
    }

    fn show_popover_guarded(
        &self,
        popover: NodeHandle,
        throw: bool,
        source: Option<NodeHandle>,
    ) -> Result<(), Error> {
        let beforetoggle =
            Event::popover_toggle("beforetoggle", true, CLOSED, OPEN, self.source_weak(source));
        self.dispatch_to(popover, &beforetoggle)?;
        if beforetoggle.default_prevented() || !self.check_popover(popover, false, throw)? {
            return Ok(());
        }
        let original = self.with_engine(|engine| engine.popover_state(popover))??;
        let mut mode = match original {
            PopoverState::Auto => Some(PopoverMode::Auto),
            PopoverState::Hint => Some(PopoverMode::Hint),
            PopoverState::Manual | PopoverState::NoPopover => None,
        };
        let mut should_restore_focus = false;
        if let Some(original_mode) = mode {
            let ancestor =
                self.with_engine(|engine| engine.topmost_popover_ancestor(popover, source))?;
            let ancestor_mode = self.with_engine(|engine| {
                ancestor.and_then(|ancestor| engine.popover_mode(ancestor))
            })?;
            // An auto popover under a hint popover joins the hint stack.
            if original_mode == PopoverMode::Auto && ancestor_mode == Some(PopoverMode::Hint) {
                mode = Some(PopoverMode::Hint);
            }
            let hint_endpoint = ancestor.filter(|_| ancestor_mode == Some(PopoverMode::Hint));
            self.hide_popover_stack_until(hint_endpoint, PopoverMode::Hint, false, true)?;
            if mode == Some(PopoverMode::Auto) {
                self.hide_popover_stack_until(ancestor, PopoverMode::Auto, false, true)?;
            }
            let now = self.with_engine(|engine| engine.popover_state(popover))??;
            if now != original {
                if throw {
                    return Err(Error::InvalidState(POPOVER_INVALID_STATE));
                }
                return Ok(());
            }
            if !self.check_popover(popover, false, throw)? {
                return Ok(());
            }
            should_restore_focus =
                self.with_engine(|engine| engine.topmost_auto_or_hint_popover().is_none())?;
            if mode == Some(PopoverMode::Hint) {
                let first_hint = self
                    .with_engine(|engine| engine.showing_popovers(PopoverMode::Hint).is_empty())?;
                if first_hint {
                    let parent = ancestor.filter(|_| ancestor_mode == Some(PopoverMode::Auto));
                    self.with_engine_mut(|engine| {
                        engine.set_hint_stack_parent(parent);
                        Ok(())
                    })?;
                }
            }
            self.prune_close_watchers()?;
            self.close_watchers()?.establish(Watched::Popover(popover));
        }
        let previous = self.with_engine(Engine::focused)?;
        self.with_engine_mut(|engine| {
            engine.set_popover_previously_focused(popover, None);
            engine.enter_popover(popover, mode, source)?;
            engine.popover_focusing_steps(popover)
        })?;
        let restore = should_restore_focus
            && self.with_engine(|engine| engine.popover_state(popover))??
                != PopoverState::NoPopover;
        if restore {
            self.with_engine_mut(|engine| {
                engine.set_popover_previously_focused(popover, previous);
                Ok(())
            })?;
        }
        self.inner
            .dialog_events
            .push_popover_toggle(popover, CLOSED, OPEN, source)?;
        let next = self.with_engine(Engine::focused)?;
        self.dispatch_focus_change(previous, next)
    }

    /// The "hide popover" algorithm.
    fn hide_popover_steps(&self, popover: NodeHandle, steps: HideSteps) -> Result<(), Error> {
        if !self.check_popover(popover, true, steps.throw)? {
            return Ok(());
        }
        let nested =
            self.with_engine_mut(|engine| Ok(engine.begin_popover_show_or_hide(popover)))?;
        let steps = HideSteps {
            fire_events: steps.fire_events && !nested,
            ..steps
        };
        let result = self.hide_popover_guarded(popover, steps);
        self.with_engine_mut(|engine| {
            engine.end_popover_show_or_hide(popover, nested);
            Ok(())
        })?;
        result
    }

    fn hide_popover_guarded(&self, popover: NodeHandle, steps: HideSteps) -> Result<(), Error> {
        let mode = self.with_engine(|engine| engine.popover_mode(popover))?;
        if mode.is_some() {
            self.hide_all_popovers_until(Some(popover), steps.focus_previous, steps.fire_events)?;
            if !self.check_popover(popover, true, steps.throw)? {
                return Ok(());
            }
        }
        if steps.fire_events {
            let beforetoggle = Event::popover_toggle(
                "beforetoggle",
                false,
                OPEN,
                CLOSED,
                self.source_weak(steps.source),
            );
            self.dispatch_to(popover, &beforetoggle)?;
            // A listener may have shown popovers above it.
            let auto = self.with_engine(|engine| engine.showing_popovers(PopoverMode::Auto))?;
            if auto.contains(&popover) && auto.last() != Some(&popover) {
                self.hide_all_popovers_until(Some(popover), steps.focus_previous, false)?;
            }
            if !self.check_popover(popover, true, steps.throw)? {
                return Ok(());
            }
        }
        let previous_focus = self.with_engine(Engine::focused)?;
        let previously_focused =
            self.with_engine_mut(|engine| Ok(engine.leave_popover(popover)))?;
        self.close_watchers()?.destroy(Watched::Popover(popover));
        if steps.fire_events {
            self.inner
                .dialog_events
                .push_popover_toggle(popover, OPEN, CLOSED, steps.source)?;
        }
        if let Some(previous) = previously_focused.filter(|_| steps.focus_previous) {
            self.with_engine_mut(|engine| engine.restore_popover_focus(popover, previous))?;
        }
        let next = self.with_engine(Engine::focused)?;
        self.dispatch_focus_change(previous_focus, next)
    }

    /// "Hide all popovers until" `endpoint` (`None` is the document): the
    /// hint stack, then the auto stack.
    fn hide_all_popovers_until(
        &self,
        endpoint: Option<NodeHandle>,
        focus_previous: bool,
        fire_events: bool,
    ) -> Result<(), Error> {
        let endpoint_mode =
            self.with_engine(|engine| endpoint.and_then(|endpoint| engine.popover_mode(endpoint)))?;
        if endpoint_mode == Some(PopoverMode::Hint) {
            self.hide_popover_stack_until(
                endpoint,
                PopoverMode::Hint,
                focus_previous,
                fire_events,
            )?;
            let parent = self.with_engine(Engine::hint_stack_parent)?;
            if parent.is_some() {
                self.hide_popover_stack_until(
                    parent,
                    PopoverMode::Auto,
                    focus_previous,
                    fire_events,
                )?;
            }
            return Ok(());
        }
        self.hide_popover_stack_until(None, PopoverMode::Hint, focus_previous, fire_events)?;
        self.hide_popover_stack_until(endpoint, PopoverMode::Auto, focus_previous, fire_events)
    }

    /// "Hide popover stack until": hide the popovers above `endpoint` in
    /// one stack, topmost first. A second pass, without events, hides what
    /// the first pass's listeners showed.
    fn hide_popover_stack_until(
        &self,
        endpoint: Option<NodeHandle>,
        mode: PopoverMode,
        focus_previous: bool,
        fire_events: bool,
    ) -> Result<(), Error> {
        let mut fire_events = fire_events;
        for _pass in 0..2 {
            loop {
                let list = self.with_engine(|engine| engine.showing_popovers(mode))?;
                let keep = match endpoint {
                    None => 0,
                    Some(endpoint) => match list.iter().position(|item| *item == endpoint) {
                        Some(index) => index + 1,
                        None if mode == PopoverMode::Hint => 0,
                        None => return Ok(()),
                    },
                };
                let Some(&top) = list.get(keep..).and_then(<[NodeHandle]>::last) else {
                    return Ok(());
                };
                self.hide_popover_steps(
                    top,
                    HideSteps {
                        focus_previous,
                        fire_events,
                        throw: false,
                        source: None,
                    },
                )?;
                if self.with_engine(|engine| engine.is_popover_showing(top))?? {
                    break;
                }
            }
            fire_events = false;
        }
        Ok(())
    }

    /// The `popover` attribute changed from `old` while the element is
    /// showing: a change of state hides it.
    pub(crate) fn popover_attribute_changed(
        &self,
        element: NodeHandle,
        old: PopoverState,
    ) -> Result<(), Error> {
        let (showing, new) = self.with_engine(|engine| {
            Ok::<_, EngineError>((
                engine.is_popover_showing(element)?,
                engine.popover_state(element)?,
            ))
        })??;
        if !showing || old == new {
            return Ok(());
        }
        // The hide's checks see the new state; one that is no longer a
        // popover still hides, as it did when the attribute changed.
        if new == PopoverState::NoPopover {
            let previous_focus = self.with_engine(Engine::focused)?;
            self.hide_all_popovers_until(Some(element), true, true)?;
            if !self.with_engine(|engine| engine.is_popover_showing(element))?? {
                return Ok(());
            }
            let beforetoggle = Event::popover_toggle("beforetoggle", false, OPEN, CLOSED, None);
            self.dispatch_to(element, &beforetoggle)?;
            if !self.target_is_live(element)?
                || !self.with_engine(|engine| engine.is_popover_showing(element))??
            {
                return Ok(());
            }
            let previously_focused =
                self.with_engine_mut(|engine| Ok(engine.leave_popover(element)))?;
            self.close_watchers()?.destroy(Watched::Popover(element));
            self.inner
                .dialog_events
                .push_popover_toggle(element, OPEN, CLOSED, None)?;
            if let Some(previous) = previously_focused {
                self.with_engine_mut(|engine| engine.restore_popover_focus(element, previous))?;
            }
            let next = self.with_engine(Engine::focused)?;
            return self.dispatch_focus_change(previous_focus, next);
        }
        self.hide_popover_steps(
            element,
            HideSteps {
                focus_previous: true,
                fire_events: true,
                throw: false,
                source: None,
            },
        )
    }

    /// The "popover target attribute activation behavior" of a click on
    /// `target` that no listener cancelled. Returns whether a
    /// `popovertarget` button handled it.
    pub(crate) fn run_popover_target_activation(&self, target: NodeHandle) -> Result<bool, Error> {
        let Some((button, popover)) =
            self.with_engine(|engine| engine.popover_invoker_for_click(target))??
        else {
            return Ok(false);
        };
        let (showing, action) = self.with_engine(|engine| {
            Ok::<_, EngineError>((
                engine.is_popover_showing(popover)?,
                engine.popover_target_action(button)?,
            ))
        })??;
        match (action, showing) {
            (PopoverTargetAction::Show, true) | (PopoverTargetAction::Hide, false) => {}
            (_, true) => self.hide_popover_steps(
                popover,
                HideSteps {
                    focus_previous: true,
                    fire_events: true,
                    throw: false,
                    source: Some(button),
                },
            )?,
            (_, false) => {
                if self.check_popover(popover, false, false)? {
                    self.show_popover_steps(popover, false, Some(button))?;
                }
            }
        }
        Ok(true)
    }

    /// "Light dismiss open popovers" for a trusted `pointerdown` or
    /// `pointerup` at `target`, before it is dispatched.
    pub(crate) fn light_dismiss_popovers(
        &self,
        target: NodeHandle,
        down: bool,
    ) -> Result<(), Error> {
        if self
            .with_engine(Engine::topmost_auto_or_hint_popover)?
            .is_none()
        {
            self.inner
                .dialog_events
                .popover_pointerdown_target
                .replace(None);
            return Ok(());
        }
        let clicked = self.with_engine(|engine| engine.topmost_clicked_popover(target))?;
        if down {
            self.inner
                .dialog_events
                .popover_pointerdown_target
                .replace(Some(clicked));
            return Ok(());
        }
        let pressed = self
            .inner
            .dialog_events
            .popover_pointerdown_target
            .replace(None);
        if pressed == Some(clicked) {
            self.hide_all_popovers_until(clicked, false, true)?;
        }
        Ok(())
    }
}

/// The popover methods, as the DOM's `HTMLElement` popover API. Each
/// returns `Err(Error::InvalidArgument("not a popover"))` on an element
/// without a `popover` attribute, as the DOM's `NotSupportedError`.
impl Element {
    /// Show the popover, as the DOM's `showPopover({source})`.
    /// `beforetoggle` fires first and can stop it; `toggle` follows in the
    /// next turn. A showing popover is left as it is. A popover outside
    /// the document, or a modal dialog, returns [`Error::InvalidState`].
    pub fn show_popover(&self, source: Option<&Element>) -> Result<(), Error> {
        self.document
            .show_popover_steps(self.handle, true, source.map(|source| source.handle))
    }

    /// Hide the popover, as the DOM's `hidePopover()`, with the popovers
    /// above it. Focus goes back to where it was before it showed.
    pub fn hide_popover(&self) -> Result<(), Error> {
        self.document.hide_popover_steps(
            self.handle,
            HideSteps {
                focus_previous: true,
                fire_events: true,
                throw: true,
                source: None,
            },
        )
    }

    /// Show or hide the popover, as the DOM's `togglePopover({force,
    /// source})`: `force` `Some(true)` only shows and `Some(false)` only
    /// hides. Returns whether it is showing afterwards.
    pub fn toggle_popover(
        &self,
        force: Option<bool>,
        source: Option<&Element>,
    ) -> Result<bool, Error> {
        let document = &self.document;
        let source = source.map(|source| source.handle);
        let showing = document.with_engine(|engine| engine.is_popover_showing(self.handle))??;
        if showing && force != Some(true) {
            document.hide_popover_steps(
                self.handle,
                HideSteps {
                    focus_previous: true,
                    fire_events: true,
                    throw: true,
                    source,
                },
            )?;
        } else if !showing && force != Some(false) {
            document.show_popover_steps(self.handle, true, source)?;
        } else {
            let state = document.with_engine(|engine| engine.popover_state(self.handle))??;
            if state == PopoverState::NoPopover {
                return Err(Error::InvalidArgument(NOT_A_POPOVER));
            }
        }
        Ok(document.with_engine(|engine| engine.is_popover_showing(self.handle))??)
    }

    /// Whether the popover is showing, as `:popover-open` matches.
    pub fn is_popover_open(&self) -> Result<bool, Error> {
        Ok(self
            .document
            .with_engine(|engine| engine.is_popover_showing(self.handle))??)
    }
}
