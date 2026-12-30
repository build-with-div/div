//! A popup layer for the menu and the select: content in a `position:
//! fixed` wrapper that is appended to the body while open, placed against
//! its trigger, and modal for the pointer.
//!
//! Div has no anchor positioning, so this does what a browser page does
//! without it:
//!
//! - the wrapper is appended to the body on [`Popup::show`] (or mounted in
//!   the open modal dialog or the popover holding the trigger, which the rest
//!   of the page is under: [`mount_above`]) and detached on [`Popup::hide`],
//!   which first returns focus to the trigger;
//! - it is placed on a side of the trigger (below unless told otherwise),
//!   `side_offset` pixels away, aligned at the trigger's start, center or
//!   end (moved `align_offset` pixels along it); flipped to the opposite
//!   side when it does not fit on its own and fits there; shifted to stay
//!   inside the viewport; and given a `max-height` of the room left (above
//!   or below) or of the viewport (left or right). It is placed again when
//!   its trigger moves, by a scroll or anything else;
//! - it starts on a whole device pixel, so that its text does not move when
//!   the opening zoom ends, and placing it again while it zooms leaves the
//!   animation alone;
//! - a nested popup (a submenu) is mounted inside its parent's wrapper, so
//!   a press in it is inside the parent too; only the outermost popup makes
//!   the page inert and listens for presses outside;
//! - while it shows, the body has `pointer-events: none` and the wrapper
//!   `auto`, so the page under a press outside receives nothing, and a
//!   press outside the wrapper and the trigger calls the popup's
//!   outside-press callback without moving focus.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use div::prelude::{current_document, with_document, Document, Element, Event, WeakElement};
use div::typed_style::StyleProperty;
use div::{ListenerHandle, Rect, ScrollAlignment, ScrollIntoViewContainer, ScrollIntoViewOptions};

use super::focus::KEEP_SCROLL;
use super::roving_focus::set_attribute;
use crate::css::{set, set_border};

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

/// The side of the trigger a popup is placed on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Side {
    /// Above the trigger, the tooltip's default.
    #[default]
    Top,
    /// To the right of the trigger.
    Right,
    /// Below the trigger.
    Bottom,
    /// To the left of the trigger.
    Left,
}

impl Side {
    /// The `data-side` value.
    pub fn name(self) -> &'static str {
        match self {
            Side::Top => "top",
            Side::Right => "right",
            Side::Bottom => "bottom",
            Side::Left => "left",
        }
    }

    /// The side across the trigger.
    pub fn opposite(self) -> Side {
        match self {
            Side::Top => Side::Bottom,
            Side::Right => Side::Left,
            Side::Bottom => Side::Top,
            Side::Left => Side::Right,
        }
    }

    fn is_vertical(self) -> bool {
        matches!(self, Side::Top | Side::Bottom)
    }
}

/// Where a popup goes, in viewport coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Placed {
    /// The side it ended up on, after any flip.
    pub(crate) side: Side,
    /// Its left edge.
    pub(crate) x: f32,
    /// Its top edge.
    pub(crate) y: f32,
    /// The height it may take, when it is taller than the room it has.
    pub(crate) max_height: Option<f32>,
}

/// The placement request: a side, an alignment and their offsets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Placement {
    pub(crate) side: Side,
    pub(crate) align: Align,
    pub(crate) side_offset: f32,
    pub(crate) align_offset: f32,
}

/// Focus an option of a list box and scroll its own list, and nothing around
/// it, just as far as it takes to show the option.
pub(crate) fn focus_option(option: &Element) {
    let _ = option.scroll_into_view(ScrollIntoViewOptions {
        block: ScrollAlignment::Nearest,
        inline: ScrollAlignment::Nearest,
        container: ScrollIntoViewContainer::Nearest,
    });
    let _ = option.focus_with(KEEP_SCROLL);
}

