//! The tray icons of an app under test.

use super::TestApp;
use crate::menu::Role;
use crate::Image;
use div_platform::tray::{TrayEvent, TrayId};
use div_platform::MenuEntry;

/// The app's name in the menu of a test's tray icon.
const APP_NAME: &str = "Test app";

/// A tray icon the app shows, as it was when [`TestApp::trays`] returned it.
#[derive(Debug, Clone)]
pub struct TestTray {
    id: TrayId,
    /// The picture.
    pub icon: Image,
    /// The text shown while the pointer rests on the icon.
    pub tooltip: String,
    menu: Vec<MenuEntry>,
}

impl TestTray {
    /// The menu, one line for each entry from top to bottom: its label
    /// without the mnemonic's `&`, `[x]` or `[ ]` before a check item,
    /// `(disabled)` after an entry that cannot be chosen, `---` for a
    /// separator, and two spaces before each entry of a submenu.
    pub fn menu(&self) -> Vec<String> {
        let mut lines = Vec::new();
        describe(&self.menu, 0, &mut lines);
        lines
    }
}

fn describe(entries: &[MenuEntry], depth: usize, lines: &mut Vec<String>) {
    let indent = "  ".repeat(depth);
    let state = |enabled: bool| if enabled { "" } else { " (disabled)" };
    for entry in entries {
        match entry {
            MenuEntry::Separator => lines.push(format!("{indent}---")),
            MenuEntry::Item {
                label,
                enabled,
                checked,
                ..
            } => {
                let mark = match checked {
                    Some(true) => "[x] ",
                    Some(false) => "[ ] ",
                    None => "",
                };
                lines.push(format!("{indent}{mark}{}{}", plain(label), state(*enabled)));
            }
            MenuEntry::Submenu {
                label,
                enabled,
                entries,
            } => {
                lines.push(format!("{indent}{}{}", plain(label), state(*enabled)));
                describe(entries, depth + 1, lines);
            }
        }
    }
}

/// `label` without the `&` of its mnemonic.
fn plain(label: &str) -> String {
    let mut text = String::new();
    let mut characters = label.chars();
    while let Some(character) = characters.next() {
        text.extend(match character {
            '&' => characters.next(),
            character => Some(character),
        });
    }
    text
}

/// A way to click a tray icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayClick {
    /// The primary button, or the keyboard.
    Primary,
    /// Twice with the primary button: a click, then a double click.
    Double,
    /// The middle button.
    Middle,
    /// The secondary button. On an icon with a menu it opens the menu, and
    /// the app hears nothing.
    Secondary,
}

impl TestApp {
    /// The tray icons the app shows now, the first shown first.
    ///
    /// ```no_run
    /// # use div::prelude::*;
    /// # use div::testing::{TestApp, TrayClick};
    /// # let mut app = TestApp::new(LogicalSize::new(200.0, 100.0)).mount(|| view! { <p>"Notes"</p> });
    /// let tray = app.trays().remove(0);
    /// assert_eq!(tray.tooltip, "Notes");
    /// app.click_tray(&tray, TrayClick::Primary);
    /// app.choose_tray_item(&tray, "Mute");
    /// assert_eq!(app.trays()[0].menu()[1], "[x] Mute");
    /// ```
    pub fn trays(&self) -> Vec<TestTray> {
        crate::tray::headless(APP_NAME)
            .into_iter()
            .map(|(id, icon, tooltip, menu)| TestTray {
                id: TrayId(id),
                icon,
                tooltip,
                menu,
            })
            .collect()
    }

    /// Click the tray icon as the user does.
    pub fn click_tray(&mut self, tray: &TestTray, click: TrayClick) {
        let now = self.tray_now(tray);
        let (menu_on_click, has_menu) = (crate::tray::menu_on_click(tray.id), !now.menu.is_empty());
        let events: &[TrayEvent] = match click {
            TrayClick::Primary | TrayClick::Double if has_menu && menu_on_click => &[],
            TrayClick::Primary => &[TrayEvent::Click],
            TrayClick::Double => &[TrayEvent::Click, TrayEvent::DoubleClick],
            TrayClick::Middle => &[TrayEvent::MiddleClick],
            TrayClick::Secondary if has_menu => &[],
            TrayClick::Secondary => &[TrayEvent::SecondaryClick],
        };
        for event in events {
            crate::tray::dispatch(tray.id, *event);
        }
        self.run_ready_tasks();
    }

    /// Choose the item labelled `label`, without its `&`, from the menu the
    /// icon has now. Panics if there is no such item, or it is disabled.
    pub fn choose_tray_item(&mut self, tray: &TestTray, label: &str) {
        let now = self.tray_now(tray);
        let item = find(&now.menu, label).unwrap_or_else(|| {
            panic!(
                "no enabled item `{label}` in the tray menu:\n{}",
                now.menu().join("\n")
            )
        });
        if crate::tray::dispatch(tray.id, TrayEvent::MenuItem(item)) == Some(Role::Quit) {
            crate::app::exit();
        }
        self.run_ready_tasks();
    }

    /// Set whether the desktop shows the icon, as when a panel starts or
    /// ends. A test's icon starts as not available.
    pub fn set_tray_available(&mut self, tray: &TestTray, available: bool) {
        crate::tray::dispatch(tray.id, TrayEvent::Available(available));
        self.run_ready_tasks();
    }

    /// Whether the app has asked to exit, with [`app::exit`](crate::app::exit)
    /// or [`Role::Quit`](crate::menu::Role::Quit).
    pub fn exit_requested(&self) -> bool {
        crate::window::exit_requested()
    }

    fn tray_now(&self, tray: &TestTray) -> TestTray {
        self.trays()
            .into_iter()
            .find(|now| now.id == tray.id)
            .expect("the app still shows the tray icon")
    }
}

/// The first enabled item with this label, in submenus too.
fn find(entries: &[MenuEntry], label: &str) -> Option<u32> {
    entries.iter().find_map(|entry| match entry {
        MenuEntry::Item {
            id,
            label: have,
            enabled: true,
            ..
        } if plain(have) == label => Some(*id),
        MenuEntry::Submenu {
            enabled: true,
            entries,
            ..
        } => find(entries, label),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_is_read_without_its_mnemonic() {
        assert_eq!(plain("&Open"), "Open");
        assert_eq!(plain("Save && E&xit"), "Save & Exit");
    }
}
