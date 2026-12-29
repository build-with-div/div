//! Linux notifications speak the Desktop Notifications Specification.
//!
//! A stand-in service on the session bus records each call and sends the
//! signals of a user who clicks and dismisses. Run it on a private bus
//! (`dbus-run-session`) so it cannot meet a real desktop; without a free bus
//! it reports a skip, unless `DIV_REQUIRE_SESSION_BUS` is set.

#[cfg(all(target_os = "linux", feature = "linux"))]
mod linux {
    use div_platform::notification::{
        NotificationApp, NotificationEvent, NotificationIcon, NotificationPermission,
        NotificationRequest, Notifier,
    };
    use std::collections::HashMap;
    use std::sync::mpsc::{self, Receiver};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use zbus::zvariant::OwnedValue;

    const NAME: &str = "org.freedesktop.Notifications";
    const PATH: &str = "/org/freedesktop/Notifications";
    const LIMIT: Duration = Duration::from_secs(20);

    #[derive(Debug)]
    struct Notify {
        app_name: String,
        replaces: u32,
        app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedValue>,
        timeout: i32,
    }

    #[derive(Default)]
    struct Log {
        notified: Vec<Notify>,
        closed: Vec<u32>,
    }

    struct Service {
        log: Arc<Mutex<Log>>,
        next: u32,
    }

    #[zbus::interface(name = "org.freedesktop.Notifications")]
    impl Service {
        fn get_capabilities(&self) -> Vec<String> {
            ["actions", "body", "body-markup"]
                .map(String::from)
                .to_vec()
        }

        #[allow(clippy::too_many_arguments)]
        fn notify(
            &mut self,
            app_name: String,
            replaces: u32,
            app_icon: String,
            summary: String,
            body: String,
            actions: Vec<String>,
            hints: HashMap<String, OwnedValue>,
            timeout: i32,
        ) -> zbus::fdo::Result<u32> {
            if summary == "refused" {
                return Err(zbus::fdo::Error::LimitsExceeded("too many".into()));
            }
            self.log.lock().unwrap().notified.push(Notify {
                app_name,
                replaces,
                app_icon,
                summary,
                body,
                actions,
                hints,
                timeout,
            });
            if replaces != 0 {
                return Ok(replaces);
            }
            self.next += 1;
            Ok(self.next)
        }

        fn close_notification(&self, id: u32) {
            self.log.lock().unwrap().closed.push(id);
        }
    }

    fn notifier(id: &str) -> (Notifier, Receiver<(u64, NotificationEvent)>) {
        let (sender, heard) = mpsc::channel();
        let sender = Mutex::new(sender);
        let app = NotificationApp {
            id: id.into(),
            name: "Notes".into(),
            icon: Some(NotificationIcon {
                file_name: "app.png".into(),
                bytes: Arc::from(&b"app icon"[..]),
            }),
        };
        let listener = Arc::new(move |key, event| {
            let _ = sender.lock().unwrap().send((key, event));
        });
        (Notifier::start(app, listener).unwrap(), heard)
    }

    fn request(title: &str, tag: &str) -> NotificationRequest {
        NotificationRequest {
            title: title.into(),
            body: "2 < 3".into(),
            tag: tag.into(),
            ..NotificationRequest::default()
        }
    }

    pub fn run() -> Result<(), String> {
        use NotificationEvent::{Clicked, Closed, Failed, Shown};
        if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none() {
            return Err("no session bus".into());
        }
        // Single-threaded here, before any connection.
        let cache = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("notifications-{}", std::process::id()));
        std::env::set_var("XDG_CACHE_HOME", &cache);

        let log = Arc::new(Mutex::new(Log::default()));
        let service = zbus::blocking::connection::Builder::session()
            .and_then(|builder| builder.name(NAME))
            .and_then(|builder| {
                builder.serve_at(
                    PATH,
                    Service {
                        log: log.clone(),
                        next: 40,
                    },
                )
            })
            .and_then(|builder| builder.build())
            .map_err(|error| format!("the service's name is not free ({error})"))?;
        let says = |signal: &str, id: u32, action: Option<&str>| {
            let sent = match action {
                Some(action) => {
                    service.emit_signal(None::<&str>, PATH, NAME, signal, &(id, action))
                }
                // 2: dismissed by the user.
                None => service.emit_signal(None::<&str>, PATH, NAME, signal, &(id, 2u32)),
            };
            sent.unwrap();
        };

