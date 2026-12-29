//! Context menus: a [`Menu`] at a point of the page, such as where the
//! pointer went down.
//!
//! ```no_run
//! use div::menu::{Menu, MenuItem};
//! use div::{Element, Error};
//!
//! fn row_menu(row: &Element) -> Result<(), Error> {
//!     let menu = Menu::new()
//!         .item(MenuItem::new("&Open").on_select(|| println!("open")))
//!         .separator()
//!         .item(MenuItem::new("&Delete").on_select(|| println!("delete")));
//!     row.set_context_menu(move || menu.clone())
//! }
//! ```
//!
//! The menu is drawn over the page in the look of Div's own menus and takes
//! the pointer and the keyboard while it is open: the arrow keys, Enter,
//! Escape and the items' mnemonics.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use div_platform::MenuEntry;

use crate::document::Document;
use crate::menu::{Action, Menu, Resolved, Role};
use crate::menu_bar::{next_selectable, split_mnemonic};
use crate::native_popup::{After, Anchor, Closing, Content, Popup, PopupKey};
use crate::pointer::PointerInputKind;
use crate::{EditCommand, Element, Error};

/// One open level of a context menu.
struct Level {
    menu: Rc<Shared>,
    entries: Vec<MenuEntry>,
    elements: RefCell<Vec<Element>>,
    at: Cell<Option<usize>>,
    /// How many popups are open under this level, itself included.
    depth: usize,
    /// The pointer moved or went down in the menu since it opened. The
    /// release of the press that opened a menu chooses nothing.
    ready: Cell<bool>,
}

/// What the levels of one menu share.
struct Shared {
    resolved: Resolved,
    dark: bool,
    chosen: Cell<Option<u32>>,
    run: RefCell<Option<Rc<dyn Fn(Action)>>>,
}

impl Level {
    fn mark(&self, popup: &Popup, to: Option<usize>) -> Result<(), Error> {
        let from = self.at.replace(to);
        if from == to {
            return Ok(());
        }
        let elements = self.elements.borrow();
        for (index, on) in [(from, false), (to, true)] {
            let Some(element) = index.and_then(|index| elements.get(index)) else {
                continue;
            };
            if on {
                element.set_attribute("data-on", "")?;
                popup.reveal(element)?;
            } else {
                element.remove_attribute("data-on")?;
            }
        }
        Ok(())
    }

    /// Open the submenu of the entry that is marked, if it has one.
    fn open_submenu(&self, popup: &Popup, by_key: bool) -> Result<bool, Error> {
        let Some(at) = self.at.get() else {
            return Ok(false);
        };
        let Some(MenuEntry::Submenu {
            enabled: true,
            entries,
            ..
        }) = self.entries.get(at)
        else {
            return Ok(false);
        };
        if popup.page.open_popups() > self.depth {
            return Ok(true);
        }
        let row = self.elements.borrow().get(at).cloned();
        let Some(row) = row.map(|row| row.bounding_rect()).transpose()?.flatten() else {
            return Ok(false);
        };
        let place = popup.place.get();
        let anchor = Anchor::Beside(crate::Rect {
            x: place.x,
            // The submenu's first entry is beside this one.
            y: place.y + row.y - 5.0,
            width: place.width,
            height: row.height,
        });
        open_level(
            &popup.page,
            self.menu.clone(),
            entries.clone(),
            anchor,
            by_key,
        )?;
        Ok(true)
    }

    fn choose(&self, popup: &Popup) -> Result<After, Error> {
        match self.at.get().and_then(|at| self.entries.get(at)) {
            Some(MenuEntry::Item {
                id, enabled: true, ..
            }) => {
                self.menu.chosen.set(Some(*id));
                Ok(After::Close(Closing::Chosen))
            }
            Some(MenuEntry::Submenu { .. }) => {
                self.open_submenu(popup, true)?;
                Ok(After::Stay)
            }
            _ => Ok(After::Stay),
        }
    }
}

