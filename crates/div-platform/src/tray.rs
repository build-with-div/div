//! Icons in the desktop's tray: the notification area of the Windows taskbar,
//! a Linux panel that hosts status notifier items, or the right end of the
//! macOS menu bar.
//!
//! A [`WindowController`](crate::WindowController) shows an icon with
//! [`WindowCommand::Tray`](crate::WindowCommand::Tray) and hears of it through
//! [`WindowController::tray_event`](crate::WindowController::tray_event). The
//! icon belongs to no window, so it stays while the app has none open.
//!
//! A desktop may have no tray, and its taskbar or panel may start later or
//! start again. The runtime puts the icon back by itself, and
//! [`TrayEvent::Available`] says whether it can be seen now.

use crate::{MenuEntry, WindowIcon};

#[cfg(all(feature = "tray", feature = "linux", target_os = "linux"))]
mod dbus_menu;
#[cfg(all(feature = "tray", feature = "linux", target_os = "linux"))]
mod linux;
#[cfg(all(feature = "tray", feature = "linux", target_os = "linux"))]
pub(crate) use linux::Trays;
#[cfg(all(feature = "tray", feature = "macos", target_os = "macos"))]
mod macos;
#[cfg(all(feature = "tray", feature = "macos", target_os = "macos"))]
pub(crate) use macos::Trays;
#[cfg(all(feature = "tray", feature = "windows", target_os = "windows"))]
mod windows;
#[cfg(all(feature = "tray", feature = "windows", target_os = "windows"))]
pub(crate) use windows::Trays;

/// Whether this build has a tray: a desktop runtime with the `tray` feature.
/// Without one, [`TrayCommand::Show`] is answered with
/// [`TrayEvent::Available`]`(false)`.
pub const NATIVE_TRAY: bool = cfg!(any(
    all(feature = "tray", feature = "linux", target_os = "linux"),
    all(feature = "tray", feature = "macos", target_os = "macos"),
    all(feature = "tray", feature = "windows", target_os = "windows")
));

/// The sizes to give an icon in: the Windows notification area at 100 % (16)
/// to 400 % (64), with a picture of its own for each step of 25 % up to
/// 200 %, the 22 and 44 pixels of many Linux panels, and the 18 and 36 of the
/// macOS menu bar.
pub const ICON_SIZES: [u32; 13] = [16, 18, 20, 22, 24, 28, 32, 36, 40, 44, 48, 56, 64];

/// Names a tray icon for the life of the process. The controller chooses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TrayId(pub u64);

/// What a tray icon shows and how it answers.
#[derive(Debug, Clone, PartialEq)]
pub struct TrayOptions {
    pub icon: WindowIcon,
    /// Shown while the pointer rests on the icon; empty for none.
    pub tooltip: String,
    /// The app's name, for a desktop's settings and screen readers.
    pub title: String,
    /// The menu of a secondary click; empty for none.
    pub menu: Vec<MenuEntry>,
    /// A primary click opens the menu too, and is not reported.
    pub menu_on_click: bool,
}

/// A change to the app's tray icons.
#[derive(Debug, Clone, PartialEq)]
pub enum TrayCommand {
    /// Show an icon, or replace everything about the one that has the id.
    Show(TrayOptions),
    Remove,
    SetIcon(WindowIcon),
    SetTooltip(String),
    SetMenu(Vec<MenuEntry>),
}

/// What happened to a tray icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    /// The icon can be seen now, or no longer. The first report comes soon
    /// after [`TrayCommand::Show`], the others only when the answer changes.
    Available(bool),
    /// The user chose the icon with the primary button or the keyboard.
    Click,
    /// The second click of a pair. The first one was reported as
    /// [`Click`](Self::Click). Linux panels report no double clicks.
    DoubleClick,
    MiddleClick,
    /// The user asked for the menu of an icon that has none.
    SecondaryClick,
    /// The user chose the menu item with this id.
    MenuItem(u32),
}

/// Tells the event loop, from any thread, what happened to an icon.
#[cfg(any(
    all(feature = "tray", feature = "linux", target_os = "linux"),
    all(feature = "tray", feature = "macos", target_os = "macos"),
    all(feature = "tray", feature = "windows", target_os = "windows")
))]
pub(crate) type Notify = std::sync::Arc<dyn Fn(TrayId, TrayEvent) + Send + Sync>;

impl TrayOptions {
    /// Take over what `command` changes. Returns false for a command that is
    /// about the icon as a whole.
    pub fn change(&mut self, command: TrayCommand) -> bool {
        match command {
            TrayCommand::SetIcon(icon) => self.icon = icon,
            TrayCommand::SetTooltip(tooltip) => self.tooltip = tooltip,
            TrayCommand::SetMenu(menu) => self.menu = menu,
            TrayCommand::Show(_) | TrayCommand::Remove => return false,
        }
        true
    }
}
