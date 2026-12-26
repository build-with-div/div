//! A window that loses the focus, and gets it back.
//!
//! The order of the events is pinned Chromium's
//! (`tests/fidelity/fixtures/app-services-v1/window-focus-linux.json`).

use crate::events::Event;
use crate::style::Error;
use crate::Document;
use div_engine::Engine;

impl Document {
    /// Whether the document's window has the focus, as the DOM's
    /// `document.hasFocus()`. A headless document has it until
    /// [`Self::set_window_focus`] says otherwise.
    ///
    /// Listen for `focus` and `blur` with [`Self::on`] to follow it: with the
    /// window as target, they do not bubble from the elements.
    pub fn has_focus(&self) -> bool {
        self.with_engine(Engine::has_window_focus).unwrap_or(true)
    }

    /// Bring `:active` in line with the control that a held key presses.
    pub(crate) fn show_key_press(&self) -> Result<(), Error> {
        let pressed = self.inner.keyboard_activation.get().map(|(node, _)| node);
        if self.with_engine(Engine::key_pressed)? != pressed {
            self.with_engine_mut(|engine| {
                engine.set_key_pressed(pressed);
                Ok(())
            })?;
        }
        Ok(())
    }

    /// Tell the document that its window got or lost the focus. The desktop
    /// runtime does this; call it in a headless test or from an embedder.
    ///
    /// Losing it commits the edit in progress (`change`), then fires `blur`
    /// and `focusout` on the focused element and `blur` on the window, and
    /// ends a composition, whose text stays. A key held on a button no longer
    /// clicks it. The focused element stays the focused element, without
    /// `:focus`. Getting the focus back fires `focus` on the window, then
    /// `focus` and `focusin` on that element.
    pub fn set_window_focus(&self, focused: bool) -> Result<(), Error> {
        if !self.with_engine_mut(|engine| Ok(engine.set_window_focus(focused)))? {
            return Ok(());
        }
        let window = self.viewport_target()?;
        if focused {
            self.dispatch_to(window.handle, &Event::focus("focus", None))?;
            for event in ["focus", "focusin"] {
                // A listener may have moved the focus or sent the window away.
                if let Some(target) = self.with_engine(Engine::focused)? {
                    if self.has_focus() && self.target_is_live(target)? {
                        self.dispatch_to(target, &Event::focus(event, None))?;
                    }
                }
            }
            return Ok(());
        }
        self.close_popups(crate::native_popup::Closing::Dismissed)?;
        self.inner.keyboard_activation.set(None);
        self.show_key_press()?;
        // The preview is part of the edit that `change` reports, and its
        // `compositionend` comes last.
        let composition = match self.inner.composition_target.take() {
            Some(target) if self.target_is_live(target)? => self
                .with_engine_mut(|engine| engine.keep_composition(target))?
                .map(|text| (target, text)),
            _ => None,
        };
        if let Some(target) = self.with_engine(Engine::focused)? {
            self.commit_text_edit(target)?;
            for event in ["blur", "focusout"] {
                if self.target_is_live(target)? {
                    self.dispatch_to(target, &Event::focus(event, None))?;
                }
            }
        }
        self.dispatch_to(window.handle, &Event::focus("blur", None))?;
        if let Some((target, text)) = composition {
            if self.target_is_live(target)? {
                self.dispatch_to(target, &Event::composition("compositionend", &text))?;
            }
        }
        Ok(())
    }
}
