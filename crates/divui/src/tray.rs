//! Tray icons: a small icon beside the clock, with a menu, for an app that
//! keeps running without a window.
//!
//! On Windows the icon is in the taskbar's notification area, and on macOS at
//! the right end of the menu bar. On Linux it is a status notifier item, which
//! KDE Plasma and most panels show; GNOME needs an extension for it. On a
//! desktop without a tray the user could not get back to an app without a
//! window. So ask [`TrayHandle::is_available`] when the last window closes, as
//! here.
//!
//! ```no_run
//! use div::menu::{Menu, MenuItem, Role};
//! use div::prelude::*;
//! use div::tray::{Tray, TrayHandle};
//! use div::window::{self, Close, WindowSpec};
//! use div::Image;
//!
//! fn notes(tray: Signal<Option<TrayHandle>>) -> WindowSpec {
//!     WindowSpec::new("main").on_close_requested(move || {
//!         if !tray.get().is_some_and(|tray| tray.is_available()) {
//!             div::app::exit();
//!         }
//!         Close::Allow
//!     })
//! }
//!
//! fn main() -> Result<(), div::Error> {
//!     let muted = create_signal(false);
//!     let tray = create_signal(None);
//!     let icon = Image::from_bytes(include_bytes!("../../../brand/icon/icon-192.png"))?;
//!     let open = move || {
//!         window::open(notes(tray), || "Notes");
//!     };
//!     let shown = Tray::new(icon)
//!         .tooltip("Notes")
//!         .on_click(open)
//!         .menu(move || {
//!             Menu::new()
//!                 .item(MenuItem::new("&Open").on_select(open))
//!                 .item(
//!                     MenuItem::new("&Mute")
//!                         .checked(move || muted.get())
//!                         .on_select(move || muted.update(|muted| *muted = !*muted)),
//!                 )
//!                 .separator()
//!                 .role(Role::Quit)
//!         })
//!         .show()?;
//!     tray.set(Some(shown));
//!     App::new("dev.example.notes")
//!         .exit_on_last_window_closed(false)
//!         .window(notes(tray), || "Notes")
//!         .run()
//! }
//! ```
//!
//! The runtime puts the icon back when the taskbar or the panel starts again,
//! and gives it a picture of the right size when the scale changes.
//!
//! A test shows no icon. `TestApp::trays` returns what the app would show,
//! and `TestApp` clicks it and chooses from its menu.

use crate::menu::{Action, Menu, Resolved, Role};
use crate::runtime::ScopeId;
use crate::style::Error;
use crate::{Image, Signal};
use div_platform::tray::{TrayCommand, TrayEvent, TrayId, TrayOptions, ICON_SIZES};
use div_platform::{MenuEntry, WindowIcon};
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::marker::PhantomData;
use std::rc::Rc;

type Handler = Rc<dyn Fn()>;

/// What the icon's clicks do.
#[derive(Clone, Default)]
struct Handlers {
    click: Option<Handler>,
    double_click: Option<Handler>,
    middle_click: Option<Handler>,
    secondary_click: Option<Handler>,
}

/// A tray icon to show. Build it, then call [`show`](Self::show).
#[derive(Clone)]
#[must_use = "an icon appears only when `show` is called"]
pub struct Tray {
    icon: Image,
    tooltip: String,
    menu: Option<Rc<dyn Fn() -> Menu>>,
    menu_on_click: bool,
    handlers: Handlers,
}

impl Tray {
    /// An icon that shows `icon`: a PNG, JPEG or GIF image, best square and
    /// 64 pixels or more. It is drawn at 16 to 64 pixels, so use a simple
    /// shape.
    pub fn new(icon: Image) -> Self {
        Self {
            icon,
            tooltip: String::new(),
            menu: None,
            menu_on_click: false,
            handlers: Handlers::default(),
        }
    }

    /// The text shown while the pointer rests on the icon. Windows shows the
    /// first 127 UTF-16 units.
    pub fn tooltip(mut self, text: impl Into<String>) -> Self {
        self.tooltip = text.into();
        self
    }

    /// The menu a secondary click opens. It is built when the icon is shown,
    /// and again whenever a signal it reads changes.
    ///
    /// The menu belongs to no window. So its items show no shortcuts, and of
    /// the [`Role`]s only `Quit` and `About` can be chosen.
    pub fn menu(mut self, menu: impl Fn() -> Menu + 'static) -> Self {
        self.menu = Some(Rc::new(menu));
        self
    }

