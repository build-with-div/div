//! Hover Card: the headless hover card behind shadcn/ui's `HoverCard`, a
//! preview shown while the pointer rests on a trigger (usually a link).
//! Written for Div from the HTML `popover` attribute's `hint` state and
//! WCAG 2.2 SC 1.4.13 ("Content on Hover or Focus"). It is not a port.
//!
//! - The trigger is any element, with `data-state`. The card opens
//!   `open_delay_ms` after the pointer enters the trigger or the trigger
//!   takes focus, and closes `close_delay_ms` after the pointer leaves
//!   both trigger and card, or focus leaves the trigger. Coming back
//!   before the delay ends cancels it, so the pointer can cross the gap
//!   onto the card and stay there (SC 1.4.13 "hoverable"). A select's list
//!   or a menu open in the card keeps it open.
//! - The content has `data-state` and `popover="manual"`: while open it is
//!   in the top layer. Escape (SC 1.4.13 "dismissible") and a press outside
//!   it and its trigger close it (`dismiss.rs`), through its state, so
//!   a styled content animates out first. Opening does not move focus.
//!   As a hint for sighted pointer users, it gets no role; what it shows
//!   should be reachable elsewhere.
//! - It is placed against the trigger like the popover ([`super::popover`]):
//!   below and centered by default, flipped and shifted into the viewport,
//!   with `data-side` and `data-align`.
//!
//! The delays default to 700ms and 300ms, Radix's documented defaults, to
//! be checked against the pinned shadcn files when they are recorded. The
//! styled layer mounts the content where the component is and adds its
//! classes. Not built: right-to-left.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use div::prelude::{create_effect, current_document, on_cleanup, Element, Signal, WeakElement};

use super::controllable::{Controllable, OnChange};
use super::dismiss::Layer;
use super::popup::{
    close_popups_within, has_modal_popup_within, place_popover, Align, Placement, Side,
};
use super::roving_focus::{listen, set_attribute};
use super::timer::{after, FrameTimer};

/// How a [`HoverCardState`] starts.
#[derive(Clone)]
pub struct HoverCardOptions {
    /// Whether the card is open, held by the caller (controlled), or
    /// `None`.
    pub open: Option<Signal<bool>>,
    /// Whether the card starts open when uncontrolled.
    pub default_open: bool,
    /// Called with the new state when the user opens or closes it.
    pub on_open_change: Option<OnChange<bool>>,
    /// Milliseconds from the pointer entering (or focus) to opening.
    pub open_delay_ms: f64,
    /// Milliseconds from the pointer leaving (or blur) to closing.
    pub close_delay_ms: f64,
}

impl Default for HoverCardOptions {
    fn default() -> Self {
        Self {
            open: None,
            default_open: false,
            on_open_change: None,
            open_delay_ms: 700.0,
            close_delay_ms: 300.0,
        }
    }
}

struct HoverCard {
    open: Controllable<bool>,
    open_delay_ms: f64,
    close_delay_ms: f64,
    trigger: RefCell<Option<WeakElement>>,
    content: RefCell<Option<Element>>,
    placement: Cell<Placement>,
    pending: RefCell<Option<FrameTimer>>,
    layer: RefCell<Option<Layer>>,
}

/// The state of one hover card, shared by its parts. Clones share it.
#[derive(Clone)]
pub struct HoverCardState {
    card: Rc<HoverCard>,
}

impl HoverCardState {
    /// A new hover card, placed below its trigger, centered, touching it
    /// until [`Self::set_placement`] says otherwise.
    pub fn new(options: HoverCardOptions) -> Self {
        let open = match options.open {
            Some(signal) => {
                Controllable::controlled_for("HoverCard", "open", signal, options.on_open_change)
            }
            None => Controllable::uncontrolled(options.default_open, options.on_open_change),
        };
        Self {
            card: Rc::new(HoverCard {
                open,
                open_delay_ms: options.open_delay_ms.max(0.0),
                close_delay_ms: options.close_delay_ms.max(0.0),
                trigger: RefCell::new(None),
                content: RefCell::new(None),
                placement: Cell::new(Placement {
                    side: Side::Bottom,
                    align: Align::Center,
                    side_offset: 0.0,
                    align_offset: 0.0,
                }),
                pending: RefCell::new(None),
                layer: RefCell::new(None),
            }),
        }
    }

    /// Whether the card is open. Inside an effect, the effect reruns when
    /// it changes.
    pub fn is_open(&self) -> bool {
        self.card.open.get()
    }

    /// Ask for the card to open or close at once. A controlled card
    /// reports the request and leaves the change to the caller.
    pub fn set_open(&self, open: bool) {
        self.cancel_pending();
        self.card.open.set(open);
    }