/// Place a `width` by `height` box against `anchor` in a viewport of
/// `viewport` (width, height; 0 when unknown, which turns off flipping and
/// shifting): on `placement.side`, flipped when it fits only across, its
/// cross position shifted into the viewport.
pub(crate) fn place_box(
    placement: Placement,
    anchor: Rect,
    (width, height): (f32, f32),
    (viewport_width, viewport_height): (f32, f32),
) -> Placed {
    let offset = placement.side_offset;
    let room = |side: Side| match side {
        Side::Bottom => viewport_height - (anchor.y + anchor.height + offset),
        Side::Top => anchor.y - offset,
        Side::Right => viewport_width - (anchor.x + anchor.width + offset),
        Side::Left => anchor.x - offset,
    };
    let known = |side: Side| {
        if side.is_vertical() {
            viewport_height > 0.0
        } else {
            viewport_width > 0.0
        }
    };
    let main = |side: Side| if side.is_vertical() { height } else { width };
    let mut side = placement.side;
    if known(side) && main(side) > room(side) && main(side) <= room(side.opposite()) {
        side = side.opposite();
    }
    // The cross axis: start, center or end along the trigger, moved by the
    // align offset, then shifted into the viewport.
    let along = |start: f32, length: f32, size: f32| match placement.align {
        Align::Start => start + placement.align_offset,
        Align::Center => start + (length - size) / 2.0,
        Align::End => start + length - size - placement.align_offset,
    };
    let shift = |position: f32, size: f32, limit: f32| {
        if limit > 0.0 {
            position.min(limit - size).max(0.0)
        } else {
            position
        }
    };
    if side.is_vertical() {
        let available = room(side).max(0.0);
        let max_height = (viewport_height > 0.0 && height > available).then_some(available);
        let shown = max_height.unwrap_or(height);
        let y = if side == Side::Bottom {
            anchor.y + anchor.height + offset
        } else {
            anchor.y - offset - shown
        };
        let x = shift(along(anchor.x, anchor.width, width), width, viewport_width);
        Placed {
            side,
            x,
            y,
            max_height,
        }
    } else {
        let max_height =
            (viewport_height > 0.0 && height > viewport_height).then_some(viewport_height);
        let shown = max_height.unwrap_or(height);
        let x = if side == Side::Right {
            anchor.x + anchor.width + offset
        } else {
            anchor.x - offset - width
        };
        let y = shift(
            along(anchor.y, anchor.height, shown),
            shown,
            viewport_height,
        );
        Placed {
            side,
            x,
            y,
            max_height,
        }
    }
}

/// Place `content`, a showing popover (in the top layer, so fixed to the
/// viewport whatever its ancestors), against `anchor` as `request` asks:
/// flipped and shifted like any popup, with `data-side` and `data-align`.
pub(crate) fn place_popover(content: &Element, anchor: &Element, request: Placement) {
    let Ok(Some(rect)) = anchor.bounding_rect() else {
        return;
    };
    let _ = content.remove_property(StyleProperty::MaxHeight);
    // The UA's `[popover]` rule centers it with `inset: 0; margin: auto`.
    set(
        content,
        &[
            ("right", "auto"),
            ("bottom", "auto"),
            ("margin", "0px"),
            ("left", "0px"),
            ("top", "0px"),
        ],
    );
    let Some(natural) = layout_rect(content) else {
        return;
    };
    let document = current_document();
    let root = document.document_element();
    let viewport = (
        root.client_width().unwrap_or(0) as f32,
        root.client_height().unwrap_or(0) as f32,
    );
    let placed = place_box(request, rect, (natural.width, natural.height), viewport);
    if let Some(max_height) = placed.max_height {
        set(content, &[("max-height", &format!("{max_height}px"))]);
    }
    set(
        content,
        &[
            (
                "left",
                &format!("{}px", on_pixel(&document, placed.x) - natural.x),
            ),
            (
                "top",
                &format!("{}px", on_pixel(&document, placed.y) - natural.y),
            ),
        ],
    );
    set_attribute(content, "data-side", placed.side.name());
    set_attribute(content, "data-align", request.align.name());
    set(
        content,
        &[(
            "transform-origin",
            &transform_origin(placed.side, request.align),
        )],
    );
}

/// The point the popup zooms from (`origin-(--radix-…-transform-origin)`):
/// on its edge facing the anchor, at its start, centre or end as it is
/// aligned.
pub(crate) fn transform_origin(side: Side, align: Align) -> String {
    let along = match align {
        Align::Start => "0%",
        Align::Center => "50%",
        Align::End => "100%",
    };
    match side {
        Side::Bottom => format!("{along} 0%"),
        Side::Top => format!("{along} 100%"),
        Side::Right => format!("0% {along}"),
        Side::Left => format!("100% {along}"),
    }
}

/// `position`, in CSS pixels, moved to the nearest whole device pixel.
///
/// A box between two pixels is painted on whole ones, but its text is drawn
/// in between while a transform animates: it would jump as the opening zoom
/// ends.
pub(crate) fn on_pixel(document: &Document, position: f32) -> f32 {
    let scale = document.device_pixel_ratio().unwrap_or(1.0);
    if scale > 0.0 {
        ((f64::from(position) * scale + 0.5).floor() / scale) as f32
    } else {
        position
    }
}

