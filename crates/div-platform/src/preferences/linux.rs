//! Linux: the appearance settings of the XDG desktop portal.
//!
//! The portal's settings interface answers a namespace and key with the
//! setting's value: through `ReadOne` from version 2 on, and through `Read`
//! in version 1, which wraps the value in one more variant. It announces each
//! change with `SettingChanged`, which carries the namespace, the key and the
//! new value.
//!
//! Two keys of the appearance namespace set [`SystemPreferences`]:
//! `color-scheme`, whose value 1 prefers a dark scheme, and `reduced-motion`,
//! whose value 1 asks for less motion. Any other value, a value of another
//! type, a missing key or an error leaves that field at its default.
//!
//! Calls go straight to the connection, without a generated proxy, so the
//! same code serves a session bus and the peer-to-peer connections the tests
//! use.

use super::SystemPreferences;
use std::time::Duration;
use zbus::blocking::connection::Builder;
use zbus::blocking::{Connection, MessageIterator};
use zbus::zvariant::{OwnedValue, Value};

const DESTINATION: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const INTERFACE: &str = "org.freedesktop.portal.Settings";
const CHANGED: &str = "SettingChanged";
const APPEARANCE: &str = "org.freedesktop.appearance";
/// The error a version 1 portal gives for `ReadOne`.
const UNKNOWN_METHOD: &str = "org.freedesktop.DBus.Error.UnknownMethod";

/// How long [`read`] waits for each answer. Div's own choice: an app reads
/// its preferences while it starts, so a portal that does not answer must
/// not hold it up. A portal that answers later, for example while it is
/// still starting, reaches the app through [`watch`].
pub(crate) const READ_TIMEOUT: Duration = Duration::from_millis(500);

/// How long the watcher waits for each answer.
const WATCH_TIMEOUT: Duration = Duration::from_secs(25);

/// A setting that sets one field of [`SystemPreferences`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Key {
    ColorScheme,
    ReducedMotion,
    Contrast,
}

impl Key {
    const ALL: [Key; 3] = [Key::ColorScheme, Key::ReducedMotion, Key::Contrast];

    fn name(self) -> &'static str {
        match self {
            Key::ColorScheme => "color-scheme",
            Key::ReducedMotion => "reduced-motion",
            Key::Contrast => "contrast",
        }
    }

    fn from_name(name: &str) -> Option<Key> {
        Key::ALL.into_iter().find(|key| key.name() == name)
    }
}

/// Set the field that `key` controls from the setting's value: true only
/// for the value 1, which asks for a dark scheme, for less motion or for more
/// contrast.
fn apply(preferences: &mut SystemPreferences, key: Key, value: Option<&Value<'_>>) {
    let asks = value.and_then(number) == Some(1);
    match key {
        Key::ColorScheme => preferences.dark = asks,
        Key::ReducedMotion => preferences.reduced_motion = asks,
        Key::Contrast => preferences.more_contrast = asks,
    }
}

/// The setting's number, inside any number of variants.
fn number(value: &Value<'_>) -> Option<u32> {
    match value {
        Value::U32(number) => Some(*number),
        Value::Value(inner) => number(inner),
        _ => None,
    }
}

/// What the portal said about one setting.
enum Answer {
    Value(OwnedValue),
    /// An error: no such setting, or no portal.
    Missing,
    /// No answer in time, or the connection failed: ask nothing more.
    Silent,
}

/// The portal's settings on one connection.
struct Settings<'c> {
    connection: &'c Connection,
    /// The portal is version 1, which has `Read` but not `ReadOne`.
    version_one: bool,
}

impl Settings<'_> {
    fn new(connection: &Connection) -> Settings<'_> {
        Settings {
            connection,
            version_one: false,
        }
    }

    fn read(&mut self, key: Key) -> Answer {
        if !self.version_one {
            match self.call("ReadOne", key) {
                Err(zbus::Error::MethodError(name, _, _)) if name.as_str() == UNKNOWN_METHOD => {
                    self.version_one = true;
                }
                result => return answer(result),
            }
        }
        answer(self.call("Read", key))
    }

    /// One method call made directly on the connection, with the names as
    /// plain strings: no proxy type, so nothing caches properties or needs
    /// a bus, and the version 1 fallback is a second name, not a second type.
    fn call(&self, method: &str, key: Key) -> zbus::Result<OwnedValue> {
        let reply = self.connection.call_method(
            Some(DESTINATION),
            PATH,
            Some(INTERFACE),
            method,
            &(APPEARANCE, key.name()),
        )?;
        reply.body().deserialize::<OwnedValue>()
    }
}