    /// Whether a primary click opens the menu too, instead of calling
    /// [`on_click`](Self::on_click). Off unless you turn it on.
    pub fn menu_on_click(mut self, opens: bool) -> Self {
        self.menu_on_click = opens;
        self
    }

    /// What a primary click does, or choosing the icon with the keyboard. In
    /// a double click it runs for the first click only.
    pub fn on_click(mut self, action: impl Fn() + 'static) -> Self {
        self.handlers.click = Some(Rc::new(action));
        self
    }

    /// What a double click does. Linux panels report none, so let a click or
    /// the menu do the same.
    pub fn on_double_click(mut self, action: impl Fn() + 'static) -> Self {
        self.handlers.double_click = Some(Rc::new(action));
        self
    }

    /// What a click with the middle button does.
    pub fn on_middle_click(mut self, action: impl Fn() + 'static) -> Self {
        self.handlers.middle_click = Some(Rc::new(action));
        self
    }

    /// What a secondary click does on an icon without a menu.
    pub fn on_secondary_click(mut self, action: impl Fn() + 'static) -> Self {
        self.handlers.secondary_click = Some(Rc::new(action));
        self
    }

    /// Show the icon until [`TrayHandle::remove`] or the end of the app.
    /// Before the app runs, the icon waits for it. An app may start with an
    /// icon and no window: declare none, and turn
    /// [`exit_on_last_window_closed`](crate::AppSpec::exit_on_last_window_closed)
    /// off.
    ///
    /// Fails if the image cannot be an icon. A desktop without a tray is not
    /// an error: see [`TrayHandle::is_available`].
    pub fn show(self) -> Result<TrayHandle, Error> {
        let options = TrayOptions {
            icon: pictures(&self.icon)?,
            tooltip: self.tooltip,
            title: String::new(),
            menu: Vec::new(),
            menu_on_click: self.menu_on_click,
        };
        let mut available = None;
        let scope = crate::runtime::create_scope_in(None, || {
            available = Some(crate::create_signal(false));
        });
        let entry = Entry {
            image: self.icon,
            options,
            build_menu: self.menu,
            menus: Menus::default(),
            handlers: self.handlers,
            available: available.expect("the scope ran"),
            scopes: vec![scope],
            started: false,
        };
        Ok(with_registry(|registry| {
            registry.last_id += 1;
            registry.entries.insert(registry.last_id, entry);
            TrayHandle::new(registry.last_id)
        }))
    }
}

impl fmt::Debug for Tray {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Tray")
            .field("tooltip", &self.tooltip)
            .field("menu_on_click", &self.menu_on_click)
            .finish_non_exhaustive()
    }
}

/// The icon's picture for each size a tray may want.
fn pictures(image: &Image) -> Result<WindowIcon, Error> {
    let picture = |size: &u32| {
        let pixels = div_engine::image_as_icon(image.bytes(), *size as i32)?;
        Some((*size, pixels))
    };
    ICON_SIZES
        .iter()
        .map(picture)
        .collect::<Option<Vec<_>>>()
        .and_then(WindowIcon::new)
        .ok_or_else(|| {
            Error::InvalidImage(format!(
                "a tray icon is a PNG, JPEG or GIF image, not {}",
                image.mime_type()
            ))
        })
}

/// A shown tray icon. Its methods do nothing once it is removed. Dropping
/// the handle leaves the icon.
///
/// Like a [`Signal`], it stays on the UI thread. Background work sets a
/// signal through its task instead, and an effect changes the icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrayHandle {
    id: u64,
    /// Neither `Send` nor `Sync`: other threads have icons of their own.
    _marker: PhantomData<*const ()>,
}

impl TrayHandle {
    fn new(id: u64) -> Self {
        Self {
            id,
            _marker: PhantomData,
        }
    }

    /// Show another picture. Fails if the image cannot be an icon.
    pub fn set_icon(&self, icon: Image) -> Result<(), Error> {
        let pictures = pictures(&icon)?;
        with_entry(self.id, |entry| entry.image = icon);
        change(self.id, TrayCommand::SetIcon(pictures));
        Ok(())
    }

    /// Change the text shown while the pointer rests on the icon. Call it in
    /// an effect to follow a signal.
    pub fn set_tooltip(&self, text: impl Into<String>) {
        change(self.id, TrayCommand::SetTooltip(text.into()));
    }