/// The layout box of `content`, a showing popover at `left: 0; top: 0`
/// without margins: its size without the transform an open animation gives
/// it, at the viewport's corner, where the top layer puts it. The animation
/// goes on: stopping it to measure would start it again from its first frame.
fn layout_rect(content: &Element) -> Option<Rect> {
    let drawn = content.bounding_rect().ok()??;
    let transform = content.computed_style().ok()?.transform;
    let t = (transform.a, transform.b, transform.c, transform.d);
    if t == (1.0, 0.0, 0.0, 1.0) && (transform.e, transform.f) == (0.0, 0.0) {
        return Some(drawn);
    }
    let (width, height) = if t.0 > 0.0 && t.3 > 0.0 && (t.1, t.2) == (0.0, 0.0) {
        // Layout counts in 1/64 pixels.
        let size = |drawn: f32, scale: f32| {
            ((f64::from(drawn) / f64::from(scale) * 64.0).round() / 64.0) as f32
        };
        (size(drawn.width, t.0), size(drawn.height, t.3))
    } else {
        (
            content.offset_width().ok()? as f32,
            content.offset_height().ok()? as f32,
        )
    };
    Some(Rect {
        x: 0.0,
        y: 0.0,
        width,
        height,
    })
}

/// The nearest element of HTML's top layer that `element` is, or is in: a
/// showing popover or an open modal `dialog`. The page paints under it, and
/// a modal dialog makes everything outside it inert.
fn top_layer_of(element: &Element) -> Option<Element> {
    let mut current = Some(element.clone());
    while let Some(node) = current {
        if node.is_popover_open().unwrap_or(false)
            || node.local_name().ok().flatten().as_deref() == Some("dialog")
                && node.backdrop_style().ok().flatten().is_some()
        {
            return Some(node);
        }
        current = node.parent().ok().flatten();
    }
    None
}

/// Mount `part` (a popup's wrapper or a tooltip's container, `position:
/// fixed`) where it shows above `origin`, the element it opens from: in the
/// top-layer element holding `origin`, else on `body`. It leaves the element
/// it was mounted in before. In a popover:
///
/// - It is a popover too, so it is above the card whatever the card's
///   transform, filter or overflow: a top-layer element is laid out in the
///   viewport and clipped by no ancestor.
/// - It goes after the card's first child, so that the first, the last and
///   the next child stay what they were for the card's own rules: classes
///   such as `space-y-2` and `divide-y` style every child but the last, and
///   `> * + *` every child but the first. Before a lone child, for the same
///   classes.
pub(crate) fn mount_above(
    part: &Element,
    origin: Option<&Element>,
    body: &Element,
) -> Result<(), div::Error> {
    let host = origin
        .and_then(top_layer_of)
        .unwrap_or_else(|| body.clone());
    let mounted = part
        .parent()?
        .is_some_and(|parent| parent.is_same_node(&host).unwrap_or(false));
    if !host.is_popover_open()? {
        if part.get_attribute("popover")?.is_some() {
            part.remove_attribute("popover")?;
        }
        return if mounted {
            Ok(())
        } else {
            host.append_child(part)
        };
    }
    if !mounted {
        match host.first_child()? {
            Some(first) => {
                let second = first.next_sibling()?;
                host.insert_before(part, second.as_ref().unwrap_or(&first))?;
            }
            None => host.append_child(part)?,
        }
    }
    if part.is_popover_open()? {
        return Ok(());
    }
    // What the UA's `[popover]` rule sets, back to a plain `div`'s, and
    // nothing from a rule for the card's children.
    set(
        part,
        &[
            ("right", "auto"),
            ("bottom", "auto"),
            ("margin", "0px"),
            ("padding", "0px"),
            ("width", "auto"),
            ("height", "auto"),
            ("overflow", "visible"),
            ("background-color", "transparent"),
        ],
    );
    set_border(part, "0");
    part.set_style("color", "inherit")?;
    set_attribute(part, "popover", "manual");
    part.show_popover(None)
}

thread_local! {
    /// The bodies whose page takes no pointer input, with the number of
    /// parts that ask for it.
    static HELD: RefCell<Vec<(WeakElement, usize)>> = const { RefCell::new(Vec::new()) };
    /// The showing popups, the latest last.
    static SHOWN: RefCell<Vec<Weak<Popup>>> = const { RefCell::new(Vec::new()) };
}

