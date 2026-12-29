//! Menu: the headless dropdown menu behind shadcn/ui's `DropdownMenu`,
//! written for Div from the WAI-ARIA Authoring Practices Guide's "Menu
//! Button" and "Menu and Menubar" patterns. It is not a port.
//!
//! - The trigger is a button with `aria-haspopup="menu"`, `aria-expanded`,
//!   `data-state` and, while open, `aria-controls`. A primary press opens
//!   the menu and focuses the menu itself; Enter and Space toggle it and
//!   ArrowDown opens it, focusing the first item; ArrowUp opens it focusing
//!   the last item.
//! - The content (`role="menu"`) shows in a popup while
//!   the menu is open: appended to the body in a `position: fixed` wrapper,
//!   `side_offset` pixels below the trigger, aligned at its start, center or
//!   end, flipped above it when it fits only there, shifted into the
//!   viewport, with a `max-height` of the room left, and placed again when
//!   anything scrolls.
//! - In the menu ArrowDown and ArrowUp move focus between the enabled items,
//!   wrapping; Home, End, PageUp and PageDown go to the first or last.
//!   Typing a character moves focus to the next item whose text starts with
//!   the characters typed within a second. Enter and Space choose the
//!   focused item: the menu closes after the item's action and its
//!   `on_select`. Disabled items take no focus and cannot be chosen.
//! - Moving the pointer over an item focuses it; leaving it focuses the
//!   menu, so the focus style follows the pointer. A menu that is closing
//!   takes nothing from the pointer while it fades.
//! - Escape, Tab, choosing an item and a press outside the menu close it,
//!   and focus returns to the trigger. While open the menu is modal for the
//!   pointer: the body gets `pointer-events: none`, so the page under a press
//!   outside receives nothing, and the press does not move focus.
//! - Checkbox items (`menuitemcheckbox`) toggle and radio items
//!   (`menuitemradio`, in a `group`) choose their group's value, with
//!   `aria-checked` and `data-state`.
//!
//! - Submenus ([`MenuState::sub`]): the submenu's trigger is an item of
//!   its parent (`aria-haspopup="menu"`, `aria-expanded`). Moving the pointer
//!   over it opens the submenu without moving focus; ArrowRight, Enter and
//!   Space open it focusing its first item, and a click opens it. The
//!   submenu goes on the trigger's right, its first item level with the
//!   trigger, flipped left when it fits only there. ArrowLeft and Escape
//!   close it and focus its trigger (the APG's reading of Escape); Tab and
//!   choosing an item close every menu. Moving the pointer over another
//!   item of the parent closes the submenu, except while the pointer heads
//!   for it: from leaving the trigger, for 300ms, moves inside the polygon
//!   between the leaving point and the submenu's box are ignored (the
//!   pointer grace area).
//!
//! - Context menus ([`MenuState::attach_context_trigger`]): the same menu
//!   opened from an area instead of a button, as shadcn/ui's
//!   `ContextMenu`. A `contextmenu` event on the area (a secondary click)
//!   opens it at the pointer, focusing the menu; Shift+F10 and the context
//!   menu key on the area or anything focused in it open it at the centre
//!   of the focused element's border box, focusing the first item; Shift+F10
//!   on its keydown and the menu key on its keyup, as pinned Chrome 147 on
//!   Windows does. It goes to the
//!   right of the point (2px away), its top at the point, flipped left or
//!   up when it fits only there and shifted into the viewport. The area
//!   gets only `data-state` (it is not a button, so no `aria-expanded`);
//!   a press anywhere outside the menu closes it, and a secondary click
//!   on the area then opens it again at the new point (its `contextmenu`
//!   goes to the element under the release, as in Chrome); closing returns
//!   focus to where it was before it opened.
//!
//! Not built: the `loop` option (arrows always wrap, as the task's APG
//! reading asks), a non-modal menu, right-to-left placement, side choices
//! other than below for the root menu (with the flip above).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use std::rc::Weak;

use div::prelude::{create_effect, current_document, on_cleanup, Element, Event, WeakElement};

use super::collection::sort_in_tree_order;
use super::controllable::{Controllable, OnChange};
use super::focus::KEEP_SCROLL;
use super::id::unique_id;
use super::keys::{Held, Key};
use super::popup::{Popup, Side};
use super::roving_focus::{is_primary_press, listen, same, set_attribute};
use crate::bool_prop::BoolProp;
use crate::css::set;

pub use super::popup::Align;

/// How a [`MenuState`] starts.
#[derive(Clone, Default)]
pub struct MenuOptions {
    /// Whether the menu is open, held by the caller (controlled), or `None`.
    pub open: Option<div::prelude::Signal<bool>>,
    /// Whether the menu starts open when uncontrolled.
    pub default_open: bool,
    /// Called with the new state when the user opens or closes the menu.
    pub on_open_change: Option<OnChange<bool>>,
}

/// A callback run when the user chooses an item.
#[derive(Clone)]
pub struct OnSelect(Rc<dyn Fn()>);

impl<F: Fn() + 'static> From<F> for OnSelect {
    fn from(callback: F) -> Self {
        Self(Rc::new(callback))
    }
}

impl Default for OnSelect {
    /// A callback that does nothing.
    fn default() -> Self {
        Self(Rc::new(|| {}))
    }
}

impl OnSelect {
    /// Run the callback.
    pub fn call(&self) {
        (self.0)()
    }
}

/// Which element takes focus when the menu opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Entry {
    Content,
    First,
    Last,
    /// Focus stays where it is (a submenu opened by the pointer).
    Stay,
}

/// How long the pointer grace area lasts after the pointer leaves a
/// submenu's trigger, in milliseconds.
const GRACE_MS: f64 = 300.0;

/// Where the pointer may move toward an open submenu without closing it.
struct Grace {
    /// The submenu's trigger.
    owner: WeakElement,
    polygon: Vec<(f32, f32)>,
    until: f64,
}

