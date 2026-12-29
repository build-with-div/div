//! The windows a native control opens: a select's list, a date, time or
//! colour field's picker, and a context menu.
//!
//! A popup is a document of its own, laid over the page's pixels when a frame
//! is rendered. The page's tree, style sheets, hit testing and focus don't
//! know it, as they don't know Chromium's popups. While one is open it takes
//! every key and the pointer over it; the page hears of it only through the
//! control's own `input`, `change` and `click`.
//!
//! The events, what closes a popup and what its keys do are recorded from
//! pinned Chromium 147 in `tests/fidelity/fixtures/native-popups-v1`. The
//! look is Div's own: a popup can't be captured there.

mod calendar;
mod color;
mod control_keys;
mod datalist;
mod field_menu;
mod file_chooser;
mod frames;
mod list_box;
mod options;
mod overlay;
mod pickers;
mod time_columns;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use div_engine::NodeHandle;

use crate::document::Document;
use crate::pointer::{PointerInput, PointerInputKind};
use crate::{
    Element, Error, Event, KeyEventType, Modifiers, MouseButton, ViewportMetrics, WheelDeltaMode,
};

pub use field_menu::{FieldMenu, FieldMenuCommand};
pub use file_chooser::FileChooserRequest;
pub(crate) use overlay::Pixels;

/// Why a popup closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Closing {
    /// Enter, Tab or a click chose what is highlighted.
    Chosen,
    /// Another key closed it.
    Key,
    /// A press outside, the focus or the window went elsewhere.
    Dismissed,
    /// The control isn't there any more, so nothing is told to it.
    Forgotten,
}

/// What a popup does after a key or the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum After {
    Stay,
    Close(Closing),
}

/// A key that went down over an open popup.
pub(crate) struct PopupKey<'a> {
    pub code: i32,
    /// The DOM's name of the key.
    pub name: &'a str,
    pub modifiers: Modifiers,
}

impl PopupKey<'_> {
    pub(crate) fn is(&self, code: i32, name: &str) -> bool {
        self.code == code || self.name == name
    }

    /// The character the key types, without Ctrl, Alt or Meta.
    pub(crate) fn character(&self) -> Option<char> {
        let held = |modifier| self.modifiers.contains(modifier);
        if held(Modifiers::CTRL) || held(Modifiers::ALT) || held(Modifiers::META) {
            return None;
        }
        let mut characters = self.name.chars();
        match (characters.next(), characters.next()) {
            (Some(character), None) if !character.is_control() => Some(character),
            _ => None,
        }
    }

    pub(crate) fn alt(&self) -> bool {
        self.modifiers.contains(Modifiers::ALT)
    }
}

/// What a popup shows and does.
pub(crate) trait Content {
    /// Whether the popup takes a key; one it doesn't goes to the page.
    fn takes_key(&self, _key: &PopupKey<'_>) -> bool {
        true
    }

    /// A key went down.
    fn key(&self, popup: &Popup, key: &PopupKey<'_>) -> Result<After, Error>;

    /// The pointer moved, or its main button went down or up. `part` is the
    /// `data-part` of what is under it.
    fn pointer(
        &self,
        popup: &Popup,
        kind: PointerInputKind,
        part: Option<&str>,
        at: (f32, f32),
    ) -> Result<After, Error>;

    /// The wheel turned over a part. Returns whether the content used it.
    fn wheel(&self, _popup: &Popup, _part: Option<&str>, _delta: f32) -> Result<bool, Error> {
        Ok(false)
    }

    /// Follow what changed in the control since the popup was filled.
    fn refresh(&self, _popup: &Popup) -> Result<After, Error> {
        Ok(After::Stay)
    }

    /// The popup is gone from the screen. Tell the control what was chosen.
    fn closed(&self, popup: &Popup, why: Closing) -> Result<(), Error>;
}

/// Where a popup is in the page, in CSS pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Place {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Place {
    pub(crate) fn contains(&self, x: f32, y: f32) -> bool {
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }
}

/// An open popup.
pub(crate) struct Popup {
    id: u64,
    /// The document the popup is over.
    pub page: Document,
    /// The control that opened it, if one did.
    pub owner: Option<NodeHandle>,
    /// The popup's own document.
    pub document: Document,
    pub panel: Element,
    /// What the panel holds.
    shown: RefCell<Vec<Element>>,
    pub place: Cell<Place>,
    /// The height the popup scrolls from.
    pub most_height: Cell<f32>,
    content: Rc<dyn Content>,
}