/// While held, the page takes no pointer input: its body has `pointer-events:
/// none`, until the last part holding it lets go (a select in a modal popover
/// closes before the popover does).
pub(crate) struct PageHold(Element);

impl PageHold {
    pub(crate) fn new(body: Element) -> Self {
        set(&body, &[("pointer-events", "none")]);
        HELD.with_borrow_mut(|held| {
            held.retain(|(other, _)| other.upgrade().is_some());
            match held.iter_mut().find(|(other, _)| is(other, &body)) {
                Some((_, count)) => *count += 1,
                None => held.push((body.downgrade(), 1)),
            }
        });
        Self(body)
    }
}

impl Drop for PageHold {
    fn drop(&mut self) {
        // The thread may be ending, and the list gone.
        let last = HELD.try_with(|held| {
            let mut held = held.borrow_mut();
            let Some(index) = held.iter().position(|(other, _)| is(other, &self.0)) else {
                return true;
            };
            held[index].1 -= 1;
            let last = held[index].1 == 0;
            if last {
                held.remove(index);
            }
            last
        });
        if last.unwrap_or(true) {
            let _ = self.0.remove_property(StyleProperty::PointerEvents);
        }
    }
}

fn is(weak: &WeakElement, element: &Element) -> bool {
    weak.upgrade()
        .is_some_and(|other| other.is_same_node(element).unwrap_or(false))
}

/// The popups showing inside `root`, the latest first.
fn shown_within(root: &Element) -> Vec<Rc<Popup>> {
    // Cloned first: `contains` may not run while the list is borrowed.
    let shown: Vec<_> =
        SHOWN.with_borrow(|shown| shown.iter().rev().filter_map(Weak::upgrade).collect());
    shown
        .into_iter()
        .filter(|popup| root.contains(&popup.wrapper).unwrap_or(false))
        .collect()
}

/// Whether a modal popup (a select's list, a menu) shows inside `root`. A
/// press outside that popup is its own, to close it, and no press outside
/// `root`: with the page's pointer input off, it may land on the document
/// element though the pointer is over `root`.
pub(crate) fn has_modal_popup_within(root: &Element) -> bool {
    shown_within(root).iter().any(|popup| popup.modal.get())
}

/// Close the popups showing inside `root`, a popover or dialog that is
/// closing: hidden with it, one would still keep the pointer from the page.
pub(crate) fn close_popups_within(root: &Element) {
    for popup in shown_within(root) {
        let dismiss = popup.dismiss.borrow().clone();
        if let Some(dismiss) = dismiss {
            dismiss();
        }
    }
}

/// Called with the trigger's box before each placement.
type BeforePlace = Box<dyn Fn(&Element, Rect)>;

/// Called with the trigger's box and the content measured at the origin:
/// where the content goes instead of beside the trigger, or `None`.
type Aligner = Box<dyn Fn(Rect, &Measured) -> Option<(f32, f32)>>;

/// A popup's content measured at the origin while its opening zoom may run:
/// its layout box and the box it is drawn in.
pub(crate) struct Measured {
    natural: Rect,
    drawn: Rect,
}

impl Measured {
    /// Where `rect`, the drawn box of something in the content, lies from the
    /// content's top left corner without the zoom.
    pub(crate) fn within(&self, rect: Rect) -> Rect {
        let scale = |natural: f32, drawn: f32| if drawn > 0.0 { natural / drawn } else { 1.0 };
        let across = scale(self.natural.width, self.drawn.width);
        let down = scale(self.natural.height, self.drawn.height);
        Rect {
            x: (rect.x - self.drawn.x) * across,
            y: (rect.y - self.drawn.y) * down,
            width: rect.width * across,
            height: rect.height * down,
        }
    }
}