impl Content for Level {
    fn key(&self, popup: &Popup, key: &PopupKey<'_>) -> Result<After, Error> {
        let at = self.at.get();
        if key.is(27, "Escape") || key.is(37, "ArrowLeft") {
            if self.depth > 1 {
                // Back to the menu this one belongs to.
                popup
                    .page
                    .close_popups_after(self.depth - 1, Closing::Key)?;
                return Ok(After::Stay);
            }
            return Ok(if key.is(27, "Escape") {
                After::Close(Closing::Key)
            } else {
                After::Stay
            });
        }
        if key.is(39, "ArrowRight") {
            self.open_submenu(popup, true)?;
            return Ok(After::Stay);
        }
        if key.is(13, "Enter") || key.is(32, " ") {
            return self.choose(popup);
        }
        let to = if key.is(38, "ArrowUp") {
            next_selectable(&self.entries, at, false)
        } else if key.is(40, "ArrowDown") {
            next_selectable(&self.entries, at, true)
        } else if key.is(36, "Home") {
            next_selectable(&self.entries, None, true)
        } else if key.is(35, "End") {
            next_selectable(&self.entries, None, false)
        } else if let Some(character) = key.character() {
            let wanted = character.to_lowercase().next();
            let found = self.entries.iter().position(|entry| {
                let (MenuEntry::Item { label, enabled, .. }
                | MenuEntry::Submenu { label, enabled, .. }) = entry
                else {
                    return false;
                };
                let mnemonic = split_mnemonic(label).1;
                *enabled && mnemonic.and_then(|letter| letter.to_lowercase().next()) == wanted
            });
            if found.is_some() {
                self.mark(popup, found)?;
                return self.choose(popup);
            }
            None
        } else {
            None
        };
        if to.is_some() {
            self.mark(popup, to)?;
        }
        Ok(After::Stay)
    }

    fn pointer(
        &self,
        popup: &Popup,
        kind: PointerInputKind,
        part: Option<&str>,
        _at: (f32, f32),
    ) -> Result<After, Error> {
        let at = part
            .and_then(|part| part.parse::<usize>().ok())
            .filter(|at| {
                matches!(
                    self.entries.get(*at),
                    Some(
                        MenuEntry::Item { enabled: true, .. }
                            | MenuEntry::Submenu { enabled: true, .. }
                    )
                )
            });
        if matches!(kind, PointerInputKind::Down | PointerInputKind::Move) {
            self.ready.set(true);
        }
        if at != self.at.get() {
            self.mark(popup, at)?;
            if at.is_some() && popup.page.open_popups() > self.depth {
                popup
                    .page
                    .close_popups_after(self.depth, Closing::Dismissed)?;
            }
        }
        if at.is_none() || !self.ready.get() {
            return Ok(After::Stay);
        }
        let submenu = matches!(
            at.and_then(|at| self.entries.get(at)),
            Some(MenuEntry::Submenu { .. })
        );
        if submenu {
            self.open_submenu(popup, false)?;
        } else if kind == PointerInputKind::Up && !submenu {
            return self.choose(popup);
        }
        Ok(After::Stay)
    }

    fn closed(&self, _popup: &Popup, why: Closing) -> Result<(), Error> {
        // The outermost level closes last.
        if self.depth > 1 || why != Closing::Chosen {
            return Ok(());
        }
        let action = self
            .menu
            .chosen
            .take()
            .and_then(|id| self.menu.resolved.action(id));
        let run = self.menu.run.borrow_mut().take();
        if let (Some(action), Some(run)) = (action, run) {
            run(action);
        }
        Ok(())
    }
}