fn answer(result: zbus::Result<OwnedValue>) -> Answer {
    match result {
        Ok(value) => Answer::Value(value),
        Err(zbus::Error::InputOutput(_)) => Answer::Silent,
        Err(_) => Answer::Missing,
    }
}

/// Read both settings. After a call that gets no answer, the rest keep
/// their defaults rather than wait again.
fn read_settings(connection: &Connection) -> SystemPreferences {
    let mut settings = Settings::new(connection);
    let mut preferences = SystemPreferences::default();
    for key in Key::ALL {
        match settings.read(key) {
            Answer::Value(value) => apply(&mut preferences, key, Some(&value)),
            Answer::Missing => {}
            Answer::Silent => break,
        }
    }
    preferences
}

fn connect(builder: zbus::Result<Builder<'_>>, timeout: Duration) -> Option<Connection> {
    builder.ok()?.method_timeout(timeout).build().ok()
}

/// Read the settings on the bus that `builder` connects to; the defaults
/// when it cannot connect.
fn read_at(builder: zbus::Result<Builder<'_>>) -> SystemPreferences {
    connect(builder, READ_TIMEOUT).map_or_else(SystemPreferences::default, |connection| {
        read_settings(&connection)
    })
}

/// The preferences now, from the session bus's portal.
pub(crate) fn read() -> SystemPreferences {
    read_at(Builder::session())
}

/// Report the preferences, then each change to them, from a thread of its
/// own. The first report is the preferences when the watcher starts, so it
/// covers any change since the app called [`read`]. The thread ends when
/// `notify` returns false (checked at each report), or when the session bus
/// or the portal is missing or closes.
pub(crate) fn watch(notify: impl Fn(SystemPreferences) -> bool + Send + 'static) {
    // Without a thread there is nothing to report, and the app keeps the
    // preferences it read.
    let _ = std::thread::Builder::new()
        .name("div-preferences".into())
        .spawn(move || {
            if let Some(connection) = connect(Builder::session(), WATCH_TIMEOUT) {
                watch_on(&connection, notify);
            }
        });
}

/// The appearance namespace's change signals on `connection`.
///
/// A match rule rather than a zbus proxy's signal stream: for a well-known
/// destination such as the portal's, that stream first asks the bus which
/// connection owns the name, and a peer-to-peer connection has no bus to
/// ask. The rule names no sender for the same reason; on a bus, only the
/// portal emits this interface's signal at this path.
fn changes(connection: &Connection) -> zbus::Result<MessageIterator> {
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .path(PATH)?
        .interface(INTERFACE)?
        .member(CHANGED)?
        .add_arg(APPEARANCE)?
        .build();
    MessageIterator::for_match_rule(rule, connection, Some(64))
}