pub(crate) struct Popup {
    /// Its document: disposing may run where no document is current (a
    /// scope's cleanup as the app goes away).
    document: Document,
    wrapper: Element,
    content: Element,
    trigger: RefCell<Option<WeakElement>>,
    side: Cell<Side>,
    align: Cell<Align>,
    side_offset: Cell<f32>,
    align_offset: Cell<f32>,
    /// Whether it is mounted in another popup (a submenu).
    nested: Cell<bool>,
    listeners: RefCell<Vec<ListenerHandle>>,
    before_place: RefCell<Option<BeforePlace>>,
    aligner: RefCell<Option<Aligner>>,
    /// A point to place against instead of the trigger (a context menu).
    point: Cell<Option<(f32, f32)>>,
    /// Whether focus goes back where it was before showing, instead of to
    /// the trigger, and whether a press on the trigger is outside.
    detached_trigger: Cell<bool>,
    previous_focus: RefCell<Option<WeakElement>>,
    /// The element it was opened from, when that isn't the trigger: what a
    /// context menu's event landed on, which may be in a popover or a dialog
    /// inside the menu's area.
    origin: RefCell<Option<WeakElement>>,
    /// Whether the page under it takes no pointer input while it shows, and
    /// the hold that does it.
    modal: Cell<bool>,
    hold: RefCell<Option<PageHold>>,
    /// Asks its component to close it, while it shows.
    dismiss: RefCell<Option<Rc<dyn Fn()>>>,
    /// Whether it is hiding: mounted until its content's exit animation
    /// ends.
    closing: Cell<bool>,
    /// The anchor's box at the last placement, and whether a frame loop
    /// follows it while shown.
    followed: RefCell<Option<Rect>>,
    following: Cell<bool>,
}

