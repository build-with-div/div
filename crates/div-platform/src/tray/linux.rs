//! Tray icons on Linux: status notifier items on the session bus.
//!
//! The app serves an item (`org.kde.StatusNotifierItem`, the freedesktop.org
//! StatusNotifierItem specification) and tells the desktop's watcher about
//! it. The panel then reads the item's icon, tooltip and menu, and calls it
//! when the user clicks. The panel draws the menu too ([`dbus_menu`]).
//!
//! When the panel starts again, a new watcher takes over the watcher's name
//! on the bus and knows no items, so each item registers again. A desktop
//! without a watcher, or whose watcher has no panel, shows no icon.
//!
//! Each icon has a thread and a connection of its own: the item's object
//! path is fixed, and nothing the bus does holds up the event loop.

use super::dbus_menu::{self, Menu, Tree};
use super::{Notify, TrayCommand, TrayEvent, TrayId, TrayOptions};
use crate::{PlatformError, WindowIcon};
use std::collections::BTreeMap;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use zbus::blocking::connection::Builder;
use zbus::blocking::{Connection, MessageIterator};
use zbus::fdo;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

const ITEM: &str = "org.kde.StatusNotifierItem";
const ITEM_PATH: &str = "/StatusNotifierItem";
const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const BUS: &str = "org.freedesktop.DBus";
const TIMEOUT: Duration = Duration::from_secs(25);

/// A picture as the bus carries it: width, height and rows of ARGB with the
/// alpha byte first.
type Pixmap = (i32, i32, Vec<u8>);

fn pixmaps(icon: &WindowIcon) -> Vec<Pixmap> {
    let argb = |rgba: &[u8]| {
        rgba.chunks_exact(4)
            .flat_map(|pixel| [pixel[3], pixel[0], pixel[1], pixel[2]])
            .collect()
    };
    icon.pictures()
        .iter()
        .map(|(side, rgba)| (*side as i32, *side as i32, argb(rgba)))
        .collect()
}

/// `text` without null characters. The bus takes no string that has one, and
/// ends the connection of an app that sends it.
fn text(text: &str) -> String {
    text.replace('\0', "")
}

/// The object the panel reads and clicks.
struct Item {
    tray: TrayId,
    options: Arc<Mutex<TrayOptions>>,
    notify: Notify,
}

impl Item {
    fn options(&self) -> MutexGuard<'_, TrayOptions> {
        self.options.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether a click is only a wish for the menu.
    fn is_menu(&self) -> bool {
        let options = self.options();
        options.menu_on_click && !options.menu.is_empty()
    }
}

#[zbus::interface(name = "org.kde.StatusNotifierItem")]
impl Item {
    fn activate(&self, _x: i32, _y: i32) {
        if !self.is_menu() {
            (self.notify)(self.tray, TrayEvent::Click);
        }
    }

    fn secondary_activate(&self, _x: i32, _y: i32) {
        (self.notify)(self.tray, TrayEvent::MiddleClick);
    }

    /// The panel calls it for an item without a menu object.
    fn context_menu(&self, _x: i32, _y: i32) {
        (self.notify)(self.tray, TrayEvent::SecondaryClick);
    }

    fn scroll(&self, _delta: i32, _orientation: &str) {}

    #[zbus(property)]
    fn category(&self) -> String {
        "ApplicationStatus".into()
    }

    #[zbus(property)]
    fn id(&self) -> String {
        text(&self.options().title)
    }

    #[zbus(property)]
    fn title(&self) -> String {
        text(&self.options().title)
    }

    #[zbus(property)]
    fn status(&self) -> String {
        "Active".into()
    }

    #[zbus(property)]
    fn window_id(&self) -> i32 {
        0
    }

    /// Empty: the icon comes as pictures, not as a name in the icon theme.
    #[zbus(property)]
    fn icon_name(&self) -> String {
        String::new()
    }

    #[zbus(property)]
    fn icon_pixmap(&self) -> Vec<Pixmap> {
        pixmaps(&self.options().icon)
    }

    /// An icon's name and pictures, which are empty, a title and a text.
    #[zbus(property)]
    fn tool_tip(&self) -> (String, Vec<Pixmap>, String, String) {
        let tooltip = text(&self.options().tooltip);
        (String::new(), Vec::new(), tooltip, String::new())
    }

    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        self.is_menu()
    }

    /// Missing for an item without a menu, so that the panel calls
    /// `ContextMenu` instead of showing an empty one.
    #[zbus(property)]
    fn menu(&self) -> fdo::Result<OwnedObjectPath> {
        if self.options().menu.is_empty() {
            return Err(fdo::Error::UnknownProperty("the item has no menu".into()));
        }
        OwnedObjectPath::try_from(dbus_menu::PATH)
            .map_err(|error| fdo::Error::Failed(error.to_string()))
    }
}