struct Item {
    element: WeakElement,
    disabled: BoolProp,
    action: Rc<dyn Fn()>,
    /// The submenu this item opens, for a submenu's trigger.
    submenu: Option<Weak<Menu>>,
}

struct Menu {
    open: Controllable<bool>,
    content_id: String,
    trigger_id: RefCell<String>,
    trigger: RefCell<Option<WeakElement>>,
    popup: RefCell<Option<Rc<Popup>>>,
    content: RefCell<Option<Element>>,
    items: RefCell<Vec<Item>>,
    entry: Cell<Entry>,
    placement: Cell<(Align, f32)>,
    side: Cell<(Side, f32)>,
    search: RefCell<(String, f64)>,
    /// The menu this one is a submenu of.
    parent: Option<MenuState>,
    /// This menu's submenus.
    subs: RefCell<Vec<Weak<Menu>>>,
    grace: RefCell<Option<Grace>>,
    /// The pointer's last position over a submenu's trigger: where the
    /// grace area starts (a `pointerleave` reports the new position).
    last_point: Cell<Option<(f32, f32)>>,
    /// Whether the trigger is a context menu's area.
    context: Cell<bool>,
    /// Whether the page takes no pointer input while the menu shows.
    modal: Cell<bool>,
    /// Whether the next close skips returning focus to the trigger.
    quiet_close: Cell<bool>,
    /// Called with `true` for ArrowRight and `false` for ArrowLeft when
    /// the arrow leaves the menu sideways (a menubar's menu).
    across: RefCell<Option<Rc<dyn Fn(&MenuState, bool)>>>,
}

/// The state of one dropdown menu, shared by its parts. Clones share it.
#[derive(Clone)]
pub struct MenuState {
    menu: Rc<Menu>,
}

/// A radio group inside a menu: the value its radio items choose. Clones
/// share it.
#[derive(Clone)]
pub struct MenuRadioGroup {
    value: Controllable<String>,
}

impl MenuRadioGroup {
    /// A group whose value is `value`.
    pub fn new(value: Controllable<String>) -> Self {
        Self { value }
    }

    /// The chosen value. Inside an effect, the effect reruns when it
    /// changes.
    pub fn value(&self) -> String {
        self.value.get()
    }
}

impl MenuState {
    /// A new menu in the current document, aligned at the start and 4px
    /// below its trigger until [`Self::set_placement`] says otherwise.
    pub fn new(options: MenuOptions) -> Self {
        Self::with_parent("Menu", options, None)
    }

    pub(super) fn with_parent(
        component: &'static str,
        options: MenuOptions,
        parent: Option<MenuState>,
    ) -> Self {
        let open = match options.open {
            Some(signal) => {
                Controllable::controlled_for(component, "open", signal, options.on_open_change)
            }
            None => Controllable::uncontrolled(options.default_open, options.on_open_change),
        };
        let nested = parent.is_some();
        Self {
            menu: Rc::new(Menu {
                open,
                content_id: unique_id("menu-content"),
                trigger_id: RefCell::new(unique_id("menu-trigger")),
                trigger: RefCell::new(None),
                popup: RefCell::new(None),
                content: RefCell::new(None),
                items: RefCell::new(Vec::new()),
                entry: Cell::new(Entry::Content),
                placement: Cell::new((Align::Start, if nested { 0.0 } else { 4.0 })),
                side: Cell::new(if nested {
                    (Side::Right, 0.0)
                } else {
                    (Side::Bottom, 0.0)
                }),
                search: RefCell::new((String::new(), f64::NEG_INFINITY)),
                parent,
                subs: RefCell::new(Vec::new()),
                grace: RefCell::new(None),
                last_point: Cell::new(None),
                context: Cell::new(false),
                modal: Cell::new(true),
                quiet_close: Cell::new(false),
                across: RefCell::new(None),
            }),
        }
    }

    /// A submenu of this menu: build its trigger with
    /// [`Self::sub_trigger`] among this menu's items and its content with
    /// [`Self::content`]. It opens on the trigger's right.
    pub fn sub(&self, options: MenuOptions) -> MenuState {
        self.named_sub("MenuSub", options)
    }

    pub(crate) fn named_sub(&self, component: &'static str, options: MenuOptions) -> MenuState {
        let sub = Self::with_parent(component, options, Some(self.clone()));
        self.menu.subs.borrow_mut().push(Rc::downgrade(&sub.menu));
        sub
    }

    /// The outermost menu.
    fn root(&self) -> MenuState {
        let mut menu = self.clone();
        while let Some(parent) = menu.menu.parent.clone() {
            menu = parent;
        }
        menu
    }

    /// The side the content goes on and how far it moves along the
    /// trigger: a submenu moves up by its content's top padding and border,
    /// so its first item is level with its trigger.
    pub fn set_side(&self, side: Side, align_offset: f32) {
        self.menu.side.set((side, align_offset));
        if let Some(popup) = self.menu.popup.borrow().as_ref() {
            popup.set_side(side, align_offset);
        }
    }

    /// Whether the menu is open. Inside an effect, the effect reruns when it
    /// changes.
    pub fn is_open(&self) -> bool {
        self.menu.open.get()
    }

    /// Ask for the menu to open or close, as the user does. A controlled
    /// menu reports the request and leaves the change to the caller.
    pub fn set_open(&self, open: bool) {
        self.menu.open.set(open);
    }

    /// Where the content goes: `align` along the trigger and `side_offset`
    /// pixels below it.
    pub fn set_placement(&self, align: Align, side_offset: f32) {
        self.menu.placement.set((align, side_offset));
        if let Some(popup) = self.menu.popup.borrow().as_ref() {
            popup.set_placement(align, side_offset);
        }
    }

    /// A new `button` that opens the menu ([`Self::attach_trigger`]).
    pub fn trigger(&self) -> Element {
        let trigger = create("button");
        set_attribute(&trigger, "type", "button");
        self.attach_trigger(&trigger);
        trigger
    }