    /// Whether the desktop shows the icon now. It is false until the desktop
    /// has answered, shortly after the app starts, and while a Linux panel is
    /// gone. Windows does not say when its taskbar ends, only when it is back,
    /// so there it stays true unless a change to the icon fails. Read in an
    /// effect or a view, it is followed.
    pub fn is_available(&self) -> bool {
        with_entry(self.id, |entry| entry.available).is_some_and(|available| available.get())
    }

    /// Take the icon away.
    pub fn remove(&self) {
        let Some(entry) = with_registry(|registry| {
            let entry = registry.entries.remove(&self.id)?;
            if entry.started {
                registry.queue.push((TrayId(self.id), TrayCommand::Remove));
            }
            Some(entry)
        }) else {
            return;
        };
        entry.retire();
    }
}

struct Entry {
    image: Image,
    options: TrayOptions,
    build_menu: Option<Rc<dyn Fn() -> Menu>>,
    menus: Menus,
    handlers: Handlers,
    available: Signal<bool>,
    scopes: Vec<ScopeId>,
    /// The event loop knows of it.
    started: bool,
}

impl Entry {
    /// Run what reads the icon's state once more, now that it is gone, and
    /// free the signal and the menu's effect.
    fn retire(self) {
        self.available.update(|available| *available = false);
        for scope in self.scopes {
            crate::scope::dispose_scope(scope);
        }
    }
}

/// How many earlier menus an icon remembers.
const EARLIER_MENUS: usize = 64;

/// What the items do of each menu that the desktop may still show.
///
/// Windows does not change a menu while it is open, and the app may set
/// another one meanwhile. So a menu with other items has other numbers, and a
/// choice from an earlier one still does what the user read there.
#[derive(Default)]
struct Menus {
    now: Resolved,
    /// The number of the first item of `now`.
    first: u32,
    /// The menus before, the latest last, each with its first item's number.
    earlier: VecDeque<(u32, Resolved)>,
}

impl Menus {
    /// Take over `menu` and number its items: as before when only states
    /// differ. Returns the menus that are forgotten, which own the app's
    /// closures, for the caller to drop.
    fn replace(&mut self, mut menu: Resolved) -> Vec<Resolved> {
        let mut forgotten = Vec::new();
        let same = same_items(&self.now.entries, &menu.entries);
        if !same {
            let after = self.first as usize + self.now.items.len();
            let old = (self.first, std::mem::take(&mut self.now));
            self.earlier.push_back(old);
            if self.earlier.len() > EARLIER_MENUS {
                forgotten.extend(self.earlier.pop_front().map(|(_, menu)| menu));
            }
            self.first = match u32::try_from(after + menu.items.len()) {
                Ok(_) => after as u32,
                // The numbers start again.
                Err(_) => {
                    forgotten.extend(self.earlier.drain(..).map(|(_, menu)| menu));
                    0
                }
            };
        }
        number(&mut menu.entries, self.first);
        let old = std::mem::replace(&mut self.now, menu);
        if same {
            forgotten.push(old);
        }
        forgotten
    }

    /// What the item `id` does, if it can be chosen.
    fn action(&self, id: u32) -> Option<Action> {
        let earlier = self.earlier.iter().map(|(first, menu)| (*first, menu));
        std::iter::once((self.first, &self.now))
            .chain(earlier)
            .find_map(|(first, menu)| menu.action(id.checked_sub(first)?))
    }
}

/// Whether two menus differ at most in what is enabled and checked.
fn same_items(one: &[MenuEntry], two: &[MenuEntry]) -> bool {
    let same = |(one, two): (&MenuEntry, &MenuEntry)| match (one, two) {
        (MenuEntry::Separator, MenuEntry::Separator) => true,
        (
            MenuEntry::Submenu {
                label: one,
                entries: in_one,
                ..
            },
            MenuEntry::Submenu {
                label: two,
                entries: in_two,
                ..
            },
        ) => one == two && same_items(in_one, in_two),
        (
            MenuEntry::Item {
                label: one,
                checked: check_one,
                ..
            },
            MenuEntry::Item {
                label: two,
                checked: check_two,
                ..
            },
        ) => one == two && check_one.is_some() == check_two.is_some(),
        _ => false,
    };
    one.len() == two.len() && one.iter().zip(two).all(same)
}

/// Add `first` to each item's number.
fn number(entries: &mut [MenuEntry], first: u32) {
    for entry in entries {
        match entry {
            MenuEntry::Item { id, .. } => *id += first,
            MenuEntry::Submenu { entries, .. } => number(entries, first),
            MenuEntry::Separator => {}
        }
    }
}

