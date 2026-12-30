//! Tooltip: the behavior behind shadcn/ui's `Tooltip`, written for Div from
//! the WAI-ARIA Authoring Practices Guide's "Tooltip" pattern.
//!
//! - The tooltip opens when the pointer enters the trigger, after the open
//!   delay (0 by default, as shadcn's provider sets it), and at once when
//!   the trigger takes keyboard focus. Focus that a press gives the trigger
//!   does not open it, and a press on the trigger closes it.
//! - It closes when the pointer leaves the trigger, unless the pointer moved
//!   onto the tooltip, which stays open while hovered (WCAG 2.2 SC 1.4.13,
//!   "hoverable"); when the trigger loses focus; and on Escape anywhere in
//!   the document.
//! - The content has `role="tooltip"` and an id, which the trigger's
//!   `aria-describedby` names while the tooltip is open. Trigger and content
//!   carry `data-state`: `delayed-open` after the pointer delay,
//!   `instant-open` after focus, `closed`.
//!
//! Div has no popover API and no anchor positioning, so the content is
//! rendered while open into a `position: fixed` container appended to the
//! body, at coordinates computed from the trigger's and the content's
//! boxes when it opens: on `side` of the trigger, `side_offset` plus the
//! arrow's 5px away, centered on the trigger. It flips to the opposite side
//! when it fits only there, and shifts along the trigger to stay inside the
//! viewport, the arrow still pointing at the trigger's center
//! (`data-side` names the side it ended on).
//!
//! Not built: the alignments other than center, repositioning while open
//! when the trigger moves, a grace area across the gap between trigger and
//! content, and the provider's skip-delay window between tooltips.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use div::prelude::{create_effect, current_document, on_cleanup, Element, Signal, WeakElement};
use div::typed_style::{Length, LengthValue, StyleProperty, StyleValue};
use div::ListenerHandle;

use super::controllable::{Controllable, OnChange};
use super::id::unique_id;
use super::keys::Key;
use super::popup::{mount_above, on_pixel, place_box, Align, Placement as Request};
use super::roving_focus::{listen, set_attribute};
use super::timer::{after, FrameTimer};
use crate::css::set;

mod arrow;

/// The arrow's extent away from the content: Radix draws a 10 by 5 arrow,
/// and shadcn's rotated 10px square reaches as far.
pub const ARROW_HEIGHT: f32 = 5.0;

pub use super::popup::Side;

/// How a [`TooltipState`] starts.
#[derive(Clone, Default)]
pub struct TooltipOptions {
    /// Whether the tooltip is open, held by the caller (controlled), or
    /// `None`.
    pub open: Option<Signal<bool>>,
    /// Whether the tooltip starts open when uncontrolled.
    pub default_open: bool,
    /// Called with the new state when the user opens or closes the tooltip.
    pub on_open_change: Option<OnChange<bool>>,
    /// Milliseconds between the pointer entering the trigger and the
    /// tooltip opening. shadcn's provider sets 0.
    pub delay_ms: f64,
}

/// How the tooltip was opened, for `data-state`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Opened {
    Delayed,
    Instant,
}

struct Tooltip {
    open: Controllable<bool>,
    delay_ms: f64,
    opened: Cell<Opened>,
    side: Cell<Side>,
    side_offset: Cell<f32>,
    content_id: String,
    trigger: RefCell<Option<WeakElement>>,
    content: RefCell<Option<WeakElement>>,
    arrow: RefCell<Option<WeakElement>>,
    square_arrow: Cell<bool>,
    container: RefCell<Option<Element>>,
    pending: RefCell<Option<FrameTimer>>,
    pressing: Cell<bool>,
    escape: RefCell<Option<ListenerHandle>>,
    described_by: RefCell<Option<String>>,
    /// The trigger's box at the last placement, while a frame loop follows
    /// it.
    followed: RefCell<Option<Rect>>,
    following: Cell<bool>,
}

/// The state of one tooltip, shared by its parts. Clones share it.
#[derive(Clone)]
pub struct TooltipState {
    tooltip: Rc<Tooltip>,
}

