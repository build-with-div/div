//! The operating system's appearance preferences that media queries read:
//! `prefers-color-scheme` and `prefers-reduced-motion`.
//!
//! [`SystemPreferences::system`] reads them now, so an app can start with
//! them before any view exists. The desktop runtime reports later changes as
//! [`PlatformEvent::SystemPreferencesChanged`](crate::PlatformEvent::SystemPreferencesChanged).

/// The user's appearance preferences, as the operating system reports them.
///
/// Windows reports both: `dark` when apps use the dark theme ("Choose your
/// app mode" in Settings), and `reduced_motion` when "Animation effects" is
/// off. Linux reads the XDG desktop portal's appearance settings: `dark`
/// when `color-scheme` prefers dark, and `reduced_motion` when
/// `reduced-motion` asks to reduce. Where the portal, the session bus or a
/// setting is missing, and on other platforms, the defaults apply: a light
/// scheme with no motion preference.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct SystemPreferences {
    /// Apps should use a dark color scheme: `prefers-color-scheme: dark`.
    pub dark: bool,
    /// The user asked for less motion: `prefers-reduced-motion: reduce`.
    pub reduced_motion: bool,
}

impl SystemPreferences {
    /// The operating system's preferences now.
    pub fn system() -> Self {
        #[cfg(all(feature = "windows", target_os = "windows"))]
        {
            windows::read()
        }
        #[cfg(all(feature = "linux", target_os = "linux"))]
        {
            linux::read()
        }
        #[cfg(not(any(
            all(feature = "windows", target_os = "windows"),
            all(feature = "linux", target_os = "linux")
        )))]
        {
            Self::default()
        }
    }
}

#[cfg(all(feature = "windows", target_os = "windows"))]
pub(crate) mod windows {
    use super::SystemPreferences;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, WM_NCDESTROY, WM_SETTINGCHANGE,
    };

    pub(crate) fn read() -> SystemPreferences {
        SystemPreferences {
            dark: apps_use_light_theme() == Some(0),
            reduced_motion: client_area_animation() == Some(false),
        }
    }

    /// `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize`
    /// `AppsUseLightTheme`: 0 when apps use the dark theme. Missing on
    /// systems that predate the setting, which are light.
    fn apps_use_light_theme() -> Option<u32> {
        let wide = |text: &str| {
            text.encode_utf16()
                .chain(std::iter::once(0))
                .collect::<Vec<u16>>()
        };
        let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        let name = wide("AppsUseLightTheme");
        let mut value = 0u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        // SAFETY: the key and value names are NUL-terminated UTF-16 buffers
        // and the output buffer is a u32 whose size is passed in `size`.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                (&mut value as *mut u32).cast(),
                &mut size,
            )
        };
        (status == 0).then_some(value)
    }

    /// `SPI_GETCLIENTAREAANIMATION`: false when "Animation effects" is off.
    fn client_area_animation() -> Option<bool> {
        let mut enabled = 0i32;
        // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL to `enabled`.
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                (&mut enabled as *mut i32).cast(),
                0,
            )
        };
        (ok != 0).then_some(enabled != 0)
    }

    /// The subclass id of the settings hook, unique to this crate.
    const SUBCLASS_ID: usize = 0x6469_7670; // "divp"

    /// Call `notify` on the window's thread whenever Windows broadcasts
    /// `WM_SETTINGCHANGE` to it, which it does for theme and animation
    /// changes alike; winit does not forward the message. The hook removes
    /// itself, and drops `notify`, when the window is destroyed.
    pub(crate) fn watch_settings(hwnd: HWND, notify: Box<dyn Fn()>) -> bool {
        let data = Box::into_raw(Box::new(notify));
        // SAFETY: `hwnd` is a live window of this thread. The subclass owns
        // `data` until `settings_proc` frees it at WM_NCDESTROY.
        let installed =
            unsafe { SetWindowSubclass(hwnd, Some(settings_proc), SUBCLASS_ID, data as usize) };
        if installed == 0 {
            // SAFETY: the subclass was not installed, so `data` is still ours.
            drop(unsafe { Box::from_raw(data) });
        }
        installed != 0
    }

    unsafe extern "system" fn settings_proc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        data: usize,
    ) -> LRESULT {
        let notify = data as *mut Box<dyn Fn()>;
        match message {
            WM_SETTINGCHANGE => {
                // SAFETY: `data` is the live box `watch_settings` installed.
                unsafe { (*notify)() };
            }
            WM_NCDESTROY => {
                // SAFETY: the window's last message: remove the hook, then
                // free the box it owned.
                unsafe {
                    RemoveWindowSubclass(hwnd, Some(settings_proc), SUBCLASS_ID);
                    drop(Box::from_raw(notify));
                }
            }
            _ => {}
        }
        // SAFETY: forwards the message to the next procedure in the chain.
        unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
    }

    #[cfg(test)]
    mod tests {
        use std::cell::Cell;
        use std::rc::Rc;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, SendMessageW, HWND_MESSAGE, WM_SETTINGCHANGE,
        };

        #[test]
        fn the_system_is_read_without_failing() {
            // The values depend on this machine; reading must not panic and
            // must agree with itself.
            assert_eq!(super::read(), super::read());
        }

        #[test]
        fn the_settings_hook_notifies_and_is_freed_with_its_window() {
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            // SAFETY: a message-only window of the predefined STATIC class,
            // owned by this thread and destroyed below.
            let hwnd = unsafe {
                CreateWindowExW(
                    0,
                    class.as_ptr(),
                    std::ptr::null(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    HWND_MESSAGE,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                )
            };
            assert!(!hwnd.is_null());
            let count = Rc::new(Cell::new(0));
            let seen = count.clone();
            assert!(super::watch_settings(
                hwnd,
                Box::new(move || seen.set(seen.get() + 1))
            ));
            // SAFETY: `hwnd` is live and belongs to this thread.
            unsafe { SendMessageW(hwnd, WM_SETTINGCHANGE, 0, 0) };
            assert_eq!(count.get(), 1);
            assert_eq!(Rc::strong_count(&count), 2);
            // SAFETY: as above; WM_NCDESTROY removes the hook and frees it.
            assert_ne!(unsafe { DestroyWindow(hwnd) }, 0);
            assert_eq!(Rc::strong_count(&count), 1, "the hook's box was freed");
        }
    }
}