    /// Where the content goes: on `side` of the trigger, `side_offset`
    /// pixels away, lined up by `align` and moved `align_offset` along it.
    pub fn set_placement(&self, side: Side, align: Align, side_offset: f32, align_offset: f32) {
        self.card.placement.set(Placement {
            side,
            align,
            side_offset,
            align_offset,
        });
        self.place();
    }

    /// Make `trigger` open the card on hover and focus.
    pub fn attach_trigger(&self, trigger: &Element) {
        *self.card.trigger.borrow_mut() = Some(trigger.downgrade());
        let state = self.clone();
        let weak = trigger.downgrade();
        create_effect(move || {
            let open = state.is_open();
            if let Some(trigger) = weak.upgrade() {
                set_attribute(&trigger, "data-state", state_name(open));
            }
        });
        for event in ["pointerenter", "focus"] {
            let state = self.clone();
            listen(trigger, event, move |_| state.schedule(true));
        }
        for event in ["pointerleave", "blur"] {
            let state = self.clone();
            listen(trigger, event, move |_| state.schedule(false));
        }
    }

    /// The content: a `popover="hint"` element, shown in the top layer
    /// while open. Mount it where the component is. Build one per state.
    pub fn content(&self) -> Element {
        let content = Element::create(&current_document(), "div").expect("create the card");
        set_attribute(&content, "popover", "manual");
        set_attribute(&content, "data-state", "closed");
        *self.card.content.borrow_mut() = Some(content.clone());
        let state = self.clone();
        listen(&content, "pointerenter", move |_| state.schedule(true));
        let state = self.clone();
        listen(&content, "pointerleave", move |_| state.schedule(false));
        // Should anything else hide it, follow.
        let state = self.clone();
        // `beforetoggle` comes at once; `toggle` waits for a later turn.
        listen(&content, "beforetoggle", move |event| {
            if event.new_state == "closed" && state.card.open.try_get().unwrap_or(false) {
                state.set_open(false);
            }
        });
        let state = self.clone();
        create_effect(move || {
            let open = state.is_open();
            state.sync(open);
        });
        let state = self.clone();
        on_cleanup(move || {
            state.cancel_pending();
            state.card.layer.borrow_mut().take();
        });
        content
    }

    /// Open (or close) after the delay, unless already so; replaces any
    /// pending change, so coming back cancels a pending close.
    fn schedule(&self, open: bool) {
        self.schedule_after_list(open, false);
    }

    /// [`Self::schedule`], with whether a list was open in the card when the
    /// delay began. An open list or menu takes the page's pointer input, so
    /// the pointer leaves the card without moving: the card stays until the
    /// list has closed, and then for a full delay, in which the pointer
    /// enters it again if it is still there.
    fn schedule_after_list(&self, open: bool, had_list: bool) {
        self.cancel_pending();
        if self.card.open.try_get() == Some(open) {
            return;
        }
        let delay = if open {
            self.card.open_delay_ms
        } else {
            self.card.close_delay_ms
        };
        let state = self.clone();
        let timer = after(delay, move || {
            state.card.pending.borrow_mut().take();
            let content = state.card.content.borrow().clone();
            let has_list = !open && content.is_some_and(|card| has_modal_popup_within(&card));
            if has_list || had_list {
                state.schedule_after_list(open, has_list);
            } else if state.card.open.try_get().is_some() {
                state.card.open.set(open);
            }
        });
        *self.card.pending.borrow_mut() = Some(timer);
    }

    fn cancel_pending(&self) {
        if let Some(timer) = self.card.pending.borrow_mut().take() {
            timer.cancel();
        }
    }

    fn place(&self) {
        let content = self.card.content.borrow().clone();
        let trigger = self
            .card
            .trigger
            .borrow()
            .as_ref()
            .and_then(WeakElement::upgrade);
        if let (Some(content), Some(trigger)) = (content, trigger) {
            if content.is_popover_open().unwrap_or(false) {
                place_popover(&content, &trigger, self.card.placement.get());
            }
        }
    }

    fn sync(&self, open: bool) {
        let Some(content) = self.card.content.borrow().clone() else {
            return;
        };
        set_attribute(&content, "data-state", state_name(open));
        let showing = content.is_popover_open().unwrap_or(false);
        if open && !showing && !content.is_connected().unwrap_or(false) {
            // Open from the start: show once the content is mounted.
            let state = self.clone();
            current_document().request_animation_frame(move |_| {
                if state.card.open.try_get() == Some(true) {
                    state.sync(true);
                }
            });
        } else if open && !showing {
            if content.show_popover(None).is_ok() {
                self.place();
                let state = self.clone();
                let trigger = self.card.trigger.borrow().clone();
                *self.card.layer.borrow_mut() = Some(Layer::open(&content, trigger, move || {
                    state.cancel_pending();
                    state.set_open(false);
                }));
            }
        } else if !open && showing {
            close_popups_within(&content);
            self.card.layer.borrow_mut().take();
            // A styled content animates out first.
            let state = self.clone();
            let weak = content.downgrade();
            super::presence::after_exit(&content, move || {
                if state.card.open.try_get() != Some(true) {
                    if let Some(content) = weak.upgrade() {
                        let _ = content.hide_popover();
                    }
                }
            });
        }
    }
}