fn open_level(
    document: &Document,
    menu: Rc<Shared>,
    entries: Vec<MenuEntry>,
    anchor: Anchor,
    mark_first: bool,
) -> Result<(), Error> {
    let dark = menu.dark;
    let level = Rc::new(Level {
        menu,
        entries,
        elements: RefCell::default(),
        at: Cell::new(None),
        depth: document.open_popups() + 1,
        ready: Cell::new(false),
    });
    let content: Rc<dyn Content> = level.clone();
    let popup = document.open_popup(None, anchor, dark, content, |popup| {
        let mut elements = Vec::with_capacity(level.entries.len());
        let checks = level.entries.iter().any(|entry| {
            matches!(
                entry,
                MenuEntry::Item {
                    checked: Some(_),
                    ..
                }
            )
        });
        for (index, entry) in level.entries.iter().enumerate() {
            let part = index.to_string();
            let (label, enabled, end, check) = match entry {
                MenuEntry::Separator => {
                    elements.push(popup.part("separator", "", &part)?);
                    continue;
                }
                MenuEntry::Submenu { label, enabled, .. } => (label, *enabled, "\u{203a}", false),
                MenuEntry::Item {
                    label,
                    accelerator,
                    enabled,
                    checked,
                    ..
                } => (
                    label,
                    *enabled,
                    accelerator.as_deref().unwrap_or_default(),
                    *checked == Some(true),
                ),
            };
            let row = popup.part(if enabled { "entry" } else { "entry off" }, "", &part)?;
            if checks {
                row.append_child(&popup.element("check", if check { "\u{2713}" } else { "" })?)?;
            }
            let text = popup.element("label", "")?;
            let (before, mnemonic, after) = split_mnemonic(label);
            for (class, text_of) in [
                ("", before),
                ("mnemonic", mnemonic.map(String::from).unwrap_or_default()),
                ("", after),
            ] {
                if !text_of.is_empty() {
                    let piece = popup.element(class, &text_of)?;
                    piece.set_attribute("style", "display: inline")?;
                    text.append_child(&piece)?;
                }
            }
            row.append_child(&text)?;
            row.append_child(&popup.element("end", end)?)?;
            elements.push(row);
        }
        popup.panel.set_attribute(
            "class",
            if dark {
                "panel menu dark"
            } else {
                "panel menu"
            },
        )?;
        popup.show(&elements)?;
        *level.elements.borrow_mut() = elements;
        Ok(())
    })?;
    if mark_first {
        let first = next_selectable(&level.entries, None, true);
        level.mark(&popup, first)?;
    }
    Ok(())
}

impl Document {
    /// Open `menu` at (`x`, `y`) in the page, in CSS pixels of the window: a
    /// context menu. It closes the popups that are open. An item's action
    /// runs after the menu closed.
    ///
    /// An item with a [`Role`] does what it does in the menu bar when it
    /// edits text or closes the app; [`Role::CloseWindow`] and
    /// [`Role::About`] need the menu bar and do nothing here.
    pub fn show_menu(&self, menu: &Menu, x: f32, y: f32) -> Result<(), Error> {
        self.close_popups(Closing::Dismissed)?;
        let resolved = Resolved::of(menu, "");
        if resolved.entries.is_empty() {
            return Ok(());
        }
        self.update_all()?;
        let html = self.document_element().handle;
        let dark = self.with_engine(|engine| engine.is_dark(html))??;
        let page = Rc::downgrade(&self.inner);
        let run = move |action: Action| {
            let Some(document) = page.upgrade().map(|inner| Document { inner }) else {
                return;
            };
            let done = match action {
                Action::Nothing => Ok(()),
                Action::Run(run) => {
                    crate::context::run_callback(&document, || "a menu action".into(), || run());
                    Ok(())
                }
                Action::Role(Role::Quit) => {
                    crate::app::exit();
                    Ok(())
                }
                Action::Role(Role::Undo) => document.edit_focused(EditCommand::Undo),
                Action::Role(Role::Redo) => document.edit_focused(EditCommand::Redo),
                Action::Role(Role::SelectAll) => document.select_all(),
                Action::Role(Role::Cut) => document.copy_selection(true),
                Action::Role(Role::Copy) => document.copy_selection(false),
                Action::Role(Role::Paste) => document.paste_clipboard(),
                Action::Role(Role::CloseWindow | Role::About) => Ok(()),
            };
            if let Err(error) = done {
                document.report_error(&error.to_string());
            }
        };
        let entries = resolved.entries.clone();
        let shared = Rc::new(Shared {
            resolved,
            dark,
            chosen: Cell::new(None),
            run: RefCell::new(Some(Rc::new(run))),
        });
        open_level(self, shared, entries, Anchor::Point(x, y), false)
    }
}

impl Element {
    /// Open a menu where the user asks for this element's context menu: a
    /// click of the secondary button on it or on something in it. `build` makes the menu each time, so its items can
    /// follow the app's state. A listener that prevents the `contextmenu`
    /// event prevents the menu, and an element's own menu comes before those
    /// of the elements around it.
    pub fn set_context_menu(&self, build: impl Fn() -> Menu + 'static) -> Result<(), Error> {
        let document = Rc::downgrade(&self.document.inner);
        self.on("contextmenu", move |event| {
            let Some(document) = document.upgrade().map(|inner| Document { inner }) else {
                return;
            };
            if event.default_prevented() {
                return;
            }
            event.prevent_default();
            let (x, y) = (event.mouse_x, event.mouse_y);
            if let Err(error) = document.show_menu(&build(), x, y) {
                document.report_error(&error.to_string());
            }
        })
        .map(|_| ())
    }
}
