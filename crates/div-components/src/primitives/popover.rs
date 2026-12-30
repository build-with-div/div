//! Popover: the headless popover behind shadcn/ui's `Popover`, a
//! non-modal dialog shown against its trigger. Written for Div from the
//! WAI-ARIA Authoring Practices Guide's dialog pattern (non-modal) and the
//! HTML `popover` attribute, which it uses. It is not a port.
//!
//! - The trigger is a button with `aria-haspopup="dialog"`,
//!   `aria-expanded`, `data-state` and, while open, `aria-controls`. A click
//!   (or Enter and Space, which click a button) toggles the popover.
//! - The content has `role="dialog"`, an id, `tabindex="-1"`, `data-state`
//!   and `popover="manual"`: while open it is in the top layer, above
//!   everything, dialogs included. A press outside it and its trigger, or
//!   Escape, closes it (`dismiss.rs`, Radix's documented
//!   `DismissableLayer`), through its state, so a styled content animates
//!   out first; focus inside then returns to the trigger. Opening moves
//!   focus to its first focusable element, else to the content.
//! - It is placed against the trigger, or the element given to
//!   [`PopoverState::attach_anchor`]: on a side (below by default),
//!   aligned at the start, center or end, `side_offset` pixels away,
//!   flipped and shifted to stay inside the viewport, with `data-side` and
//!   `data-align`. It is placed again when anything scrolls.
//! - Tab moves focus on through the page, the popover staying open, as an
//!   HTML popover does.
//! - A modal popover ([`PopoverOptions::modal`], like Radix's `modal`, which
//!   blocks the rest of the page and hides it from screen readers) keeps Tab and
//!   Shift+Tab inside the content, wrapping as the APG's modal dialog does.
//!   While it is open, the body has `pointer-events: none` and the content
//!   `auto`, so a press outside reaches nothing but still closes the
//!   popover. Every element outside the content's ancestors gets
//!   `aria-hidden="true"` until it closes (those that had it keep it).
//!
//! The styled layer mounts the content where the component is and adds its
//! classes; a `data-slot` is left to it. Not built: closing when focus
//! leaves a non-modal popover, locking the page's scroll while modal,
//! collision padding, right-to-left.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use div::prelude::{create_effect, current_document, on_cleanup, Element, Signal, WeakElement};
use div::typed_style::StyleProperty;
use div::ListenerHandle;

use super::keys::{Held, Key};
use crate::css::set;

use super::controllable::{Controllable, OnChange};
use super::dismiss::Layer;
use super::focus::KEEP_SCROLL;
use super::id::unique_id;
use super::popup::{close_popups_within, place_popover, PageHold, Placement};
pub use super::popup::{Align, Side};
use super::roving_focus::{focus_first, listen, set_attribute};

/// How a [`PopoverState`] starts.
#[derive(Clone, Default)]
pub struct PopoverOptions {
    /// Whether the popover is open, held by the caller (controlled), or
    /// `None`.
    pub open: Option<Signal<bool>>,
    /// Whether the popover starts open when uncontrolled.
    pub default_open: bool,
    /// Called with the new state when the user opens or closes it.
    pub on_open_change: Option<OnChange<bool>>,
    /// Whether the popover is modal while open: focus stays inside, the
    /// page outside takes no pointer input and is hidden from assistive
    /// technology.
    pub modal: bool,
}

/// What a modal popover changed while open, undone when it closes.
struct ModalHold {
    content: Element,
    hidden: Vec<Element>,
    trap: ListenerHandle,
    _page: PageHold,
}

impl Drop for ModalHold {
    fn drop(&mut self) {
        let _ = self.trap.remove();
        let _ = self.content.remove_property(StyleProperty::PointerEvents);
        for element in &self.hidden {
            let _ = element.remove_attribute("aria-hidden");
        }
    }
}

