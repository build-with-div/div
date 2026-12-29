//! The default context menu of a text control or editing host.

mod accessibility;
#[cfg(test)]
mod tests;

use super::{
    After, Anchor, Closing, Content, Document, Element, Error, Event, NodeHandle, PointerInputKind,
    Popup, PopupKey,
};
use crate::clipboard::ClipboardContent;
use crate::pointer::{PointerId, PointerInput};
use crate::{EditCommand, Modifiers, MouseButton};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// A built-in action whose label can be replaced with [`FieldMenu::label`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FieldMenuCommand {
    /// Reverse the last edit.
    Undo,
    /// Restore an undone edit.
    Redo,
    /// Copy and remove the selection.
    Cut,
    /// Copy the selection.
    Copy,
    /// Insert the clipboard contents.
    Paste,
    /// Insert only clipboard text in an editing host.
    PastePlain,
    /// Remove the selection.
    Delete,
    /// Select the field's contents.
    SelectAll,
}

use FieldMenuCommand::*;

type Callback = Rc<dyn Fn(&Element)>;

/// Customizations for the built-in text editing menu. Install with
/// [`Document::set_field_menu`]. The default uses English labels.
#[derive(Clone, Default)]
pub struct FieldMenu {
    labels: Vec<(FieldMenuCommand, String)>,
    extra: Vec<(String, Callback)>,
}

impl FieldMenu {
    /// Start with the standard commands.
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace one command's text. The first letter follows the new label.
    pub fn label(mut self, command: FieldMenuCommand, text: impl Into<String>) -> Self {
        self.labels.retain(|(key, _)| *key != command);
        self.labels.push((command, text.into()));
        self
    }

    /// Append an action. It receives the text control or editing host after
    /// the menu closes. App actions are available on read-only fields too.
    pub fn item(mut self, text: impl Into<String>, run: impl Fn(&Element) + 'static) -> Self {
        self.extra.push((text.into(), Rc::new(run)));
        self
    }
}

#[derive(Default)]
pub(super) struct Menus {
    options: RefCell<FieldMenu>,
    open: RefCell<Weak<Open>>,
    dirty: Cell<bool>,
    announced: Cell<bool>,
    dismissal: Cell<Option<PointerId>>,
}

struct Availability {
    host: bool,
    writable: bool,
    password: bool,
    selected: bool,
    selectable: bool,
    undo: bool,
    redo: bool,
    text: bool,
    html: bool,
}

impl Availability {
    fn enabled(&self, command: FieldMenuCommand) -> bool {
        match command {
            Undo => self.writable && self.undo,
            Redo => self.writable && self.redo,
            Cut => self.writable && self.selected && !self.password,
            Copy => self.selected && !self.password,
            Paste => self.writable && (self.text || self.html),
            PastePlain => self.writable && self.host && self.text,
            Delete => self.writable && self.selected,
            SelectAll => self.selectable,
        }
    }
}

enum Action {
    BuiltIn(FieldMenuCommand),
    Extra(Callback),
}

struct Item {
    action: Action,
    label: String,
    shortcut: String,
    enabled: bool,
    divider: bool,
}

impl FieldMenu {
    fn items(&self, state: &Availability) -> Vec<Item> {
        let mut items = Vec::new();
        for (key, label, shortcut) in [
            (Undo, "Undo", "Ctrl+Z"),
            (
                Redo,
                "Redo",
                if cfg!(target_os = "windows") {
                    "Ctrl+Y"
                } else {
                    "Ctrl+Shift+Z"
                },
            ),
            (Cut, "Cut", "Ctrl+X"),
            (Copy, "Copy", "Ctrl+C"),
            (Paste, "Paste", "Ctrl+V"),
            (PastePlain, "Paste as plain text", ""),
            (Delete, "Delete", "Del"),
            (SelectAll, "Select all", "Ctrl+A"),
        ] {
            if key == PastePlain && !state.host {
                continue;
            }
            items.push(Item {
                label: self
                    .labels
                    .iter()
                    .find(|(command, _)| *command == key)
                    .map_or_else(|| label.to_owned(), |(_, text)| text.clone()),
                action: Action::BuiltIn(key),
                shortcut: if cfg!(target_os = "macos") {
                    shortcut.replace("Ctrl+Shift+", "⇧⌘").replace("Ctrl+", "⌘")
                } else {
                    shortcut.to_owned()
                },
                enabled: state.enabled(key),
                divider: matches!(key, Cut | SelectAll),
            });
        }
        for (index, (label, run)) in self.extra.iter().enumerate() {
            items.push(Item {
                label: label.clone(),
                action: Action::Extra(run.clone()),
                shortcut: String::new(),
                enabled: true,
                divider: index == 0,
            });
        }
        items
    }
}

