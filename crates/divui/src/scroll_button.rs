//! Public native controls owned by a retained scroll container.

use crate::{AccessibilityAction, Element, Error, Rect, Style, StyleProperty, StyleValue};
pub use div_engine::{
    ScrollButtonAvailability, ScrollButtonDirection, ScrollButtonState, ScrollSnapStrictness,
};

/// A native scroll button with origin-owned lifetime and shared Engine defaults.
///
/// Pointer and accessibility clicks use the same cancelable event/default path.
/// Enter and Space activate on keydown. Application event targets and the
/// public focused element are the originating scroller. Register callbacks on
/// [`Self::origin`]; no document scripts or synthetic application handler are
/// needed to implement the control.
#[derive(Debug, Clone)]
pub struct ScrollButton {
    element: Element,
}

impl Element {
    /// Create a scroll button for this container. Direction is unique per
    /// origin. The button moves, detaches and is removed with this element.
    pub fn create_scroll_button(
        &self,
        direction: ScrollButtonDirection,
    ) -> Result<ScrollButton, Error> {
        let handle = self
            .document
            .with_engine_mut(|engine| engine.create_scroll_button(self.handle, direction))?;
        Ok(ScrollButton {
            element: Element::from_handle(self.document.clone(), handle),
        })
    }

    /// Look up this element's generated scroll button in the specified direction, if present.
    pub fn scroll_button(
        &self,
        direction: ScrollButtonDirection,
    ) -> Result<Option<ScrollButton>, Error> {
        let handle = self
            .document
            .with_engine(|engine| engine.scroll_button(self.handle, direction))??;
        Ok(handle.map(|handle| ScrollButton {
            element: Element::from_handle(self.document.clone(), handle),
        }))
    }

    /// Set the logical block and inline snap alignment through retained
    /// declarations; the compatibility single value still sets both axes.
    pub fn set_scroll_snap_alignment(
        &self,
        block: crate::typed_style::ScrollSnapAlign,
        inline: crate::typed_style::ScrollSnapAlign,
    ) -> Result<(), Error> {
        self.set_property(
            StyleProperty::ScrollSnapAlign,
            StyleValue::Renderer(crate::typed_style::RendererStyleValue::ScrollSnapAlignPair(
                [block, inline],
            )),
        )
    }

    /// Select a native targeted area for the shared snap tie-breaking rules.
    pub fn set_scroll_snap_target(&self, target: Option<&Element>) -> Result<(), Error> {
        if target.is_some_and(|target| {
            !std::rc::Rc::ptr_eq(&self.document.inner, &target.document.inner)
        }) {
            return Err(div_engine::EngineError::WrongDocument.into());
        }
        self.document.with_engine_mut(|engine| {
            engine.set_scroll_snap_target(self.handle, target.map(|target| target.handle))
        })
    }

    /// Settle at the end of a native scroll gesture using authored snap areas.
    /// Layout changes also preserve the current snapped target automatically.
    pub fn settle_native_scroll_snap(&self) -> Result<bool, Error> {
        self.document
            .with_engine_mut(|engine| engine.settle_native_scroll_snap(self.handle))
    }
}

impl ScrollButton {
    /// Return the element whose `::scroll-button()` this is.
    pub fn origin(&self) -> Result<Element, Error> {
        let state = self.state()?;
        Ok(Element::from_handle(
            self.element.document.clone(),
            state.origin,
        ))
    }

    /// Read the current scroll button state.
    pub fn state(&self) -> Result<ScrollButtonState, Error> {
        self.element
            .document
            .with_engine_mut(|engine| engine.scroll_button_state(self.element.handle))
    }

    /// Read the logical scroll direction controlled by this button.
    pub fn direction(&self) -> Result<ScrollButtonDirection, Error> {
        Ok(self.state()?.direction)
    }
    /// Return whether the button can scroll in its direction.
    pub fn is_enabled(&self) -> Result<bool, Error> {
        Ok(self.state()?.enabled)
    }

    /// Update direction without changing ownership, style or handle identity.
    /// A collision with another owned direction leaves both buttons intact.
    pub fn set_direction(&self, direction: ScrollButtonDirection) -> Result<(), Error> {
        self.element.document.with_engine_mut(|engine| {
            engine.set_scroll_button_direction(self.element.handle, direction)
        })
    }

    /// Replace the text shown by the generated button.
    pub fn set_text(&self, text: &str) -> Result<(), Error> {
        self.element.set_text(text)
    }
    /// Set a typed style declaration on the generated button.
    pub fn set_property(&self, property: StyleProperty, value: StyleValue) -> Result<(), Error> {
        self.element.set_property(property, value)
    }
    /// As [`Element::apply_style`](crate::Element::apply_style).
    pub fn apply_style(&self, style: &Style) -> Result<(), Error> {
        self.element.apply_style(style)
    }
    /// Enable or disable the button's native control appearance.
    pub fn set_native_appearance(&self, enabled: bool) -> Result<(), Error> {
        self.element.set_native_appearance(enabled)
    }
    /// Read the button's resolved style.
    pub fn computed_style(&self) -> Result<crate::ComputedStyle, Error> {
        self.element.computed_style()
    }
    /// Read the viewport-relative bounding box, or `None` if there is no box.
    pub fn bounding_rect(&self) -> Result<Option<Rect>, Error> {
        self.element.bounding_rect()
    }
    /// Read the button's viewport-relative fragment rectangles.
    pub fn client_rects(&self) -> Result<Vec<Rect>, Error> {
        self.element.client_rects()
    }

    /// Author suppression is independent of boundary-derived availability.
    pub fn set_disabled(&self, disabled: bool) -> Result<(), Error> {
        if disabled {
            self.element.set_attribute("disabled", "")
        } else {
            self.element.remove_attribute("disabled").map(|_| ())
        }
    }

    /// Set the accessible name of the button.
    pub fn set_accessibility_label(&self, label: &str) -> Result<(), Error> {
        self.element.set_attribute("aria-label", label)
    }

    /// Return the button's node ID in the accessibility tree.
    pub fn accessibility_node_id(&self) -> Result<crate::AccessibilityNodeId, Error> {
        self.element
            .document
            .with_engine(|engine| engine.accessibility_node_id(self.element.handle))?
            .map_err(Into::into)
    }

    /// Request focus for the button.
    pub fn focus(&self) -> Result<(), Error> {
        self.element.focus()
    }
    /// Clear the button's focus if it has focus.
    pub fn blur(&self) -> Result<(), Error> {
        self.element.blur()
    }
    /// Return whether the button itself is focused.
    pub fn has_focus(&self) -> Result<bool, Error> {
        self.element
            .document
            .with_engine(|engine| engine.focused() == Some(self.element.handle))
    }

    /// Run an ordinary cancelable native click through retained default action.
    pub fn activate(&self) -> Result<(), Error> {
        self.element
            .perform_accessibility_action(AccessibilityAction::Click)
    }

    /// Perform an accessibility action on the generated button.
    pub fn perform_accessibility_action(&self, action: AccessibilityAction) -> Result<(), Error> {
        self.element.perform_accessibility_action(action)
    }

    /// Remove the owned control and invalidate its generation-checked handle.
    pub fn remove(&self) -> Result<(), Error> {
        self.element.remove()
    }
}