/// The XDG desktop portal's `org.freedesktop.portal.Settings`, namespace
/// `org.freedesktop.appearance`: `color-scheme` (`u`: 0 no preference,
/// 1 prefer dark, 2 prefer light) and `reduced-motion` (`u`: 0 no
/// preference, 1 reduce). An unknown value means no preference, as the
/// portal's specification says.
#[cfg(all(feature = "linux", target_os = "linux"))]
pub(crate) mod linux {
    use super::SystemPreferences;
    use std::sync::{Mutex, MutexGuard, PoisonError};
    use std::time::Duration;
    use zbus::blocking::connection::Builder;
    use zbus::blocking::Connection;
    use zbus::zvariant::{OwnedValue, Value};

    const DESTINATION: &str = "org.freedesktop.portal.Desktop";
    const PATH: &str = "/org/freedesktop/portal/desktop";
    const INTERFACE: &str = "org.freedesktop.portal.Settings";
    const NAMESPACE: &str = "org.freedesktop.appearance";
    const COLOR_SCHEME: &str = "color-scheme";
    const REDUCED_MOTION: &str = "reduced-motion";

    /// How long [`read`] waits for each answer. The portal is started on
    /// demand, zbus sets no limit of its own, and a stuck portal must not
    /// hold a window's first frame. The watcher sets no limit, and reports
    /// the settings once it has them.
    const READ_TIMEOUT: Duration = Duration::from_secs(1);

    /// What earlier reads and the watcher learned, for the reads after them.
    /// An app reads the preferences when it starts and as each window opens.
    #[derive(Default)]
    struct Known {
        /// The watcher's latest report, while it runs: what the windows
        /// already open were told, and so what a new one must start with.
        watched: Option<SystemPreferences>,
        /// A read timed out. Later reads do not wait for the portal again.
        unresponsive: bool,
    }

    static KNOWN: Mutex<Known> = Mutex::new(Known {
        watched: None,
        unresponsive: false,
    });

    fn lock(known: &Mutex<Known>) -> MutexGuard<'_, Known> {
        known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn read() -> SystemPreferences {
        read_with(Builder::session, &KNOWN)
    }

