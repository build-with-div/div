//! A status notifier item against a stand-in panel, over a peer-to-peer
//! connection or a session bus that the test starts for itself. Nothing
//! reaches the user's session bus or panel.

use super::*;
use crate::MenuEntry;
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Instant;
use zbus::zvariant::{DynamicType, Value};

type Properties = HashMap<String, OwnedValue>;
/// A node of the menu: its number, properties and children.
type Layout = (i32, Properties, Vec<OwnedValue>);

/// The desktop's watcher, with a panel or without.
struct Watcher {
    panel: Arc<Mutex<bool>>,
    registered: mpsc::Sender<String>,
}

#[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
impl Watcher {
    fn register_status_notifier_item(&self, service: String) {
        let _ = self.registered.send(service);
    }

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        *self.panel.lock().unwrap()
    }
}

struct Desktop {
    /// The panel's end of the connection.
    peer: Connection,
    panel: Arc<Mutex<bool>>,
    registered: mpsc::Receiver<String>,
    work: Sender<Work>,
    told: mpsc::Receiver<(TrayId, TrayEvent)>,
    icon: std::thread::JoinHandle<()>,
}

const ONE: TrayId = TrayId(41);

impl Desktop {
    /// A desktop whose watcher has a panel if `panel` says so, and the app's
    /// icon.
    fn new(options: TrayOptions, panel: bool) -> Self {
        let (client, server) = UnixStream::pair().expect("a socket pair");
        let (sender, registered) = mpsc::channel();
        let panel = Arc::new(Mutex::new(panel));
        let watcher = Watcher {
            panel: panel.clone(),
            registered: sender,
        };
        let peer = std::thread::spawn(move || {
            Builder::unix_stream(server)
                .server(zbus::Guid::generate())
                .and_then(|builder| builder.p2p().serve_at(WATCHER_PATH, watcher))
                .and_then(|builder| builder.build())
                .expect("the panel's connection")
        });
        let (teller, told) = mpsc::channel();
        let teller = Mutex::new(teller);
        let notify: Notify = Arc::new(move |id, event| {
            let _ = teller.lock().unwrap().send((id, event));
        });
        let (work, receiver) = channel();
        let own = work.clone();
        let icon = std::thread::spawn(move || {
            let icon = Icon::new(ONE, options, notify);
            let connection = icon
                .serve(Ok(Builder::unix_stream(client).p2p()))
                .expect("the item's connection");
            icon.run(connection, "org.example.Item", own, receiver);
        });
        Self {
            peer: peer.join().expect("the panel's thread"),
            panel,
            registered,
            work,
            told,
            icon,
        }
    }

    fn told(&self) -> TrayEvent {
        let (id, event) = self
            .told
            .recv_timeout(Duration::from_secs(10))
            .expect("the app is told something");
        assert_eq!(id, ONE);
        event
    }

    fn registered(&self) -> String {
        self.registered
            .recv_timeout(Duration::from_secs(10))
            .expect("the item registers")
    }

    fn command(&self, command: TrayCommand) {
        self.work.send(Work::Command(command)).expect("an icon");
    }

    fn call<B>(&self, path: &str, interface: &str, method: &str, body: &B) -> zbus::Message
    where
        B: zbus::export::serde::Serialize + DynamicType,
    {
        self.peer
            .call_method(None::<&str>, path, Some(interface), method, body)
            .unwrap_or_else(|error| panic!("{method}: {error}"))
    }

    fn property(&self, path: &str, interface: &str, name: &str) -> OwnedValue {
        self.call(
            path,
            "org.freedesktop.DBus.Properties",
            "Get",
            &(interface, name),
        )
        .body()
        .deserialize()
        .expect("a value")
    }

    /// The menu's revision and root, `depth` levels deep.
    fn layout(&self, depth: i32) -> (u32, Layout) {
        let all: &[&str] = &[];
        self.call(
            dbus_menu::PATH,
            dbus_menu::INTERFACE,
            "GetLayout",
            &(0i32, depth, all),
        )
        .body()
        .deserialize()
        .expect("a layout")
    }

    fn signals(&self, path: &'static str) -> MessageIterator {
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .path(path)
            .expect("a path")
            .build();
        MessageIterator::for_match_rule(rule, &self.peer, Some(16)).expect("the signals")
    }

    fn end(self) {
        self.command(TrayCommand::Remove);
        self.icon.join().expect("the icon's thread ends");
    }
}

