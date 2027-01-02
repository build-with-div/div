//! The menu bar at the top of the screen.
//!
//! macOS shows one menu bar, that of the active app. Its first menu carries
//! the app's name and holds what every app has: About, Services, Hide and
//! Quit. Behind it come the menus of the window that has the focus, and last
//! the menu Window with what macOS does to a window.

pub(crate) use super::menu_keys::Choice;
pub(crate) use super::menu_keys::Owner;
use super::menu_keys::{accelerator, choice, has_menu, item_id, literal, takes, QUIT};
use crate::{MenuEntry, PlatformError, WindowId};
use muda::{CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use objc2_app_kit::NSRunningApplication;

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
        menu.append(&app_menu(&literal(&app_name()))?)
            .map_err(failed)?;
        for entry in entries {
            if let Some(submenu) = top_level(Owner::Window(window), entry)? {
                menu.append(&submenu).map_err(failed)?;
            }
        }
        if !has_menu(entries, WINDOW) {
            menu.append(&window_menu(entries)?).map_err(failed)?;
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

/// `name` is the app's, as a label.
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

const WINDOW: &str = "Window";

/// Minimize, Zoom, full screen and Close, which macOS itself carries out on
/// the window with the focus; Close asks the app, as the window's button does.
/// An item whose keys the app's own menus use is left out.
fn window_menu(entries: &[MenuEntry]) -> Result<Submenu, PlatformError> {
    let menu = Submenu::new(WINDOW, true);
    if !takes(entries, "Cmd+M") {
        menu.append(&PredefinedMenuItem::minimize(Some("Minimize")))
            .map_err(failed)?;
    }
    menu.append(&PredefinedMenuItem::maximize(Some("Zoom")))
        .map_err(failed)?;
    if !takes(entries, "Ctrl+Cmd+F") {
        menu.append(&PredefinedMenuItem::fullscreen(Some("Toggle Full Screen")))
            .map_err(failed)?;
    }
    if !takes(entries, "Cmd+W") {
        menu.append(&PredefinedMenuItem::separator())
            .map_err(failed)?;
        menu.append(&PredefinedMenuItem::close_window(Some("Close Window")))
            .map_err(failed)?;
    }
    Ok(menu)
}

/// An entry of the bar itself. Only menus work there on macOS, so a plain
/// item gets a menu that holds it, and a separator has no meaning.
fn top_level(owner: Owner, entry: &MenuEntry) -> Result<Option<Submenu>, PlatformError> {
    Ok(match entry {
        MenuEntry::Submenu {
            label,
            enabled,
            entries,
        } => Some(submenu(owner, label, *enabled, entries)?),
        MenuEntry::Item { label, enabled, .. } => Some(submenu(
            owner,
            label,
            *enabled,
            std::slice::from_ref(entry),
        )?),
        MenuEntry::Separator => None,
    })
}

fn submenu(
    owner: Owner,
    label: &str,
    enabled: bool,
    entries: &[MenuEntry],
) -> Result<Submenu, PlatformError> {
    let submenu = Submenu::new(label, enabled);
    for entry in entries {
        submenu
            .append(build(owner, entry)?.as_ref())
            .map_err(failed)?;
    }
    Ok(submenu)
}

fn build(owner: Owner, entry: &MenuEntry) -> Result<Box<dyn IsMenuItem>, PlatformError> {
    Ok(match entry {
        MenuEntry::Submenu {
            label,
            enabled,
            entries,
        } => Box::new(submenu(owner, label, *enabled, entries)?),
        MenuEntry::Item {
            id,
            label,
            accelerator: shortcut,
            enabled,
            checked,
        } => {
            let id = item_id(owner, *id);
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

/// The menu of a tray icon.
#[cfg(feature = "tray")]
pub(crate) fn for_tray(
    tray: crate::tray::TrayId,
    entries: &[MenuEntry],
) -> Result<Menu, PlatformError> {
    let menu = Menu::new();
    for entry in entries {
        menu.append(build(Owner::Tray(tray), entry)?.as_ref())
            .map_err(failed)?;
    }
    Ok(menu)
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