/// The UI thread's tray icons, and the commands that wait for the event loop.
#[derive(Default)]
struct Registry {
    last_id: u64,
    entries: BTreeMap<u64, Entry>,
    queue: Vec<(TrayId, TrayCommand)>,
    /// An event loop, not a test, takes the commands.
    native: bool,
}

thread_local! {
    static REGISTRY: RefCell<Registry> = RefCell::new(Registry::default());
}

/// Borrow the registry briefly. Never call app code inside `operation`.
fn with_registry<R>(operation: impl FnOnce(&mut Registry) -> R) -> R {
    REGISTRY.with_borrow_mut(operation)
}

fn with_entry<R>(id: u64, operation: impl FnOnce(&mut Entry) -> R) -> Option<R> {
    with_registry(|registry| registry.entries.get_mut(&id).map(operation))
}

fn change(id: u64, command: TrayCommand) {
    with_registry(|registry| {
        let Some(entry) = registry.entries.get_mut(&id) else {
            return;
        };
        entry.options.change(command.clone());
        if entry.started {
            registry.queue.push((TrayId(id), command));
        }
    });
}

/// The commands since the last call. An icon's menu is built here first,
/// once the app's name is known.
pub(crate) fn take_commands(app_name: &str) -> Vec<(TrayId, TrayCommand)> {
    with_registry(|registry| registry.native = true);
    start_new(app_name);
    with_registry(|registry| std::mem::take(&mut registry.queue))
}

fn start_new(app_name: &str) {
    let new = with_registry(|registry| {
        let new = registry.entries.iter().filter(|(_, entry)| !entry.started);
        new.map(|(id, entry)| (*id, entry.build_menu.clone()))
            .collect::<Vec<_>>()
    });
    for (id, build_menu) in new {
        if let Some(build) = build_menu {
            let name = app_name.to_owned();
            let scope = crate::runtime::create_scope_in(None, || {
                crate::create_effect(move || {
                    let resolved = Resolved::for_tray(&build(), &name);
                    let Some((entries, forgotten)) = with_entry(id, |entry| {
                        let forgotten = entry.menus.replace(resolved);
                        (entry.menus.now.entries.clone(), forgotten)
                    }) else {
                        return;
                    };
                    drop(forgotten);
                    change(id, TrayCommand::SetMenu(entries));
                });
            });
            // Building the menu may have removed the icon.
            if with_entry(id, |entry| entry.scopes.push(scope)).is_none() {
                crate::scope::dispose_scope(scope);
            }
        }
        with_registry(|registry| {
            if let Some(entry) = registry.entries.get_mut(&id) {
                entry.started = true;
                entry.options.title = app_name.to_owned();
                let show = TrayCommand::Show(entry.options.clone());
                registry.queue.push((TrayId(id), show));
            }
        });
    }
}

/// Do what the app wants for `event`. A chosen role is returned, for the
/// caller to act on.
pub(crate) fn dispatch(id: TrayId, event: TrayEvent) -> Option<Role> {
    let run = |context: &str, handler: Option<Handler>| {
        if let Some(handler) = handler {
            crate::panics::guard(None, || context.into(), || handler());
        }
    };
    let handlers = with_entry(id.0, |entry| entry.handlers.clone())?;
    match event {
        TrayEvent::Available(now) => {
            let available = with_entry(id.0, |entry| entry.available)?;
            if available.get_untracked() != now {
                available.set(now);
            }
        }
        TrayEvent::Click => run("a click on the tray icon", handlers.click),
        TrayEvent::DoubleClick => run("a double click on the tray icon", handlers.double_click),
        TrayEvent::MiddleClick => run("a middle click on the tray icon", handlers.middle_click),
        TrayEvent::SecondaryClick => run(
            "a secondary click on the tray icon",
            handlers.secondary_click,
        ),
        TrayEvent::MenuItem(item) => match with_entry(id.0, |entry| entry.menus.action(item))?? {
            Action::Run(action) => run("a tray menu action", Some(action)),
            Action::Role(role) => return Some(role),
            Action::Nothing => {}
        },
    }
    None
}

/// Forget every icon after the event loop ends, so a later run on this
/// thread starts empty.
pub(crate) fn reset() {
    // It can go after this thread's locals.
    let Ok(old) = REGISTRY.try_with(|registry| {
        let mut registry = registry.borrow_mut();
        let last_id = registry.last_id;
        let new = Registry {
            last_id,
            ..Registry::default()
        };
        std::mem::replace(&mut *registry, new)
    }) else {
        return;
    };
    for entry in old.entries.into_values() {
        entry.retire();
    }
}