fn next_signal(signals: &mut MessageIterator) -> String {
    let message = signals.next().expect("a signal").expect("a signal");
    let header = message.header();
    header.member().expect("a name").to_string()
}

fn icon(side: u32, pixel: [u8; 4]) -> WindowIcon {
    WindowIcon::new(vec![(side, pixel.repeat((side * side) as usize))]).expect("an icon")
}

fn item(id: u32, label: &str) -> MenuEntry {
    MenuEntry::Item {
        id,
        label: label.into(),
        accelerator: None,
        enabled: true,
        checked: None,
    }
}

fn options(menu: Vec<MenuEntry>) -> TrayOptions {
    TrayOptions {
        icon: icon(2, [1, 2, 3, 4]),
        tooltip: "Ready".into(),
        title: "Notes".into(),
        menu,
        menu_on_click: false,
    }
}

/// A child of a node, out of its variant.
fn child(value: &OwnedValue) -> (i32, HashMap<String, Value<'_>>) {
    let Value::Structure(node) = &**value else {
        panic!("a node is a structure");
    };
    let [Value::I32(id), Value::Dict(properties), Value::Array(_)] = node.fields() else {
        panic!("a node is a number, properties and children");
    };
    let properties = properties
        .iter()
        .map(|(name, value)| {
            let Value::Str(name) = name else {
                panic!("a name is a string");
            };
            let Value::Value(value) = value else {
                panic!("a property is in a variant");
            };
            let value = value.try_clone().expect("no file descriptor");
            (name.to_string(), value)
        })
        .collect();
    (*id, properties)
}

#[test]
fn the_panel_reads_the_item_and_its_clicks_reach_the_app() {
    let desktop = Desktop::new(options(vec![item(7, "Open")]), true);
    assert_eq!(desktop.registered(), "org.example.Item");
    assert_eq!(desktop.told(), TrayEvent::Available(true));

    let get = |name: &str| desktop.property(ITEM_PATH, ITEM, name);
    assert_eq!(String::try_from(get("Title")).unwrap(), "Notes");
    assert_eq!(String::try_from(get("Status")).unwrap(), "Active");
    assert!(!bool::try_from(get("ItemIsMenu")).unwrap());
    let menu = OwnedObjectPath::try_from(get("Menu")).unwrap();
    assert_eq!(menu.as_str(), dbus_menu::PATH);
    let pictures = Vec::<Pixmap>::try_from(get("IconPixmap")).unwrap();
    assert_eq!(pictures, [(2, 2, [4, 1, 2, 3].repeat(4))], "alpha first");
    let tooltip = <(String, Vec<Pixmap>, String, String)>::try_from(get("ToolTip")).unwrap();
    assert_eq!(tooltip.2, "Ready");

    let at = (10i32, 20i32);
    for (method, event) in [
        ("Activate", TrayEvent::Click),
        ("SecondaryActivate", TrayEvent::MiddleClick),
        ("ContextMenu", TrayEvent::SecondaryClick),
    ] {
        desktop.call(ITEM_PATH, ITEM, method, &at);
        assert_eq!(desktop.told(), event);
    }
    desktop.end();
}

#[test]
fn an_item_without_a_menu_answers_for_all_its_properties() {
    let desktop = Desktop::new(options(Vec::new()), true);
    assert_eq!(desktop.told(), TrayEvent::Available(true));
    let read = || {
        let all = desktop.call(
            ITEM_PATH,
            "org.freedesktop.DBus.Properties",
            "GetAll",
            &(ITEM,),
        );
        let all: Properties = all.body().deserialize().expect("the properties");
        let mut names: Vec<_> = all.into_keys().collect();
        names.sort();
        names
    };
    let mut names = [
        "Category",
        "IconName",
        "IconPixmap",
        "Id",
        "ItemIsMenu",
        "Status",
        "Title",
        "ToolTip",
        "WindowId",
    ]
    .to_vec();
    assert_eq!(read(), names);
    desktop.command(TrayCommand::Show(options(vec![item(0, "Open")])));
    desktop.command(TrayCommand::SetTooltip("Later".into()));
    names.insert(5, "Menu");
    let give_up = Instant::now() + Duration::from_secs(10);
    while read() != names {
        assert!(Instant::now() < give_up, "the item names its new menu");
        std::thread::sleep(Duration::from_millis(5));
    }
    desktop.end();
}