struct Open {
    field: NodeHandle,
    items: Vec<Item>,
    rows: RefCell<Vec<Element>>,
    current: Cell<Option<usize>>,
    pressed: Cell<bool>,
}

impl Document {
    /// Customize subsequent text field menus in this document. Pass
    /// [`FieldMenu::default()`] to reset. Cancelling `contextmenu` still
    /// suppresses the entire menu, including app actions.
    pub fn set_field_menu(&self, menu: FieldMenu) {
        self.inner.native_popups.field_menu.options.replace(menu);
    }

    fn field_owner(&self) -> Result<Option<NodeHandle>, Error> {
        if let Some(field) = self.focused_text_control()? {
            return Ok(Some(field));
        }
        self.focused_editing_host()
    }

    fn field_availability(
        &self,
        field: NodeHandle,
        clipboard: &ClipboardContent,
    ) -> Result<Availability, Error> {
        let text = clipboard.text.as_ref().is_some_and(|s| !s.is_empty());
        self.with_engine_mut(|engine| {
            if let Some(control) = engine.control_state(field)? {
                let (from, to) = control.selection();
                let (undo, redo) = engine.text_history(field)?;
                return Ok(Availability {
                    host: false,
                    writable: engine.can_edit_text(field)?,
                    password: control.password,
                    selected: from != to,
                    selectable: from != 0 || to != control.value.len(),
                    undo,
                    redo,
                    text,
                    html: false,
                });
            }
            Ok(Availability {
                host: true,
                writable: true,
                password: false,
                selected: engine.editing_host_selection_text(field, false)?.is_some(),
                selectable: engine
                    .plan_select_host(field)?
                    .is_some_and(|plan| plan.changes),
                undo: engine.can_traverse_host_history(field, false),
                redo: engine.can_traverse_host_history(field, true),
                text,
                html: !engine.editing_host_is_plaintext(field)?
                    && clipboard.html.as_ref().is_some_and(|s| !s.is_empty()),
            })
        })
    }

    pub(crate) fn dispatch_field_menu(
        &self,
        target: NodeHandle,
        event: &Event,
        pointer: bool,
    ) -> Result<(), Error> {
        self.dispatch_to(target, event)?;
        if event.default_prevented() || !self.target_is_live(target)? {
            return Ok(());
        }
        let Some(field) = self.field_owner()? else {
            return Ok(());
        };
        if field != target
            && self.with_engine(|engine| engine.editing_host_of(target))?? != Some(field)
        {
            return Ok(());
        }
        let (x, y) = (event.mouse_x, event.mouse_y);
        self.close_popups(Closing::Dismissed)?;
        self.update_all()?;
        if !self.target_is_live(field)? || self.field_owner()? != Some(field) {
            return Ok(());
        }
        if pointer && self.focused_text_control()? == Some(field) {
            self.mutate_control(field, true, |engine| {
                engine.place_text_context_menu(field, x, y)
            })?;
        }
        // A clipboard held by another application has nothing available to paste.
        let state =
            self.field_availability(field, &self.clipboard_content().unwrap_or_default())?;
        let menus = &self.inner.native_popups.field_menu;
        let menu = Rc::new(Open {
            field,
            items: menus.options.borrow().items(&state),
            rows: RefCell::default(),
            current: Cell::new(None),
            pressed: Cell::new(false),
        });
        let dark = self.with_engine(|engine| engine.is_dark(field))??;
        let popup = self.open_popup(None, Anchor::Point(x, y), dark, menu.clone(), |popup| {
            menu.draw(popup, dark)
        })?;
        menus.open.replace(Rc::downgrade(&menu));
        menus.dirty.set(true);
        if !pointer {
            menu.mark(&popup, next(&menu.items, None, true, None))?;
        }
        Ok(())
    }

