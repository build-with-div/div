//! A popup layer for the menu and the select: content in a `position:
//! fixed` wrapper that is appended to the body while open, placed against
//! its trigger, and modal for the pointer.
//!
//! Div has no popover API and no anchor positioning, so this does what a
//! browser page does without them:
//!
//! - the wrapper is appended to the body on [`Popup::show`] (or to the
//!   open modal dialog holding the trigger, which makes the rest of the page
//!   inert) and detached on [`Popup::hide`], which first returns focus to
//!   the trigger;
//! - it is placed below the trigger, `side_offset` pixels away, aligned at
//!   the trigger's start, center or end; flipped above the trigger when it
//!   does not fit below and fits above; shifted to stay inside the viewport;
//!   and given a `max-height` of the room left on its side. It is placed
//!   again when anything scrolls;
//! - while it shows, the body has `pointer-events: none` and the wrapper
//!   `auto`, so the page under a press outside receives nothing, and a
//!   press outside the wrapper and the trigger calls the popup's
//!   outside-press callback without moving focus.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use div::prelude::{current_document, Element, Event, WeakElement};
use div::typed_style::StyleProperty;
use div::{ListenerHandle, Rect};

use super::roving_focus::set_attribute;
use crate::css::set;

/// Where a popup lines up with its trigger along the trigger's width.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Align {
    /// The popup's left edge at the trigger's left edge.
    #[default]
    Start,
    /// Centered on the trigger.
    Center,
    /// The popup's right edge at the trigger's right edge.
    End,
}

impl Align {
    /// The `data-align` value.
    pub fn name(self) -> &'static str {
        match self {
            Align::Start => "start",
            Align::Center => "center",
            Align::End => "end",
        }
    }
}

/// The open modal `dialog` holding `element`, if any: a popup for a
/// trigger inside it must be mounted in it, because a modal dialog makes
/// everything outside it inert and paints above it (HTML's top layer).
pub(crate) fn top_layer_of(element: &Element) -> Option<Element> {
    let mut current = element.parent().ok().flatten();
    while let Some(node) = current {
        if node.local_name().ok().flatten().as_deref() == Some("dialog")
            && node.backdrop_style().ok().flatten().is_some()
        {
            return Some(node);
        }
        current = node.parent().ok().flatten();
    }
    None
}

/// Whether `element` is mounted in a top-layer dialog rather than on the
/// body. There its fixed position is relative to the dialog (DialogContent
/// is transformed), so coordinates are corrected by the measured origin;
/// on the body they are the viewport's.
pub(crate) fn in_top_layer(element: &Element) -> bool {
    element
        .parent()
        .ok()
        .flatten()
        .is_some_and(|parent| parent.local_name().ok().flatten().as_deref() == Some("dialog"))
}

/// Called with the trigger's box before each placement.
type BeforePlace = Box<dyn Fn(&Element, Rect)>;

pub(crate) struct Popup {
    wrapper: Element,
    content: Element,
    trigger: RefCell<Option<WeakElement>>,
    align: Cell<Align>,
    side_offset: Cell<f32>,
    listeners: RefCell<Vec<ListenerHandle>>,
    before_place: RefCell<Option<BeforePlace>>,
}

impl Popup {
    /// A hidden popup holding `content`.
    pub(crate) fn new(content: &Element) -> Rc<Self> {
        let wrapper = Element::create(&current_document(), "div").expect("create the wrapper");
        set(
            &wrapper,
            &[
                ("position", "fixed"),
                ("left", "0px"),
                ("top", "0px"),
                ("z-index", "50"),
                ("pointer-events", "auto"),
            ],
        );
        wrapper.append_child(content).expect("hold the content");
        Rc::new(Self {
            wrapper,
            content: content.clone(),
            trigger: RefCell::new(None),
            align: Cell::new(Align::Start),
            side_offset: Cell::new(4.0),
            listeners: RefCell::new(Vec::new()),
            before_place: RefCell::new(None),
        })
    }

    pub(crate) fn set_trigger(&self, trigger: &Element) {
        *self.trigger.borrow_mut() = Some(trigger.downgrade());
    }

    pub(crate) fn trigger(&self) -> Option<Element> {
        self.trigger
            .borrow()
            .as_ref()
            .and_then(WeakElement::upgrade)
    }

    pub(crate) fn set_placement(&self, align: Align, side_offset: f32) {
        self.align.set(align);
        self.side_offset.set(side_offset);
    }

    /// Run `hook` with the content and the trigger's box before each
    /// placement, to size the content from the trigger.
    pub(crate) fn before_place(&self, hook: impl Fn(&Element, Rect) + 'static) {
        *self.before_place.borrow_mut() = Some(Box::new(hook));
    }

    pub(crate) fn is_shown(&self) -> bool {
        self.wrapper.is_connected().unwrap_or(false)
    }

    /// Whether the trigger is in the document, so the popup can show.
    pub(crate) fn can_show(&self) -> bool {
        self.trigger()
            .is_some_and(|trigger| trigger.is_connected().unwrap_or(false))
    }

