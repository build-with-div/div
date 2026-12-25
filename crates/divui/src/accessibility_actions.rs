//! What a screen reader asks for, as the events a user would cause.
//!
//! Components listen for different parts of a press: a tab changes on
//! `mousedown`, a menu opens on `pointerdown`, a button acts on `click`. So
//! "press this" sends the whole press, and changing an ARIA slider sends the
//! arrow keys that WAI-ARIA's Authoring Practices give it.

use crate::{Document, Error, Event, Key, KeyEventType, Modifiers, MouseButton};
use div_engine::{
    AccessibilityAction, AccessibilityPlatformAction, AccessibilityRole, Engine, FocusOrigin,
    NodeHandle,
};

impl Document {
    /// Press and release the main button on `target`, wherever it is.
    pub(crate) fn press_for_accessibility(&self, target: NodeHandle) -> Result<(), Error> {
        let disabled =
            self.with_engine(|engine| engine.is_effectively_disabled(target).unwrap_or(false))?;
        if !disabled {
            for name in ["pointerdown", "mousedown", "pointerup", "mouseup"] {
                if !self.with_engine(|engine| engine.is_connected(target).unwrap_or(false))? {
                    return Ok(());
                }
                let (x, y) = self.centre_of(target)?;
                self.dispatch_to(
                    target,
                    &Event::pointer(name, 1, x, y, MouseButton::Main, Modifiers::NONE),
                )?;
            }
        }
        if !self.with_engine(|engine| engine.is_connected(target).unwrap_or(false))? {
            return Ok(());
        }
        self.dispatch_click(target, &Event::keyboard("click", 0, None, Modifiers::NONE))
    }

    fn centre_of(&self, target: NodeHandle) -> Result<(f32, f32), Error> {
        let boxes = self.with_engine_mut(|engine| engine.client_rects(target))?;
        Ok(boxes.first().map_or((0.0, 0.0), |first| {
            (first.x + first.width / 2.0, first.y + first.height / 2.0)
        }))
    }

    /// Do `action` through events where the element's own code has to act on
    /// it. Returns whether that was the case.
    pub(crate) fn act_through_events(
        &self,
        target: NodeHandle,
        action: &AccessibilityAction,
    ) -> Result<bool, Error> {
        let (wanted, increase) = match action {
            AccessibilityAction::Expand => (AccessibilityPlatformAction::Expand, false),
            AccessibilityAction::Collapse => (AccessibilityPlatformAction::Collapse, false),
            AccessibilityAction::Increment => (AccessibilityPlatformAction::Increment, true),
            AccessibilityAction::Decrement => (AccessibilityPlatformAction::Decrement, false),
            _ => return Ok(false),
        };
        if self.with_engine(|engine| engine.has_native_accessibility_action(target, wanted))?? {
            return Ok(false);
        }
        let node = self.with_engine_mut(|engine| engine.accessibility_node(target))?;
        // An element that is expanded already offers only to collapse.
        let Some(node) = node.filter(|node| node.supports_action(wanted)) else {
            return Ok(true);
        };
        if matches!(
            action,
            AccessibilityAction::Expand | AccessibilityAction::Collapse
        ) {
            self.press_for_accessibility(target)?;
            return Ok(true);
        }
        // Up is more on a slider. A splitter moves the way the arrow points,
        // and it stands across that way.
        let upright = format!("{:?}", node.orientation()).contains("Vertical");
        let key = match (
            node.role() == AccessibilityRole::Splitter,
            upright,
            increase,
        ) {
            (true, true, true) => Key::ArrowRight,
            (true, true, false) => Key::ArrowLeft,
            (true, false, true) | (false, _, false) => Key::ArrowDown,
            (true, false, false) | (false, _, true) => Key::ArrowUp,
        };
        self.change_focus(Some(target), FocusOrigin::Accessibility)?;
        if self.with_engine(Engine::focused)? == Some(target) {
            self.dispatch_key(KeyEventType::Down, key.clone(), Modifiers::NONE, false)?;
            self.dispatch_key(KeyEventType::Up, key, Modifiers::NONE, false)?;
        }
        Ok(true)
    }
}