impl Popup {
    /// Make an element in the popup, with `class` and `text`.
    pub(crate) fn element(&self, class: &str, text: &str) -> Result<Element, Error> {
        let element = Element::create(&self.document, "div")?;
        element.set_attribute("class", class)?;
        if !text.is_empty() {
            element.set_text(text)?;
        }
        Ok(element)
    }

    /// Make an element that the pointer finds as `part`.
    pub(crate) fn part(&self, class: &str, text: &str, part: &str) -> Result<Element, Error> {
        let element = self.element(class, text)?;
        element.set_attribute("data-part", part)?;
        Ok(element)
    }

    /// Replace everything the popup shows.
    pub(crate) fn show(&self, content: &[Element]) -> Result<(), Error> {
        for child in self.shown.replace(content.to_vec()) {
            child.remove()?;
        }
        for element in content {
            self.panel.append_child(element)?;
        }
        Ok(())
    }

    /// The part at a point of the page.
    fn part_at(&self, x: f32, y: f32) -> Result<Option<String>, Error> {
        let place = self.place.get();
        let mut element = self.document.hit_test(x - place.x, y - place.y)?;
        while let Some(current) = element {
            if let Some(part) = current.get_attribute("data-part")? {
                return Ok(Some(part));
            }
            element = current.parent()?;
        }
        Ok(None)
    }

    /// Tell the owner that the user changed its value.
    pub(crate) fn tell_owner(&self, events: &[&str]) -> Result<(), Error> {
        let Some(owner) = self.owner else {
            return Ok(());
        };
        for name in events {
            if self.page.target_is_live(owner)? {
                if *name == "change" {
                    self.page.dispatch_user_change(owner, Modifiers::NONE)?;
                    continue;
                }
                self.page
                    .dispatch_to(owner, &Event::keyboard(*name, 0, None, Modifiers::NONE))?;
            }
        }
        Ok(())
    }
}

impl NativePopups {
    /// Take the open popups, for the caller to drop. Nothing tells their
    /// controls: the page ends too.
    pub(crate) fn take_open(&self) -> Vec<Rc<Popup>> {
        let open = self.open.try_borrow_mut();
        open.map(|mut open| std::mem::take(&mut *open))
            .unwrap_or_default()
    }
}

/// The popups of a document, and what its controls remember between events.
#[derive(Default)]
pub(crate) struct NativePopups {
    /// The open popups, each opened from the one before it.
    open: RefCell<Vec<Rc<Popup>>>,
    next_id: Cell<u64>,
    field_menu: field_menu::Menus,
    /// The pointer is over a popup, so the page has had its leave.
    inside: Cell<bool>,
    /// The main button went down in a popup.
    pressed: Cell<bool>,
    /// The control whose popup the current press closed: that press doesn't
    /// open it again.
    closed_by_press: Cell<Option<NodeHandle>>,
    /// Where the pointer was last seen over the page.
    page_point: Cell<(f32, f32)>,
    drawn: RefCell<overlay::Drawn>,
    /// Where popups may go when they are windows of their own: the work
    /// area of the window's monitor, from the page's origin. `None` keeps
    /// them inside the window.
    screen: Cell<Option<Place>>,
    /// The popup windows last given to the platform.
    #[cfg_attr(
        not(any(
            all(feature = "linux", target_os = "linux"),
            all(feature = "macos", target_os = "macos"),
            all(feature = "windows", target_os = "windows")
        )),
        allow(dead_code)
    )]
    given: RefCell<Vec<(u64, [u64; 5], Place)>>,
    pub(super) typeahead: RefCell<options::Typeahead>,
    pub(super) list_box: Cell<Option<list_box::ListBoxState>>,
    pub(super) spinning: Cell<Option<(NodeHandle, bool)>>,
    /// The half of the arrows held down, and when it steps again.
    pub(super) spin_repeat: Cell<Option<(bool, f64)>>,
    pub(super) file_chooser: RefCell<Option<file_chooser::Chooser>>,
}

/// Where a popup wants to be.
pub(crate) enum Anchor {
    /// Below a box, or above it where there is no room, and as wide.
    Below(crate::Rect),
    /// Beside a box: a submenu.
    #[cfg_attr(not(feature = "menu"), allow(dead_code))]
    Beside(crate::Rect),
    /// At a point of the page.
    #[cfg_attr(not(feature = "menu"), allow(dead_code))]
    Point(f32, f32),
}