struct Popover {
    open: Controllable<bool>,
    content_id: String,
    trigger: RefCell<Option<WeakElement>>,
    anchor: RefCell<Option<WeakElement>>,
    content: RefCell<Option<Element>>,
    placement: Cell<Placement>,
    scrolled: RefCell<Option<ListenerHandle>>,
    /// The anchor's box at the last placement.
    followed: Cell<Option<div::Rect>>,
    layer: RefCell<Option<Layer>>,
    modal: bool,
    modal_hold: RefCell<Option<ModalHold>>,
}

/// The state of one popover, shared by its parts. Clones share it.
#[derive(Clone)]
pub struct PopoverState {
    popover: Rc<Popover>,
}

impl PopoverState {
    /// A new popover, placed below its trigger, centered, touching it
    /// until [`Self::set_placement`] says otherwise.
    pub fn new(options: PopoverOptions) -> Self {
        let open = match options.open {
            Some(signal) => {
                Controllable::controlled_for("Popover", "open", signal, options.on_open_change)
            }
            None => Controllable::uncontrolled(options.default_open, options.on_open_change),
        };
        Self {
            popover: Rc::new(Popover {
                open,
                content_id: unique_id("popover-content"),
                trigger: RefCell::new(None),
                anchor: RefCell::new(None),
                content: RefCell::new(None),
                placement: Cell::new(Placement {
                    side: Side::Bottom,
                    align: Align::Center,
                    side_offset: 0.0,
                    align_offset: 0.0,
                }),
                scrolled: RefCell::new(None),
                followed: Cell::new(None),
                layer: RefCell::new(None),
                modal: options.modal,
                modal_hold: RefCell::new(None),
            }),
        }
    }

    /// Whether the popover is open. Inside an effect, the effect reruns
    /// when it changes.
    pub fn is_open(&self) -> bool {
        self.popover.open.get()
    }

    /// Ask for the popover to open or close, as the user does. A
    /// controlled popover reports the request and leaves the change to the
    /// caller.
    pub fn set_open(&self, open: bool) {
        self.popover.open.set(open);
    }

    /// The content's id, which the trigger's `aria-controls` names.
    pub fn content_id(&self) -> &str {
        &self.popover.content_id
    }

    /// Where the content goes: on `side` of the trigger (or anchor),
    /// `side_offset` pixels away, lined up by `align` and moved
    /// `align_offset` pixels along it.
    pub fn set_placement(&self, side: Side, align: Align, side_offset: f32, align_offset: f32) {
        self.popover.placement.set(Placement {
            side,
            align,
            side_offset,
            align_offset,
        });
        self.place();
    }

    /// A new `button` that toggles the popover ([`Self::attach_trigger`]).
    pub fn trigger(&self) -> Element {
        let trigger = create("button");
        set_attribute(&trigger, "type", "button");
        self.attach_trigger(&trigger);
        trigger
    }

    /// Make `trigger` (a button) toggle the popover, as Radix's `asChild`
    /// trigger does.
    pub fn attach_trigger(&self, trigger: &Element) {
        set_attribute(trigger, "aria-haspopup", "dialog");
        *self.popover.trigger.borrow_mut() = Some(trigger.downgrade());
        let state = self.clone();
        let weak = trigger.downgrade();
        create_effect(move || {
            let open = state.is_open();
            if let Some(trigger) = weak.upgrade() {
                set_attribute(
                    &trigger,
                    "aria-expanded",
                    if open { "true" } else { "false" },
                );
                set_attribute(&trigger, "data-state", state_name(open));
                if open {
                    set_attribute(&trigger, "aria-controls", &state.popover.content_id);
                } else {
                    let _ = trigger.remove_attribute("aria-controls");
                }
            }
        });
        let state = self.clone();
        listen(trigger, "click", move |_| state.set_open(!state.is_open()));
    }

    /// Place the content against `anchor` instead of the trigger, as
    /// Radix's `PopoverAnchor`.
    pub fn attach_anchor(&self, anchor: &Element) {
        *self.popover.anchor.borrow_mut() = Some(anchor.downgrade());
        self.place();
    }

