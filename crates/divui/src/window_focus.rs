//! A window that opens without the focus, loses it, and gets it back.
//!
//! The order of the events is pinned Chromium's
//! (`tests/fidelity/fixtures/app-services-v1/window-focus-linux.json` and
//! `window-open-linux.json` beside it).

use crate::events::Event;
use crate::style::Error;
use crate::Document;
use div_engine::{Engine, NodeHandle};

impl Document {
    /// Whether the document's window has the focus, as the DOM's
    /// `document.hasFocus()`. A headless document has it until
    /// [`Self::set_window_focus`] says otherwise, a document in a window of
    /// the desktop gets it when the system activates the window.
    ///
    /// Listen for `focus` and `blur` with [`Self::on`] to follow it: with the
    /// window as target, they do not bubble from the elements.
    pub fn has_focus(&self) -> bool {
        self.with_engine(Engine::has_window_focus).unwrap_or(true)
    }

    /// The document goes into a window of the desktop that the system has not
    /// activated yet. `App` calls this. Call it in an embedder that shows the
    /// document in a window of its own, or in a headless test that plays a
    /// window's start, and then [`Self::set_window_focus`] when the system
    /// activates the window.
    ///
    /// The document hears nothing of it: until the first activation the focus
    /// moves without events, and there is no `blur` for a focus that the
    /// window never had. The first activation fires `focus` on the window,
    /// and a second time if no element has ever been focused, as in Chromium.
    ///
    /// An element focused before, while the document had the focus, has heard
    /// of it. The first activation doesn't tell it again, and it hears `blur`
    /// if it loses the focus before that.
    pub fn enter_window(&self) -> Result<(), Error> {
        self.with_engine_mut(|engine| {
            if engine.set_window_focus(false) {
                self.inner.focus_heard.set(engine.focused());
            }
            self.inner.window_is_new.set(true);
            Ok(())
        })
    }

    /// Whether an event ends the focus that `target` heard of before the
    /// document entered its window. It fires although the window is away.
    pub(crate) fn ends_heard_focus(&self, target: NodeHandle, event_type: &str) -> bool {
        let heard = self.inner.focus_heard.get() == Some(target);
        if heard && event_type == "focusout" {
            self.inner.focus_heard.set(None);
        }
        heard && matches!(event_type, "blur" | "focusout")
    }