    /// Make `trigger` (a button) open the menu, as Radix's `asChild`
    /// trigger does. It keeps its own `id` if it has one.
    pub fn attach_trigger(&self, trigger: &Element) {
        match trigger.get_attribute("id").ok().flatten() {
            Some(id) if !id.is_empty() => *self.menu.trigger_id.borrow_mut() = id,
            _ => set_attribute(trigger, "id", &self.menu.trigger_id.borrow()),
        }
        if let Some(content) = self.content_element() {
            set_attribute(&content, "aria-labelledby", &self.menu.trigger_id.borrow());
        }
        self.adopt_trigger(trigger);
        let state = self.clone();
        listen(trigger, "pointerdown", move |event| {
            if !is_primary_press(event) {
                return;
            }
            if state.is_open() {
                state.set_open(false);
            } else {
                // Keep focus off the trigger, so the menu takes it.
                event.prevent_default();
                state.menu.entry.set(Entry::Content);
                state.set_open(true);
            }
        });
        let state = self.clone();
        listen(trigger, "keydown", move |event| {
            let entry = match Key::of(event) {
                Some(Key::Enter | Key::Space) => {
                    event.prevent_default();
                    state.menu.entry.set(Entry::First);
                    state.set_open(!state.is_open());
                    return;
                }
                Some(Key::ArrowDown) => Entry::First,
                Some(Key::ArrowUp) => Entry::Last,
                _ => return,
            };
            event.prevent_default();
            state.menu.entry.set(entry);
            state.set_open(true);
        });
    }

    /// Make `area` open the menu as a context menu: on a secondary click at
    /// the pointer, and on Shift+F10 or the context menu key. Its side and
    /// placement become those of shadcn/ui's `ContextMenu`: right of the
    /// point, aligned at the start, 2px away. A `disabled` area opens
    /// nothing.
    pub fn attach_context_trigger(&self, area: &Element, disabled: bool) {
        self.menu.context.set(true);
        self.menu.side.set((Side::Right, 0.0));
        self.menu.placement.set((Align::Start, 2.0));
        *self.menu.trigger.borrow_mut() = Some(area.downgrade());
        if let Some(popup) = self.menu.popup.borrow().as_ref() {
            self.configure_context_popup(popup, area);
        }
        if let Some(content) = self.content_element() {
            let _ = content.remove_attribute("aria-labelledby");
        }
        let state = self.clone();
        let weak = area.downgrade();
        create_effect(move || {
            let open = state.is_open();
            if let Some(area) = weak.upgrade() {
                set_attribute(&area, "data-state", state_name(open));
            }
        });
        if disabled {
            set_attribute(area, "data-disabled", "");
            return;
        }
        // Div sends `contextmenu` for a secondary press and, as pinned
        // Chrome 147 on Windows, for Shift+F10 (after its keydown) and the
        // context menu key (after its keyup), at the focused element's
        // centre or a text field's caret. A keyboard one has no button:
        // the first item takes focus, as Radix focuses it when the keyboard
        // opened the menu.
        let state = self.clone();
        listen(area, "contextmenu", move |event| {
            event.prevent_default();
            let Some(point) = pointer_point(event) else {
                return;
            };
            let from_keyboard = event
                .pointer_info()
                .map(|info| &info.mouse)
                .or_else(|| event.mouse_info())
                .is_some_and(|mouse| mouse.button.is_none());
            if from_keyboard && state.is_open() {
                return;
            }
            let entry = if from_keyboard {
                Entry::First
            } else {
                Entry::Content
            };
            state.open_at(point, event.target().as_ref(), entry);
        });
    }

    /// Make the menu non-modal ([`Popup::set_modal`]), as a menubar's.
    pub(crate) fn set_modal(&self, modal: bool) {
        self.menu.modal.set(modal);
        if let Some(popup) = self.menu.popup.borrow().as_ref() {
            popup.set_modal(modal);
        }
    }

    /// Call `across` when ArrowRight or ArrowLeft leaves the menu sideways:
    /// ArrowLeft in this menu, ArrowRight on an item that opens no submenu
    /// (here or in a submenu).
    pub(crate) fn on_across(&self, across: impl Fn(&MenuState, bool) + 'static) {
        *self.menu.across.borrow_mut() = Some(Rc::new(across));
    }

    /// Whether `other` is this menu's state.
    pub(crate) fn same_as(&self, other: &MenuState) -> bool {
        Rc::ptr_eq(&self.menu, &other.menu)
    }

    /// Open the menu as a key does: focusing the first item, or the last
    /// for `first == false`.
    pub(crate) fn open_from_keyboard(&self, first: bool) {
        self.menu
            .entry
            .set(if first { Entry::First } else { Entry::Last });
        self.set_open(true);
    }

    /// Open the menu as the pointer does, focusing the menu.
    pub(crate) fn open_from_pointer(&self) {
        self.menu.entry.set(Entry::Content);
        self.set_open(true);
    }

    /// Close the menu without moving focus back to its trigger, when
    /// another menu takes over.
    pub(crate) fn close_without_focus(&self) {
        if self.is_still_open() {
            // The close consumes the flag.
            self.menu.quiet_close.set(true);
            self.set_open(false);
        }
    }

    /// Open the context menu at `point`, above the element `pressed` there,
    /// or move it there if open.
    fn open_at(&self, point: (f32, f32), pressed: Option<&Element>, entry: Entry) {
        if let Some(popup) = self.menu.popup.borrow().as_ref() {
            popup.set_point(Some(point));
            popup.set_origin(pressed);
            if popup.is_shown() {
                popup.place();
                return;
            }
        }
        self.menu.entry.set(entry);
        self.set_open(true);
    }

    fn configure_context_popup(&self, popup: &Popup, area: &Element) {
        popup.set_trigger(area);
        popup.detach_trigger();
        let (side, align_offset) = self.menu.side.get();
        popup.set_side(side, align_offset);
        let (align, side_offset) = self.menu.placement.get();
        popup.set_placement(align, side_offset);
    }

