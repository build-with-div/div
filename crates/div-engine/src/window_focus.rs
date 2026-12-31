//! Whether the document's window has the focus.
//!
//! The focused element stays the same while the window is away, but it does
//! not match `:focus` or `:focus-visible`, and its caret is not drawn. When
//! the window goes, nothing matches `:focus-within` any more. The focus can
//! still move, and then the elements that it enters match `:focus-within`:
//! the new focused element and its ancestors, except those that contained
//! the old one too, which stay as they were. All of it is pinned Chromium's
//! (`window-focus-linux.json` and `window-open-linux.json` in
//! `tests/fidelity/fixtures/app-services-v1`).

use crate::{Engine, EngineError, FocusOrigin, NodeHandle};
use div_dom::FormControlRole;

pub(crate) struct WindowFocus {
    focused: bool,
    /// The focused button when the window lost the focus: a pointer that
    /// holds it no longer makes it `:active`, until the next pointer press.
    /// A key can still press it.
    pub(crate) released: Option<NodeHandle>,
    /// The control the held Space key presses.
    pub(crate) key_pressed: Option<NodeHandle>,
    /// The focused element and those of its ancestors that the focus entered
    /// while the window was away. Not read while the window has the focus.
    entered_away: Vec<NodeHandle>,
    /// Whether an element has ever had the focus.
    was_on_element: bool,
}

/// What the focus leaves behind on its way to another element: see
/// [`Engine::leave_focus`].
#[derive(Debug, Clone, Default)]
pub struct FocusLeft {
    /// The element that had the focus, and its ancestors.
    path: Vec<NodeHandle>,
    /// Those of them that matched `:focus-within`.
    within: Vec<NodeHandle>,
}