    /// [`Self::enter_window`] for the application of another language facade.
    /// Callers must release every engine and facade borrow before calling.
    #[cfg(feature = "ffi-integration")]
    #[doc(hidden)]
    pub fn enter_window_for_native_facade(&self) -> Result<(), Error> {
        self.enter_window()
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
    /// `focus` and `focusin` on that element. The first activation of a
    /// window differs: see [`Self::enter_window`].
    pub fn set_window_focus(&self, focused: bool) -> Result<(), Error> {
        if !self.with_engine_mut(|engine| Ok(engine.set_window_focus(focused)))? {
            return Ok(());
        }
        let window = self.viewport_target()?;
        if focused {
            let heard = self.inner.focus_heard.take();
            // Chromium's page then has no place for the focus yet, and gives
            // it to the document as well. A listener of the first event can't
            // change that any more, even if it focuses an element.
            let twice = self.inner.window_is_new.take()
                && !self.with_engine(Engine::has_ever_focused)?;
            self.dispatch_to(window.handle, &Event::focus("focus", None))?;
            if twice && self.has_focus() {
                self.dispatch_to(window.handle, &Event::focus("focus", None))?;
            }
            for event in ["focus", "focusin"] {
                // A listener may have moved the focus or sent the window away.
                let target = self.with_engine(Engine::focused)?;
                if let Some(target) = target.filter(|target| heard != Some(*target)) {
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
            Some(target) if self.target_is_live(target)? => {
                match self.keep_host_composition(target)? {
                    Some(text) => Some((
                        target,
                        Event::editing_host_composition("compositionend", &text),
                    )),
                    None => self
                        .with_engine_mut(|engine| engine.keep_composition(target))?
                        .map(|text| (target, Event::composition("compositionend", &text))),
                }
            }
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
        if let Some((target, end)) = composition {
            if self.target_is_live(target)? {
                self.dispatch_to(target, &end)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::{Document, Element, ListenerOptions};
    use std::cell::RefCell;
    use std::rc::Rc;

    type Log = Rc<RefCell<Vec<String>>>;

    /// Two fields, neither ever focused, and the focus events since.
    fn untouched_fields() -> (Document, [Element; 2], Log) {
        let document = Document::new(200, 100).unwrap();
        let fields = ["first", "second"].map(|id| {
            let field = Element::create(&document, "input").unwrap();
            field.set_id(id).unwrap();
            document.body().append_child(&field).unwrap();
            field
        });
        let log = Log::default();
        let capture = ListenerOptions {
            capture: true,
            ..Default::default()
        };
        for event_type in ["focus", "focusin", "blur", "focusout"] {
            let log = log.clone();
            document
                .on_with(event_type, capture, move |event| {
                    let id = event.target().unwrap().get_attribute("id").unwrap();
                    let target = id.unwrap_or_else(|| "window".into());
                    log.borrow_mut().push(format!("{event_type} {target}"));
                })
                .unwrap();
        }
        (document, fields, log)
    }

    /// Two fields, the first focused, and the focus events since.
    fn fields() -> (Document, [Element; 2], Log) {
        let (document, fields, log) = untouched_fields();
        fields[0].focus().unwrap();
        assert_eq!(taken(&log), ["focus first", "focusin first"]);
        (document, fields, log)
    }

    fn taken(log: &Log) -> Vec<String> {
        log.borrow_mut().split_off(0)
    }

    #[test]
    fn a_window_does_not_repeat_the_focus_its_document_came_with() {
        let (document, _fields, log) = fields();
        document.enter_window().unwrap();
        // X11 repeats the state when the window appears.
        document.set_window_focus(false).unwrap();
        // `App::run` enters the window twice.
        document.enter_window().unwrap();
        assert!(!document.has_focus());
        assert!(taken(&log).is_empty());
        document.set_window_focus(true).unwrap();
        assert_eq!(taken(&log), ["focus window"]);
        // From here on the window's focus is the element's.
        document.set_window_focus(false).unwrap();
        assert_eq!(taken(&log), ["blur first", "focusout first", "blur window"]);
        document.set_window_focus(true).unwrap();
        assert_eq!(
            taken(&log),
            ["focus window", "focus first", "focusin first"]
        );
    }

    #[test]
    fn only_the_first_activation_of_an_untouched_document_fires_the_windows_focus_twice() {
        let (document, _fields, log) = untouched_fields();
        document.enter_window().unwrap();
        // X11 repeats the state when the window appears.
        document.set_window_focus(false).unwrap();
        document.set_window_focus(true).unwrap();
        assert_eq!(taken(&log), ["focus window", "focus window"]);
        document.set_window_focus(false).unwrap();
        document.set_window_focus(true).unwrap();
        assert_eq!(taken(&log), ["blur window", "focus window"]);

        // The document whose element has had the focus hears it once
        // (`blurred_before` in window-open-linux.json).
        let (document, [first, _], log) = fields();
        first.blur().unwrap();
        taken(&log);
        document.enter_window().unwrap();
        document.set_window_focus(true).unwrap();
        assert_eq!(taken(&log), ["focus window"]);
    }

    #[test]
    fn an_element_that_heard_focus_hears_blur_before_the_window_is_active() {
        let (document, [first, second], log) = fields();
        document.enter_window().unwrap();
        second.focus().unwrap();
        assert_eq!(taken(&log), ["blur first", "focusout first"]);
        // Both heard of no focus since, so the rest is silent.
        first.focus().unwrap();
        second.focus().unwrap();
        first.focus().unwrap();
        assert!(taken(&log).is_empty());
        document.set_window_focus(true).unwrap();
        assert_eq!(
            taken(&log),
            ["focus window", "focus first", "focusin first"]
        );
    }
}