impl TooltipState {
    /// A new tooltip.
    pub fn new(options: TooltipOptions) -> Self {
        let open = match options.open {
            Some(signal) => {
                Controllable::controlled_for("Tooltip", "open", signal, options.on_open_change)
            }
            None => Controllable::uncontrolled(options.default_open, options.on_open_change),
        };
        Self {
            tooltip: Rc::new(Tooltip {
                open,
                delay_ms: options.delay_ms.max(0.0),
                opened: Cell::new(Opened::Delayed),
                side: Cell::new(Side::Top),
                side_offset: Cell::new(0.0),
                content_id: unique_id("tooltip-content"),
                trigger: RefCell::new(None),
                content: RefCell::new(None),
                arrow: RefCell::new(None),
                square_arrow: Cell::new(false),
                container: RefCell::new(None),
                pending: RefCell::new(None),
                pressing: Cell::new(false),
                escape: RefCell::new(None),
                described_by: RefCell::new(None),
                followed: RefCell::new(None),
                following: Cell::new(false),
            }),
        }
    }

    /// Whether the tooltip is open. Inside an effect, the effect reruns when
    /// it changes.
    pub fn is_open(&self) -> bool {
        self.tooltip.open.get()
    }

    /// Ask for the tooltip to open (at once) or close. A controlled tooltip
    /// reports the request and leaves the change to the caller.
    pub fn set_open(&self, open: bool) {
        self.cancel_pending();
        if open {
            self.tooltip.opened.set(Opened::Instant);
        }
        self.tooltip.open.set(open);
    }

    /// The content's id, which the trigger's `aria-describedby` names while
    /// open.
    pub fn content_id(&self) -> &str {
        &self.tooltip.content_id
    }

    /// Place the content on `side` of the trigger, `offset` CSS pixels
    /// (plus the arrow) away. Takes effect the next time it opens.
    pub fn set_placement(&self, side: Side, offset: f32) {
        self.tooltip.side.set(side);
        self.tooltip.side_offset.set(offset);
    }

    /// Make `trigger` this tooltip's trigger: it opens the tooltip on hover
    /// and keyboard focus and gets `data-state` and, while open,
    /// `aria-describedby`.
    pub fn attach_trigger(&self, trigger: &Element) {
        *self.tooltip.trigger.borrow_mut() = Some(trigger.downgrade());
        let state = self.clone();
        let weak = trigger.downgrade();
        create_effect(move || {
            let open = state.is_open();
            if let Some(trigger) = weak.upgrade() {
                set_attribute(&trigger, "data-state", state.state_name(open));
                state.describe(&trigger, open);
            }
        });

        let state = self.clone();
        listen(trigger, "pointerenter", move |_| {
            if state.is_open() || state.tooltip.pressing.get() {
                return;
            }
            state.open_after_delay();
        });
        let state = self.clone();
        listen(trigger, "pointerleave", move |event| {
            state.cancel_pending();
            let onto_content = state
                .content_element()
                .is_some_and(|content| contains_point(&content, event.mouse_x, event.mouse_y));
            if !onto_content {
                state.close();
            }
        });
        let state = self.clone();
        listen(trigger, "pointerdown", move |_| {
            state.tooltip.pressing.set(true);
            state.cancel_pending();
            state.close();
        });
        let state = self.clone();
        listen(trigger, "pointerup", move |_| {
            state.tooltip.pressing.set(false)
        });
        let state = self.clone();
        listen(trigger, "focus", move |_| {
            if !state.tooltip.pressing.get() && !state.is_open() {
                state.set_open(true);
            }
        });
        let state = self.clone();
        listen(trigger, "blur", move |_| {
            state.tooltip.pressing.set(false);
            state.cancel_pending();
            state.close();
        });
    }

    /// The content: a `div` with `role="tooltip"` and the state's id,
    /// rendered into a fixed container on the body while the tooltip is
    /// open. Build one per state.
    pub fn content(&self) -> Element {
        let content = create("div");
        set_attribute(&content, "role", "tooltip");
        set_attribute(&content, "id", &self.tooltip.content_id);
        *self.tooltip.content.borrow_mut() = Some(content.downgrade());

        let state = self.clone();
        listen(&content, "pointerleave", move |event| {
            let onto_trigger = state
                .trigger_element()
                .is_some_and(|trigger| contains_point(&trigger, event.mouse_x, event.mouse_y));
            if !onto_trigger {
                state.close();
            }
        });

        let state = self.clone();
        create_effect(move || {
            let open = state.is_open();
            state.sync(open);
        });
        // The container and the Escape listener live on the body and the
        // document, outside the component: take them away with it, even
        // while open.
        let state = self.clone();
        on_cleanup(move || {
            state.cancel_pending();
            state.unmount(false);
        });
        content
    }