/// What an icon's thread has to do.
enum Work {
    Command(TrayCommand),
    /// Another watcher runs now, or none, or the connection has ended.
    Watcher(bool),
    /// A panel has come to the watcher or left it.
    Panels,
}

/// The app's tray icons. Dropping it ends them.
pub(crate) struct Trays {
    notify: Notify,
    icons: BTreeMap<TrayId, Sender<Work>>,
}

impl Trays {
    pub(crate) fn new(notify: Notify) -> Result<Self, PlatformError> {
        Ok(Self {
            notify,
            icons: BTreeMap::new(),
        })
    }

    pub(crate) fn apply(&mut self, id: TrayId, command: TrayCommand) {
        let command = match command {
            TrayCommand::Remove => {
                if let Some(icon) = self.icons.remove(&id) {
                    let _ = icon.send(Work::Command(TrayCommand::Remove));
                }
                return;
            }
            TrayCommand::Show(options) if !self.icons.contains_key(&id) => {
                let (sender, work) = channel();
                let own = sender.clone();
                let notify = self.notify.clone();
                let started = std::thread::Builder::new()
                    .name("div-tray".into())
                    .spawn(move || on_bus(Builder::session(), id, options, own, work, notify));
                match started {
                    Ok(_) => {
                        self.icons.insert(id, sender);
                    }
                    Err(_) => (self.notify)(id, TrayEvent::Available(false)),
                }
                return;
            }
            command => command,
        };
        if let Some(icon) = self.icons.get(&id) {
            // Fails when there is no session bus, and so no icon.
            let _ = icon.send(Work::Command(command));
        }
    }
}

impl Drop for Trays {
    fn drop(&mut self) {
        for icon in self.icons.values() {
            let _ = icon.send(Work::Command(TrayCommand::Remove));
        }
    }
}

/// An icon's thread.
fn on_bus(
    builder: zbus::Result<Builder<'_>>,
    id: TrayId,
    options: TrayOptions,
    sender: Sender<Work>,
    work: Receiver<Work>,
    notify: Notify,
) {
    let icon = Icon::new(id, options, notify.clone());
    let Ok(connection) = icon.serve(builder) else {
        notify(id, TrayEvent::Available(false));
        return;
    };
    // The name the specification asks for. A sandbox may refuse it, and then
    // the connection's own name does.
    let name = format!("{ITEM}-{}-{}", std::process::id(), id.0);
    let service = match connection.request_name(name.as_str()) {
        Ok(()) => name,
        Err(_) => connection
            .unique_name()
            .map(ToString::to_string)
            .unwrap_or_default(),
    };
    icon.run(connection, &service, sender, work);
}

/// One icon and what it told the app.
struct Icon {
    id: TrayId,
    options: Arc<Mutex<TrayOptions>>,
    tree: Arc<Mutex<Tree>>,
    notify: Notify,
}

impl Icon {
    fn new(id: TrayId, options: TrayOptions, notify: Notify) -> Self {
        Self {
            id,
            tree: Arc::new(Mutex::new(Tree::new(&options.menu))),
            options: Arc::new(Mutex::new(options)),
            notify,
        }
    }

    /// A connection that serves the item and its menu.
    fn serve(&self, builder: zbus::Result<Builder<'_>>) -> zbus::Result<Connection> {
        let item = Item {
            tray: self.id,
            options: self.options.clone(),
            notify: self.notify.clone(),
        };
        let menu = Menu {
            tray: self.id,
            tree: self.tree.clone(),
            notify: self.notify.clone(),
        };
        builder?
            .serve_at(ITEM_PATH, item)?
            .serve_at(dbus_menu::PATH, menu)?
            .method_timeout(TIMEOUT)
            .build()
    }

    /// Show the item, which the bus knows as `service`, until it is removed.
    fn run(
        &self,
        connection: Connection,
        service: &str,
        sender: Sender<Work>,
        work: Receiver<Work>,
    ) {
        // Listen before registering, so that no change between the two is
        // lost.
        if listen(&connection, &sender).is_err() {
            (self.notify)(self.id, TrayEvent::Available(false));
            return;
        }
        // The listening threads have their own.
        drop(sender);
        let mut shown = register(&connection, service);
        (self.notify)(self.id, TrayEvent::Available(shown));
        for work in work {
            let now = match work {
                Work::Command(TrayCommand::Remove) => break,
                Work::Command(command) => {
                    self.change(&connection, command);
                    shown
                }
                Work::Watcher(true) => register(&connection, service),
                Work::Watcher(false) => false,
                Work::Panels => has_panel(&connection),
            };
            if now != shown {
                shown = now;
                (self.notify)(self.id, TrayEvent::Available(shown));
            }
        }
        // The item leaves the bus, and the listening threads end.
        let _ = connection.close();
    }