fn watch_on(connection: &Connection, notify: impl Fn(SystemPreferences) -> bool) {
    // Listen before reading, so that no change between the two is lost.
    let Ok(changes) = changes(connection) else {
        return;
    };
    let mut preferences = read_settings(connection);
    if !notify(preferences) {
        return;
    }
    for message in changes {
        let Ok(message) = message else {
            return;
        };
        let body = message.body();
        let Ok((namespace, key, value)) = body.deserialize::<(String, String, OwnedValue)>() else {
            continue;
        };
        let Some(key) = Key::from_name(&key).filter(|_| namespace == APPEARANCE) else {
            continue;
        };
        let before = preferences;
        apply(&mut preferences, key, Some(&value));
        if preferences != before && !notify(preferences) {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::os::unix::net::UnixStream;
    use std::sync::{mpsc, Arc, Mutex};
    use std::time::Instant;
    use zbus::fdo;

    /// The appearance namespace's settings, by key.
    type Values = Arc<Mutex<HashMap<String, OwnedValue>>>;

    fn owned(value: impl Into<Value<'static>>) -> OwnedValue {
        OwnedValue::try_from(value.into()).expect("a value without file descriptors")
    }

    fn values(entries: &[(&str, OwnedValue)]) -> Values {
        let entries = entries.iter().map(|(key, value)| {
            let value = value.try_clone().expect("a value without file descriptors");
            (key.to_string(), value)
        });
        Arc::new(Mutex::new(entries.collect()))
    }

    fn lookup(values: &Values, namespace: &str, key: &str) -> fdo::Result<OwnedValue> {
        let values = values.lock().unwrap();
        match values.get(key) {
            Some(value) if namespace == APPEARANCE => value
                .try_clone()
                .map_err(|error| fdo::Error::Failed(error.to_string())),
            _ => Err(fdo::Error::Failed(format!("no setting {namespace} {key}"))),
        }
    }

    /// `Read`'s answer: the value inside one more variant.
    fn wrapped(value: fdo::Result<OwnedValue>) -> fdo::Result<OwnedValue> {
        value.map(|value| owned(Value::Value(Box::new(Value::from(value)))))
    }

    /// A portal of version 2 or later.
    struct Portal {
        values: Values,
    }

    #[zbus::interface(name = "org.freedesktop.portal.Settings")]
    impl Portal {
        fn read_one(&self, namespace: &str, key: &str) -> fdo::Result<OwnedValue> {
            lookup(&self.values, namespace, key)
        }

        fn read(&self, namespace: &str, key: &str) -> fdo::Result<OwnedValue> {
            wrapped(lookup(&self.values, namespace, key))
        }
    }

    /// A version 1 portal, which has only `Read`.
    struct PortalOne {
        values: Values,
    }

    #[zbus::interface(name = "org.freedesktop.portal.Settings")]
    impl PortalOne {
        fn read(&self, namespace: &str, key: &str) -> fdo::Result<OwnedValue> {
            wrapped(lookup(&self.values, namespace, key))
        }
    }

    /// A portal that takes each call and never answers.
    struct Silent;

    #[zbus::interface(name = "org.freedesktop.portal.Settings")]
    impl Silent {
        async fn read_one(&self, _namespace: &str, _key: &str) -> fdo::Result<OwnedValue> {
            std::future::pending().await
        }
    }

    /// Some other service: the peer answers, but there is no portal.
    struct Elsewhere;

    #[zbus::interface(name = "org.example.Elsewhere")]
    impl Elsewhere {
        fn ping(&self) {}
    }

    /// A client connection to a peer that serves `service` at `path`, and
    /// the peer's own connection.
    fn peer<I: zbus::object_server::Interface>(
        path: &'static str,
        service: I,
    ) -> (Connection, Connection) {
        let (client, server) = UnixStream::pair().expect("a socket pair");
        let guid = zbus::Guid::generate();
        let server = std::thread::spawn(move || {
            Builder::unix_stream(server)
                .server(guid)
                .and_then(|builder| builder.p2p().serve_at(path, service))
                .and_then(|builder| builder.build())
                .expect("the peer's connection")
        });
        let client = connect(Ok(Builder::unix_stream(client).p2p()), READ_TIMEOUT)
            .expect("the client's connection");
        (client, server.join().expect("the peer's thread"))
    }

    fn portal(entries: &[(&str, OwnedValue)]) -> (Connection, Connection, Values) {
        let values = values(entries);
        let (client, server) = peer(
            PATH,
            Portal {
                values: values.clone(),
            },
        );
        (client, server, values)
    }

    const DARK: SystemPreferences = SystemPreferences {
        dark: true,
        reduced_motion: false,
        more_contrast: false,
        reduced_transparency: false,
        contrast_theme: None,
        colors: None,
        scroll_bars: None,
    };
    const BOTH: SystemPreferences = SystemPreferences {
        dark: true,
        reduced_motion: true,
        more_contrast: false,
        reduced_transparency: false,
        contrast_theme: None,
        colors: None,
        scroll_bars: None,
    };

    #[test]
    fn without_a_session_bus_the_defaults_apply() {
        let started = Instant::now();
        let address = "unix:path=/nonexistent/div-platform-test/bus";
        assert_eq!(
            read_at(Builder::address(address)),
            SystemPreferences::default()
        );
        assert!(
            started.elapsed() < READ_TIMEOUT,
            "a missing bus fails at once"
        );
    }

    #[test]
    fn without_a_portal_the_defaults_apply() {
        let (client, _server) = peer("/org/example/elsewhere", Elsewhere);
        assert_eq!(read_settings(&client), SystemPreferences::default());
    }

    #[test]
    fn a_portal_that_does_not_answer_gives_the_defaults_in_time() {
        let (client, _server) = peer(PATH, Silent);
        let started = Instant::now();
        assert_eq!(read_settings(&client), SystemPreferences::default());
        let waited = started.elapsed();
        assert!(waited >= READ_TIMEOUT, "waited {waited:?} for an answer");
        // One timeout, not one per setting.
        assert!(waited < READ_TIMEOUT * 2, "waited {waited:?}");
    }

    #[test]
    fn a_version_1_portal_answers_through_read() {
        let values = values(&[
            ("color-scheme", owned(1u32)),
            ("reduced-motion", owned(1u32)),
        ]);
        let (client, _server) = peer(PATH, PortalOne { values });
        assert_eq!(read_settings(&client), BOTH);
    }

    #[test]
    fn a_missing_or_mistyped_setting_keeps_its_default() {
        // A string, where the portal sends a number, and no motion setting.
        let (client, _server, _) = portal(&[("color-scheme", owned("prefer-dark"))]);
        assert_eq!(read_settings(&client), SystemPreferences::default());

        // A signed number is the wrong type too; the other setting still
        // applies.
        let (client, _server, _) = portal(&[
            ("color-scheme", owned(1u32)),
            ("reduced-motion", owned(1i32)),
        ]);
        assert_eq!(read_settings(&client), DARK);
    }

    #[test]
    fn only_the_values_that_ask_for_them_set_the_preferences() {
        for number in 0..=3u32 {
            let value = Value::U32(number);
            let mut preferences = SystemPreferences::default();
            apply(&mut preferences, Key::ColorScheme, Some(&value));
            apply(&mut preferences, Key::ReducedMotion, Some(&value));
            apply(&mut preferences, Key::Contrast, Some(&value));
            let asks = number == 1;
            assert_eq!(
                preferences,
                SystemPreferences {
                    dark: asks,
                    reduced_motion: asks,
                    more_contrast: asks,
                    ..SystemPreferences::default()
                },
                "value {number}"
            );
        }

        // 2 prefers a light scheme and 0 has no motion preference.
        let (client, _server, _) = portal(&[
            ("color-scheme", owned(2u32)),
            ("reduced-motion", owned(0u32)),
        ]);
        assert_eq!(read_settings(&client), SystemPreferences::default());
        let (client, _server, _) = portal(&[
            ("color-scheme", owned(1u32)),
            ("reduced-motion", owned(1u32)),
        ]);
        assert_eq!(read_settings(&client), BOTH);
    }

    #[test]
    fn the_watcher_reports_the_start_and_each_change() {
        let (client, server, values) = portal(&[("color-scheme", owned(0u32))]);
        let change = |namespace: &str, key: &str, number: u32| {
            if namespace == APPEARANCE {
                values
                    .lock()
                    .unwrap()
                    .insert(key.to_string(), owned(number));
            }
            let body = (namespace, key, Value::from(number));
            server
                .emit_signal(None::<&str>, PATH, INTERFACE, CHANGED, &body)
                .expect("the signal is sent");
        };
        let (sender, reports) = mpsc::channel();
        let watcher = std::thread::spawn(move || {
            watch_on(&client, move |preferences| sender.send(preferences).is_ok());
        });
        let next = || {
            reports
                .recv_timeout(Duration::from_secs(10))
                .expect("a report")
        };

        assert_eq!(next(), SystemPreferences::default(), "the start");
        change(APPEARANCE, "color-scheme", 1);
        assert_eq!(next(), DARK);

        // Another namespace, and a value that changes nothing, are not
        // reported; the next change is.
        change("org.example.other", "reduced-motion", 1);
        change(APPEARANCE, "color-scheme", 1);
        change(APPEARANCE, "reduced-motion", 1);
        assert_eq!(next(), BOTH);
        assert!(reports.try_recv().is_err(), "one report per change");

        // Once nobody listens, the next change ends the watcher.
        drop(reports);
        change(APPEARANCE, "color-scheme", 0);
        watcher.join().expect("the watcher ends");
    }
}
