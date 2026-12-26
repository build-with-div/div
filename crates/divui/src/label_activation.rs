//! What a click does through a label or a form button.
//!
//! A click that no listener cancels acts on its target's own control first.
//! Then the target, or the nearest ancestor that is a label or a submit or
//! reset button, acts ([`div_engine::Engine::click_activation`]). A label
//! moves focus to its control and clicks it; `form_submission.rs` has the
//! buttons.
//!
//! The behavior is the one recorded from pinned Chromium 147 in
//! `tests/fidelity/fixtures/forms-activation-v1/chromium-linux.json`, which
//! `tests/forms_activation_oracle.rs` replays:
//!
//! - The label's own `click` has finished before the control is focused, and
//!   the control's `click` follows its `focus`. Stopping the first click's
//!   propagation doesn't stop the activation; cancelling it does.
//! - The control's click keeps the pointer's position and modifiers. Its
//!   `detail` is 0.
//! - The second and later clicks of a series click the control again but
//!   don't focus it.
//!
//! Not modelled: a drag that selects the label's text, which activates
//! nothing in Chromium. Div has no text selection outside text controls.

use super::Document;
use crate::element::Element;
use crate::events::{Event, MouseButton};
use crate::pointer::MouseInfo;
use crate::style::Error;
use crate::{Buttons, Modifiers, Point};
use div_dom::ElementTag;
use div_engine::{ClickActivation, Engine, FocusOrigin, NodeHandle};

impl Document {
    /// The default action, through a label or a form button, of a `click` on
    /// `target` that was not cancelled.
    pub(super) fn run_click_activation(
        &self,
        target: NodeHandle,
        click: &Event,
    ) -> Result<(), Error> {
        if !self.target_is_live(target)? {
            return Ok(());
        }
        if self.run_popover_target_activation(target)? {
            return Ok(());
        }
        if self.click_search_cancel(target, click)? {
            return Ok(());
        }
        // The summary line of a `details` without a `summary`: a press on
        // it, or Enter (a click at no point).
        let keyboard = click.mouse_info().is_none_or(|info| info.detail == 0);
        let (x, y) = (click.mouse_x, click.mouse_y);
        if self.with_engine_mut(|engine| {
            Ok::<_, div_engine::EngineError>(
                engine.is_summaryless_details(target)
                    && (keyboard || engine.on_default_summary(target, x, y)?),
            )
        })? {
            let open = self.with_engine(|engine| {
                engine
                    .attribute(target, "open")
                    .map(|value| value.is_some())
            })??;
            self.with_engine_mut(|engine| {
                if open {
                    engine.remove_attribute(target, "open").map(|_| ())
                } else {
                    engine.set_attribute(target, "open", "")
                }
            })?;
            return self.notify_control_activation(target);
        }
        match self.with_engine(|engine| engine.click_activation(target))?? {
            None => self.open_clicked_picker(target, click),
            Some(ClickActivation::Label { control }) => self.click_labeled_control(control, click),
            Some(ClickActivation::Submit { form, submitter }) => {
                self.submit_form(form, Some(submitter))
            }
            Some(ClickActivation::Reset { form }) => self.reset_form(form),
        }
    }

    fn click_labeled_control(&self, control: NodeHandle, click: &Event) -> Result<(), Error> {
        if click.mouse_info().is_none_or(|info| info.detail <= 1) {
            self.focus_from(control, FocusOrigin::Pointer)?;
            // The press was not in the control's text, so its caret shows.
            if self.with_engine(Engine::focused)? == Some(control) {
                self.mutate_control(control, true, |engine| engine.focus_text(control, false))?;
            }
        }
        // A focus listener may have destroyed the control.
        if !self.target_is_live(control)? {
            return Ok(());
        }
        let (x, y) = (click.mouse_x, click.mouse_y);
        let (offset_x, offset_y) =
            self.with_engine_mut(|engine| engine.local_point(control, x, y))?;
        let client = Point::new(f64::from(x), f64::from(y));
        let info = MouseInfo {
            button: Some(MouseButton::Main),
            buttons: Buttons::NONE,
            client,
            offset: Point::new(f64::from(offset_x), f64::from(offset_y)),
            screen: click.mouse_info().map_or(client, |info| info.screen),
            movement: Point::default(),
            modifiers: Modifiers(click.modifiers as u32),
            detail: 0,
        };
        let click = Event::from_mouse_info("click", 0, info);
        // In Chromium a press opens a select, and a click on it does nothing.
        // Div opens it on a click, which must not follow from its label.
        if self.with_engine(|engine| engine.element_tag(control))?? == ElementTag::Select {
            return self.dispatch_to(control, &click);
        }
        self.dispatch_click(control, &click)
    }
}

impl Element {
    /// The control this label is for, as the DOM's
    /// `HTMLLabelElement.control`: the element whose ID is its `for`, or
    /// without a `for` the first form control inside it. `None` when that
    /// isn't a control a label can name, such as a hidden input, and for any
    /// element that isn't a `label`.
    ///
    /// Clicking the label focuses and clicks this control, and the control
    /// is hovered and active with the label.
    pub fn labeled_control(&self) -> Result<Option<Element>, Error> {
        let control = self
            .document
            .with_engine(|engine| engine.labeled_control(self.handle))??;
        Ok(control.map(|handle| Self::from_handle(self.document.clone(), handle)))
    }
}