    /// Take over a change and tell the panel to read it.
    fn change(&self, connection: &Connection, command: TrayCommand) {
        let (icon, tooltip, menu) = match &command {
            TrayCommand::Show(_) => (true, true, true),
            TrayCommand::SetIcon(_) => (true, false, false),
            TrayCommand::SetTooltip(_) => (false, true, false),
            TrayCommand::SetMenu(_) => (false, false, true),
            TrayCommand::Remove => return,
        };
        let mut options = self.options.lock().unwrap_or_else(PoisonError::into_inner);
        match command {
            TrayCommand::Show(new) => *options = new,
            command => {
                options.change(command);
            }
        }
        let title = icon && tooltip;
        let entries = menu.then(|| options.menu.clone());
        drop(options);
        // A signal that cannot be sent means that the connection is gone.
        let tell = |name: &str| {
            let _ = connection.emit_signal(None::<&str>, ITEM_PATH, ITEM, name, &());
        };
        if title {
            tell("NewTitle");
        }
        if icon {
            tell("NewIcon");
        }
        if tooltip {
            tell("NewToolTip");
        }
        if let Some(entries) = entries {
            let mut tree = self.tree.lock().unwrap_or_else(PoisonError::into_inner);
            tree.replace(&entries);
            let body = (tree.revision(), 0i32);
            drop(tree);
            let _ = connection.emit_signal(
                None::<&str>,
                dbus_menu::PATH,
                dbus_menu::INTERFACE,
                "LayoutUpdated",
                &body,
            );
        }
    }
}

/// Tell the watcher about the item. True if there is a panel to show it.
fn register(connection: &Connection, service: &str) -> bool {
    let call = connection.call_method(
        Some(WATCHER),
        WATCHER_PATH,
        Some(WATCHER),
        "RegisterStatusNotifierItem",
        &(service,),
    );
    call.is_ok() && has_panel(connection)
}

/// Whether the watcher has a panel that shows items.
fn has_panel(connection: &Connection) -> bool {
    let answer = connection.call_method(
        Some(WATCHER),
        WATCHER_PATH,
        Some("org.freedesktop.DBus.Properties"),
        "Get",
        &(WATCHER, "IsStatusNotifierHostRegistered"),
    );
    // A watcher that does not say has taken the item all the same.
    answer
        .and_then(|reply| reply.body().deserialize::<OwnedValue>())
        .ok()
        .and_then(|value| bool::try_from(value).ok())
        .unwrap_or(true)
}

/// Report each new watcher and each change of its panels, from two threads
/// that end with the connection.
fn listen(connection: &Connection, sender: &Sender<Work>) -> zbus::Result<()> {
    let rule = || zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal);
    let owner = rule()
        .path("/org/freedesktop/DBus")?
        .interface(BUS)?
        .member("NameOwnerChanged")?
        .add_arg(WATCHER)?
        .build();
    let panels = rule().path(WATCHER_PATH)?.interface(WATCHER)?.build();
    forward(connection, owner, sender.clone(), |message| {
        let body = message.body();
        let (name, _, new) = body.deserialize::<(&str, &str, &str)>().ok()?;
        (name == WATCHER).then_some(Work::Watcher(!new.is_empty()))
    })?;
    forward(
        connection,
        panels,
        sender.clone(),
        |message| match message.header().member()?.as_str() {
            "StatusNotifierHostRegistered" | "StatusNotifierHostUnregistered" => Some(Work::Panels),
            _ => None,
        },
    )
}

fn forward(
    connection: &Connection,
    rule: zbus::MatchRule<'static>,
    sender: Sender<Work>,
    work: impl Fn(&zbus::Message) -> Option<Work> + Send + 'static,
) -> zbus::Result<()> {
    let messages = MessageIterator::for_match_rule(rule, connection, Some(16))?;
    std::thread::Builder::new()
        .name("div-tray-watch".into())
        .spawn(move || {
            for message in messages.map_while(Result::ok) {
                if let Some(work) = work(&message) {
                    if sender.send(work).is_err() {
                        return;
                    }
                }
            }
            // The bus is gone, and no panel can show the item. Nobody
            // listens any more if the icon was removed.
            let _ = sender.send(Work::Watcher(false));
        })
        .map(drop)
        .map_err(|error| zbus::Error::Failure(error.to_string()))
}

#[cfg(test)]
#[path = "linux_tests.rs"]
mod tests;