    /// Take `trigger` as the element that opens the menu: its ARIA
    /// attributes and `data-state` follow the menu's.
    fn adopt_trigger(&self, trigger: &Element) {
        set_attribute(trigger, "aria-haspopup", "menu");
        *self.menu.trigger.borrow_mut() = Some(trigger.downgrade());
        if let Some(popup) = self.menu.popup.borrow().as_ref() {
            popup.set_trigger(trigger);
        }
        let state = self.clone();
        let weak = trigger.downgrade();
        create_effect(move || {
            let open = state.is_open();
            if let Some(trigger) = weak.upgrade() {
                set_attribute(&trigger, "aria-expanded", bool_name(open));
                set_attribute(&trigger, "data-state", state_name(open));
                if open {
                    set_attribute(&trigger, "aria-controls", &state.menu.content_id);
                } else {
                    let _ = trigger.remove_attribute("aria-controls");
                }
            }
        });
    }

    /// A submenu's trigger: a `role="menuitem"` of the parent menu that
    /// opens this submenu. Call it on the state [`Self::sub`] returned.
    pub fn sub_trigger(&self, disabled: impl Into<BoolProp>) -> Element {
        let disabled = disabled.into();
        let parent = self
            .menu
            .parent
            .clone()
            .expect("sub_trigger is for a submenu's state");
        let item = create("div");
        set_attribute(&item, "role", "menuitem");
        set_attribute(&item, "id", &self.menu.trigger_id.borrow());
        self.adopt_trigger(&item);
        // The parent keeps the action, and the submenu keeps its parent.
        let sub = Rc::downgrade(&self.menu);
        parent.register_item(
            &item,
            disabled.clone(),
            Rc::new(move || {
                if let Some(menu) = sub.upgrade() {
                    MenuState { menu }.open_sub(Entry::First);
                }
            }),
            Some(Rc::downgrade(&self.menu)),
        );
        let sub = self.clone();
        listen(&item, "pointermove", move |_| {
            if !disabled.get_untracked() && !sub.is_open() {
                sub.open_sub(Entry::Stay);
            }
        });
        item
    }

    /// Open this submenu, closing its open siblings first.
    fn open_sub(&self, entry: Entry) {
        if let Some(parent) = &self.menu.parent {
            parent.close_subs(Some(&self.menu));
        }
        if self.is_open() {
            if entry == Entry::First {
                if let Some(first) = self.enabled_items().first() {
                    let _ = first.focus();
                }
            }
            return;
        }
        self.menu.entry.set(entry);
        self.set_open(true);
    }

    /// Close this menu's open submenus, except `keep`.
    fn close_subs(&self, keep: Option<&Rc<Menu>>) {
        let subs: Vec<Rc<Menu>> = self
            .menu
            .subs
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .collect();
        for menu in subs {
            if keep.is_some_and(|keep| Rc::ptr_eq(keep, &menu)) {
                continue;
            }
            let sub = MenuState { menu };
            if sub.is_still_open() {
                sub.set_open(false);
            }
        }
        *self.menu.grace.borrow_mut() = None;
    }

    /// Whether `event` is a pointer move inside the grace area toward an
    /// open submenu whose trigger is not `item`.
    fn in_grace(&self, event: &Event, item: &Element) -> bool {
        let grace = self.menu.grace.borrow();
        let Some(grace) = grace.as_ref() else {
            return false;
        };
        if grace
            .owner
            .upgrade()
            .is_some_and(|owner| same(&owner, item))
        {
            return false;
        }
        let Some(point) = pointer_point(event) else {
            return false;
        };
        Self::event_time(event) <= grace.until && inside_polygon(point, &grace.polygon)
    }

    /// Start the grace area as the pointer leaves `trigger`, the open
    /// submenu `sub`'s trigger.
    fn start_grace(&self, event: &Event, trigger: &Element, sub: &MenuState) {
        let point = self.menu.last_point.get().or_else(|| pointer_point(event));
        let (Some((x, y)), Some(content)) = (point, sub.content_element()) else {
            return;
        };
        let Ok(Some(rect)) = content.bounding_rect() else {
            return;
        };
        let right = rect.x >= x;
        // From a point a little behind the pointer, so a move straight
        // across stays inside, to the submenu's near and far edges.
        let (behind, near, far) = if right {
            (x - 5.0, rect.x, rect.x + rect.width)
        } else {
            (x + 5.0, rect.x + rect.width, rect.x)
        };
        let polygon = vec![
            (behind, y),
            (near, rect.y),
            (far, rect.y),
            (far, rect.y + rect.height),
            (near, rect.y + rect.height),
        ];
        *self.menu.grace.borrow_mut() = Some(Grace {
            owner: trigger.downgrade(),
            polygon,
            until: Self::event_time(event) + GRACE_MS,
        });
    }

    /// The content: a `role="menu"` element, shown in a fixed wrapper
    /// appended to the body while the menu is open. Build one per state.
    pub fn content(&self) -> Element {
        let content = create("div");
        set_attribute(&content, "id", &self.menu.content_id);
        set_attribute(&content, "role", "menu");
        set_attribute(&content, "aria-orientation", "vertical");
        if !self.menu.context.get() {
            set_attribute(&content, "aria-labelledby", &self.menu.trigger_id.borrow());
        }
        set_attribute(&content, "tabindex", "-1");
        set_attribute(&content, "data-state", "closed");
        set(&content, &[("outline-style", "none")]);
        let popup = Popup::new(&content);
        let (align, side_offset) = self.menu.placement.get();
        popup.set_placement(align, side_offset);
        if let Some(trigger) = self.trigger_element() {
            popup.set_trigger(&trigger);
        }
        let (side, align_offset) = self.menu.side.get();
        popup.set_side(side, align_offset);
        if self.menu.context.get() {
            if let Some(area) = self.trigger_element() {
                self.configure_context_popup(&popup, &area);
            }
        }
        popup.set_modal(self.menu.modal.get());
        *self.menu.popup.borrow_mut() = Some(popup);
        *self.menu.content.borrow_mut() = Some(content.clone());

        let state = self.clone();
        listen(&content, "keydown", move |event| state.key_down(event));
        if let Some(parent) = self.menu.parent.clone() {
            // The pointer reached the submenu: the grace area is done.
            listen(&content, "pointermove", move |_| {
                *parent.menu.grace.borrow_mut() = None;
            });
            // A submenu closes with its parent.
            let (sub, parent) = (self.clone(), self.menu.parent.clone().expect("a parent"));
            create_effect(move || {
                if !parent.is_open() && sub.is_still_open() {
                    sub.set_open(false);
                }
            });
        }

        let state = self.clone();
        create_effect(move || {
            let open = state.is_open();
            state.sync(open);
        });
        // The popup lives on the body, outside the component: take it away
        // with the component, even while open.
        let state = self.clone();
        on_cleanup(move || {
            if let Some(popup) = state.menu.popup.borrow().clone() {
                popup.dispose();
            }
        });
        content
    }