    /// Whether the tooltip is open, false once its signal is gone: for
    /// listeners and frame callbacks that may outlive the component.
    fn is_still_open(&self) -> bool {
        self.tooltip.open.try_get().unwrap_or(false)
    }

    /// The arrow: an element the content holds, placed at the content's
    /// edge facing the trigger, centered on the trigger. The caller draws
    /// it; the state sets its `position`, `left` and `top`.
    pub fn arrow(&self) -> Element {
        self.tooltip.square_arrow.set(false);
        let arrow = create("span");
        set_attribute(&arrow, "aria-hidden", "true");
        // Out of flow from the start, so it never adds to the content's
        // size, which places the content.
        set(&arrow, &[("position", "absolute")]);
        *self.tooltip.arrow.borrow_mut() = Some(arrow.downgrade());
        arrow
    }

    fn state_name(&self, open: bool) -> &'static str {
        match (open, self.tooltip.opened.get()) {
            (false, _) => "closed",
            (true, Opened::Delayed) => "delayed-open",
            (true, Opened::Instant) => "instant-open",
        }
    }

    fn open_after_delay(&self) {
        self.cancel_pending();
        let delay = self.tooltip.delay_ms;
        if delay == 0.0 {
            self.tooltip.opened.set(Opened::Delayed);
            self.tooltip.open.set(true);
            return;
        }
        let state = self.clone();
        let timer = after(delay, move || {
            state.tooltip.pending.borrow_mut().take();
            state.tooltip.opened.set(Opened::Delayed);
            state.tooltip.open.set(true);
        });
        *self.tooltip.pending.borrow_mut() = Some(timer);
    }

    fn cancel_pending(&self) {
        if let Some(timer) = self.tooltip.pending.borrow_mut().take() {
            timer.cancel();
        }
    }

    fn close(&self) {
        if self.is_open() {
            self.tooltip.open.set(false);
        }
    }

    /// Add the content's id to the trigger's `aria-describedby` while open,
    /// keeping any ids the trigger had, and restore them when closed.
    fn describe(&self, trigger: &Element, open: bool) {
        let id = &self.tooltip.content_id;
        if open {
            let existing = trigger.get_attribute("aria-describedby").ok().flatten();
            if existing
                .as_deref()
                .is_some_and(|value| value.split_whitespace().any(|token| token == id))
            {
                return;
            }
            let value = match &existing {
                Some(value) if !value.trim().is_empty() => format!("{value} {id}"),
                _ => id.clone(),
            };
            *self.tooltip.described_by.borrow_mut() = existing;
            set_attribute(trigger, "aria-describedby", &value);
        } else {
            let mounted = trigger
                .get_attribute("aria-describedby")
                .ok()
                .flatten()
                .is_some_and(|value| value.split_whitespace().any(|token| token == id));
            if !mounted {
                return;
            }
            match self.tooltip.described_by.borrow_mut().take() {
                Some(previous) => set_attribute(trigger, "aria-describedby", &previous),
                None => {
                    trigger
                        .remove_attribute("aria-describedby")
                        .unwrap_or_else(|error| panic!("remove aria-describedby: {error}"));
                }
            }
        }
    }

    fn trigger_element(&self) -> Option<Element> {
        self.tooltip
            .trigger
            .borrow()
            .as_ref()
            .and_then(WeakElement::upgrade)
    }

    fn content_element(&self) -> Option<Element> {
        self.tooltip
            .content
            .borrow()
            .as_ref()
            .and_then(WeakElement::upgrade)
    }

    fn arrow_element(&self) -> Option<Element> {
        self.tooltip
            .arrow
            .borrow()
            .as_ref()
            .and_then(WeakElement::upgrade)
    }

    /// Mount or unmount the content to match `open`.
    fn sync(&self, open: bool) {
        let Some(content) = self.content_element() else {
            return;
        };
        set_attribute(&content, "data-state", self.state_name(open));
        set_attribute(&content, "data-side", self.tooltip.side.get().name());
        if open {
            self.mount(&content);
        } else {
            self.unmount(true);
        }
    }

    fn mount(&self, content: &Element) {
        let document = current_document();
        let container = self
            .tooltip
            .container
            .borrow_mut()
            .get_or_insert_with(|| {
                let container = create("div");
                set_attribute(&container, "data-tooltip-container", "");
                set(
                    &container,
                    &[
                        ("position", "fixed"),
                        ("left", "0px"),
                        ("top", "0px"),
                        ("z-index", "50"),
                    ],
                );
                // `min-width: max-content`, so the content does not wrap
                // against the viewport's edge; Div's literal has no
                // keywords, so the typed value.
                container
                    .set_property(
                        StyleProperty::MinWidth,
                        StyleValue::Length(LengthValue::Computed(Length::max_content())),
                    )
                    .unwrap_or_else(|error| panic!("set min-width: {error}"));
                container
            })
            .clone();
        let parent_is_container = content
            .parent()
            .ok()
            .flatten()
            .is_some_and(|parent| parent.is_same_node(&container).unwrap_or(false));
        if !parent_is_container {
            container
                .append_child(content)
                .unwrap_or_else(|error| panic!("mount the tooltip content: {error}"));
        }
        mount_above(
            &container,
            self.trigger_element().as_ref(),
            &document.body(),
        )
        .unwrap_or_else(|error| panic!("mount the tooltip container: {error}"));
        if self.tooltip.escape.borrow().is_none() {
            let state = self.clone();
            let handle = document
                .on("keydown", move |event| {
                    if Key::of(event) == Some(Key::Escape) && state.is_still_open() {
                        state.cancel_pending();
                        state.tooltip.open.set(false);
                    }
                })
                .unwrap_or_else(|error| panic!("listen for Escape: {error}"));
            *self.tooltip.escape.borrow_mut() = Some(handle);
        }
        // Place it now, then follow the trigger while open: a trigger with
        // no box yet, or one that moves (in a dialog that is still zooming
        // in, or under a layout change), places it again on the frame it
        // changes. Floating UI's `autoUpdate`, which Radix uses, does the
        // same.
        self.position(&container, content);
        if !self.tooltip.following.replace(true) {
            self.follow(container);
        }
    }

    /// On each frame while the tooltip is open, place it again if the
    /// trigger's box changed since the last placement.
    fn follow(&self, container: Element) {
        let state = self.clone();
        current_document().request_animation_frame(move |_| {
            if !state.is_still_open() || !container.is_connected().unwrap_or(false) {
                state.tooltip.following.set(false);
                return;
            }
            let anchor = state
                .trigger_element()
                .and_then(|trigger| trigger.bounding_rect().ok().flatten())
                .map(|rect| Rect::from(&rect));
            if anchor != *state.tooltip.followed.borrow() {
                if let Some(content) = state.content_element() {
                    state.position(&container, &content);
                }
            }
            state.follow(container);
        });
    }

    /// Take the container away: after the content's exit animation when
    /// `animated`, at once when the component goes away.
    fn unmount(&self, animated: bool) {
        if let Some(handle) = self.tooltip.escape.borrow_mut().take() {
            // The document may be gone; its listeners went with it.
            let _ = handle.remove();
        }
        let Some(container) = self.tooltip.container.borrow().clone() else {
            return;
        };
        // Mounted, though maybe in a menu that left the document first: the
        // container must not come back with it.
        let is_mounted = |container: &Element| container.parent().ok().flatten().is_some();
        if !is_mounted(&container) {
            return;
        }
        // A styled content animates out first (its `data-state` is
        // `closed`); opening again in the meantime keeps it.
        let state = self.clone();
        let detach = move || {
            if !state.is_still_open() && is_mounted(&container) {
                container
                    .detach()
                    .unwrap_or_else(|error| panic!("unmount the tooltip: {error}"));
            }
        };
        match self.content_element().filter(|_| animated) {
            Some(content) => super::presence::after_exit(&content, detach),
            None => detach(),
        }
    }

    /// Place the container on the trigger's side and the arrow on the
    /// content's edge facing the trigger. False when the trigger or the
    /// content has no box.
    fn position(&self, container: &Element, content: &Element) -> bool {
        let Some(trigger) = self.trigger_element() else {
            return false;
        };
        // The container at left 0, top 0: its box is the content's size
        // without the content's opening zoom, and its corner the origin of
        // its containing block (the dialog's, in a dialog).
        set(container, &[("left", "0px"), ("top", "0px")]);
        let (Ok(Some(anchor)), Ok(Some(own))) =
            (trigger.bounding_rect(), container.bounding_rect())
        else {
            *self.tooltip.followed.borrow_mut() = None;
            return false;
        };
        *self.tooltip.followed.borrow_mut() = Some(Rect::from(&anchor));
        let document = current_document();
        let root = document.document_element();
        let viewport = (
            root.client_width().unwrap_or(0) as f32,
            root.client_height().unwrap_or(0) as f32,
        );
        let placement = place(
            self.tooltip.side.get(),
            self.tooltip.side_offset.get(),
            Rect::from(&anchor),
            Rect::from(&own),
            viewport,
        );
        set_attribute(content, "data-side", placement.side.name());
        // `origin-(--radix-tooltip-content-transform-origin)`: the arrow's
        // tip, where it zooms from.
        let half = ARROW_SIZE / 2.0;
        let (ax, ay) = (placement.arrow_x + half, placement.arrow_y + half);
        let origin = match placement.side {
            Side::Top => format!("{ax}px {}px", own.height + ARROW_HEIGHT),
            Side::Bottom => format!("{ax}px {}px", -ARROW_HEIGHT),
            Side::Right => format!("{}px {ay}px", -ARROW_HEIGHT),
            Side::Left => format!("{}px {ay}px", own.width + ARROW_HEIGHT),
        };
        set(content, &[("transform-origin", &origin)]);
        let pixel = |position| on_pixel(&document, position);
        let (x, y) = (pixel(placement.x) - own.x, pixel(placement.y) - own.y);
        set(
            container,
            &[("left", &format!("{x}px")), ("top", &format!("{y}px"))],
        );
        if let Some(arrow) = self.arrow_element() {
            arrow::position(&arrow, placement, self.tooltip.square_arrow.get());
        }
        true
    }
}