#[test]
fn a_change_at_run_time_is_announced() {
    let desktop = Desktop::new(options(Vec::new()), true);
    assert_eq!(desktop.told(), TrayEvent::Available(true));
    let get = |name: &'static str| {
        desktop.peer.call_method(
            None::<&str>,
            ITEM_PATH,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(ITEM, name),
        )
    };
    assert!(get("Menu").is_err(), "an item without a menu names none");

    let mut signals = desktop.signals(ITEM_PATH);
    desktop.command(TrayCommand::SetIcon(icon(1, [9, 8, 7, 255])));
    assert_eq!(next_signal(&mut signals), "NewIcon");
    let pictures = desktop.property(ITEM_PATH, ITEM, "IconPixmap");
    assert_eq!(
        Vec::<Pixmap>::try_from(pictures).unwrap(),
        [(1, 1, vec![255, 9, 8, 7])]
    );
    desktop.command(TrayCommand::SetTooltip("3 unread".into()));
    assert_eq!(next_signal(&mut signals), "NewToolTip");

    let mut signals = desktop.signals(dbus_menu::PATH);
    desktop.command(TrayCommand::SetMenu(vec![item(0, "Open")]));
    assert_eq!(next_signal(&mut signals), "LayoutUpdated");
    assert!(get("Menu").is_ok());
    let (revision, (_, _, children)) = desktop.layout(-1);
    assert_eq!((revision, children.len()), (2, 1));
    desktop.end();
}

#[test]
fn the_panel_draws_the_menu_and_a_choice_reaches_the_app() {
    let desktop = Desktop::new(
        options(vec![
            item(0, "&Open"),
            MenuEntry::Separator,
            MenuEntry::Item {
                id: 1,
                label: "Mute".into(),
                accelerator: None,
                enabled: true,
                checked: Some(true),
            },
            MenuEntry::Submenu {
                label: "More".into(),
                enabled: true,
                entries: vec![item(2, "Inside")],
            },
            MenuEntry::Item {
                id: 3,
                label: "Later".into(),
                accelerator: None,
                enabled: false,
                checked: None,
            },
        ]),
        true,
    );
    assert_eq!(desktop.told(), TrayEvent::Available(true));

    let (revision, (root, properties, children)) = desktop.layout(-1);
    assert_eq!((revision, root), (1, 0));
    assert_eq!(*properties["children-display"], Value::from("submenu"));
    let nodes: Vec<_> = children.iter().map(child).collect();
    let expected = [
        (
            1,
            vec![
                ("label", Value::from("_Open")),
                ("enabled", Value::from(true)),
            ],
        ),
        (2, vec![("type", Value::from("separator"))]),
        (
            3,
            vec![
                ("label", Value::from("Mute")),
                ("enabled", Value::from(true)),
                ("toggle-type", Value::from("checkmark")),
                ("toggle-state", Value::from(1i32)),
            ],
        ),
        (
            4,
            vec![
                ("label", Value::from("More")),
                ("enabled", Value::from(true)),
                ("children-display", Value::from("submenu")),
            ],
        ),
        (
            6,
            vec![
                ("label", Value::from("Later")),
                ("enabled", Value::from(false)),
            ],
        ),
    ];
    for ((id, properties), (wanted_id, wanted)) in nodes.iter().zip(expected) {
        let wanted: HashMap<String, Value<'_>> = wanted
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value))
            .collect();
        assert_eq!((id, properties), (&wanted_id, &wanted));
    }
    assert_eq!(nodes.len(), 5);
    assert!(desktop.layout(0).1 .2.is_empty(), "the root alone");

    let choose = |id: i32, event: &str| {
        let body = (id, event, Value::from(0i32), 0u32);
        desktop.peer.call_method(
            None::<&str>,
            dbus_menu::PATH,
            Some(dbus_menu::INTERFACE),
            "Event",
            &body,
        )
    };
    choose(5, "hovered").expect("a known item");
    choose(6, "clicked").expect("a known item");
    choose(5, "clicked").expect("a known item");
    // Neither the pointer over an item nor a disabled one is a choice.
    assert_eq!(desktop.told(), TrayEvent::MenuItem(2));
    assert!(choose(99, "clicked").is_err());

    let group = [(1i32, "clicked", Value::from(0i32), 0u32)];
    let unknown: Vec<i32> = desktop
        .call(
            dbus_menu::PATH,
            dbus_menu::INTERFACE,
            "EventGroup",
            &(&group[..],),
        )
        .body()
        .deserialize()
        .expect("the unknown ids");
    assert!(unknown.is_empty());
    assert_eq!(desktop.told(), TrayEvent::MenuItem(0));
    desktop.end();
}