    /// Whether the popup is open, false once its signal is gone: for frame
    /// callbacks that may outlive the component.
    pub(crate) fn is_still_open(&self) -> bool {
        self.menu.open.try_get().unwrap_or(false)
    }

    /// A `role="menuitem"` that runs `on_select` and closes the menu when
    /// chosen.
    pub fn item(&self, disabled: impl Into<BoolProp>, on_select: Option<OnSelect>) -> Element {
        let item = create("div");
        set_attribute(&item, "role", "menuitem");
        self.register(&item, disabled.into(), on_select, Rc::new(|| {}));
        item
    }

    /// A `role="menuitemcheckbox"` that toggles `checked` when chosen.
    pub fn checkbox_item(
        &self,
        checked: Controllable<bool>,
        disabled: impl Into<BoolProp>,
        on_select: Option<OnSelect>,
    ) -> Element {
        let item = create("div");
        set_attribute(&item, "role", "menuitemcheckbox");
        let weak = item.downgrade();
        let value = checked.clone();
        create_effect(move || {
            let checked = value.get();
            if let Some(item) = weak.upgrade() {
                set_attribute(&item, "aria-checked", bool_name(checked));
                set_attribute(&item, "data-state", checked_name(checked));
            }
        });
        self.register(
            &item,
            disabled.into(),
            on_select,
            Rc::new(move || checked.set(!checked.get())),
        );
        item
    }

    /// The `role="group"` element of a radio group.
    pub fn radio_group(&self) -> Element {
        let group = create("div");
        set_attribute(&group, "role", "group");
        group
    }

    /// A `role="menuitemradio"` of `group` that chooses `value`.
    pub fn radio_item(
        &self,
        group: &MenuRadioGroup,
        value: &str,
        disabled: impl Into<BoolProp>,
        on_select: Option<OnSelect>,
    ) -> Element {
        let item = create("div");
        set_attribute(&item, "role", "menuitemradio");
        let weak = item.downgrade();
        let (watched, own) = (group.clone(), value.to_owned());
        create_effect(move || {
            let checked = watched.value() == own;
            if let Some(item) = weak.upgrade() {
                set_attribute(&item, "aria-checked", bool_name(checked));
                set_attribute(&item, "data-state", checked_name(checked));
            }
        });
        let (group, value) = (group.clone(), value.to_owned());
        self.register(
            &item,
            disabled.into(),
            on_select,
            Rc::new(move || group.value.set(value.clone())),
        );
        item
    }

    /// A `role="separator"` between items.
    pub fn separator(&self) -> Element {
        let separator = create("div");
        set_attribute(&separator, "role", "separator");
        set_attribute(&separator, "aria-orientation", "horizontal");
        separator
    }

    /// A `role="group"` of items.
    pub fn group(&self) -> Element {
        let group = create("div");
        set_attribute(&group, "role", "group");
        group
    }

    fn register(
        &self,
        item: &Element,
        disabled: BoolProp,
        on_select: Option<OnSelect>,
        action: Rc<dyn Fn()>,
    ) {
        let action: Rc<dyn Fn()> = Rc::new(move || {
            action();
            if let Some(on_select) = &on_select {
                on_select.call();
            }
        });
        self.register_item(item, disabled, action, None);
    }

    /// Record `item` and give it the pointer behaviour of an item: an
    /// item that runs `action` and closes every menu, or with `submenu`
    /// the trigger whose `action` opens that submenu. The pointer does
    /// nothing to an item of a menu that is closing: the focus is where the
    /// close or the chosen action put it.
    fn register_item(
        &self,
        item: &Element,
        disabled: BoolProp,
        action: Rc<dyn Fn()>,
        submenu: Option<Weak<Menu>>,
    ) {
        set_attribute(item, "tabindex", "-1");
        disabled.attributes(item, &[("aria-disabled", "true"), ("data-disabled", "")]);
        let opens = submenu.clone();
        self.menu.items.borrow_mut().push(Item {
            element: item.downgrade(),
            disabled: disabled.clone(),
            action: action.clone(),
            submenu,
        });
        // The entry goes with the item. What it runs may hold the menu.
        let menu = Rc::downgrade(&self.menu);
        let mine = Rc::downgrade(&action);
        on_cleanup(move || {
            if let Some(menu) = menu.upgrade() {
                let is_mine =
                    |entry: &Item| std::ptr::addr_eq(Rc::as_ptr(&entry.action), mine.as_ptr());
                let index = menu.items.borrow().iter().position(is_mine);
                // Dropped after the borrow.
                let entry = index.map(|index| menu.items.borrow_mut().remove(index));
                drop(entry);
            }
        });
        let state = self.clone();
        let weak = item.downgrade();
        let is_trigger = opens.is_some();
        let blocked = disabled.clone();
        listen(item, "pointermove", move |event| {
            let Some(item) = weak.upgrade().filter(|_| state.is_still_open()) else {
                return;
            };
            if state.in_grace(event, &item) {
                return;
            }
            if is_trigger {
                state.menu.last_point.set(pointer_point(event));
            } else {
                state.close_subs(None);
            }
            if blocked.get_untracked() {
                state.focus_content();
            } else if !item.has_focus().unwrap_or(false) {
                let _ = item.focus_with(KEEP_SCROLL);
            }
        });
        let state = self.clone();
        let weak = item.downgrade();
        let sub = opens.clone();
        listen(item, "pointerleave", move |event| {
            let Some(item) = weak.upgrade().filter(|_| state.is_still_open()) else {
                return;
            };
            if state.in_grace(event, &item) {
                return;
            }
            let open_sub = sub
                .as_ref()
                .and_then(Weak::upgrade)
                .map(|menu| MenuState { menu })
                .filter(MenuState::is_still_open);
            match open_sub {
                // Heading for the submenu, perhaps: focus stays on its
                // trigger.
                Some(sub) => state.start_grace(event, &item, &sub),
                None => state.focus_content(),
            }
        });
        let state = self.clone();
        listen(item, "click", move |_| {
            if disabled.get_untracked() || !state.is_still_open() {
                return;
            }
            match opens.as_ref().and_then(Weak::upgrade) {
                Some(menu) => MenuState { menu }.open_sub(Entry::Stay),
                None => state.choose(&action),
            }
        });
    }