/// A box in viewport coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rect {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

impl From<&div::Rect> for Rect {
    fn from(rect: &div::Rect) -> Self {
        Rect {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
        }
    }
}

/// Where the content and its arrow go.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Placement {
    /// The side it ended on.
    side: Side,
    /// The content's left edge in the viewport.
    x: f32,
    /// The content's top edge in the viewport.
    y: f32,
    /// The arrow's left edge, relative to the content.
    arrow_x: f32,
    /// The arrow's top edge, relative to the content.
    arrow_y: f32,
}

/// shadcn's arrow: a 10px square, rotated 45 degrees.
const ARROW_SIZE: f32 = 10.0;
/// shadcn moves the arrow's square `-50% - 2px` towards the content, so its
/// center sits 2px inside the content's edge.
const ARROW_INSET: f32 = 2.0;

fn place(side: Side, offset: f32, anchor: Rect, own: Rect, viewport: (f32, f32)) -> Placement {
    let gap = offset + ARROW_HEIGHT;
    let half = ARROW_SIZE / 2.0;
    let placed = place_box(
        Request {
            side,
            align: Align::Center,
            side_offset: gap,
            align_offset: 0.0,
        },
        div::Rect {
            x: anchor.x,
            y: anchor.y,
            width: anchor.width,
            height: anchor.height,
        },
        (own.width, own.height),
        viewport,
    );
    let (side, x, y) = (placed.side, placed.x, placed.y);
    // The arrow's center on the cross axis: the trigger's center, kept on
    // the content.
    let cross = |anchor_center: f32, start: f32, length: f32| {
        (anchor_center - start).clamp(half, (length - half).max(half)) - half
    };
    let (arrow_x, arrow_y) = match side {
        Side::Top => (
            cross(anchor.x + anchor.width / 2.0, x, own.width),
            own.height - ARROW_INSET - half,
        ),
        Side::Bottom => (
            cross(anchor.x + anchor.width / 2.0, x, own.width),
            ARROW_INSET - half,
        ),
        Side::Left => (
            own.width - ARROW_INSET - half,
            cross(anchor.y + anchor.height / 2.0, y, own.height),
        ),
        Side::Right => (
            ARROW_INSET - half,
            cross(anchor.y + anchor.height / 2.0, y, own.height),
        ),
    };
    Placement {
        side,
        x,
        y,
        arrow_x,
        arrow_y,
    }
}

fn contains_point(element: &Element, x: f32, y: f32) -> bool {
    match element.bounding_rect() {
        Ok(Some(rect)) => {
            x >= rect.x && y >= rect.y && x < rect.x + rect.width && y < rect.y + rect.height
        }
        _ => false,
    }
}

fn create(tag: &str) -> Element {
    Element::create(&current_document(), tag).expect("create an element")
}