#[test]
fn an_item_that_is_a_menu_reports_no_click() {
    let mut options = options(vec![item(0, "Open")]);
    options.menu_on_click = true;
    let desktop = Desktop::new(options, true);
    assert_eq!(desktop.told(), TrayEvent::Available(true));
    let is_menu = desktop.property(ITEM_PATH, ITEM, "ItemIsMenu");
    assert!(bool::try_from(is_menu).unwrap());
    let at = (0i32, 0i32);
    desktop.call(ITEM_PATH, ITEM, "Activate", &at);
    desktop.call(ITEM_PATH, ITEM, "SecondaryActivate", &at);
    assert_eq!(desktop.told(), TrayEvent::MiddleClick);
    desktop.end();
}

#[test]
fn the_item_registers_again_when_the_panel_restarts() {
    let desktop = Desktop::new(options(Vec::new()), true);
    assert_eq!(desktop.registered(), "org.example.Item");
    assert_eq!(desktop.told(), TrayEvent::Available(true));
    let owner = |old: &str, new: &str| {
        desktop
            .peer
            .emit_signal(
                None::<&str>,
                "/org/freedesktop/DBus",
                BUS,
                "NameOwnerChanged",
                &(WATCHER, old, new),
            )
            .expect("the bus reports it");
    };
    owner(":1.5", "");
    assert_eq!(desktop.told(), TrayEvent::Available(false));
    owner("", ":1.9");
    assert_eq!(desktop.registered(), "org.example.Item");
    assert_eq!(desktop.told(), TrayEvent::Available(true));
    desktop.end();
}

#[test]
fn a_panel_can_come_to_the_watcher_later() {
    let desktop = Desktop::new(options(Vec::new()), false);
    assert_eq!(desktop.told(), TrayEvent::Available(false));
    let report = |there: bool, name: &str| {
        *desktop.panel.lock().unwrap() = there;
        desktop
            .peer
            .emit_signal(None::<&str>, WATCHER_PATH, WATCHER, name, &())
            .expect("the watcher reports it");
    };
    report(true, "StatusNotifierHostRegistered");
    assert_eq!(desktop.told(), TrayEvent::Available(true));
    report(false, "StatusNotifierHostUnregistered");
    assert_eq!(desktop.told(), TrayEvent::Available(false));
    desktop.end();
}

#[test]
fn the_app_hears_that_the_bus_has_ended() {
    let desktop = Desktop::new(options(Vec::new()), true);
    assert_eq!(desktop.told(), TrayEvent::Available(true));
    desktop.peer.clone().close().expect("the bus ends");
    assert_eq!(desktop.told(), TrayEvent::Available(false));
    desktop.end();
}

#[test]
fn a_null_character_never_reaches_the_bus() {
    let mut options = options(vec![item(0, "O\0pen")]);
    options.title = "No\0tes".into();
    options.tooltip = "Re\0ady".into();
    let desktop = Desktop::new(options, true);
    assert_eq!(desktop.told(), TrayEvent::Available(true));
    let get = |name: &str| desktop.property(ITEM_PATH, ITEM, name);
    for name in ["Id", "Title"] {
        assert_eq!(String::try_from(get(name)).unwrap(), "Notes");
    }
    let tooltip = <(String, Vec<Pixmap>, String, String)>::try_from(get("ToolTip")).unwrap();
    assert_eq!(tooltip.2, "Ready");
    let (_, (_, _, children)) = desktop.layout(-1);
    assert_eq!(child(&children[0]).1["label"], Value::from("Open"));
    desktop.end();
}

#[test]
fn without_a_session_bus_the_app_hears_that_there_is_no_icon() {
    let (teller, told) = mpsc::channel();
    let teller = Mutex::new(teller);
    let notify: Notify = Arc::new(move |id, event| {
        let _ = teller.lock().unwrap().send((id, event));
    });
    let missing = Builder::address("unix:path=/nonexistent/div-platform-test/bus");
    let (sender, work) = channel();
    on_bus(missing, ONE, options(Vec::new()), sender, work, notify);
    let told: Vec<_> = told.try_iter().collect();
    assert_eq!(told, [(ONE, TrayEvent::Available(false))]);
}

/// A session bus of the test's own.
struct Bus {
    daemon: Child,
    address: String,
}