    /// Close the menu, then run the item's action: the trigger has focus
    /// again before the action runs, so a dialog it opens returns focus
    /// there, and an action that removes the menu leaves nothing open.
    fn choose(&self, action: &Rc<dyn Fn()>) {
        self.root().set_open(false);
        action();
    }

    fn focus_content(&self) {
        if let Some(content) = self.content_element() {
            let _ = content.focus_with(KEEP_SCROLL);
        }
    }

    fn content_element(&self) -> Option<Element> {
        self.menu.content.borrow().clone()
    }

    fn trigger_element(&self) -> Option<Element> {
        self.menu
            .trigger
            .borrow()
            .as_ref()
            .and_then(WeakElement::upgrade)
    }

    /// The enabled items in the open menu, in tree order.
    fn enabled_items(&self) -> Vec<Element> {
        let mut items: Vec<Element> = self
            .menu
            .items
            .borrow()
            .iter()
            .filter(|item| !item.disabled.get_untracked())
            .filter_map(|item| item.element.upgrade())
            .filter(|item| item.is_connected().unwrap_or(false))
            .collect();
        sort_in_tree_order(&mut items, Element::clone);
        items
    }

    fn key_down(&self, event: &Event) {
        let Some(content) = self.content_element() else {
            return;
        };
        let target = event.target();
        let on_content = target.as_ref().is_none_or(|target| same(target, &content));
        match Key::of(event) {
            // In a submenu, Escape closes only the submenu (the APG).
            Some(Key::Escape) => {
                event.prevent_default();
                self.set_open(false);
                return;
            }
            Some(Key::ArrowLeft) if self.menu.parent.is_some() => {
                event.prevent_default();
                self.set_open(false);
                return;
            }
            Some(Key::ArrowLeft) => {
                let across = self.menu.across.borrow().clone();
                if let Some(across) = across {
                    event.prevent_default();
                    across(self, false);
                }
                return;
            }
            Some(Key::ArrowRight) => {
                if let Some(sub) = target.as_ref().and_then(|target| self.submenu_of(target)) {
                    event.prevent_default();
                    sub.open_sub(Entry::First);
                } else {
                    let root = self.root();
                    let across = root.menu.across.borrow().clone();
                    if let Some(across) = across {
                        event.prevent_default();
                        across(&root, true);
                    }
                }
                return;
            }
            // The APG's Tab: close, and let focus move on from the trigger.
            Some(Key::Tab) => {
                self.root().set_open(false);
                return;
            }
            Some(Key::Space) if self.searching(event) => {}
            Some(Key::Enter | Key::Space) => {
                event.prevent_default();
                let Some(target) = target else {
                    return;
                };
                let found = self
                    .menu
                    .items
                    .borrow()
                    .iter()
                    .find(|item| {
                        !item.disabled.get_untracked()
                            && item
                                .element
                                .upgrade()
                                .is_some_and(|element| same(&element, &target))
                    })
                    .map(|item| (item.action.clone(), item.submenu.is_some()));
                match found {
                    // A submenu's trigger opens it.
                    Some((action, true)) => action(),
                    Some((action, false)) => self.choose(&action),
                    None => {}
                }
                return;
            }
            Some(key @ (Key::ArrowDown | Key::ArrowUp | Key::Home | Key::End))
            | Some(key @ (Key::PageUp | Key::PageDown)) => {
                event.prevent_default();
                let items = self.enabled_items();
                if items.is_empty() {
                    return;
                }
                let current = target
                    .as_ref()
                    .and_then(|target| items.iter().position(|item| same(item, target)));
                let last = items.len() - 1;
                let next = match (key, current) {
                    (Key::Home | Key::PageUp, _) => 0,
                    (Key::End | Key::PageDown, _) => last,
                    (Key::ArrowDown, Some(index)) => (index + 1) % items.len(),
                    (Key::ArrowUp, Some(index)) => (index + last) % items.len(),
                    (Key::ArrowDown, None) => 0,
                    _ => last,
                };
                if current.is_some() || on_content {
                    let _ = items[next].focus();
                }
                return;
            }
            Some(_) => return,
            None => {}
        }
        let held = Held::of(event);
        if held.ctrl || held.alt || held.meta {
            return;
        }
        let mut chars = event.key_text.chars();
        let (Some(character), None) = (chars.next(), chars.next()) else {
            return;
        };
        if character.is_control() {
            return;
        }
        self.typeahead(event, character);
    }

    /// The enabled submenu that `item` opens, if it is a submenu's trigger.
    fn submenu_of(&self, item: &Element) -> Option<MenuState> {
        self.menu
            .items
            .borrow()
            .iter()
            .filter(|entry| !entry.disabled.get_untracked())
            .find(|entry| {
                entry
                    .element
                    .upgrade()
                    .is_some_and(|element| same(&element, item))
            })
            .and_then(|entry| entry.submenu.as_ref().and_then(Weak::upgrade))
            .map(|menu| MenuState { menu })
    }