impl Popup {
    /// A hidden popup holding `content`.
    pub(crate) fn new(content: &Element) -> Rc<Self> {
        let document = current_document();
        let wrapper = Element::create(&document, "div").expect("create the wrapper");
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
            document,
            wrapper,
            content: content.clone(),
            trigger: RefCell::new(None),
            side: Cell::new(Side::Bottom),
            align: Cell::new(Align::Start),
            side_offset: Cell::new(4.0),
            align_offset: Cell::new(0.0),
            nested: Cell::new(false),
            listeners: RefCell::new(Vec::new()),
            before_place: RefCell::new(None),
            aligner: RefCell::new(None),
            point: Cell::new(None),
            detached_trigger: Cell::new(false),
            previous_focus: RefCell::new(None),
            origin: RefCell::new(None),
            modal: Cell::new(true),
            hold: RefCell::new(None),
            dismiss: RefCell::new(None),
            closing: Cell::new(false),
            followed: RefCell::new(None),
            following: Cell::new(false),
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

    /// The side it goes on (below by default) and how far it moves along
    /// the trigger from its alignment.
    pub(crate) fn set_side(&self, side: Side, align_offset: f32) {
        self.side.set(side);
        self.align_offset.set(align_offset);
    }

    /// Place against `point` (in viewport coordinates) instead of the
    /// trigger's box, or against the trigger again for `None`.
    pub(crate) fn set_point(&self, point: Option<(f32, f32)>) {
        self.point.set(point);
    }

    /// The element it opens from next, if not the trigger.
    pub(crate) fn set_origin(&self, origin: Option<&Element>) {
        *self.origin.borrow_mut() = origin.map(Element::downgrade);
    }

    /// Treat the trigger as an area rather than a button, as a context
    /// menu's: a press on it is outside the popup, and hiding returns focus
    /// to where it was before the popup showed, not to the trigger.
    pub(crate) fn detach_trigger(&self) {
        self.detached_trigger.set(true);
    }

    /// Make the popup non-modal: the page keeps its pointer input, and a
    /// press outside closes the popup without being stopped (it focuses
    /// what it lands on, as a menubar's menus do).
    pub(crate) fn set_modal(&self, modal: bool) {
        self.modal.set(modal);
    }

    /// The wrapper, which holds the content and any nested popups.
    pub(crate) fn wrapper(&self) -> &Element {
        &self.wrapper
    }

    /// Run `hook` with the content and the trigger's box before each
    /// placement, to size the content from the trigger.
    pub(crate) fn before_place(&self, hook: impl Fn(&Element, Rect) + 'static) {
        *self.before_place.borrow_mut() = Some(Box::new(hook));
    }

    /// Whether the wrapper is mounted: on the body, in a dialog, or (for a
    /// nested popup) in its parent's wrapper, shown or not.
    /// Place the content where `hook` says (the select's item-aligned
    /// position) when it returns a point and the content fits there,
    /// shifted sideways into the viewport; otherwise beside the trigger.
    pub(crate) fn align_over(
        &self,
        hook: impl Fn(Rect, &Measured) -> Option<(f32, f32)> + 'static,
    ) {
        *self.aligner.borrow_mut() = Some(Box::new(hook));
    }

    pub(crate) fn is_shown(&self) -> bool {
        self.is_mounted() && !self.closing.get()
    }

    /// Whether the wrapper is in the document, shown or still hiding.
    fn is_mounted(&self) -> bool {
        self.wrapper.parent().ok().flatten().is_some()
    }

    /// Whether the trigger is in the document, so the popup can show.
    pub(crate) fn can_show(&self) -> bool {
        self.trigger()
            .is_some_and(|trigger| trigger.is_connected().unwrap_or(false))
    }

    /// Mount the popup ([`mount_above`]) and place it. A press outside it and
    /// its trigger then calls `dismiss`, and so does the closing of a popover
    /// or dialog it is in.
    pub(crate) fn show(self: &Rc<Self>, dismiss: impl Fn() + 'static) {
        if self.is_shown() {
            return;
        }
        let document = self.document.clone();
        if self.detached_trigger.get() {
            let focused = document.focused_element().ok().flatten();
            *self.previous_focus.borrow_mut() = focused.map(|element| element.downgrade());
        }
        let body = document.body();
        // Shown again while hiding, it may still be mounted.
        self.closing.set(false);
        let origin = self.origin.borrow().as_ref().and_then(WeakElement::upgrade);
        mount_above(
            &self.wrapper,
            origin.or_else(|| self.trigger()).as_ref(),
            &body,
        )
        .expect("attach the popup");
        if self.modal.get() {
            *self.hold.borrow_mut() = Some(PageHold::new(body));
        }
        let dismiss: Rc<dyn Fn()> = Rc::new(dismiss);
        *self.dismiss.borrow_mut() = Some(dismiss.clone());
        SHOWN.with_borrow_mut(|shown| shown.push(Rc::downgrade(self)));
        set(&self.wrapper, &[("pointer-events", "auto")]);
        self.place();
        let popup = Rc::downgrade(self);
        let pressed = document
            .on("pointerdown", move |event| {
                if let Some(popup) = popup.upgrade() {
                    if popup.is_outside(event) {
                        // The press does not move focus: it returns to the
                        // trigger when the popup hides.
                        if popup.modal.get() {
                            event.prevent_default();
                        }
                        dismiss();
                    }
                }
            })
            .expect("listen for presses");
        let popup = Rc::downgrade(self);
        let scrolled = document
            .on_capture("scroll", move |_| {
                if let Some(popup) = popup.upgrade() {
                    // A list that scrolls, the popup's own or one elsewhere
                    // on the page, leaves the trigger where it is.
                    popup.place_if_moved();
                }
            })
            .expect("listen for scrolls");
        self.listeners.borrow_mut().extend([pressed, scrolled]);
        self.follow();
    }

    /// On each frame while shown, place the popup again if its anchor's box
    /// changed since the last placement: a trigger in a menu or a dialog
    /// that is still zooming in, or one moved by layout. Floating UI's
    /// `autoUpdate`, which Radix uses, follows its anchor the same way.
    fn follow(self: &Rc<Self>) {
        if self.following.replace(true) {
            return;
        }
        self.follow_next();
    }

    fn follow_next(self: &Rc<Self>) {
        let popup = Rc::downgrade(self);
        self.document.request_animation_frame(move |_| {
            let Some(popup) = popup.upgrade() else {
                return;
            };
            if !popup.is_shown() {
                popup.following.set(false);
                return;
            }
            popup.place_if_moved();
            popup.follow_next();
        });
    }

    /// Place the popup again if its anchor's box changed since the last
    /// placement. A point (a context menu's) stays where it is.
    fn place_if_moved(&self) {
        if self.point.get().is_some() {
            return;
        }
        let anchor = self
            .trigger()
            .and_then(|trigger| trigger.bounding_rect().ok().flatten());
        if anchor != *self.followed.borrow() {
            self.place();
        }
    }

    /// Mount the popup inside `parent`'s wrapper and place it: a press in it
    /// is a press inside `parent`, which handles presses outside.
    pub(crate) fn show_nested(self: &Rc<Self>, parent: &Popup) {
        if self.is_shown() {
            return;
        }
        self.nested.set(true);
        if !self.closing.replace(false) {
            parent
                .wrapper
                .append_child(&self.wrapper)
                .expect("attach the nested popup");
        }
        set(&self.wrapper, &[("pointer-events", "auto")]);
        self.place();
        let popup = Rc::downgrade(self);
        let scrolled = self
            .document
            .on_capture("scroll", move |_| {
                if let Some(popup) = popup.upgrade() {
                    popup.place_if_moved();
                }
            })
            .expect("listen for scrolls");
        self.listeners.borrow_mut().push(scrolled);
        self.follow();
    }

    /// Focus the trigger and detach the popup once its content's exit
    /// animation, if any, ends (its `data-state` is `closed` by now).
    pub(crate) fn hide(self: &Rc<Self>) {
        if !self.is_shown() {
            return;
        }
        self.release();
        let back = if self.detached_trigger.get() {
            self.previous_focus
                .borrow_mut()
                .take()
                .and_then(|previous| previous.upgrade())
        } else {
            self.trigger()
        };
        let returned = back.is_some_and(|element| element.focus_with(KEEP_SCROLL).is_ok());
        if !returned {
            // A trigger that was disabled meanwhile takes no focus: leave
            // none in the closing popup.
            let focused = self.document.focused_element().ok().flatten();
            if let Some(focused) = focused {
                if self.wrapper.contains(&focused).unwrap_or(false) {
                    let _ = focused.blur();
                }
            }
        }
        self.closing.set(true);
        let popup = Rc::downgrade(self);
        with_document(&self.document, || {
            super::presence::after_exit(&self.content, move || {
                if let Some(popup) = popup.upgrade() {
                    if popup.closing.replace(false) {
                        let _ = popup.wrapper.detach();
                    }
                }
            });
        });
    }

    /// While the popup is hiding, the pointer reaches what is under it.
    pub(crate) fn let_pointer_through(&self) {
        if self.closing.get() {
            set(&self.wrapper, &[("pointer-events", "none")]);
        }
    }

    /// Detach the popup without moving focus, for a component that goes
    /// away while its popup shows: the wrapper, the listeners and the
    /// body's `pointer-events: none` would otherwise stay behind.
    pub(crate) fn dispose(&self) {
        if !self.is_mounted() {
            return;
        }
        if !self.closing.replace(false) {
            self.release();
        }
        let _ = self.wrapper.detach();
    }

    fn release(&self) {
        for listener in self.listeners.borrow_mut().drain(..) {
            let _ = listener.remove();
        }
        self.dismiss.borrow_mut().take();
        self.hold.borrow_mut().take();
        // The thread may be ending, and the list gone.
        let _ = SHOWN.try_with(|shown| {
            shown
                .borrow_mut()
                .retain(|popup| popup.strong_count() > 0 && !std::ptr::eq(popup.as_ptr(), self));
        });
    }

    fn is_outside(&self, event: &Event) -> bool {
        let Some(target) = event.target() else {
            return true;
        };
        let inside = self.wrapper.contains(&target).unwrap_or(false)
            || !self.detached_trigger.get()
                && self
                    .trigger()
                    .is_some_and(|trigger| trigger.contains(&target).unwrap_or(false));
        !inside
    }

    /// Place the shown popup against its trigger.
    pub(crate) fn place(&self) {
        let Some(trigger) = self.trigger() else {
            return;
        };
        let anchor = match self.point.get() {
            Some((x, y)) => Rect {
                x,
                y,
                width: 0.0,
                height: 0.0,
            },
            None => match trigger.bounding_rect() {
                Ok(Some(rect)) => rect,
                _ => return,
            },
        };
        if self.point.get().is_none() {
            *self.followed.borrow_mut() = Some(anchor);
        }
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
        let root = self.document.document_element();
        let viewport = (
            root.client_width().unwrap_or(0) as f32,
            root.client_height().unwrap_or(0) as f32,
        );
        let align = self.align.get();
        let (width, height) = viewport;
        let over = self
            .aligner
            .borrow()
            .as_ref()
            .and_then(|hook| {
                // The wrapper has no transform, and its box is the content's.
                let drawn = self.content.bounding_rect().ok().flatten()?;
                hook(anchor, &Measured { natural, drawn })
            })
            .map(|(left, top)| {
                let left = if width > 0.0 {
                    left.min(width - natural.width).max(0.0)
                } else {
                    left
                };
                (left, top)
            })
            .filter(|&(_, top)| height <= 0.0 || (top >= 0.0 && top + natural.height <= height));
        let (x, y) = match over {
            Some(point) => {
                let _ = self.content.remove_attribute("data-side");
                point
            }
            None => {
                let placed = place_box(
                    Placement {
                        side: self.side.get(),
                        align,
                        side_offset: self.side_offset.get(),
                        align_offset: self.align_offset.get(),
                    },
                    anchor,
                    (natural.width, natural.height),
                    viewport,
                );
                if let Some(max_height) = placed.max_height {
                    set(&self.content, &[("max-height", &format!("{max_height}px"))]);
                }
                set_attribute(&self.content, "data-side", placed.side.name());
                set(
                    &self.content,
                    &[("transform-origin", &transform_origin(placed.side, align))],
                );
                (placed.x, placed.y)
            }
        };
        // `natural` was measured at left 0, top 0: its corner is the origin
        // of the wrapper's containing block, the viewport's on the body and
        // the dialog's in a transformed top-layer dialog.
        let pixel = |position| on_pixel(&self.document, position);
        let (left, top) = (pixel(x) - natural.x, pixel(y) - natural.y);
        set(
            &self.wrapper,
            &[("left", &format!("{left}px")), ("top", &format!("{top}px"))],
        );
        set_attribute(&self.content, "data-align", align.name());
        for (element, top) in scrolled {
            let _ = element.scroll_to(0.0, top);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    fn placement(side: Side, align: Align) -> Placement {
        Placement {
            side,
            align,
            side_offset: 4.0,
            align_offset: 0.0,
        }
    }

    #[test]
    fn a_popup_goes_on_its_side_aligned_with_the_trigger() {
        let anchor = rect(100.0, 100.0, 80.0, 30.0);
        let viewport = (800.0, 600.0);
        let below = place_box(
            placement(Side::Bottom, Align::Start),
            anchor,
            (120.0, 50.0),
            viewport,
        );
        assert_eq!(
            (below.side, below.x, below.y, below.max_height),
            (Side::Bottom, 100.0, 134.0, None)
        );
        let above = place_box(
            placement(Side::Top, Align::Center),
            anchor,
            (120.0, 50.0),
            viewport,
        );
        assert_eq!((above.side, above.x, above.y), (Side::Top, 80.0, 46.0));
        let right = place_box(
            placement(Side::Right, Align::End),
            anchor,
            (120.0, 50.0),
            viewport,
        );
        assert_eq!((right.side, right.x, right.y), (Side::Right, 184.0, 80.0));
        let left = place_box(
            placement(Side::Left, Align::Start),
            anchor,
            (60.0, 50.0),
            viewport,
        );
        assert_eq!((left.side, left.x, left.y), (Side::Left, 36.0, 100.0));
    }

    #[test]
    fn a_popup_flips_only_when_it_fits_across() {
        let viewport = (800.0, 600.0);
        let low = rect(100.0, 500.0, 80.0, 30.0);
        let flipped = place_box(
            placement(Side::Bottom, Align::Start),
            low,
            (120.0, 200.0),
            viewport,
        );
        assert_eq!(
            (flipped.side, flipped.y, flipped.max_height),
            (Side::Top, 296.0, None)
        );
        let tall = place_box(
            placement(Side::Bottom, Align::Start),
            low,
            (120.0, 700.0),
            viewport,
        );
        assert_eq!(tall.side, Side::Bottom, "fits neither side: stays");
        assert_eq!(tall.max_height, Some(66.0), "with the room left");
        let edge = rect(700.0, 100.0, 80.0, 30.0);
        let left = place_box(
            placement(Side::Right, Align::Start),
            edge,
            (120.0, 50.0),
            viewport,
        );
        assert_eq!((left.side, left.x), (Side::Left, 576.0));
    }

    #[test]
    fn a_popup_shifts_into_the_viewport() {
        let viewport = (800.0, 600.0);
        let near_right = rect(760.0, 100.0, 30.0, 30.0);
        let below = place_box(
            placement(Side::Bottom, Align::Start),
            near_right,
            (120.0, 50.0),
            viewport,
        );
        assert_eq!(below.x, 680.0);
        let near_left = rect(5.0, 100.0, 30.0, 30.0);
        let centered = place_box(
            placement(Side::Bottom, Align::Center),
            near_left,
            (120.0, 50.0),
            viewport,
        );
        assert_eq!(centered.x, 0.0);
        let near_bottom = rect(100.0, 580.0, 80.0, 16.0);
        let right = place_box(
            placement(Side::Right, Align::Start),
            near_bottom,
            (120.0, 100.0),
            viewport,
        );
        assert_eq!(right.y, 500.0);
        let unknown = place_box(
            placement(Side::Bottom, Align::Start),
            near_right,
            (120.0, 50.0),
            (0.0, 0.0),
        );
        assert_eq!(
            (unknown.x, unknown.side),
            (760.0, Side::Bottom),
            "no viewport: as asked"
        );
    }
}
