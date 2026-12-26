//! Whether the document's window has the focus.
//!
//! The focused element stays the same while the window is away, but it does
//! not match `:focus`, `:focus-visible` or `:focus-within`, and its caret is
//! not drawn, as pinned Chromium shows
//! (`tests/fidelity/fixtures/app-services-v1/window-focus-linux.json`).

use crate::{Engine, EngineError, NodeHandle};
use div_dom::FormControlRole;

pub(crate) struct WindowFocus {
    focused: bool,
    /// The focused button when the window lost the focus: a pointer that
    /// holds it no longer makes it `:active`, until the next pointer press.
    /// A key can still press it.
    pub(crate) released: Option<NodeHandle>,
    /// The control the held Space key presses.
    pub(crate) key_pressed: Option<NodeHandle>,
}

impl Default for WindowFocus {
    /// A document without a window acts as the one in front.
    fn default() -> Self {
        Self {
            focused: true,
            released: None,
            key_pressed: None,
        }
    }
}

impl Engine {
    /// Whether the document's window has the focus.
    pub fn has_window_focus(&self) -> bool {
        self.window_focus.focused
    }

    /// Record that the document's window got or lost the focus. Returns
    /// whether that is a change.
    pub fn set_window_focus(&mut self, focused: bool) -> bool {
        if self.window_focus.focused == focused {
            return false;
        }
        let had_editing_caret = self.editing_caret_point().is_some();
        self.window_focus.focused = focused;
        if had_editing_caret || self.editing_caret_point().is_some() {
            self.restart_editing_caret_blink();
        }
        if !focused {
            // A key held on a control no longer presses it.
            self.window_focus.key_pressed = None;
        }
        if let Some(handle) = self.focused {
            if let Ok(node) = self.resolve(handle) {
                self.write_engine_attribute(node, "data-divui-focused", focused.then_some(""));
            }
            let is_button = self
                .controls
                .get(&handle.index)
                .is_some_and(|control| control.role == FormControlRole::Button);
            if !focused && is_button {
                self.window_focus.released = Some(handle);
            }
        }
        self.note_selector_state_change();
        self.dirty.paint = true;
        self.paint_changes.unattributed = true;
        true
    }

    /// The control that a held Space key presses: it is `:active`, without
    /// its ancestors (the capture's `space_held`).
    pub fn set_key_pressed(&mut self, handle: Option<NodeHandle>) {
        if self.window_focus.key_pressed != handle {
            self.window_focus.key_pressed = handle;
            self.note_selector_state_change();
        }
    }

    pub fn key_pressed(&self) -> Option<NodeHandle> {
        self.window_focus.key_pressed
    }

    /// The focused element while the window has the focus.
    pub(crate) fn focused_in_window(&self) -> Option<NodeHandle> {
        self.focused.filter(|_| self.window_focus.focused)
    }

    /// End the composition in progress in this control and keep its text as
    /// an edit of the user's. Returns the text.
    pub fn keep_composition(&mut self, handle: NodeHandle) -> Result<Option<String>, EngineError> {
        let Some(control) = self.control_state(handle)? else {
            return Ok(None);
        };
        let Some((start, end)) = control.composition else {
            return Ok(None);
        };
        let text = control.value.get(start..end).unwrap_or_default().to_owned();
        if self.can_edit_text(handle)? {
            self.commit_composition(handle, &text)?;
        } else {
            self.finish_composition(handle)?;
        }
        Ok(Some(text))
    }
}