impl Document {
    /// Whether a native popup is open: a select's list, a picker or a menu.
    pub fn has_open_popup(&self) -> bool {
        !self.inner.native_popups.open.borrow().is_empty()
    }

    /// Popups become windows of their own that may go anywhere in `area`,
    /// the work area of the window's monitor from the page's origin, or
    /// stay inside the window (`None`). Open popups close when it changes,
    /// as when the window moves.
    #[cfg_attr(
        not(any(
            all(feature = "linux", target_os = "linux"),
            all(feature = "macos", target_os = "macos"),
            all(feature = "windows", target_os = "windows")
        )),
        allow(dead_code)
    )]
    pub(crate) fn set_popup_screen(&self, area: Option<Place>) -> Result<(), Error> {
        let popups = &self.inner.native_popups;
        if popups.screen.replace(area) != area {
            self.close_popups(Closing::Dismissed)?;
        }
        Ok(())
    }

    /// Whether popups are windows of their own.
    pub(crate) fn popups_in_windows(&self) -> bool {
        self.inner.native_popups.screen.get().is_some()
    }

    /// The popups to show in windows of their own, the innermost last, and
    /// their pixels, or `None` when they are what was given last.
    #[cfg_attr(
        not(any(
            all(feature = "linux", target_os = "linux"),
            all(feature = "macos", target_os = "macos"),
            all(feature = "windows", target_os = "windows")
        )),
        allow(dead_code)
    )]
    pub(crate) fn popup_windows(&self) -> Result<Option<Vec<(u64, Place, crate::Bitmap)>>, Error> {
        if !self.popups_in_windows() {
            return Ok(None);
        }
        let open = self.inner.native_popups.open.borrow().clone();
        let mut now = Vec::with_capacity(open.len());
        for popup in &open {
            popup.document.update_all()?;
            let generations = popup.document.with_engine(overlay::generations)?;
            now.push((popup.id, generations, popup.place.get()));
        }
        if *self.inner.native_popups.given.borrow() == now {
            return Ok(None);
        }
        let mut frames = Vec::with_capacity(open.len());
        for popup in &open {
            frames.push((
                popup.id,
                popup.place.get(),
                popup.document.render_to_bitmap()?,
            ));
        }
        *self.inner.native_popups.given.borrow_mut() = now;
        Ok(Some(frames))
    }

    /// How many popups are open.
    #[cfg_attr(not(feature = "menu"), allow(dead_code))]
    pub(crate) fn open_popups(&self) -> usize {
        self.inner.native_popups.open.borrow().len()
    }

    pub(crate) fn top_popup(&self) -> Option<Rc<Popup>> {
        self.inner.native_popups.open.borrow().last().cloned()
    }

    /// Show every open popup in the user's own colours, or in Div's again.
    pub(crate) fn force_popup_colors(
        &self,
        colors: Option<div_style::ForcedColors>,
    ) -> Result<(), Error> {
        let open = self.inner.native_popups.open.borrow().clone();
        for popup in open {
            popup.document.set_forced_colors(colors)?;
        }
        Ok(())
    }

    fn popup_at(&self, x: f32, y: f32) -> Option<Rc<Popup>> {
        let open = self.inner.native_popups.open.borrow();
        let found = open
            .iter()
            .rev()
            .find(|popup| popup.place.get().contains(x, y));
        found.cloned()
    }

    /// Open a popup over this document. `fill` makes what it shows.
    pub(crate) fn open_popup(
        &self,
        owner: Option<NodeHandle>,
        anchor: Anchor,
        dark: bool,
        content: Rc<dyn Content>,
        fill: impl FnOnce(&Popup) -> Result<(), Error>,
    ) -> Result<Rc<Popup>, Error> {
        let (viewport, fonts, options, forced_colors) = self.with_engine(|engine| {
            (
                engine.viewport(),
                engine.font_collection().clone(),
                div_engine::EngineOptions {
                    raster_configuration: engine.raster_configuration(),
                },
                engine.forced_colors(),
            )
        })?;
        let document = Document::with_font_collection_and_options(viewport, fonts, options)?;
        document.set_forced_colors(forced_colors)?;
        document.adopt_stylesheet(&pickers::sheet())?;
        let panel = Element::create(&document, "div")?;
        panel.set_attribute("class", if dark { "panel dark" } else { "panel" })?;
        document.body().append_child(&panel)?;
        let popups = &self.inner.native_popups;
        popups.next_id.set(popups.next_id.get() + 1);
        let popup = Rc::new(Popup {
            id: popups.next_id.get(),
            page: self.clone(),
            owner,
            document,
            panel,
            shown: RefCell::default(),
            place: Cell::new(Place {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
            }),
            most_height: Cell::new(f32::INFINITY),
            content,
        });
        if let Anchor::Below(anchor) = &anchor {
            popup
                .panel
                .set_min_width(div_style::LengthValue::px(anchor.width))?;
        }
        fill(&popup)?;
        popup.arrange(viewport, &anchor)?;
        popups.open.borrow_mut().push(popup.clone());
        if let Some(owner) = owner {
            self.with_engine_mut(|engine| engine.set_picker_open(owner, true))?;
        }
        Ok(popup)
    }

    /// Close every popup, the innermost first.
    pub(crate) fn close_popups(&self, why: Closing) -> Result<(), Error> {
        self.close_popups_after(0, why)
    }

    /// Close the popups opened after the first `kept`.
    pub(crate) fn close_popups_after(&self, kept: usize, why: Closing) -> Result<(), Error> {
        loop {
            let popup = {
                let mut open = self.inner.native_popups.open.borrow_mut();
                if open.len() <= kept {
                    break;
                }
                open.pop()
            };
            let Some(popup) = popup else { break };
            self.inner.native_popups.inside.set(false);
            self.inner.native_popups.pressed.set(false);
            if let Some(owner) = popup.owner {
                if self.target_is_live(owner)? {
                    self.with_engine_mut(|engine| engine.set_picker_open(owner, false))?;
                } else if why != Closing::Forgotten {
                    continue;
                }
            }
            popup.content.closed(&popup, why)?;
        }
        Ok(())
    }

    fn finish_popup(&self, after: After) -> Result<(), Error> {
        match after {
            After::Stay => Ok(()),
            After::Close(why) => self.close_popups(why),
        }
    }

    /// Bring the innermost popup up to date with its control.
    fn refresh_popup(&self) -> Result<(), Error> {
        let Some(popup) = self.top_popup() else {
            return Ok(());
        };
        let after = popup.content.clone().refresh(&popup)?;
        self.finish_popup(after)
    }

    /// Give a popup the pointer. Returns whether the page doesn't get it.
    pub(crate) fn popup_pointer(&self, input: &PointerInput) -> Result<bool, Error> {
        let popups = &self.inner.native_popups;
        if input.kind == PointerInputKind::Up || input.kind == PointerInputKind::Cancel {
            // Read by the click this release makes, so cleared by the next press.
        } else if input.kind == PointerInputKind::Down {
            popups.closed_by_press.set(None);
        }
        self.refresh_popup()?;
        if self.field_menu_dismissal(input)? {
            return Ok(true);
        }
        if input.kind == PointerInputKind::ReleaseMissed {
            // Whichever had the press; the other one has nothing to end.
            popups.pressed.set(false);
            if let Some(popup) = self.top_popup() {
                popup.document.dispatch_pointer_input(input.clone())?;
            }
            return Ok(false);
        }
        if !self.has_open_popup() {
            popups.page_point.set((input.x, input.y));
            return Ok(false);
        }
        let held = popups.pressed.get();
        let over = match input.kind {
            PointerInputKind::Leave => None,
            _ if held => self.top_popup(),
            _ => self.popup_at(input.x, input.y),
        };
        let Some(popup) = over else {
            popups.inside.set(false);
            if input.kind == PointerInputKind::Down {
                let owner = popups.open.borrow().first().and_then(|popup| popup.owner);
                popups.closed_by_press.set(owner);
                self.close_popups(Closing::Dismissed)?;
            }
            popups.page_point.set((input.x, input.y));
            return Ok(false);
        };
        if !popups.inside.replace(true) {
            // The popup is a window of its own, so the pointer left the page's.
            let leave = PointerInput {
                kind: PointerInputKind::Leave,
                ..*input
            };
            self.dispatch_window_leave(&leave)?;
        }
        let main = input.button == MouseButton::Main || input.kind == PointerInputKind::Move;
        let place = popup.place.get();
        // What a scroll bar holds is not for the rows under the pointer.
        let mut on_scroll_bar = popup.holds_scroll_bar()?;
        popup.document.dispatch_pointer_input(PointerInput {
            x: input.x - place.x,
            y: input.y - place.y,
            ..*input
        })?;
        match input.kind {
            PointerInputKind::Down if main => popups.pressed.set(true),
            PointerInputKind::Up | PointerInputKind::Cancel => popups.pressed.set(false),
            _ => {}
        }
        if input.kind == PointerInputKind::Up && !held {
            // The press was on the page, which must see its button come up.
            let (x, y) = popups.page_point.get();
            self.page_pointer_input(PointerInput { x, y, ..*input })?;
            // Only then can the pointer leave the page for the popup.
            self.dispatch_window_leave(&PointerInput {
                kind: PointerInputKind::Leave,
                ..*input
            })?;
        }
        on_scroll_bar |= popup.holds_scroll_bar()?;
        if main && !on_scroll_bar {
            let part = popup.part_at(input.x, input.y)?;
            let at = (input.x - place.x, input.y - place.y);
            let after = popup
                .content
                .clone()
                .pointer(&popup, input.kind, part.as_deref(), at)?;
            self.finish_popup(after)?;
        }
        Ok(true)
    }

    /// Give a popup the wheel. Anywhere else it scrolls the page, which
    /// closes the popup.
    pub(crate) fn popup_wheel(
        &self,
        (x, y): (f32, f32),
        (delta_x, delta_y): (f32, f32),
        mode: WheelDeltaMode,
        modifiers: Modifiers,
    ) -> Result<bool, Error> {
        if !self.has_open_popup() {
            return Ok(false);
        }
        let Some(popup) = self.popup_at(x, y) else {
            self.close_popups(Closing::Dismissed)?;
            return Ok(false);
        };
        let place = popup.place.get();
        let part = popup.part_at(x, y)?;
        if !popup.content.wheel(&popup, part.as_deref(), delta_y)? {
            popup.document.dispatch_wheel_event_with_mode(
                x - place.x,
                y - place.y,
                delta_x,
                delta_y,
                mode,
                modifiers,
            )?;
        }
        Ok(true)
    }

    /// Give a popup a key. The page sees no event for it, not even for the
    /// key that closes the popup; its release goes to the page again.
    pub(crate) fn popup_key(
        &self,
        event_type: KeyEventType,
        code: i32,
        name: Option<&str>,
        modifiers: Modifiers,
    ) -> Result<bool, Error> {
        if event_type == KeyEventType::Down {
            self.refresh_popup()?;
        }
        let Some(popup) = self.top_popup() else {
            return Ok(false);
        };
        let key = PopupKey {
            code,
            name: name.unwrap_or_default(),
            modifiers,
        };
        if !popup.content.takes_key(&key) {
            return Ok(false);
        }
        if event_type == KeyEventType::Down {
            self.inner.dialog_events.note_user_activation();
            let after = popup.content.clone().key(&popup, &key)?;
            self.finish_popup(after)?;
        }
        Ok(true)
    }

    /// The focus moves to `next`. A popup of another control closes first.
    pub(crate) fn popup_focus_moves(&self, next: Option<NodeHandle>) -> Result<(), Error> {
        let owner = self
            .inner
            .native_popups
            .open
            .borrow()
            .first()
            .map(|popup| popup.owner);
        match owner {
            Some(owner) if owner.is_none() || owner != next => {
                self.close_popups(Closing::Dismissed)
            }
            _ => Ok(()),
        }
    }

    /// `root` and what is in it leaves the document.
    pub(crate) fn popup_owner_leaves(&self, root: NodeHandle) -> Result<(), Error> {
        let owner = self
            .inner
            .native_popups
            .open
            .borrow()
            .first()
            .and_then(|popup| popup.owner);
        let Some(owner) = owner else {
            return Ok(());
        };
        let inside = self.with_engine(|engine| {
            let mut node = Some(owner);
            while let Some(current) = node {
                if current == root {
                    return true;
                }
                node = engine.parent(current).ok().flatten();
            }
            false
        })?;
        if inside {
            self.close_popups(Closing::Dismissed)?;
        }
        Ok(())
    }

    /// Before each frame: a popup whose control is gone, hidden or disabled
    /// closes.
    pub(crate) fn settle_popups(&self) -> Result<(), Error> {
        let owner = self
            .inner
            .native_popups
            .open
            .borrow()
            .first()
            .and_then(|popup| popup.owner);
        let Some(owner) = owner else {
            return Ok(());
        };
        if !self.target_is_live(owner)? {
            return self.close_popups(Closing::Forgotten);
        }
        if self.with_engine(|engine| engine.is_effectively_disabled(owner))?? {
            return self.close_popups(Closing::Dismissed);
        }
        if self
            .with_engine_mut(|engine| engine.client_rects(owner))?
            .is_empty()
        {
            return self.close_popups(Closing::Forgotten);
        }
        self.refresh_popup()
    }

    /// Whether the press that is going on closed the popup of `control`.
    pub(crate) fn closed_by_this_press(&self, control: NodeHandle) -> bool {
        self.inner.native_popups.closed_by_press.get() == Some(control)
    }
}