        // Nothing shows before permission is asked for.
        let (notifier, heard) = notifier("dev.example.notes");
        assert_eq!(notifier.permission(), NotificationPermission::Default);
        notifier.show(1, request("too early", ""));
        assert!(matches!(heard.recv_timeout(LIMIT).unwrap(), (1, Failed(_))));
        assert_eq!(
            notifier.request_permission().recv_timeout(LIMIT),
            Ok(NotificationPermission::Granted)
        );
        assert_eq!(notifier.permission(), NotificationPermission::Granted);
        println!("notification_service: permission ok");

        // Show one, replace it, click it and dismiss it.
        let mut first = request("first", "mail");
        first.icon = Some(NotificationIcon {
            file_name: "i.png".into(),
            bytes: Arc::from(&b"icon"[..]),
        });
        notifier.show(2, first);
        assert_eq!(heard.recv_timeout(LIMIT).unwrap(), (2, Shown));
        notifier.show(3, request("second", "mail"));
        assert_eq!(heard.recv_timeout(LIMIT).unwrap(), (3, Shown));
        {
            let log = log.lock().unwrap();
            let [first, second] = &log.notified[..] else {
                panic!("two calls, not {:?}", log.notified);
            };
            assert_eq!(first.app_name, "Notes");
            assert_eq!(first.replaces, 0);
            assert_eq!(first.summary, "first");
            assert_eq!(first.body, "2 &lt; 3");
            assert_eq!(first.actions, ["default", "Open"]);
            assert_eq!(first.timeout, -1);
            let text = |name: &str| -> String {
                first.hints[name].try_clone().unwrap().try_into().unwrap()
            };
            assert_eq!(text("desktop-entry"), "dev.example.notes");
            for (uri, bytes) in [
                (first.app_icon.clone(), &b"app icon"[..]),
                (text("image-path"), &b"icon"[..]),
            ] {
                let path = uri.strip_prefix("file://").unwrap();
                assert_eq!(std::fs::read(path).unwrap(), bytes);
            }
            assert!(!first.hints.contains_key("suppress-sound"));
            assert_eq!(second.replaces, 41);
            assert!(second.hints.contains_key("suppress-sound"));
        }
        // Not ours, and not a click on the notification itself.
        says("ActionInvoked", 7, Some("default"));
        says("ActionInvoked", 41, Some("other"));
        says("ActionInvoked", 41, Some("default"));
        says("NotificationClosed", 41, None);
        assert_eq!(heard.recv_timeout(LIMIT).unwrap(), (3, Clicked));
        assert_eq!(heard.recv_timeout(LIMIT).unwrap(), (3, Closed));
        println!("notification_service: show, replace, click and close ok");

        // Close one from the app, and hear of a refused one.
        notifier.show(4, request("third", ""));
        assert_eq!(heard.recv_timeout(LIMIT).unwrap(), (4, Shown));
        notifier.close(4);
        notifier.show(5, request("refused", ""));
        let (key, event) = heard.recv_timeout(LIMIT).unwrap();
        assert_eq!(key, 5);
        assert!(matches!(&event, Failed(reason) if reason.contains("too many")));
        assert_eq!(log.lock().unwrap().closed, [42]);
        println!("notification_service: closing and refusal ok");

        // What was asked for just before the end still arrives.
        notifier.show(6, request("last", ""));
        drop(notifier);
        assert_eq!(log.lock().unwrap().notified.last().unwrap().summary, "last");
        println!("notification_service: ending ok");

        // Without a service there is no permission.
        service.release_name(NAME).unwrap();
        let (notifier, _heard) = self::notifier("dev.example.other");
        assert_eq!(
            notifier.request_permission().recv_timeout(LIMIT),
            Ok(NotificationPermission::Denied)
        );
        println!("notification_service: no service ok");
        let _ = std::fs::remove_dir_all(&cache);
        Ok(())
    }
}

fn main() {
    #[cfg(all(target_os = "linux", feature = "linux"))]
    if let Err(reason) = linux::run() {
        assert!(
            std::env::var_os("DIV_REQUIRE_SESSION_BUS").is_none(),
            "{reason}"
        );
        println!("notification_service: skipped: {reason}");
    }
    #[cfg(not(all(target_os = "linux", feature = "linux")))]
    println!("notification_service: skipped (Linux only)");
}