    /// Append the popup to the body and place it. A press outside it and
    /// its trigger then calls `on_outside_press`.
    pub(crate) fn show(self: &Rc<Self>, on_outside_press: impl Fn() + 'static) {
        if self.is_shown() {
            return;
        }
        let document = current_document();
        let body = document.body();
        let parent = self
            .trigger()
            .and_then(|trigger| top_layer_of(&trigger))
            .unwrap_or_else(|| body.clone());
        parent
            .append_child(&self.wrapper)
            .expect("attach the popup");
        set(&body, &[("pointer-events", "none")]);
        self.place();
        let popup = Rc::downgrade(self);
        let pressed = document
            .on("pointerdown", move |event| {
                if let Some(popup) = popup.upgrade() {
                    if popup.is_outside(event) {
                        // The press does not move focus: it returns to the
                        // trigger when the popup hides.
                        event.prevent_default();
                        on_outside_press();
                    }
                }
            })
            .expect("listen for presses");
        let popup = Rc::downgrade(self);
        let scrolled = document
            .on_capture("scroll", move |event| {
                if let Some(popup) = popup.upgrade() {
                    // The list scrolling itself leaves the trigger where it
                    // is: placing again would only undo its scroll.
                    let inside = event
                        .target()
                        .is_some_and(|target| popup.wrapper.contains(&target).unwrap_or(false));
                    if !inside {
                        popup.place();
                    }
                }
            })
            .expect("listen for scrolls");
        self.listeners.borrow_mut().extend([pressed, scrolled]);
    }

    /// Focus the trigger and detach the popup.
    pub(crate) fn hide(&self) {
        if !self.is_shown() {
            return;
        }
        self.release();
        if let Some(trigger) = self.trigger() {
            let _ = trigger.focus();
        }
        self.wrapper.detach().expect("detach the popup");
    }

    /// Detach the popup without moving focus, for a component that goes
    /// away while its popup shows: the wrapper, the listeners and the
    /// body's `pointer-events: none` would otherwise stay behind.
    pub(crate) fn dispose(&self) {
        if !self.is_shown() {
            return;
        }
        self.release();
        let _ = self.wrapper.detach();
    }

    fn release(&self) {
        for listener in self.listeners.borrow_mut().drain(..) {
            let _ = listener.remove();
        }
        let _ = current_document()
            .body()
            .remove_property(StyleProperty::PointerEvents);
    }

    fn is_outside(&self, event: &Event) -> bool {
        let Some(target) = event.target() else {
            return true;
        };
        let inside = self.wrapper.contains(&target).unwrap_or(false)
            || self
                .trigger()
                .is_some_and(|trigger| trigger.contains(&target).unwrap_or(false));
        !inside
    }

    /// Place the shown popup against its trigger.
    pub(crate) fn place(&self) {
        let Some(trigger) = self.trigger() else {
            return;
        };
        let Ok(Some(anchor)) = trigger.bounding_rect() else {
            return;
        };
        if let Some(hook) = self.before_place.borrow().as_ref() {
            hook(&self.content, anchor);
        }
        // Measure at the origin, where the fixed wrapper's shrink-to-fit
        // width is the content's own (Div has no `min-width: max-content`
        // literal to keep it so elsewhere).
        // Measuring at the natural height clamps the list's scroll offset
        // to 0 (the content's, or its viewport's); keep them.
        let mut scrolled = Vec::new();
        let mut child = self.content.first_child().ok().flatten();
        for element in std::iter::once(self.content.clone()).chain(std::iter::from_fn(|| {
            let current = child.take()?;
            child = current.next_sibling().ok().flatten();
            Some(current)
        })) {
            let top = element.scroll_top().unwrap_or(0.0);
            if top > 0.0 {
                scrolled.push((element, top));
            }
        }
        let _ = self.content.remove_property(StyleProperty::MaxHeight);
        set(&self.wrapper, &[("left", "0px"), ("top", "0px")]);
        let Ok(Some(natural)) = self.wrapper.bounding_rect() else {
            return;
        };
        let root = current_document().document_element();
        let viewport_width = root.client_width().unwrap_or(0) as f32;
        let viewport_height = root.client_height().unwrap_or(0) as f32;
        let offset = self.side_offset.get();
        let below = anchor.y + anchor.height + offset;
        let room_below = viewport_height - below;
        let room_above = anchor.y - offset;
        let above =
            viewport_height > 0.0 && natural.height > room_below && natural.height <= room_above;
        let available = if above { room_above } else { room_below };
        if viewport_height > 0.0 && natural.height > available {
            set(
                &self.content,
                &[("max-height", &format!("{}px", available.max(0.0)))],
            );
        }
        let height = if viewport_height > 0.0 {
            natural.height.min(available.max(0.0))
        } else {
            natural.height
        };
        let top = if above {
            anchor.y - offset - height
        } else {
            below
        };
        let align = self.align.get();
        let mut left = match align {
            Align::Start => anchor.x,
            Align::Center => anchor.x + (anchor.width - natural.width) / 2.0,
            Align::End => anchor.x + anchor.width - natural.width,
        };
        if viewport_width > 0.0 {
            left = left.min(viewport_width - natural.width).max(0.0);
        }
        let mut top = top;
        if in_top_layer(&self.wrapper) {
            // `natural` was measured at left 0, top 0: its corner is the
            // dialog's origin.
            left -= natural.x;
            top -= natural.y;
        }
        set(
            &self.wrapper,
            &[("left", &format!("{left}px")), ("top", &format!("{top}px"))],
        );
        set_attribute(
            &self.content,
            "data-side",
            if above { "top" } else { "bottom" },
        );
        set_attribute(&self.content, "data-align", align.name());
        for (element, top) in scrolled {
            let _ = element.scroll_to(0.0, top);
        }
    }
}