    /// The content: a `role="dialog"` popover element, shown in the top
    /// layer while open. Mount it where the component is. Build one per
    /// state.
    pub fn content(&self) -> Element {
        let content = create("div");
        set_attribute(&content, "id", &self.popover.content_id);
        set_attribute(&content, "role", "dialog");
        set_attribute(&content, "tabindex", "-1");
        set_attribute(&content, "popover", "manual");
        set_attribute(&content, "data-state", "closed");
        *self.popover.content.borrow_mut() = Some(content.clone());
        // Should anything else hide it, follow.
        let state = self.clone();
        // `beforetoggle` comes at once; `toggle` waits for a later turn.
        listen(&content, "beforetoggle", move |event| {
            if event.new_state == "closed" && state.is_still_open() {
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
            state.stop_following_scroll();
            state.popover.layer.borrow_mut().take();
            state.popover.modal_hold.borrow_mut().take();
        });
        content
    }

    /// Whether the popover is open, false once its signal is gone.
    pub(crate) fn is_still_open(&self) -> bool {
        self.popover.open.try_get().unwrap_or(false)
    }

    fn content_element(&self) -> Option<Element> {
        self.popover.content.borrow().clone()
    }

    fn trigger_element(&self) -> Option<Element> {
        self.popover
            .trigger
            .borrow()
            .as_ref()
            .and_then(WeakElement::upgrade)
    }

    fn anchor_element(&self) -> Option<Element> {
        self.popover
            .anchor
            .borrow()
            .as_ref()
            .and_then(WeakElement::upgrade)
            .or_else(|| self.trigger_element())
    }

    fn place(&self) {
        let (Some(content), Some(anchor)) = (self.content_element(), self.anchor_element()) else {
            return;
        };
        if content.is_popover_open().unwrap_or(false) {
            let rect = anchor.bounding_rect().ok().flatten();
            self.popover.followed.set(rect);
            place_popover(&content, &anchor, self.popover.placement.get());
        }
    }

    /// Place the content again if its anchor's box changed: a list that
    /// scrolls elsewhere on the page leaves it where it is.
    fn place_if_moved(&self) {
        let anchor = self
            .anchor_element()
            .and_then(|anchor| anchor.bounding_rect().ok().flatten());
        if anchor != self.popover.followed.get() {
            self.place();
        }
    }

    fn stop_following_scroll(&self) {
        if let Some(listener) = self.popover.scrolled.borrow_mut().take() {
            let _ = listener.remove();
        }
    }

    /// Show or hide the popover element to match `open`.
    fn sync(&self, open: bool) {
        let Some(content) = self.content_element() else {
            return;
        };
        set_attribute(&content, "data-state", state_name(open));
        let showing = content.is_popover_open().unwrap_or(false);
        if open && !showing {
            if !content.is_connected().unwrap_or(false) {
                // Open from the start: show once the content is mounted.
                let state = self.clone();
                current_document().request_animation_frame(move |_| {
                    if state.is_still_open() {
                        state.sync(true);
                    }
                });
                return;
            }
            let trigger = self.trigger_element();
            if content.show_popover(trigger.as_ref()).is_err() {
                return;
            }
            self.place();
            let state = self.clone();
            let listener = current_document()
                .on_capture("scroll", move |_| state.place_if_moved())
                .expect("listen for scrolls");
            self.stop_following_scroll();
            *self.popover.scrolled.borrow_mut() = Some(listener);
            let state = self.clone();
            let trigger = self.popover.trigger.borrow().clone();
            *self.popover.layer.borrow_mut() = Some(Layer::open(&content, trigger, move || {
                state.set_open(false)
            }));
            if self.popover.modal {
                *self.popover.modal_hold.borrow_mut() = Some(hold_modal(&content));
            }
            let document = current_document();
            let mut candidates = Vec::new();
            focusable_descendants(&content, &mut candidates);
            focus_first(&document, &candidates, KEEP_SCROLL);
            let focused_inside = document
                .focused_element()
                .ok()
                .flatten()
                .is_some_and(|focused| content.contains(&focused).unwrap_or(false));
            if !focused_inside {
                let _ = content.focus_with(KEEP_SCROLL);
            }
        } else if !open {
            close_popups_within(&content);
            self.stop_following_scroll();
            self.popover.layer.borrow_mut().take();
            self.popover.modal_hold.borrow_mut().take();
            if showing {
                // A styled content animates out first. Focus still inside
                // then returns to the trigger (a press outside has moved it
                // where the press went).
                let state = self.clone();
                let weak = content.downgrade();
                super::presence::after_exit(&content, move || {
                    if state.popover.open.try_get() == Some(true) {
                        return;
                    }
                    let Some(content) = weak.upgrade() else {
                        return;
                    };
                    let focused = current_document().focused_element().ok().flatten();
                    let inside =
                        focused.is_some_and(|focused| content.contains(&focused).unwrap_or(false));
                    if inside {
                        if let Some(trigger) = state.trigger_element() {
                            let _ = trigger.focus_with(KEEP_SCROLL);
                        }
                    }
                    let _ = content.hide_popover();
                });
            }
        }
    }
}

/// Make the page modal around the shown `content`.
fn hold_modal(content: &Element) -> ModalHold {
    let document = current_document();
    let body = document.body();
    let page = PageHold::new(body.clone());
    set(content, &[("pointer-events", "auto")]);
    // Hide every sibling of the content and of each of its ancestors.
    let mut hidden = Vec::new();
    let mut node = content.clone();
    while let Some(parent) = node.parent().ok().flatten() {
        let mut child = parent.first_child().ok().flatten();
        while let Some(sibling) = child {
            child = sibling.next_sibling().ok().flatten();
            if sibling.is_same_node(&node).unwrap_or(false)
                || sibling
                    .get_attribute("aria-hidden")
                    .ok()
                    .flatten()
                    .is_some()
            {
                continue;
            }
            set_attribute(&sibling, "aria-hidden", "true");
            hidden.push(sibling);
        }
        if parent.is_same_node(&body).unwrap_or(false) {
            break;
        }
        node = parent;
    }
    // Tab and Shift+Tab wrap inside the content.
    let inside = content.downgrade();
    let trap = content
        .on("keydown", move |event| {
            if Key::of(event) != Some(Key::Tab) {
                return;
            }
            let Some(content) = inside.upgrade() else {
                return;
            };
            let document = current_document();
            let mut candidates = Vec::new();
            focusable_descendants(&content, &mut candidates);
            let focused = document.focused_element().ok().flatten();
            let is = |element: Option<&Element>| {
                element.is_some_and(|element| {
                    focused
                        .as_ref()
                        .is_some_and(|focused| focused.is_same_node(element).unwrap_or(false))
                })
            };
            let backwards = Held::of(event).shift;
            let target = if candidates.is_empty() {
                Some(content.clone())
            } else if backwards && (is(candidates.first()) || is(Some(&content))) {
                candidates.last().cloned()
            } else if !backwards && is(candidates.last()) {
                candidates.first().cloned()
            } else {
                None
            };
            if let Some(target) = target {
                event.prevent_default();
                let _ = target.focus_with(KEEP_SCROLL);
            }
        })
        .expect("trap Tab");
    ModalHold {
        content: content.clone(),
        hidden,
        trap,
        _page: page,
    }
}

/// The elements under `element` that can take focus from Tab, in tree
/// order.
pub(crate) fn focusable_descendants(element: &Element, found: &mut Vec<Element>) {
    let mut child = element.first_child().ok().flatten();
    while let Some(node) = child {
        let tag = node.local_name().ok().flatten().unwrap_or_default();
        let attribute = |name: &str| node.get_attribute(name).ok().flatten();
        let tabindex = attribute("tabindex").and_then(|value| value.trim().parse::<i32>().ok());
        let natively = match tag.as_str() {
            "button" | "input" | "select" | "textarea" => attribute("disabled").is_none(),
            "a" => attribute("href").is_some(),
            _ => false,
        };
        if tabindex.map_or(natively, |index| index >= 0) {
            found.push(node.clone());
        }
        focusable_descendants(&node, found);
        child = node.next_sibling().ok().flatten();
    }
}

fn create(tag: &str) -> Element {
    Element::create(&current_document(), tag).expect("create an element")
}

fn state_name(open: bool) -> &'static str {
    if open {
        "open"
    } else {
        "closed"
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use div::prelude::{with_document, Document, Element};
    use div::{KeyEventType, Modifiers, MouseButton, MouseEventType};

    use super::*;
    use crate::primitives::Key;

    /// A document with helpers to press, type and run frames.
    pub(crate) struct Driver {
        pub(crate) document: Document,
        time: f64,
    }

    impl Driver {
        pub(crate) fn new(document: Document) -> Self {
            Self {
                document,
                time: 0.0,
            }
        }

        pub(crate) fn frames(&mut self, ms: f64) {
            let end = self.time + ms;
            while self.time < end {
                self.time += 16.0;
                self.document.begin_frame(self.time).unwrap();
            }
        }

        pub(crate) fn mouse(&self, kinds: &[MouseEventType], x: f32, y: f32) {
            for kind in kinds {
                self.document
                    .dispatch_mouse_event(*kind, x, y, MouseButton::Main, Modifiers::NONE)
                    .unwrap();
            }
            self.document.update_all().unwrap();
        }

        pub(crate) fn click(&self, element: &Element) {
            let rect = element.bounding_rect().unwrap().expect("a box");
            self.mouse(
                &[
                    MouseEventType::Move,
                    MouseEventType::Down,
                    MouseEventType::Up,
                ],
                rect.x + rect.width / 2.0,
                rect.y + rect.height / 2.0,
            );
        }

        pub(crate) fn hover(&self, element: &Element) {
            let rect = element.bounding_rect().unwrap().expect("a box");
            self.mouse(
                &[MouseEventType::Move],
                rect.x + rect.width / 2.0,
                rect.y + rect.height / 2.0,
            );
        }

        /// A secondary click (press and release) at `x`, `y`.
        pub(crate) fn right_click_at(&self, x: f32, y: f32) {
            for kind in [
                MouseEventType::Move,
                MouseEventType::Down,
                MouseEventType::Up,
            ] {
                let button = if kind == MouseEventType::Move {
                    MouseButton::Main
                } else {
                    MouseButton::Secondary
                };
                self.document
                    .dispatch_mouse_event(kind, x, y, button, Modifiers::NONE)
                    .unwrap();
            }
            self.document.update_all().unwrap();
        }

        pub(crate) fn press(&self, key: Key) {
            self.press_held(key, Modifiers::NONE);
        }

        pub(crate) fn press_held(&self, key: Key, held: Modifiers) {
            let (code, text) = (key.code(), key.text());
            let none = held;
            self.document
                .dispatch_key_input(KeyEventType::Down, code, text, text, none)
                .unwrap();
            self.document
                .dispatch_key_input(KeyEventType::Up, code, text, None, none)
                .unwrap();
            self.document.update_all().unwrap();
        }

        pub(crate) fn focused(&self) -> Option<Element> {
            self.document.focused_element().unwrap()
        }
    }

    struct Page {
        driver: Driver,
        state: PopoverState,
        trigger: Element,
        content: Element,
        field: Element,
    }

    /// A trigger with `padding` around it, and a popover holding a field
    /// and a button, 4px below.
    fn page(padding: &str, options: PopoverOptions) -> Page {
        let document = Document::new(800, 600).unwrap();
        let (state, trigger, content, field) = with_document(&document, || {
            let state = PopoverState::new(options);
            state.set_placement(Side::Bottom, Align::Center, 4.0, 0.0);
            let wrapper = create("div");
            wrapper
                .set_attribute("style", &format!("padding: {padding}"))
                .unwrap();
            let trigger = state.trigger();
            trigger.set_text("Open").unwrap();
            let content = state.content();
            content
                .set_attribute("style", "width: 200px; height: 80px")
                .unwrap();
            let field = create("input");
            let done = create("button");
            done.set_text("Done").unwrap();
            content.append_child(&field).unwrap();
            content.append_child(&done).unwrap();
            wrapper.append_child(&trigger).unwrap();
            wrapper.append_child(&content).unwrap();
            document.body().append_child(&wrapper).unwrap();
            (state, trigger, content, field)
        });
        let mut driver = Driver::new(document);
        driver.frames(32.0);
        Page {
            driver,
            state,
            trigger,
            content,
            field,
        }
    }

    fn attr(element: &Element, name: &str) -> Option<String> {
        element.get_attribute(name).unwrap()
    }

    fn same(a: Option<Element>, b: &Element) -> bool {
        a.is_some_and(|a| a.is_same_node(b).unwrap())
    }

    #[test]
    fn a_click_opens_it_against_the_trigger_and_focuses_its_first_field() {
        let page = page("200px 300px", PopoverOptions::default());
        assert_eq!(
            attr(&page.trigger, "aria-haspopup").as_deref(),
            Some("dialog")
        );
        assert_eq!(
            attr(&page.trigger, "aria-expanded").as_deref(),
            Some("false")
        );
        assert_eq!(attr(&page.content, "role").as_deref(), Some("dialog"));
        assert!(!page.content.is_popover_open().unwrap());
        page.driver.click(&page.trigger);
        assert!(page.state.is_open());
        assert!(page.content.is_popover_open().unwrap(), "in the top layer");
        assert_eq!(
            attr(&page.trigger, "aria-expanded").as_deref(),
            Some("true")
        );
        assert_eq!(
            attr(&page.trigger, "aria-controls").as_deref(),
            Some(page.state.content_id())
        );
        assert_eq!(attr(&page.content, "data-state").as_deref(), Some("open"));
        assert!(
            same(page.driver.focused(), &page.field),
            "its first field takes focus"
        );
        let (anchor, own) = (
            page.trigger.bounding_rect().unwrap().unwrap(),
            page.content.bounding_rect().unwrap().unwrap(),
        );
        assert_eq!(attr(&page.content, "data-side").as_deref(), Some("bottom"));
        assert!(
            (own.y - (anchor.y + anchor.height + 4.0)).abs() < 0.5,
            "{own:?} under {anchor:?}"
        );
        assert!(
            ((own.x + own.width / 2.0) - (anchor.x + anchor.width / 2.0)).abs() < 0.5,
            "centered"
        );
        page.driver.click(&page.trigger);
        assert!(!page.state.is_open(), "the trigger toggles it closed");
        assert!(!page.content.is_popover_open().unwrap());
        assert_eq!(attr(&page.trigger, "aria-controls"), None);
    }

    #[test]
    fn escape_closes_it_and_focus_returns_to_the_trigger() {
        let page = page("200px 300px", PopoverOptions::default());
        page.trigger.focus().unwrap();
        page.driver.press(Key::Enter);
        assert!(page.state.is_open(), "Enter on the button opens it");
        assert!(same(page.driver.focused(), &page.field));
        page.driver.press(Key::Escape);
        assert!(!page.state.is_open());
        assert!(!page.content.is_popover_open().unwrap());
        assert!(same(page.driver.focused(), &page.trigger), "focus returns");
    }

    #[test]
    fn a_press_outside_closes_it() {
        let page = page("200px 300px", PopoverOptions::default());
        page.driver.click(&page.trigger);
        assert!(page.state.is_open());
        page.driver.click(&page.field);
        assert!(page.state.is_open(), "a press inside keeps it");
        page.driver.mouse(
            &[
                MouseEventType::Move,
                MouseEventType::Down,
                MouseEventType::Up,
            ],
            5.0,
            5.0,
        );
        assert!(!page.state.is_open(), "light dismiss");
        assert!(!page.content.is_popover_open().unwrap());
    }

    #[test]
    fn a_modal_popover_holds_focus_and_the_page_while_open() {
        let page = page(
            "200px 300px",
            PopoverOptions {
                modal: true,
                ..PopoverOptions::default()
            },
        );
        let document = page.driver.document.clone();
        let clicks = std::rc::Rc::new(std::cell::Cell::new(0));
        let (outside, quiet) = with_document(&document, || {
            let outside = create("button");
            outside.set_text("Outside").unwrap();
            outside
                .set_attribute(
                    "style",
                    "position: absolute; left: 0; top: 0; width: 80px; height: 30px",
                )
                .unwrap();
            let counted = clicks.clone();
            outside
                .on("click", move |_| counted.set(counted.get() + 1))
                .unwrap();
            let quiet = create("p");
            quiet.set_attribute("aria-hidden", "true").unwrap();
            document.body().append_child(&outside).unwrap();
            document.body().append_child(&quiet).unwrap();
            (outside, quiet)
        });
        let mut driver = page.driver;
        driver.frames(32.0);
        driver.click(&page.trigger);
        driver.frames(32.0);
        assert!(page.state.is_open());
        assert!(same(driver.focused(), &page.field));
        // Tab and Shift+Tab wrap inside the content.
        driver.press(Key::Tab);
        let done = page.field.next_sibling().unwrap().unwrap();
        assert!(same(driver.focused(), &done));
        driver.press(Key::Tab);
        assert!(same(driver.focused(), &page.field), "wraps to the first");
        driver.press_held(Key::Tab, Modifiers::SHIFT);
        assert!(same(driver.focused(), &done), "wraps to the last");
        // The rest of the page is hidden from assistive technology.
        assert_eq!(attr(&page.trigger, "aria-hidden").as_deref(), Some("true"));
        assert_eq!(attr(&outside, "aria-hidden").as_deref(), Some("true"));
        assert_eq!(attr(&page.content, "aria-hidden"), None);
        // A press outside reaches nothing there, but closes the popover.
        driver.click(&outside);
        driver.frames(400.0);
        assert_eq!(clicks.get(), 0, "the page takes no pointer input");
        assert!(!page.state.is_open());
        // Closed: everything is as before.
        assert_eq!(attr(&page.trigger, "aria-hidden"), None);
        assert_eq!(attr(&outside, "aria-hidden"), None);
        assert_eq!(attr(&quiet, "aria-hidden").as_deref(), Some("true"), "kept");
        driver.click(&outside);
        assert_eq!(clicks.get(), 1);
    }

    #[test]
    fn it_flips_above_a_trigger_near_the_bottom() {
        let page = page("540px 300px 0", PopoverOptions::default());
        page.driver.click(&page.trigger);
        assert_eq!(attr(&page.content, "data-side").as_deref(), Some("top"));
        let (anchor, own) = (
            page.trigger.bounding_rect().unwrap().unwrap(),
            page.content.bounding_rect().unwrap().unwrap(),
        );
        assert!(
            (own.y + own.height + 4.0 - anchor.y).abs() < 0.5,
            "{own:?} over {anchor:?}"
        );
    }

    #[test]
    fn a_popover_open_from_the_start_shows_once_mounted() {
        let page = page(
            "200px 300px",
            PopoverOptions {
                default_open: true,
                ..PopoverOptions::default()
            },
        );
        assert!(page.content.is_popover_open().unwrap());
        assert_eq!(attr(&page.content, "data-side").as_deref(), Some("bottom"));
    }
}