    /// The time of `event` in milliseconds: the native timestamp, else the
    /// document's clock.
    fn event_time(event: &Event) -> f64 {
        match event.timestamp_ns() {
            0 => current_document().get_time().unwrap_or(0.0),
            ns => ns as f64 / 1_000_000.0,
        }
    }

    /// Whether a typeahead search typed within the last second is going on,
    /// so that Space is part of it.
    fn searching(&self, event: &Event) -> bool {
        let search = self.menu.search.borrow();
        !search.0.is_empty() && Self::event_time(event) - search.1 < 1000.0
    }

    fn typeahead(&self, event: &Event, character: char) {
        let now = Self::event_time(event);
        let search = {
            let mut search = self.menu.search.borrow_mut();
            if now - search.1 >= 1000.0 {
                search.0.clear();
            }
            search.0.extend(character.to_lowercase());
            search.1 = now;
            search.0.clone()
        };
        let items = self.enabled_items();
        if items.is_empty() {
            return;
        }
        let focused = current_document().focused_element().ok().flatten();
        let current = focused
            .as_ref()
            .and_then(|focused| items.iter().position(|item| same(item, focused)));
        // Typing the same character again cycles through the items it
        // starts, so it searches for one character from the next item.
        let mut search_chars = search.chars();
        let first = search_chars.next().expect("a typed character");
        let repeated = search_chars.all(|character| character == first);
        let needle = if repeated { first.to_string() } else { search };
        let start = current.map_or(0, |index| if repeated { index + 1 } else { index });
        let found = (0..items.len())
            .map(|offset| (start + offset) % items.len())
            .find(|&index| {
                items[index]
                    .text_content()
                    .unwrap_or_default()
                    .trim()
                    .to_lowercase()
                    .starts_with(&needle)
            });
        if let Some(index) = found {
            if Some(index) != current {
                let _ = items[index].focus();
            }
        }
    }

    /// Bring the document to the state's value: show and focus the content
    /// when opening, hide it (focusing the trigger) when closing.
    fn sync(&self, open: bool) {
        let (Some(popup), Some(content)) =
            (self.menu.popup.borrow().clone(), self.content_element())
        else {
            return;
        };
        set_attribute(&content, "data-state", state_name(open));
        if open && !popup.is_shown() {
            if !popup.can_show() {
                // A menu open from the start opens once its trigger is in
                // the document.
                let state = self.clone();
                current_document().request_animation_frame(move |_| {
                    if state.is_still_open() {
                        state.sync(true);
                    }
                });
                return;
            }
            match self.parent_popup() {
                Some(parent) => popup.show_nested(&parent),
                None => {
                    let state = self.clone();
                    popup.show(move || state.set_open(false));
                }
            }
            match self.menu.entry.replace(Entry::Content) {
                Entry::Stay => {}
                Entry::Content => self.focus_content(),
                entry => {
                    let items = self.enabled_items();
                    let item = if entry == Entry::First {
                        items.first()
                    } else {
                        items.last()
                    };
                    if let Some(item) = item {
                        let _ = item.focus();
                    } else {
                        self.focus_content();
                    }
                }
            }
        } else if !open && popup.is_shown() {
            // A submenu returns focus to its trigger only if it holds focus:
            // the pointer may have moved it to a sibling of the trigger.
            let holds_focus = current_document()
                .focused_element()
                .ok()
                .flatten()
                .is_some_and(|focused| popup.wrapper().contains(&focused).unwrap_or(false));
            if self.menu.quiet_close.replace(false) {
                popup.dispose();
            } else if self.menu.parent.is_none() || holds_focus {
                popup.hide();
                // A press right after a choice is for the page, not for the
                // menu that is still fading: it would choose again.
                popup.let_pointer_through();
            } else {
                popup.dispose();
            }
            self.menu.search.borrow_mut().0.clear();
        }
    }

    /// The parent menu's popup, for a submenu.
    fn parent_popup(&self) -> Option<Rc<Popup>> {
        self.menu
            .parent
            .as_ref()
            .and_then(|parent| parent.menu.popup.borrow().clone())
    }
}

/// The pointer's position in the viewport, for a pointer or mouse event.
fn pointer_point(event: &Event) -> Option<(f32, f32)> {
    let mouse = event
        .pointer_info()
        .map(|info| &info.mouse)
        .or_else(|| event.mouse_info())?;
    Some((mouse.client.x as f32, mouse.client.y as f32))
}

/// Whether `point` is inside `polygon` (even-odd rule).
fn inside_polygon((x, y): (f32, f32), polygon: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let mut previous = polygon.len().wrapping_sub(1);
    for (index, &(xi, yi)) in polygon.iter().enumerate() {
        let (xj, yj) = polygon[previous];
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        previous = index;
    }
    inside
}

fn create(tag: &str) -> Element {
    Element::create(&current_document(), tag).expect("create an element")
}

fn bool_name(value: bool) -> &'static str {
    if value {
        "true"
    } else {
        "false"
    }
}

fn state_name(open: bool) -> &'static str {
    if open {
        "open"
    } else {
        "closed"
    }
}

fn checked_name(checked: bool) -> &'static str {
    if checked {
        "checked"
    } else {
        "unchecked"
    }
}

#[cfg(test)]
mod context_tests {
    use div::prelude::{with_document, Document, Element};
    use div::{Modifiers, MouseEventType};

    use super::*;
    use crate::primitives::popover::tests::Driver;

    struct Page {
        driver: Driver,
        state: MenuState,
        area: Element,
        button: Element,
        content: Element,
        items: Vec<Element>,
    }

    /// An 800 by 600 window with a 600 by 400 area at 20, 20 holding a
    /// button, and a context menu of three 120 by 30 items on the area.
    fn page(disabled: bool) -> Page {
        page_with(disabled, "margin: 20px; width: 600px; height: 400px")
    }

