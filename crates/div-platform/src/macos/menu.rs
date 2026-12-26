//! The menu bar at the top of the screen.
//!
//! macOS shows one menu bar, that of the active app. Its first menu carries
//! the app's name and holds what every app has: About, Services, Hide and
//! Quit. Behind it come the menus of the window that has the focus.

use crate::{MenuEntry, PlatformError, WindowId};
use muda::accelerator::Accelerator;
use muda::{
    CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu,
};
use objc2_app_kit::NSRunningApplication;

/// What the user chose in the menu bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Choice {
    Item { window: WindowId, item: u32 },
    Quit,
}

const QUIT: &str = "quit";

fn choice(id: &MenuId) -> Option<Choice> {
    if id.as_ref() == QUIT {
        return Some(Choice::Quit);
    }
    let (window, item) = id.as_ref().split_once(':')?;
    Some(Choice::Item {
        window: WindowId(window.parse().ok()?),
        item: item.parse().ok()?,
    })
}

fn failed(error: muda::Error) -> PlatformError {
    PlatformError::Window(format!("native menu: {error}"))
}

/// The menu bar on screen. AppKit shows it for as long as this is kept.
#[derive(Default)]
pub(crate) struct MenuBar(Option<Menu>);

impl MenuBar {
    /// Show the app's own menu and then `entries`, the menus of `window`.
    pub(crate) fn show(
        &mut self,
        window: WindowId,
        entries: &[MenuEntry],
    ) -> Result<(), PlatformError> {
        let menu = Menu::new();
        menu.append(&app_menu(&app_name())?).map_err(failed)?;
        for entry in entries {
            if let Some(submenu) = top_level(window, entry)? {
                menu.append(&submenu).map_err(failed)?;
            }
        }
        menu.init_for_nsapp();
        // Drops the last menu only now that AppKit no longer shows it.
        self.0 = Some(menu);
        Ok(())
    }
}

/// The app's name as the Dock shows it: the bundle's, or the program's.
fn app_name() -> String {
    NSRunningApplication::currentApplication()
        .localizedName()
        .map_or_else(|| "App".to_owned(), |name| name.to_string())
}

fn app_menu(name: &str) -> Result<Submenu, PlatformError> {
    // Not AppKit's own Quit, which ends the process without asking the
    // windows.
    let quit = MenuItem::with_id(QUIT, format!("Quit {name}"), true, accelerator("Cmd+Q"));
    Submenu::with_items(
        name,
        true,
        &[
            &PredefinedMenuItem::about(Some(&format!("About {name}")), None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::services(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::hide(Some(&format!("Hide {name}"))),
            &PredefinedMenuItem::hide_others(None),
            &PredefinedMenuItem::show_all(None),
            &PredefinedMenuItem::separator(),
            &quit,
        ],
    )
    .map_err(failed)
}

/// An entry of the bar itself. Only menus work there on macOS, so a plain
/// item gets a menu that holds it, and a separator has no meaning.
fn top_level(window: WindowId, entry: &MenuEntry) -> Result<Option<Submenu>, PlatformError> {
    Ok(match entry {
        MenuEntry::Submenu {
            label,
            enabled,
            entries,
        } => Some(submenu(window, label, *enabled, entries)?),
        MenuEntry::Item { label, enabled, .. } => Some(submenu(
            window,
            label,
            *enabled,
            std::slice::from_ref(entry),
        )?),
        MenuEntry::Separator => None,
    })
}

fn submenu(
    window: WindowId,
    label: &str,
    enabled: bool,
    entries: &[MenuEntry],
) -> Result<Submenu, PlatformError> {
    let submenu = Submenu::new(label, enabled);
    for entry in entries {
        submenu
            .append(build(window, entry)?.as_ref())
            .map_err(failed)?;
    }
    Ok(submenu)
}

fn build(window: WindowId, entry: &MenuEntry) -> Result<Box<dyn IsMenuItem>, PlatformError> {
    Ok(match entry {
        MenuEntry::Submenu {
            label,
            enabled,
            entries,
        } => Box::new(submenu(window, label, *enabled, entries)?),
        MenuEntry::Item {
            id,
            label,
            accelerator: shortcut,
            enabled,
            checked,
        } => {
            let id = MenuId::new(format!("{}:{id}", window.0));
            let shortcut = shortcut.as_deref().and_then(accelerator);
            match checked {
                None => Box::new(MenuItem::with_id(id, label, *enabled, shortcut)),
                Some(checked) => Box::new(CheckMenuItem::with_id(
                    id, label, *enabled, *checked, shortcut,
                )),
            }
        }
        MenuEntry::Separator => Box::new(PredefinedMenuItem::separator()),
    })
}

/// The key equivalent for a shortcut such as `Ctrl+Shift+N`. macOS chooses
/// the item itself when the keys are pressed, so the page does not see them.
///
/// `None` for a key the menu cannot name, and for a key without Command or
/// Control: a menu must not take a letter, Enter or Delete from a text
/// field. The app still matches those itself.
fn accelerator(shortcut: &str) -> Option<Accelerator> {
    let (modifiers, key) = match shortcut.rsplit_once('+') {
        Some((modifiers, key)) => (modifiers, key),
        None => ("", shortcut),
    };
    let function_key = key
        .strip_prefix('F')
        .is_some_and(|number| number.parse::<u8>().is_ok());
    let command = modifiers
        .split('+')
        .any(|modifier| matches!(modifier, "Ctrl" | "Cmd" | "Super"));
    if !command && !function_key {
        return None;
    }
    let key = match key {
        "Del" => "Delete",
        "Ins" => "Insert",
        "PgUp" => "PageUp",
        "PgDn" => "PageDown",
        "PrtSc" => "PrintScreen",
        key => key,
    };
    let shortcut = if modifiers.is_empty() {
        key.to_owned()
    } else {
        format!("{modifiers}+{key}")
    };
    shortcut.parse().ok()
}

/// Deliver every choice to `choose`. AppKit runs it on the main thread,
/// while the event loop waits.
pub(crate) fn route_choices_to(choose: impl Fn(Choice) + Send + Sync + 'static) {
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        if let Some(choice) = choice(&event.id) {
            choose(choice);
        }
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_names_the_window_and_the_item() {
        assert_eq!(
            choice(&MenuId::new("7:42")),
            Some(Choice::Item {
                window: WindowId(7),
                item: 42
            })
        );
        assert_eq!(choice(&MenuId::new(QUIT)), Some(Choice::Quit));
        assert_eq!(choice(&MenuId::new("other")), None);
    }

    #[test]
    fn a_menu_takes_only_keys_that_type_nothing() {
        for shortcut in ["Ctrl+N", "Super+Shift+N", "Cmd+PgUp", "Ctrl+Del", "F5"] {
            assert!(accelerator(shortcut).is_some(), "{shortcut}");
        }
        for shortcut in ["N", "Shift+N", "Alt+N", "Del", "Enter", "Ctrl+é"] {
            assert!(accelerator(shortcut).is_none(), "{shortcut}");
        }
    }
}