/// The thread's last headless app is gone, and the icons it showed.
pub(crate) fn forget_headless() {
    if REGISTRY.try_with(|registry| registry.borrow().native) == Ok(false) {
        reset();
    }
}

/// Whether a primary click opens the icon's menu, if it has one.
#[cfg(feature = "testing")]
pub(crate) fn menu_on_click(id: TrayId) -> bool {
    with_entry(id.0, |entry| entry.options.menu_on_click).unwrap_or(false)
}

/// A test's view of an icon: its number, picture, tooltip and menu.
#[cfg(feature = "testing")]
pub(crate) type Shown = (u64, Image, String, Vec<MenuEntry>);

/// The icons a test's app shows.
#[cfg(feature = "testing")]
pub(crate) fn headless(app_name: &str) -> Vec<Shown> {
    start_new(app_name);
    with_registry(|registry| {
        registry.queue.clear();
        let entries = registry.entries.iter();
        entries
            .map(|(id, entry)| {
                let options = &entry.options;
                (
                    *id,
                    entry.image.clone(),
                    options.tooltip.clone(),
                    options.menu.clone(),
                )
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::create_signal;
    use crate::menu::MenuItem;
    use std::cell::Cell;

    const SMALL: &[u8] = include_bytes!("../../../brand/icon/favicon-16.png");
    const LARGE: &[u8] = include_bytes!("../../../brand/icon/favicon-32.png");

    fn image(png: &'static [u8]) -> Image {
        Image::from_bytes(png).expect("an image")
    }

    fn shown(commands: &[(TrayId, TrayCommand)]) -> &TrayOptions {
        match commands {
            [(_, TrayCommand::Show(options))] => options,
            other => panic!("one icon is shown, not {other:?}"),
        }
    }

    #[test]
    fn an_icon_waits_for_the_app_and_then_follows_its_handle() {
        let tray = Tray::new(image(LARGE)).tooltip("One").show().unwrap();
        tray.set_tooltip("Two");
        let commands = take_commands("Notes");
        let options = shown(&commands);
        assert_eq!(options.tooltip, "Two");
        assert_eq!(options.title, "Notes");
        assert!(take_commands("Notes").is_empty());

        tray.set_tooltip("Three");
        tray.set_icon(image(SMALL)).unwrap();
        let id = TrayId(tray.id);
        let commands = take_commands("Notes");
        assert_eq!(commands[0], (id, TrayCommand::SetTooltip("Three".into())));
        assert!(matches!(commands[1], (_, TrayCommand::SetIcon(_))));

        tray.remove();
        tray.set_tooltip("Four");
        assert_eq!(take_commands("Notes"), [(id, TrayCommand::Remove)]);
        assert!(!tray.is_available());
        assert_eq!(dispatch(id, TrayEvent::Click), None);
        reset();
    }

    #[test]
    fn the_menu_follows_its_signals_and_runs_its_actions() {
        let muted = create_signal(false);
        let tray = Tray::new(image(LARGE))
            .menu(move || {
                Menu::new()
                    .item(
                        MenuItem::new("Mute")
                            .checked(move || muted.get())
                            .on_select(move || muted.set(true)),
                    )
                    .role(Role::Quit)
                    .role(Role::Copy)
            })
            .show()
            .unwrap();
        let commands = take_commands("Notes");
        let options = shown(&commands);
        let states = |entries: &[MenuEntry]| {
            let state = |entry: &MenuEntry| match entry {
                MenuEntry::Item {
                    enabled,
                    checked,
                    accelerator,
                    ..
                } => (*enabled, *checked, accelerator.is_some()),
                other => panic!("an item, not {other:?}"),
            };
            entries.iter().map(state).collect::<Vec<_>>()
        };
        assert_eq!(
            states(&options.menu),
            [
                (true, Some(false), false),
                (true, None, false),
                // Nothing to copy from without a window.
                (false, None, false)
            ]
        );
        let id = TrayId(tray.id);
        assert_eq!(dispatch(id, TrayEvent::MenuItem(0)), None);
        assert!(muted.get_untracked());
        let commands = take_commands("Notes");
        let [(_, TrayCommand::SetMenu(entries))] = &commands[..] else {
            panic!("the menu changes once: {commands:?}");
        };
        assert_eq!(states(entries)[0], (true, Some(true), false));
        assert_eq!(dispatch(id, TrayEvent::MenuItem(1)), Some(Role::Quit));
        assert_eq!(dispatch(id, TrayEvent::MenuItem(2)), None);
        assert_eq!(dispatch(id, TrayEvent::MenuItem(9)), None);

        tray.remove();
        take_commands("Notes");
        muted.set(false);
        assert!(take_commands("Notes").is_empty(), "its effect is gone");
        reset();
    }

    /// Windows shows a menu as it was when it opened.
    #[test]
    fn a_choice_from_an_open_menu_does_what_the_user_read_there() {
        let mail = create_signal(vec!["Ann", "Bob"]);
        let chosen = Rc::new(RefCell::new(Vec::new()));
        let log = chosen.clone();
        let tray = Tray::new(image(LARGE))
            .menu(move || {
                mail.get().into_iter().fold(Menu::new(), |menu, name| {
                    let log = log.clone();
                    let choose = move || log.borrow_mut().push(name);
                    menu.item(MenuItem::new(name).on_select(choose))
                })
            })
            .show()
            .unwrap();
        let id = TrayId(tray.id);
        let ids = |menu: &[MenuEntry]| {
            let id = |entry: &MenuEntry| match entry {
                MenuEntry::Item { id, .. } => *id,
                other => panic!("an item, not {other:?}"),
            };
            menu.iter().map(id).collect::<Vec<_>>()
        };
        let open = ids(&shown(&take_commands("Notes")).menu);

        // The menu is open, and a message arrives.
        mail.set(vec!["Eve", "Ann", "Bob"]);
        let commands = take_commands("Notes");
        let [(_, TrayCommand::SetMenu(menu))] = &commands[..] else {
            panic!("another menu: {commands:?}");
        };
        dispatch(id, TrayEvent::MenuItem(open[1]));
        dispatch(id, TrayEvent::MenuItem(ids(menu)[0]));
        assert_eq!(*chosen.borrow(), ["Bob", "Eve"]);

        // It does not remember menus for ever.
        for _ in 0..EARLIER_MENUS {
            mail.set(vec!["Ann"]);
            mail.set(vec!["Bob"]);
        }
        dispatch(id, TrayEvent::MenuItem(open[1]));
        assert_eq!(chosen.borrow().len(), 2);
        let earlier = with_entry(tray.id, |entry| entry.menus.earlier.len());
        assert_eq!(earlier, Some(EARLIER_MENUS));
        reset();
    }

    #[test]
    fn clicks_call_their_handlers_which_may_change_the_tray() {
        let clicks = Rc::new(Cell::new(0));
        let add = |amount: i32| {
            let clicks = clicks.clone();
            move || clicks.set(clicks.get() + amount)
        };
        let tray = Tray::new(image(LARGE))
            .on_click(add(1))
            .on_double_click(add(10))
            .on_middle_click(add(100))
            .on_secondary_click(|| {
                let tray = with_registry(|registry| *registry.entries.keys().next().unwrap());
                TrayHandle::new(tray).remove();
            })
            .show()
            .unwrap();
        take_commands("Notes");
        let id = TrayId(tray.id);
        for event in [
            TrayEvent::Click,
            TrayEvent::DoubleClick,
            TrayEvent::MiddleClick,
        ] {
            dispatch(id, event);
        }
        assert_eq!(clicks.get(), 111);
        dispatch(id, TrayEvent::SecondaryClick);
        assert_eq!(take_commands("Notes"), [(id, TrayCommand::Remove)]);
        reset();
    }

    #[test]
    fn availability_is_reactive_and_ends_with_the_icon() {
        let tray = Tray::new(image(LARGE)).show().unwrap();
        let seen = Rc::new(RefCell::new(Vec::new()));
        let log = seen.clone();
        crate::create_effect(move || log.borrow_mut().push(tray.is_available()));
        take_commands("Notes");
        let id = TrayId(tray.id);
        for now in [false, true, true, false, true] {
            dispatch(id, TrayEvent::Available(now));
        }
        tray.remove();
        assert_eq!(*seen.borrow(), [false, true, false, true, false]);
        reset();
    }

    #[test]
    fn an_image_that_cannot_be_an_icon_is_an_error_at_the_call() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"/>"#;
        let svg = Image::from_bytes(svg.as_bytes()).unwrap();
        let error = Tray::new(svg.clone()).show().unwrap_err().to_string();
        assert!(error.contains("not image/svg+xml"), "{error}");
        let tray = Tray::new(image(LARGE)).show().unwrap();
        assert!(tray.set_icon(svg).is_err());
        reset();
    }
}