    fn page_with(disabled: bool, area_style: &str) -> Page {
        let document = Document::new(800, 600).unwrap();
        let (state, area, button, content, items) = with_document(&document, || {
            let state = MenuState::new(MenuOptions::default());
            let area = create("div");
            area.set_attribute("style", area_style).unwrap();
            let button = create("button");
            button.set_text("Focus me").unwrap();
            area.append_child(&button).unwrap();
            state.attach_context_trigger(&area, disabled);
            let content = state.content();
            let items: Vec<Element> = ["Back", "Forward", "Reload"]
                .iter()
                .map(|text| {
                    let item = state.item(false, None);
                    item.set_attribute("style", "width: 120px; height: 30px")
                        .unwrap();
                    item.set_text(text).unwrap();
                    content.append_child(&item).unwrap();
                    item
                })
                .collect();
            document.body().set_attribute("style", "margin: 0").unwrap();
            document.body().append_child(&area).unwrap();
            // The popup holds the content: it is not mounted.
            (state, area, button, content, items)
        });
        let mut driver = Driver::new(document);
        driver.frames(32.0);
        Page {
            driver,
            state,
            area,
            button,
            content,
            items,
        }
    }

    fn origin(element: &Element) -> (f32, f32) {
        let rect = element.bounding_rect().unwrap().expect("a box");
        (rect.x, rect.y)
    }

    fn focused_is(page: &Page, element: &Element) -> bool {
        page.driver
            .focused()
            .is_some_and(|focused| focused.is_same_node(element).unwrap())
    }

    #[test]
    fn a_secondary_click_opens_it_at_the_pointer() {
        let page = page(false);
        assert_eq!(
            page.area.get_attribute("data-state").unwrap().as_deref(),
            Some("closed")
        );
        page.driver.right_click_at(100.0, 120.0);
        assert!(page.state.is_open());
        assert_eq!(
            origin(&page.content),
            (102.0, 120.0),
            "2px right of the point"
        );
        assert!(focused_is(&page, &page.content), "the menu takes focus");
        assert_eq!(
            page.area.get_attribute("data-state").unwrap().as_deref(),
            Some("open")
        );
        assert_eq!(
            page.area.get_attribute("aria-expanded").unwrap(),
            None,
            "not a button"
        );
        assert_eq!(page.area.get_attribute("aria-haspopup").unwrap(), None);
        assert_eq!(page.content.get_attribute("aria-labelledby").unwrap(), None);
        assert_eq!(
            page.content.get_attribute("role").unwrap().as_deref(),
            Some("menu")
        );
    }

    #[test]
    fn it_flips_left_and_shifts_up_at_the_window_edge() {
        let page = page_with(false, "width: 800px; height: 600px");
        page.driver.right_click_at(600.0, 410.0);
        let rect = page.content.bounding_rect().unwrap().unwrap();
        assert_eq!(
            (rect.x, rect.y),
            (602.0, 410.0),
            "room on the right and below"
        );
        page.driver.press(Key::Escape);
        page.driver.right_click_at(750.0, 590.0);
        let rect = page.content.bounding_rect().unwrap().unwrap();
        assert_eq!(
            page.content.get_attribute("data-side").unwrap().as_deref(),
            Some("left")
        );
        assert_eq!(
            rect.x + rect.width,
            748.0,
            "flipped to the left of the point"
        );
        assert_eq!(
            rect.y + rect.height,
            600.0,
            "shifted up into the window: {rect:?}"
        );
    }

    #[test]
    fn shift_f10_and_the_menu_key_open_it_from_the_focused_element() {
        let page = page(false);
        page.button.focus().unwrap();
        page.driver.press(Key::F10);
        assert!(!page.state.is_open(), "F10 alone opens nothing");
        page.driver.press_held(Key::F10, Modifiers::SHIFT);
        assert!(page.state.is_open());
        let button = page.button.bounding_rect().unwrap().unwrap();
        assert_eq!(
            origin(&page.content),
            (
                (button.x + button.width / 2.0).trunc() + 2.0,
                (button.y + button.height / 2.0).trunc()
            ),
            "at the centre of the focused element's border box, in whole \
             pixels, as Chrome"
        );
        assert!(
            focused_is(&page, &page.items[0]),
            "the first item takes focus"
        );
        page.driver.press(Key::Escape);
        assert!(!page.state.is_open());
        assert!(
            focused_is(&page, &page.button),
            "focus returns where it was"
        );
        let menu_key = |kind| {
            page.driver
                .document
                .dispatch_key_input(kind, Key::ContextMenu.code(), None, None, Modifiers::NONE)
                .unwrap();
            page.driver.document.update_all().unwrap();
        };
        menu_key(div::KeyEventType::Down);
        assert!(
            !page.state.is_open(),
            "the context menu key waits for its keyup"
        );
        menu_key(div::KeyEventType::Up);
        assert!(page.state.is_open(), "the context menu key");
        page.driver.press(Key::ArrowDown);
        assert!(focused_is(&page, &page.items[1]), "it is the same menu");
        page.driver.press(Key::Enter);
        assert!(!page.state.is_open(), "choosing closes it");
        assert!(focused_is(&page, &page.button));
    }

    #[test]
    fn a_press_outside_closes_it_and_a_second_secondary_click_moves_it() {
        let page = page(false);
        page.driver.right_click_at(100.0, 120.0);
        page.driver.right_click_at(300.0, 200.0);
        assert!(page.state.is_open(), "opened again");
        assert_eq!(origin(&page.content), (302.0, 200.0), "at the new point");
        page.driver.mouse(
            &[
                MouseEventType::Move,
                MouseEventType::Down,
                MouseEventType::Up,
            ],
            400.0,
            300.0,
        );
        assert!(
            !page.state.is_open(),
            "a press on the area is outside the menu"
        );
    }

    #[test]
    fn a_disabled_area_opens_nothing() {
        let page = page(true);
        page.driver.right_click_at(100.0, 120.0);
        assert!(!page.state.is_open());
        page.button.focus().unwrap();
        page.driver.press_held(Key::F10, Modifiers::SHIFT);
        assert!(!page.state.is_open());
        assert_eq!(
            page.area.get_attribute("data-disabled").unwrap().as_deref(),
            Some("")
        );
    }
}