    // The primary click dismissing a context menu belongs to the menu.
    // Do not also move the selection or activate a control behind it.
    pub(super) fn field_menu_dismissal(&self, input: &PointerInput) -> Result<bool, Error> {
        let menus = &self.inner.native_popups.field_menu;
        if menus.dismissal.get() == Some(input.pointer_id) {
            match input.kind {
                PointerInputKind::Up if input.button == MouseButton::Main => {
                    menus.dismissal.set(None);
                    return Ok(true);
                }
                PointerInputKind::Cancel
                | PointerInputKind::ReleaseMissed
                | PointerInputKind::Down => menus.dismissal.set(None),
                _ => {}
            }
        }
        if input.kind == PointerInputKind::Down
            && input.button == MouseButton::Main
            && menus.open.borrow().strong_count() > 0
            && self.popup_at(input.x, input.y).is_none()
        {
            menus.dismissal.set(Some(input.pointer_id));
            self.close_popups(Closing::Dismissed)?;
            return Ok(true);
        }
        Ok(false)
    }

    pub(crate) fn dismiss_field_menu(&self) -> Result<(), Error> {
        let menus = &self.inner.native_popups.field_menu;
        if menus.open.borrow().strong_count() > 0 {
            self.close_popups(Closing::Dismissed)?;
        }
        Ok(())
    }

    fn run_field_command(&self, field: NodeHandle, action: &Action) -> Result<(), Error> {
        if !self.target_is_live(field)? || self.field_owner()? != Some(field) {
            return Ok(());
        }
        let command = match action {
            Action::BuiltIn(command) => command,
            Action::Extra(run) => {
                let element = Element::from_handle(self.clone(), field);
                crate::context::run_callback(
                    self,
                    || "a field menu action".into(),
                    || run(&element),
                );
                return Ok(());
            }
        };
        // The page or another application could have changed the selection,
        // editability or clipboard while this menu was open.
        let mut clipboard = if matches!(command, Paste | PastePlain) {
            self.clipboard_content().unwrap_or_default()
        } else {
            ClipboardContent::default()
        };
        if !self
            .field_availability(field, &clipboard)?
            .enabled(*command)
        {
            return Ok(());
        }
        match command {
            Undo => self.edit_focused(EditCommand::Undo),
            Redo => self.edit_focused(EditCommand::Redo),
            Cut => self.copy_selection(true),
            Copy => self.copy_selection(false),
            Paste => self.paste_content(Ok(clipboard)),
            PastePlain => {
                clipboard.html = None;
                clipboard.custom.clear();
                self.paste_content(Ok(clipboard))
            }
            Delete => {
                if !self.editing_host_key(46, "Delete", Modifiers::NONE)? {
                    self.text_key(field, 46, "Delete", Modifiers::NONE)?;
                }
                Ok(())
            }
            SelectAll => self.select_all(),
        }
    }
}

fn next(
    items: &[Item],
    from: Option<usize>,
    forward: bool,
    initial: Option<char>,
) -> Option<usize> {
    let count = items.len();
    let start = from.unwrap_or(if forward { count.saturating_sub(1) } else { 0 });
    (1..=count)
        .map(|step| {
            if forward {
                (start + step) % count
            } else {
                (start + count - step) % count
            }
        })
        .find(|&index| {
            let item = &items[index];
            item.enabled
                && initial.is_none_or(|ch| {
                    item.label
                        .trim_start()
                        .chars()
                        .next()
                        .is_some_and(|c| c.to_lowercase().eq(ch.to_lowercase()))
                })
        })
}