    /// The watcher's latest report, else the preferences over the bus
    /// `builder` connects to; the defaults when it cannot connect, or once a
    /// read has timed out.
    fn read_with<'a>(
        builder: impl FnOnce() -> zbus::Result<Builder<'a>>,
        known: &Mutex<Known>,
    ) -> SystemPreferences {
        {
            let known = lock(known);
            if let Some(preferences) = known.watched {
                return preferences;
            }
            if known.unresponsive {
                return SystemPreferences::default();
            }
        }
        let Ok(connection) =
            builder().and_then(|builder| builder.method_timeout(READ_TIMEOUT).build())
        else {
            return SystemPreferences::default();
        };
        let (preferences, timed_out) = read_settings(&connection);
        if timed_out {
            lock(known).unresponsive = true;
        }
        preferences
    }

    /// The preferences the portal on `connection` reports. A missing portal
    /// or setting, an error or an answer of another type leaves that
    /// preference at its default.
    fn read_from(connection: &Connection) -> SystemPreferences {
        read_settings(connection).0
    }

    /// [`read_from`], and whether a read timed out, which ends the reading.
    fn read_settings(connection: &Connection) -> (SystemPreferences, bool) {
        let mut preferences = SystemPreferences::default();
        for key in [COLOR_SCHEME, REDUCED_MOTION] {
            match read_setting(connection, key) {
                Ok(Some(value)) => {
                    apply(&mut preferences, key, &value);
                }
                Ok(None) => {}
                Err(TimedOut) => return (preferences, true),
            }
        }
        (preferences, false)
    }

    struct TimedOut;

    /// The setting's value: None when the portal or the setting is missing
    /// or the read failed.
    fn read_setting(connection: &Connection, key: &str) -> Result<Option<OwnedValue>, TimedOut> {
        let call = |method: &str| {
            connection.call_method(
                Some(DESTINATION),
                PATH,
                Some(INTERFACE),
                method,
                &(NAMESPACE, key),
            )
        };
        let reply = match call("ReadOne") {
            Ok(reply) => reply,
            // Version 1 of the interface has only `Read`, deprecated since,
            // which wraps the value in a second variant.
            Err(error) if unknown_method(&error) => match call("Read") {
                Ok(reply) => reply,
                Err(error) => return failed(error),
            },
            Err(error) => return failed(error),
        };
        Ok(reply.body().deserialize::<OwnedValue>().ok())
    }

    fn failed(error: zbus::Error) -> Result<Option<OwnedValue>, TimedOut> {
        match error {
            zbus::Error::InputOutput(error) if error.kind() == std::io::ErrorKind::TimedOut => {
                Err(TimedOut)
            }
            _ => Ok(None),
        }
    }

    fn unknown_method(error: &zbus::Error) -> bool {
        match error {
            zbus::Error::MethodError(name, ..) => {
                name.as_str() == "org.freedesktop.DBus.Error.UnknownMethod"
            }
            zbus::Error::FDO(error) => matches!(**error, zbus::fdo::Error::UnknownMethod(_)),
            _ => false,
        }
    }

    /// Set the preference `key` names from `value`. False for a key that is
    /// not one of the preferences.
    fn apply(preferences: &mut SystemPreferences, key: &str, value: &Value<'_>) -> bool {
        let set = number(value) == Some(1);
        match key {
            COLOR_SCHEME => preferences.dark = set,
            REDUCED_MOTION => preferences.reduced_motion = set,
            _ => return false,
        }
        true
    }

    /// The number in `value`, through any variant layers around it.
    fn number(value: &Value<'_>) -> Option<u32> {
        match value {
            Value::U32(number) => Some(*number),
            Value::Value(inner) => number(inner),
            _ => None,
        }
    }

    /// On a new thread, call `notify` with the preferences now, then again
    /// whenever the portal reports that one of them changed. The thread
    /// ends once `notify` returns false. Without a session bus, or when the
    /// thread cannot start, nothing is reported.
    pub(crate) fn watch(notify: impl Fn(SystemPreferences) -> bool + Send + 'static) {
        let _ = std::thread::Builder::new()
            .name("div-system-preferences".into())
            .spawn(move || {
                if let Ok(connection) = Connection::session() {
                    watch_on(&connection, &KNOWN, notify);
                }
            });
    }

    /// [`watch`] on `connection`, on the calling thread. `known` has each
    /// report before `notify` does, and none once the watcher ends.
    fn watch_on(
        connection: &Connection,
        known: &Mutex<Known>,
        notify: impl Fn(SystemPreferences) -> bool,
    ) {
        report_changes(connection, |preferences| {
            lock(known).watched = Some(preferences);
            notify(preferences)
        });
        lock(known).watched = None;
    }

    fn report_changes(connection: &Connection, notify: impl Fn(SystemPreferences) -> bool) {
        // The bus matches the sender, so only the portal's signals arrive.
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender(DESTINATION)
            .and_then(|rule| rule.path(PATH))
            .and_then(|rule| rule.interface(INTERFACE))
            .and_then(|rule| rule.member("SettingChanged"))
            .and_then(|rule| rule.arg(0, NAMESPACE))
            .map(|rule| rule.build());
        // Listen before reading, so a change between the two is not lost.
        let Ok(changes) = rule.and_then(|rule| {
            zbus::blocking::MessageIterator::for_match_rule(rule, connection, None)
        }) else {
            return;
        };
        let mut preferences = read_from(connection);
        if !notify(preferences) {
            return;
        }
        for message in changes {
            let Ok(message) = message else {
                continue;
            };
            let Ok((_, key, value)) = message.body().deserialize::<(String, String, OwnedValue)>()
            else {
                continue;
            };
            let before = preferences;
            if apply(&mut preferences, &key, &value)
                && preferences != before
                && !notify(preferences)
            {
                return;
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::collections::HashMap;
        use std::io::BufRead;
        use std::process::{Child, Command, Stdio};
        use std::sync::{mpsc, Arc};

        /// A private bus from `dbus-daemon`, with no services to activate, so
        /// a real portal can never answer.
        struct Bus {
            daemon: Child,
            address: String,
            config: std::path::PathBuf,
        }

        impl Bus {
            /// None, and a skip message, when `dbus-daemon` is not installed,
            /// unless `DIV_REQUIRE_SESSION_BUS` is set.
            fn start(test: &str) -> Option<Bus> {
                let config = std::env::temp_dir().join(format!(
                    "div-preferences-{}-{test}.conf",
                    std::process::id()
                ));
                std::fs::write(
                    &config,
                    r#"<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <listen>unix:tmpdir=/tmp</listen>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
"#,
                )
                .unwrap();
                let spawned = Command::new("dbus-daemon")
                    .arg(format!("--config-file={}", config.display()))
                    .args(["--nofork", "--print-address=1"])
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn();
                let mut daemon = match spawned {
                    Ok(daemon) => daemon,
                    Err(error) => {
                        let _ = std::fs::remove_file(&config);
                        assert!(
                            std::env::var_os("DIV_REQUIRE_SESSION_BUS").is_none(),
                            "dbus-daemon: {error}, but DIV_REQUIRE_SESSION_BUS is set"
                        );
                        eprintln!("{test}: skipped (dbus-daemon: {error})");
                        return None;
                    }
                };
                let mut address = String::new();
                std::io::BufReader::new(daemon.stdout.take().unwrap())
                    .read_line(&mut address)
                    .unwrap();
                Some(Bus {
                    daemon,
                    address: address.trim().to_owned(),
                    config,
                })
            }

            fn builder(&self) -> Builder<'static> {
                Builder::address(self.address.as_str()).unwrap()
            }

            /// Serve `portal` as the desktop portal on this bus.
            fn serve(&self, portal: Portal) -> Connection {
                self.builder()
                    .name(DESTINATION)
                    .unwrap()
                    .serve_at(PATH, portal)
                    .unwrap()
                    .build()
                    .unwrap()
            }
        }

        impl Drop for Bus {
            fn drop(&mut self) {
                let _ = self.daemon.kill();
                let _ = self.daemon.wait();
                let _ = std::fs::remove_file(&self.config);
            }
        }

        /// A stand-in portal with fixed settings in the appearance namespace.
        struct Portal {
            version: u32,
            settings: HashMap<String, OwnedValue>,
            delay: Duration,
        }

        impl Portal {
            fn new(version: u32, settings: Vec<(&str, Value<'static>)>) -> Self {
                Portal {
                    version,
                    settings: settings
                        .into_iter()
                        .map(|(key, value)| (key.to_owned(), OwnedValue::try_from(value).unwrap()))
                        .collect(),
                    delay: Duration::ZERO,
                }
            }

            fn lookup(&self, namespace: &str, key: &str) -> zbus::fdo::Result<OwnedValue> {
                std::thread::sleep(self.delay);
                self.settings
                    .get(key)
                    .filter(|_| namespace == NAMESPACE)
                    .map(|value| value.try_clone().unwrap())
                    .ok_or_else(|| {
                        zbus::fdo::Error::Failed(format!("{namespace} {key}: not found"))
                    })
            }
        }

        #[zbus::interface(name = "org.freedesktop.portal.Settings")]
        impl Portal {
            fn read_one(&self, namespace: String, key: String) -> zbus::fdo::Result<OwnedValue> {
                if self.version < 2 {
                    return Err(zbus::fdo::Error::UnknownMethod(
                        "ReadOne is version 2".into(),
                    ));
                }
                self.lookup(&namespace, &key)
            }

            fn read(&self, namespace: String, key: String) -> zbus::fdo::Result<OwnedValue> {
                let value = self.lookup(&namespace, &key)?;
                OwnedValue::try_from(Value::Value(Box::new(value.into())))
                    .map_err(|error| zbus::fdo::Error::Failed(error.to_string()))
            }
        }

        /// What `read` gives with `portal` on a bus of its own; None when
        /// the test is skipped.
        fn read_portal(test: &str, portal: Portal) -> Option<SystemPreferences> {
            let bus = Bus::start(test)?;
            let _portal = bus.serve(portal);
            Some(read_with(|| Ok(bus.builder()), &Mutex::default()))
        }

        fn no_bus() -> zbus::Result<Builder<'static>> {
            Builder::address("unix:path=/nonexistent/div-preferences-bus")
        }

        fn preferences(dark: bool, reduced_motion: bool) -> SystemPreferences {
            SystemPreferences {
                dark,
                reduced_motion,
            }
        }

        #[test]
        fn without_a_session_bus_the_defaults_apply() {
            assert_eq!(
                read_with(no_bus, &Mutex::default()),
                SystemPreferences::default()
            );
        }

        #[test]
        fn without_a_portal_the_defaults_apply() {
            let Some(bus) = Bus::start("without_a_portal") else {
                return;
            };
            assert_eq!(
                read_with(|| Ok(bus.builder()), &Mutex::default()),
                SystemPreferences::default()
            );
        }

        #[test]
        fn only_the_values_that_ask_for_them_set_the_preferences() {
            // color-scheme: 0 no preference, 1 dark, 2 light, others unknown.
            // reduced-motion: 0 no preference, 1 reduce, others unknown.
            let cases = [
                (0, 0, preferences(false, false)),
                (1, 0, preferences(true, false)),
                (2, 1, preferences(false, true)),
                (7, 5, preferences(false, false)),
                (1, 1, preferences(true, true)),
            ];
            for (scheme, motion, expected) in cases {
                let portal = Portal::new(
                    2,
                    vec![
                        (COLOR_SCHEME, Value::U32(scheme)),
                        (REDUCED_MOTION, Value::U32(motion)),
                    ],
                );
                let Some(read) = read_portal("values", portal) else {
                    return;
                };
                assert_eq!(
                    read, expected,
                    "color-scheme {scheme}, reduced-motion {motion}"
                );
            }
        }

        #[test]
        fn a_missing_or_mistyped_setting_keeps_its_default() {
            // A portal from before `reduced-motion` existed.
            let portal = Portal::new(2, vec![(COLOR_SCHEME, Value::U32(1))]);
            let Some(read) = read_portal("missing", portal) else {
                return;
            };
            assert_eq!(read, preferences(true, false));
            let portal = Portal::new(
                2,
                vec![
                    (COLOR_SCHEME, Value::from("prefer-dark")),
                    (REDUCED_MOTION, Value::U32(1)),
                ],
            );
            assert_eq!(
                read_portal("mistyped", portal),
                Some(preferences(false, true))
            );
        }

        #[test]
        fn a_version_1_portal_answers_through_read() {
            let portal = Portal::new(
                1,
                vec![
                    (COLOR_SCHEME, Value::U32(1)),
                    (REDUCED_MOTION, Value::U32(1)),
                ],
            );
            if let Some(read) = read_portal("version_1", portal) {
                assert_eq!(read, preferences(true, true));
            }
        }

        #[test]
        fn a_portal_that_does_not_answer_gives_the_defaults_in_time() {
            let Some(bus) = Bus::start("stuck") else {
                return;
            };
            let mut portal = Portal::new(2, vec![(COLOR_SCHEME, Value::U32(1))]);
            portal.delay = Duration::from_secs(3);
            let _portal = bus.serve(portal);
            let known = Mutex::default();
            let started = std::time::Instant::now();
            assert_eq!(
                read_with(|| Ok(bus.builder()), &known),
                SystemPreferences::default()
            );
            // The first setting times out, and the second is not asked for.
            let elapsed = started.elapsed();
            assert!(elapsed >= READ_TIMEOUT, "{elapsed:?}");
            assert!(elapsed < 2 * READ_TIMEOUT, "{elapsed:?}");
            // Later reads, as each window opens, do not ask again.
            let not_asked = || -> zbus::Result<Builder<'static>> { panic!("asked again") };
            assert_eq!(read_with(not_asked, &known), SystemPreferences::default());
            // Once the watcher has an answer, they give that.
            lock(&known).watched = Some(preferences(true, false));
            assert_eq!(read_with(not_asked, &known), preferences(true, false));
        }

        #[test]
        fn the_watcher_reports_the_start_and_each_change() {
            let Some(bus) = Bus::start("watcher") else {
                return;
            };
            let portal = bus.serve(Portal::new(2, vec![(COLOR_SCHEME, Value::U32(0))]));
            let client = bus.builder().build().unwrap();
            let (sender, reports) = mpsc::channel();
            let (done, ended) = mpsc::channel();
            let known = Arc::new(Mutex::default());
            let watched = known.clone();
            std::thread::spawn(move || {
                watch_on(&client, &watched, move |preferences| {
                    sender.send(preferences).is_ok()
                });
                let _ = done.send(());
            });
            // A window opened after a report starts with what it said.
            let next = || {
                let reported = reports.recv_timeout(Duration::from_secs(5)).unwrap();
                assert_eq!(read_with(no_bus, &known), reported);
                reported
            };
            assert_eq!(next(), preferences(false, false), "the start");

            let change = |namespace: &str, key: &str, value: Value<'_>| {
                portal
                    .emit_signal(
                        None::<zbus::names::BusName<'_>>,
                        PATH,
                        INTERFACE,
                        "SettingChanged",
                        &(namespace, key, value),
                    )
                    .unwrap();
            };
            change(NAMESPACE, COLOR_SCHEME, Value::U32(1));
            assert_eq!(next(), preferences(true, false));
            // The same signal from anyone but the portal reports nothing.
            let other = bus.builder().build().unwrap();
            other
                .emit_signal(
                    None::<zbus::names::BusName<'_>>,
                    PATH,
                    INTERFACE,
                    "SettingChanged",
                    &(NAMESPACE, COLOR_SCHEME, Value::U32(2)),
                )
                .unwrap();
            // The bus answers `other` only after routing its signal.
            zbus::blocking::fdo::DBusProxy::new(&other)
                .unwrap()
                .get_id()
                .unwrap();
            // Nor do another namespace, another key or an unchanged value,
            // so the next report is the motion change.
            change("org.gnome.desktop.interface", COLOR_SCHEME, Value::U32(2));
            change(
                NAMESPACE,
                "accent-color",
                Value::from((0.5f64, 0.5f64, 0.5f64)),
            );
            change(NAMESPACE, COLOR_SCHEME, Value::U32(1));
            change(NAMESPACE, REDUCED_MOTION, Value::U32(1));
            assert_eq!(next(), preferences(true, true));
            change(NAMESPACE, COLOR_SCHEME, Value::U32(2));
            assert_eq!(next(), preferences(false, true));

            // Once nobody listens, the next change ends the thread.
            drop(reports);
            change(NAMESPACE, COLOR_SCHEME, Value::U32(1));
            ended.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(read_with(no_bus, &known), SystemPreferences::default());
        }
    }
}