impl Default for WindowFocus {
    /// A document without a window acts as the one in front.
    fn default() -> Self {
        Self {
            focused: true,
            released: None,
            key_pressed: None,
            entered_away: Vec::new(),
            was_on_element: false,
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
        self.window_focus.entered_away.clear();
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
            // The focus ring comes or goes.
            self.dirty_generations.paint += 1;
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

    /// Whether an element of the document has ever been the focused element,
    /// with its window active or not.
    pub fn has_ever_focused(&self) -> bool {
        self.window_focus.was_on_element
    }

    /// Whether an element matches `:focus-within`.
    pub(crate) fn matches_focus_within(&self, element: NodeHandle) -> Result<bool, EngineError> {
        let Some(focused) = self.focused else {
            return Ok(false);
        };
        let entered =
            self.window_focus.focused || self.window_focus.entered_away.contains(&element);
        if !entered {
            return Ok(false);
        }
        // Matching a selector only needs membership. Keep the public
        // target used by event paths, including for a scroll button.
        let mut current = self.public_event_target(focused);
        loop {
            let parent = self.parent(current)?;
            if current == element {
                return Ok(true);
            }
            let Some(parent) = parent else {
                return Ok(false);
            };
            current = parent;
        }
    }

    /// What the focus leaves behind if it moves now.
    pub(crate) fn focus_to_leave(&self) -> Result<FocusLeft, EngineError> {
        match self.focused {
            Some(focused) if !self.window_focus.focused => Ok(FocusLeft {
                path: self.path_to_root(focused)?,
                within: self.window_focus.entered_away.clone(),
            }),
            _ => Ok(FocusLeft::default()),
        }
    }

    /// The focus is on an element that didn't have it: note what it entered
    /// with the window away.
    pub(crate) fn note_focus_entered(&mut self, left: &FocusLeft) -> Result<(), EngineError> {
        self.window_focus.was_on_element = true;
        self.window_focus.entered_away = match self.focused {
            Some(focused) if !self.window_focus.focused => {
                let mut path = self.path_to_root(focused)?;
                path.retain(|element| {
                    !left.path.contains(element) || left.within.contains(element)
                });
                path
            }
            _ => Vec::new(),
        };
        Ok(())
    }

    /// [`Self::blur`] for an element that loses the focus to another one.
    /// Between the two, listeners run while nothing is focused. Give the
    /// result to [`Self::focus_after`].
    pub fn leave_focus(&mut self, handle: NodeHandle) -> Result<FocusLeft, EngineError> {
        let left = self.focus_to_leave()?;
        self.blur(handle)?;
        Ok(left)
    }

    /// [`Self::focus_with_origin`] for the element that gets the focus from
    /// the one that [`Self::leave_focus`] took it from.
    pub fn focus_after(
        &mut self,
        handle: NodeHandle,
        origin: FocusOrigin,
        left: &FocusLeft,
    ) -> Result<(), EngineError> {
        if self.focus_with_origin(handle, origin)?.is_none() {
            self.note_focus_entered(left)?;
        }
        Ok(())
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

#[cfg(test)]
mod tests {
    use crate::{Engine, FocusOrigin, NodeHandle, ViewportMetrics};
    use div_dom::ElementTag;

    /// Two buttons in a box, the first focused, with the window away.
    fn away() -> (Engine, NodeHandle, [NodeHandle; 2]) {
        let viewport = ViewportMetrics::from_logical_size(480.0, 400.0, 1.0).unwrap();
        let mut engine = Engine::new(viewport).unwrap();
        let root = engine.root();
        let mut child = |parent, tag| {
            let node = engine.create_native_element(tag).unwrap();
            engine.append_child(parent, node).unwrap();
            node
        };
        let group = child(root, ElementTag::Div);
        let buttons = [ElementTag::Button; 2].map(|tag| child(group, tag));
        engine.focus(buttons[0]).unwrap();
        engine.set_window_focus(false);
        (engine, group, buttons)
    }

    #[test]
    fn a_focus_that_moves_in_one_step_or_in_two_enters_the_same_elements() {
        for two_steps in [false, true] {
            let (mut engine, group, [first, second]) = away();
            let within = |engine: &Engine| {
                [group, first, second].map(|node| engine.matches_focus_within(node).unwrap())
            };
            assert_eq!(within(&engine), [false; 3]);
            if two_steps {
                let left = engine.leave_focus(first).unwrap();
                assert_eq!(within(&engine), [false; 3]);
                engine
                    .focus_after(second, FocusOrigin::Script, &left)
                    .unwrap();
            } else {
                engine.focus(second).unwrap();
            }
            assert_eq!(within(&engine), [false, false, true]);
            engine.set_window_focus(true);
            assert_eq!(within(&engine), [true, false, true]);
        }
    }

    #[test]
    fn focus_within_follows_the_event_path_when_a_subtree_moves() {
        let (mut engine, group, [first, second]) = away();
        engine.set_window_focus(true);
        let branch = engine.create_native_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), branch).unwrap();
        for destination in [branch, engine.root(), branch] {
            engine.detach(group).unwrap();
            engine.append_child(destination, group).unwrap();
            engine.focus(first).unwrap();
            let path = engine.path_to_root(first).unwrap();
            for node in [engine.root(), branch, group, first, second] {
                assert_eq!(
                    engine.matches_focus_within(node).unwrap(),
                    path.contains(&node)
                );
            }
        }
    }

    #[test]
    fn a_focus_that_comes_from_nowhere_enters_every_ancestor() {
        let (mut engine, group, [first, second]) = away();
        engine.blur(first).unwrap();
        engine.focus(second).unwrap();
        assert!(engine.matches_focus_within(group).unwrap());
        assert!(engine.matches_focus_within(second).unwrap());
        // Removing the focused element takes the focus away without a trace.
        engine.remove(second).unwrap();
        assert!(!engine.matches_focus_within(group).unwrap());
        engine.focus(first).unwrap();
        assert!(engine.matches_focus_within(group).unwrap());
    }
}