impl Open {
    fn draw(&self, popup: &Popup, dark: bool) -> Result<(), Error> {
        popup.panel.set_attribute(
            "class",
            if dark {
                "panel menu dark"
            } else {
                "panel menu"
            },
        )?;
        popup.panel.set_attribute("role", "menu")?;
        let mut parts = Vec::new();
        for (index, item) in self.items.iter().enumerate() {
            if item.divider {
                parts.push(popup.element("separator", "")?);
            }
            let class = if item.enabled { "entry" } else { "entry off" };
            let row = popup.part(class, "", &index.to_string())?;
            row.set_attribute("role", "menuitem")?;
            row.set_attribute("aria-label", &item.label)?;
            if !item.enabled {
                row.set_attribute("aria-disabled", "true")?;
            }
            row.append_child(&popup.element("label", &item.label)?)?;
            row.append_child(&popup.element("end", &item.shortcut)?)?;
            self.rows.borrow_mut().push(row.clone());
            parts.push(row);
        }
        popup.show(&parts)
    }

    fn mark(&self, popup: &Popup, to: Option<usize>) -> Result<(), Error> {
        let old = self.current.replace(to);
        if old != to {
            popup.page.inner.native_popups.field_menu.dirty.set(true);
            let rows = self.rows.borrow();
            if let Some(i) = old {
                rows[i].remove_attribute("data-on")?;
            }
            if let Some(i) = to {
                rows[i].set_attribute("data-on", "")?;
                popup.reveal(&rows[i])?;
            }
        }
        Ok(())
    }

    fn choose(&self) -> After {
        if self.current.get().is_some() {
            After::Close(Closing::Chosen)
        } else {
            After::Stay
        }
    }
}

impl Content for Open {
    fn key(&self, popup: &Popup, key: &PopupKey<'_>) -> Result<After, Error> {
        if key.is(27, "Escape") || key.is(9, "Tab") {
            return Ok(After::Close(Closing::Key));
        }
        if key.is(13, "Enter") || key.is(32, " ") {
            return Ok(self.choose());
        }
        let at = self.current.get();
        let to = if key.is(38, "ArrowUp") || key.is(40, "ArrowDown") {
            next(&self.items, at, key.is(40, "ArrowDown"), None)
        } else if key.is(36, "Home") || key.is(35, "End") {
            next(&self.items, None, key.is(36, "Home"), None)
        } else if let Some(ch) = key.character() {
            if let Some(i) = next(&self.items, at, true, Some(ch)) {
                self.mark(popup, Some(i))?;
                if next(&self.items, Some(i), true, Some(ch)) == Some(i) {
                    return Ok(self.choose());
                }
            }
            return Ok(After::Stay);
        } else {
            return Ok(After::Stay);
        };
        self.mark(popup, to)?;
        Ok(After::Stay)
    }

    fn pointer(
        &self,
        popup: &Popup,
        kind: PointerInputKind,
        part: Option<&str>,
        _: (f32, f32),
    ) -> Result<After, Error> {
        let at = part
            .and_then(|s| s.parse().ok())
            .filter(|&i: &usize| self.items[i].enabled);
        self.mark(popup, at)?;
        if kind == PointerInputKind::Down {
            self.pressed.set(true);
        } else if kind == PointerInputKind::Up && self.pressed.take() {
            return Ok(self.choose());
        }
        Ok(After::Stay)
    }

    fn wheel(&self, popup: &Popup, _: Option<&str>, _: f32) -> Result<bool, Error> {
        popup.page.dismiss_field_menu()?;
        Ok(true)
    }

    fn closed(&self, popup: &Popup, why: Closing) -> Result<(), Error> {
        let menus = &popup.page.inner.native_popups.field_menu;
        menus.open.take();
        menus.dirty.set(true);
        if let (Closing::Chosen, Some(i)) = (why, self.current.get()) {
            popup
                .page
                .run_field_command(self.field, &self.items[i].action)?;
        }
        Ok(())
    }
}