impl Bus {
    /// `None` on a machine without `dbus-daemon`, unless
    /// `DIV_REQUIRE_SESSION_BUS` is set.
    fn start() -> Option<Self> {
        let started = Command::new("dbus-daemon")
            .arg(concat!(
                "--config-file=",
                env!("CARGO_MANIFEST_DIR"),
                "/src/tray/test_bus.conf"
            ))
            .args(["--nofork", "--print-address"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn();
        let mut daemon = match started {
            Ok(daemon) => daemon,
            Err(error) => {
                assert!(
                    std::env::var_os("DIV_REQUIRE_SESSION_BUS").is_none(),
                    "dbus-daemon: {error}"
                );
                eprintln!("skipped: dbus-daemon does not start: {error}");
                return None;
            }
        };
        let mut address = String::new();
        BufReader::new(daemon.stdout.take().expect("its output"))
            .read_line(&mut address)
            .expect("the address");
        let address = address.trim().to_owned();
        assert!(!address.is_empty(), "the bus says where it is");
        Some(Self { daemon, address })
    }

    /// A panel that is its own watcher, as another process of the session.
    fn panel(&self) -> (Connection, mpsc::Receiver<String>) {
        let (sender, registered) = mpsc::channel();
        let watcher = Watcher {
            panel: Arc::new(Mutex::new(true)),
            registered: sender,
        };
        let connection = Builder::address(self.address.as_str())
            .and_then(|builder| builder.serve_at(WATCHER_PATH, watcher))
            .and_then(|builder| builder.name(WATCHER))
            .and_then(|builder| builder.build())
            .expect("the watcher is on the bus");
        (connection, registered)
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
        // A killed daemon leaves its socket behind.
        let socket = self.address.strip_prefix("unix:path=");
        if let Some(path) = socket.and_then(|rest| rest.split(',').next()) {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[test]
fn over_a_session_bus_the_icon_follows_the_panels_that_come_and_go() {
    let Some(bus) = Bus::start() else {
        return;
    };
    let (teller, told) = mpsc::channel();
    let teller = Mutex::new(teller);
    let notify: Notify = Arc::new(move |id, event| {
        let _ = teller.lock().unwrap().send((id, event));
    });
    let wait = Duration::from_secs(10);
    let next = || told.recv_timeout(wait).expect("the app is told something");
    let (work, receiver) = channel();
    let own = work.clone();
    let address = bus.address.clone();
    let icon = std::thread::spawn(move || {
        let builder = Builder::address(address.as_str());
        let options = options(vec![item(7, "Open")]);
        on_bus(builder, ONE, options, own, receiver, notify);
    });
    assert_eq!(next(), (ONE, TrayEvent::Available(false)), "no panel yet");

    let (panel, registered) = bus.panel();
    let service = registered.recv_timeout(wait).expect("the item registers");
    assert_eq!(service, format!("{ITEM}-{}-41", std::process::id()));
    assert_eq!(next(), (ONE, TrayEvent::Available(true)));
    let call = |path: &str, interface: &str, method: &str, id: i32| {
        let name = Some(service.as_str());
        let sent = match method {
            "Event" => {
                let body = (id, "clicked", Value::from(0i32), 0u32);
                panel.call_method(name, path, Some(interface), method, &body)
            }
            _ => panel.call_method(name, path, Some(interface), method, &(0i32, 0i32)),
        };
        sent.unwrap_or_else(|error| panic!("{method}: {error}"));
    };
    call(ITEM_PATH, ITEM, "Activate", 0);
    assert_eq!(next(), (ONE, TrayEvent::Click));
    call(dbus_menu::PATH, dbus_menu::INTERFACE, "Event", 1);
    assert_eq!(next(), (ONE, TrayEvent::MenuItem(7)));

    // The panel ends and starts again.
    panel.close().expect("the panel leaves the bus");
    assert_eq!(next(), (ONE, TrayEvent::Available(false)));
    let (panel, registered) = bus.panel();
    assert_eq!(registered.recv_timeout(wait).as_ref(), Ok(&service));
    assert_eq!(next(), (ONE, TrayEvent::Available(true)));

    // A panel hears of the item's end from the bus.
    work.send(Work::Command(TrayCommand::Remove))
        .expect("the icon's thread");
    icon.join().expect("the icon's thread ends");
    let give_up = Instant::now() + wait;
    loop {
        let has = panel
            .call_method(
                Some(BUS),
                "/org/freedesktop/DBus",
                Some(BUS),
                "NameHasOwner",
                &(service.as_str(),),
            )
            .expect("the bus answers");
        if !has.body().deserialize::<bool>().expect("an answer") {
            break;
        }
        assert!(Instant::now() < give_up, "the item leaves the bus");
        std::thread::sleep(Duration::from_millis(5));
    }
}
