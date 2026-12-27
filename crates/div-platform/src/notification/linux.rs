//! Notifications through `org.freedesktop.Notifications` on the session bus,
//! as the Desktop Notifications Specification describes it.

use super::{
    file_uri, icon_file, Command, Desktop, NotificationApp, NotificationEvent,
    NotificationPermission, NotificationRequest,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::Duration;
use zbus::blocking::{connection, Connection, Proxy};
use zbus::zvariant::Value;

const DESTINATION: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const INTERFACE: &str = "org.freedesktop.Notifications";
/// The key of the action that a click on the notification itself invokes.
const DEFAULT_ACTION: &str = "default";
/// The specification's urgency levels.
const NORMAL: u8 = 1;
const CRITICAL: u8 = 2;
/// How long the service may take to answer. It can have to start first.
const ANSWER_LIMIT: Duration = Duration::from_secs(10);

/// The service, once it has answered.
struct Service {
    connection: Connection,
    proxy: Proxy<'static>,
    capabilities: Vec<String>,
}

pub(super) struct System {
    app: NotificationApp,
    icons: PathBuf,
    commands: Sender<Command<Self>>,
    service: Option<Service>,
}

/// The arguments of the service's `Notify` method.
#[derive(Debug, PartialEq)]
pub(super) struct Call {
    pub(super) replaces: u32,
    pub(super) app_icon: String,
    pub(super) summary: String,
    pub(super) body: String,
    pub(super) actions: Vec<&'static str>,
    pub(super) hints: HashMap<&'static str, Value<'static>>,
    pub(super) timeout: i32,
}

/// What to send for `request`. `icon` and `app_icon` are `file:` URIs.
pub(super) fn call(
    app_id: &str,
    request: &NotificationRequest,
    capabilities: &[String],
    replaces: Option<u32>,
    icon: Option<String>,
    app_icon: Option<String>,
) -> Call {
    let can = |capability: &str| capabilities.iter().any(|name| name == capability);
    let mut hints = HashMap::from([
        ("desktop-entry", Value::from(app_id.to_owned())),
        // Some desktops keep only a critical one on the screen, whatever its
        // timeout says.
        (
            "urgency",
            Value::from(if request.require_interaction {
                CRITICAL
            } else {
                NORMAL
            }),
        ),
    ]);
    if let Some(icon) = icon {
        hints.insert("image-path", Value::from(icon));
    }
    if request.silent || (replaces.is_some() && !request.renotify) {
        hints.insert("suppress-sound", Value::from(true));
    }
    Call {
        // Zero replaces nothing.
        replaces: replaces.unwrap_or(0),
        app_icon: app_icon.unwrap_or_default(),
        summary: sendable(&request.title),
        body: if can("body-markup") {
            without_markup(&sendable(&request.body))
        } else {
            sendable(&request.body)
        },
        // A service without actions may still draw what it cannot invoke.
        actions: if can("actions") {
            vec![DEFAULT_ACTION, "Open"]
        } else {
            Vec::new()
        },
        hints,
        // Never, or as the service sees fit.
        timeout: if request.require_interaction { 0 } else { -1 },
    }
}

/// D-Bus strings hold no null character.
fn sendable(text: &str) -> String {
    text.replace('\0', "")
}

/// Text that reads the same where the body may contain markup.
fn without_markup(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The notification a signal is about, and what happened to it.
fn reported(message: &zbus::Message) -> Option<(u32, NotificationEvent)> {
    let header = message.header();
    let body = message.body();
    match header.member()?.as_str() {
        "ActionInvoked" => {
            let (id, action): (u32, String) = body.deserialize().ok()?;
            (action == DEFAULT_ACTION).then_some((id, NotificationEvent::Clicked))
        }
        "NotificationClosed" => {
            let (id, _reason): (u32, u32) = body.deserialize().ok()?;
            Some((id, NotificationEvent::Closed))
        }
        _ => None,
    }
}

impl System {
    pub(super) fn new(
        app: NotificationApp,
        icons: PathBuf,
        commands: Sender<Command<Self>>,
    ) -> Self {
        Self {
            app,
            icons,
            commands,
            service: None,
        }
    }

    /// Reach the service and listen to it.
    fn connect(&self) -> Result<Service, zbus::Error> {
        let connection = connection::Builder::session()?
            .method_timeout(ANSWER_LIMIT)
            .build()?;
        let proxy = Proxy::new_owned(connection.clone(), DESTINATION, PATH, INTERFACE)?;
        // This also starts a service that starts on demand.
        let capabilities = proxy.call("GetCapabilities", &())?;
        let signals = proxy.receive_all_signals()?;
        let commands = self.commands.clone();
        std::thread::Builder::new()
            .name("div-notification-signals".into())
            .spawn(move || {
                // Ends when the connection is closed.
                for message in signals {
                    let Some((id, event)) = reported(&message) else {
                        continue;
                    };
                    if commands.send(Command::Happened(id, event)).is_err() {
                        break;
                    }
                }
            })
            .map_err(|error| zbus::Error::Failure(error.to_string()))?;
        Ok(Service {
            connection,
            proxy,
            capabilities,
        })
    }
}

impl Drop for System {
    fn drop(&mut self) {
        if let Some(service) = self.service.take() {
            let _ = service.connection.close();
        }
    }
}

impl Desktop for System {
    type Id = u32;
    type Shown = u32;

    fn request_permission(&mut self) -> NotificationPermission {
        if self.service.is_none() {
            self.service = self.connect().ok();
        }
        if self.service.is_some() {
            NotificationPermission::Granted
        } else {
            NotificationPermission::Denied
        }
    }

    fn show(
        &mut self,
        _key: u64,
        request: &NotificationRequest,
        replaced: Option<&u32>,
    ) -> Result<u32, String> {
        let Some(service) = &self.service else {
            return Err("permission for notifications has not been granted".into());
        };
        // As on the web, an icon that cannot be had is left out.
        let uri = |icon: &Option<super::NotificationIcon>| {
            let file = icon_file(&self.icons, icon.as_ref()?).ok()?;
            Some(file_uri(&file))
        };
        let call = call(
            &self.app.id,
            request,
            &service.capabilities,
            replaced.copied(),
            uri(&request.icon),
            uri(&self.app.icon),
        );
        service
            .proxy
            .call(
                "Notify",
                &(
                    sendable(&self.app.name),
                    call.replaces,
                    call.app_icon,
                    call.summary,
                    call.body,
                    call.actions,
                    call.hints,
                    call.timeout,
                ),
            )
            .map_err(|error| format!("the notification service failed: {error}"))
    }

    fn close(&mut self, shown: u32) {
        if let Some(service) = &self.service {
            // It may be gone by now, which some services call an error.
            let _ = service.proxy.call::<_, _, ()>("CloseNotification", &shown);
        }
    }

    fn id(shown: &u32) -> u32 {
        *shown
    }
}

/// A Linux desktop has no question to ask before its service has answered.
pub(super) fn permission(_id: &str) -> Option<NotificationPermission> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn capable(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn a_call_follows_the_request_and_the_service() {
        let request = NotificationRequest {
            title: "a < b\0".into(),
            body: "<b>1 & 2</b>".into(),
            require_interaction: true,
            ..NotificationRequest::default()
        };
        let full = call(
            "dev.example.notes",
            &request,
            &capable(&["body", "body-markup", "actions"]),
            None,
            Some("file:///i.png".into()),
            Some("file:///app.png".into()),
        );
        assert_eq!(full.replaces, 0);
        assert_eq!(full.app_icon, "file:///app.png");
        // The summary is never markup.
        assert_eq!(full.summary, "a < b");
        assert_eq!(full.body, "&lt;b&gt;1 &amp; 2&lt;/b&gt;");
        assert_eq!(full.actions, ["default", "Open"]);
        assert_eq!(full.timeout, 0);
        assert_eq!(
            full.hints,
            HashMap::from([
                ("desktop-entry", Value::from("dev.example.notes")),
                ("image-path", Value::from("file:///i.png")),
                ("urgency", Value::from(2u8)),
            ])
        );

        let plain = NotificationRequest {
            require_interaction: false,
            ..request
        };
        let plain = call("a.b", &plain, &capable(&["body"]), None, None, None);
        assert_eq!(plain.body, "<b>1 & 2</b>");
        assert!(plain.actions.is_empty());
        assert_eq!(plain.app_icon, "");
        assert_eq!(plain.timeout, -1);
    }

    /// The pinned Chrome asked a stand-in service for the same
    /// notifications. Its body starts with the page's address.
    #[test]
    fn options_reach_the_service_as_chrome_sends_them() {
        let recorded: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../tests/fidelity/fixtures/notifications-v1/chromium-linux.json"
        ))
        .unwrap();
        let request = |title: &str| NotificationRequest {
            title: title.into(),
            ..NotificationRequest::default()
        };
        let requests = [
            NotificationRequest {
                body: "<b>1 & \"2\"</b>\nnext".into(),
                ..request("a < b & \"c\"")
            },
            NotificationRequest {
                silent: true,
                ..request("silent")
            },
            request("loud"),
            NotificationRequest {
                require_interaction: true,
                ..request("stays")
            },
        ];
        let records = recorded["scenarios"]["options"]["records"]
            .as_array()
            .unwrap();
        assert_eq!(records.len(), requests.len());
        for (request, record) in requests.iter().zip(records) {
            let chrome = &record["calls"][0][1];
            let ours = call(
                "a.b",
                request,
                &capable(&["actions", "body", "body-markup", "persistence"]),
                None,
                None,
                None,
            );
            assert_eq!(ours.replaces, chrome["replaces"].as_u64().unwrap() as u32);
            assert_eq!(ours.summary, chrome["summary"].as_str().unwrap());
            let body = chrome["body"]
                .as_str()
                .unwrap()
                .strip_prefix("127.0.0.1:8147")
                .unwrap();
            assert_eq!(ours.body, body.strip_prefix("\n\n").unwrap_or(body));
            assert_eq!(ours.actions[0], chrome["actions"][0].as_str().unwrap());
            assert_eq!(i64::from(ours.timeout), chrome["timeout"].as_i64().unwrap());
            let theirs = chrome["hints"].as_object().unwrap();
            assert_eq!(
                ours.hints
                    .keys()
                    .copied()
                    .collect::<std::collections::BTreeSet<_>>(),
                theirs.keys().map(String::as_str).collect()
            );
            for (name, hint) in theirs {
                let value = &ours.hints[name.as_str()];
                assert_eq!(
                    value.value_signature().to_string(),
                    hint[0].as_str().unwrap()
                );
                match value {
                    Value::U8(level) => assert_eq!(Some(u64::from(*level)), hint[1].as_u64()),
                    Value::Bool(set) => assert_eq!(Some(*set), hint[1].as_bool()),
                    _ => assert_eq!(name, "desktop-entry"),
                }
            }
        }
    }

    #[test]
    fn a_replacement_is_quiet_unless_it_renotifies() {
        let quiet = |renotify, silent, replaces| {
            let request = NotificationRequest {
                renotify,
                silent,
                ..NotificationRequest::default()
            };
            let call = call("a.b", &request, &[], replaces, None, None);
            assert_eq!(call.replaces, replaces.unwrap_or(0));
            call.hints.contains_key("suppress-sound")
        };
        assert!(!quiet(false, false, None));
        assert!(quiet(false, false, Some(7)));
        assert!(!quiet(true, false, Some(7)));
        assert!(quiet(true, true, Some(7)));
        assert!(quiet(false, true, None));
    }
}