fn state_name(open: bool) -> &'static str {
    if open {
        "open"
    } else {
        "closed"
    }
}

#[cfg(test)]
mod tests {
    use div::prelude::{with_document, Document, Element};
    use div::MouseEventType;

    use super::*;
    use crate::primitives::popover::tests::Driver;
    use crate::primitives::Key;

    struct Page {
        driver: Driver,
        state: HoverCardState,
        trigger: Element,
        content: Element,
    }

    fn page() -> Page {
        page_with(HoverCardOptions::default())
    }

    fn page_with(options: HoverCardOptions) -> Page {
        let document = Document::new(800, 600).unwrap();
        let (state, trigger, content) = with_document(&document, || {
            let state = HoverCardState::new(options);
            state.set_placement(Side::Bottom, Align::Center, 4.0, 0.0);
            let wrapper = Element::create(&document, "div").unwrap();
            wrapper
                .set_attribute("style", "padding: 200px 300px")
                .unwrap();
            let trigger = Element::create(&document, "a").unwrap();
            trigger.set_attribute("href", "#profile").unwrap();
            trigger.set_text("@nextjs").unwrap();
            state.attach_trigger(&trigger);
            let content = state.content();
            content
                .set_attribute("style", "width: 256px; height: 100px")
                .unwrap();
            wrapper.append_child(&trigger).unwrap();
            wrapper.append_child(&content).unwrap();
            document.body().append_child(&wrapper).unwrap();
            (state, trigger, content)
        });
        let mut driver = Driver::new(document);
        driver.frames(32.0);
        Page {
            driver,
            state,
            trigger,
            content,
        }
    }

    #[test]
    fn a_card_open_from_the_start_shows_once_mounted() {
        let page = page_with(HoverCardOptions {
            default_open: true,
            ..Default::default()
        });
        assert!(page.state.is_open());
        assert!(
            page.content.is_popover_open().unwrap(),
            "shown in the top layer"
        );
    }

    #[test]
    fn hovering_opens_it_after_the_delay_without_taking_focus() {
        let mut page = page();
        page.driver.hover(&page.trigger);
        page.driver.frames(600.0);
        assert!(!page.state.is_open(), "not before 700ms");
        page.driver.frames(150.0);
        assert!(page.state.is_open());
        assert!(page.content.is_popover_open().unwrap(), "in the top layer");
        assert_eq!(
            page.trigger.get_attribute("data-state").unwrap().as_deref(),
            Some("open")
        );
        assert!(page.driver.focused().is_none(), "focus stays where it was");
        let (anchor, own) = (
            page.trigger.bounding_rect().unwrap().unwrap(),
            page.content.bounding_rect().unwrap().unwrap(),
        );
        assert!(
            (own.y - (anchor.y + anchor.height + 4.0)).abs() < 0.5,
            "{own:?} under {anchor:?}"
        );
    }

    #[test]
    fn the_pointer_can_move_onto_the_card_and_closing_waits() {
        let mut page = page();
        page.driver.hover(&page.trigger);
        page.driver.frames(800.0);
        assert!(page.state.is_open());
        // Off the trigger, then onto the card within the close delay.
        page.driver.mouse(&[MouseEventType::Move], 5.0, 5.0);
        page.driver.frames(100.0);
        page.driver.hover(&page.content);
        page.driver.frames(500.0);
        assert!(page.state.is_open(), "hovering the card keeps it");
        page.driver.mouse(&[MouseEventType::Move], 5.0, 5.0);
        page.driver.frames(200.0);
        assert!(page.state.is_open(), "closing waits 300ms");
        page.driver.frames(150.0);
        assert!(!page.state.is_open());
        assert!(!page.content.is_popover_open().unwrap());
    }

    #[test]
    fn a_short_pass_over_the_trigger_opens_nothing() {
        let mut page = page();
        page.driver.hover(&page.trigger);
        page.driver.frames(300.0);
        page.driver.mouse(&[MouseEventType::Move], 5.0, 5.0);
        page.driver.frames(800.0);
        assert!(!page.state.is_open());
    }

    #[test]
    fn focus_opens_it_and_escape_closes_it() {
        let mut page = page();
        page.trigger.focus().unwrap();
        page.driver.frames(800.0);
        assert!(page.state.is_open(), "keyboard focus opens it too");
        page.driver.press(Key::Escape);
        assert!(!page.state.is_open(), "Escape dismisses it");
        assert!(!page.content.is_popover_open().unwrap());
    }

    #[test]
    fn a_link_trigger_takes_focus() {
        let page = page();
        page.trigger.focus().unwrap();
        assert!(page.trigger.has_focus().unwrap());
    }
}