impl Popup {
    /// Let `fill` change what the popup shows, and then size and place it
    /// again. It stays scrolled as far as it was.
    pub(crate) fn refill(
        &self,
        fill: impl FnOnce(&Popup) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let Some(owner) = self.owner else {
            return Ok(());
        };
        let rects = self
            .page
            .with_engine_mut(|engine| engine.client_rects(owner))?;
        let Some(anchor) = rects.first().copied() else {
            return Ok(());
        };
        let viewport = self.page.with_engine(|engine| engine.viewport())?;
        let top = self.panel.scroll_top()?;
        self.document.set_viewport(viewport)?;
        self.panel
            .remove_property(div_style::StyleProperty::Width)?;
        self.panel
            .remove_property(div_style::StyleProperty::Height)?;
        self.panel
            .set_min_width(div_style::LengthValue::px(anchor.width))?;
        self.most_height.set(f32::INFINITY);
        fill(self)?;
        self.arrange(viewport, &Anchor::Below(anchor))?;
        self.document.update_all()?;
        self.panel.scroll_to(0.0, top)?;
        Ok(())
    }

    /// Size the popup to what it shows and put it beside its anchor, on the
    /// screen's pixels and inside the window.
    fn arrange(&self, viewport: ViewportMetrics, anchor: &Anchor) -> Result<(), Error> {
        self.document.update_all()?;
        let Some(size) = self.panel.bounding_rect()? else {
            return Ok(());
        };
        let scale = viewport.device_scale_factor();
        // Inside the window, or the screen when popups are windows.
        let bounds = self.page.inner.native_popups.screen.get().unwrap_or(Place {
            x: 0.0,
            y: 0.0,
            width: viewport.logical_width() as f32,
            height: viewport.logical_height() as f32,
        });
        let (left, top) = (bounds.x, bounds.y);
        let (right, bottom) = (bounds.x + bounds.width, bounds.y + bounds.height);
        let (across, down) = (bounds.width, bounds.height);
        let whole = |value: f32| ((f64::from(value) * scale).ceil() / scale) as f32;
        let natural = whole(size.height.min(self.most_height.get()));
        let room = match anchor {
            Anchor::Below(anchor) => (anchor.y - top).max(bottom - anchor.y - anchor.height),
            _ => down,
        };
        // A scroll bar needs its own width.
        let bar = if size.height > natural || natural > room {
            15.0
        } else {
            0.0
        };
        let width = whole(size.width + bar).min(across);
        let (x, y, height) = match anchor {
            Anchor::Below(anchor) => {
                let below = (bottom - anchor.y - anchor.height).max(0.0);
                let above = (anchor.y - top).max(0.0);
                if natural <= below || below >= above {
                    let height = natural.min(below.max(1.0));
                    (anchor.x, anchor.y + anchor.height, height)
                } else {
                    let height = natural.min(above);
                    (anchor.x, anchor.y - height, height)
                }
            }
            Anchor::Beside(anchor) => {
                let x = if anchor.x + anchor.width + width <= right || anchor.x - left < width {
                    anchor.x + anchor.width
                } else {
                    anchor.x - width
                };
                (x, anchor.y, natural.min(down))
            }
            Anchor::Point(x, y) => {
                let height = natural.min(down);
                // Over the point where there is no room under it.
                let y = if y + height > bottom && *y - top >= height {
                    y - height
                } else {
                    *y
                };
                (*x, y, height)
            }
        };
        let snap = |value: f32| ((f64::from(value) * scale).round() / scale) as f32;
        let place = Place {
            x: snap(x.min(right - width).max(left)),
            y: snap(y.min(bottom - height).max(top)),
            width,
            height,
        };
        self.panel.set_width(div_style::LengthValue::px(width))?;
        self.panel.set_height(div_style::LengthValue::px(height))?;
        self.document
            .set_viewport(ViewportMetrics::from_logical_size(
                f64::from(width),
                f64::from(height),
                scale,
            )?)?;
        self.place.set(place);
        Ok(())
    }
}
