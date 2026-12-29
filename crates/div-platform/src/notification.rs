//! Desktop notifications.
//!
//! A [`Notifier`] owns a thread that talks to the desktop, so a slow
//! notification service never holds up the caller. On Windows it shows toast
//! notifications for an unpackaged app; on Linux it speaks the Desktop
//! Notifications Specification over D-Bus (`org.freedesktop.Notifications`).
//! On macOS it shows none yet: every request for one fails.
//!
//! The caller names each notification with a number of its own. What becomes
//! of it arrives at the [`Listener`], on another thread.

use std::path::Path;
#[cfg(any(test, target_os = "linux", target_os = "windows"))]
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

#[cfg(target_os = "linux")]
#[path = "notification/linux.rs"]
mod system;
#[cfg(target_os = "macos")]
#[path = "notification/macos.rs"]
mod system;
#[cfg(target_os = "windows")]
#[path = "notification/windows.rs"]
mod system;
#[cfg(any(test, target_os = "windows"))]
#[path = "notification/toast_xml.rs"]
mod toast_xml;

/// The app that shows notifications.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationApp {
    /// The app's reverse-DNS name. On Windows it is the AppUserModelID, on
    /// Linux the name of the app's `.desktop` file.
    pub id: String,
    /// The name the user reads.
    pub name: String,
    pub icon: Option<NotificationIcon>,
}

/// An image file for a notification. The desktop reads images from files, so
/// a [`Notifier`] writes it to the app's cache folder.
#[derive(Clone, PartialEq, Eq)]
pub struct NotificationIcon {
    /// A file name that differs for different bytes: their SHA-256 in
    /// hexadecimal, and an extension. A file with such a name is deleted
    /// some time after its last use.
    pub file_name: String,
    pub bytes: Arc<[u8]>,
}

impl std::fmt::Debug for NotificationIcon {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("NotificationIcon")
            .field("file_name", &self.file_name)
            .field("bytes", &self.bytes.len())
            .finish()
    }
}

/// A notification to show.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NotificationRequest {
    pub title: String,
    pub body: String,
    pub icon: Option<NotificationIcon>,
    /// A new notification takes the place of the one with the same tag. An
    /// empty tag is none.
    pub tag: String,
    /// Alert the user again when this replaces another notification. Without
    /// it the replacement makes no sound.
    pub renotify: bool,
    /// Make no sound.
    pub silent: bool,
    /// Stay until the user acts, where the desktop can do that.
    pub require_interaction: bool,
}

/// Whether the app may show notifications.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum NotificationPermission {
    /// Nobody has asked yet.
    #[default]
    Default,
    Granted,
    Denied,
}

/// What became of a notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotificationEvent {
    /// The desktop took it.
    Shown,
    /// It could not be shown, and why.
    Failed(String),
    /// The user clicked it. [`Self::Closed`] follows when that removes it.
    Clicked,
    /// It is gone. This is not reported for one that another replaced or
    /// that [`Notifier::close`] removed.
    Closed,
}

/// Hears of each notification, by the caller's number for it.
pub type Listener = Arc<dyn Fn(u64, NotificationEvent) + Send + Sync>;

/// How long a dropped [`Notifier`] waits for the desktop to take what was
/// asked for before.
const FINISH_LIMIT: Duration = Duration::from_secs(2);

/// How long an image file stays after its last use, which has to be longer
/// than a desktop keeps a notification.
const ICON_LIFE: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// One desktop's notifications, used by one thread.
trait Desktop: Sized {
    /// How the desktop names a notification in its reports.
    type Id: PartialEq + Send + 'static;
    /// What is kept of a notification while it is there.
    type Shown;

    fn request_permission(&mut self) -> NotificationPermission;
    /// Show `request` in the place of `replaced`, if there is one.
    fn show(
        &mut self,
        key: u64,
        request: &NotificationRequest,
        replaced: Option<&Self::Shown>,
    ) -> Result<Self::Shown, String>;
    fn close(&mut self, shown: Self::Shown);
    fn id(shown: &Self::Shown) -> Self::Id;
}

enum Command<D: Desktop> {
    RequestPermission(Sender<NotificationPermission>),
    Show(u64, NotificationRequest),
    Close(u64),
    /// From the desktop. macOS shows none that something could happen to.
    #[cfg_attr(all(target_os = "macos", not(test)), allow(dead_code))]
    Happened(D::Id, NotificationEvent),
    Stop,
}

/// Shows an app's notifications.
pub struct Notifier {
    app_id: String,
    commands: Sender<Command<system::System>>,
    /// The last answer to [`Self::request_permission`].
    answered: Arc<Mutex<NotificationPermission>>,
    /// Closed when the thread ends.
    ended: Mutex<Receiver<()>>,
}

impl std::fmt::Debug for Notifier {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Notifier")
            .field("app_id", &self.app_id)
            .finish_non_exhaustive()
    }
}

impl Notifier {
    /// Start the thread that shows `app`'s notifications. It does not touch
    /// the desktop before the first call.
    pub fn start(app: NotificationApp, listener: Listener) -> Result<Self, String> {
        let icons = crate::paths::app_folders(&app.id)?
            .cache
            .join("notifications");
        let (commands, received) = mpsc::channel();
        let (ends, ended) = mpsc::channel();
        let answered = Arc::new(Mutex::new(NotificationPermission::Default));
        let app_id = app.id.clone();
        let (from_desktop, remembered) = (commands.clone(), answered.clone());
        std::thread::Builder::new()
            .name("div-notifications".into())
            .spawn(move || {
                let _ends: Sender<()> = ends;
                if let Some(before) = SystemTime::now().checked_sub(ICON_LIFE) {
                    let keep = app.icon.as_ref().map(|icon| icon.file_name.as_str());
                    delete_old_icons(&icons, keep, before);
                }
                let desktop = system::System::new(app, icons, from_desktop);
                work(desktop, &received, &remembered, &*listener);
            })
            .map_err(|error| error.to_string())?;
        Ok(Self {
            app_id,
            commands,
            answered,
            ended: Mutex::new(ended),
        })
    }

    /// Whether the app may show notifications now. Windows is asked each
    /// time. A Linux desktop has no such setting, so there it is
    /// `Default` until [`Self::request_permission`] has found a
    /// notification service.
    pub fn permission(&self) -> NotificationPermission {
        system::permission(&self.app_id)
            .unwrap_or_else(|| *self.answered.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Do what the desktop needs before it shows this app's notifications.
    /// The answer comes through the receiver, which may take as long as the
    /// desktop does.
    ///
    /// On Windows this registers the app for the user, unless an installer
    /// has.
    pub fn request_permission(&self) -> Receiver<NotificationPermission> {
        let (answer, receiver) = mpsc::channel();
        self.send(Command::RequestPermission(answer));
        receiver
    }

    /// Show a notification that the listener will know as `key`.
    pub fn show(&self, key: u64, request: NotificationRequest) {
        self.send(Command::Show(key, request));
    }

    /// Remove a notification. The listener hears no more of it.
    pub fn close(&self, key: u64) {
        self.send(Command::Close(key));
    }

    fn send(&self, command: Command<system::System>) {
        // The thread ends only after `Stop`, or by a panic that has been
        // reported.
        let _ = self.commands.send(command);
    }
}

impl Drop for Notifier {
    /// Notifications stay when the app ends; what was asked for just before
    /// that still has to appear.
    fn drop(&mut self) {
        self.send(Command::Stop);
        let _ = self
            .ended
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .recv_timeout(FINISH_LIMIT);
    }
}

struct Live<S> {
    key: u64,
    tag: String,
    shown: S,
}

/// The body of the [`Notifier`]'s thread.
fn work<D: Desktop>(
    mut desktop: D,
    commands: &Receiver<Command<D>>,
    answered: &Mutex<NotificationPermission>,
    listener: &dyn Fn(u64, NotificationEvent),
) {
    let mut live: Vec<Live<D::Shown>> = Vec::new();
    for command in commands {
        match command {
            Command::RequestPermission(answer) => {
                let permission = desktop.request_permission();
                *answered.lock().unwrap_or_else(PoisonError::into_inner) = permission;
                // Nobody waits for it any more.
                let _ = answer.send(permission);
            }
            Command::Show(key, request) => {
                let old = live
                    .iter()
                    .position(|old| !request.tag.is_empty() && old.tag == request.tag);
                let replaced = old.map(|index| &live[index].shown);
                match desktop.show(key, &request, replaced) {
                    Ok(shown) => {
                        if let Some(index) = old {
                            live.remove(index);
                        }
                        // A notification service that started again counts
                        // from the beginning. What had this id is gone.
                        let id = D::id(&shown);
                        let gone = live.iter().position(|old| D::id(&old.shown) == id);
                        if let Some(index) = gone {
                            listener(live.remove(index).key, NotificationEvent::Closed);
                        }
                        live.push(Live {
                            key,
                            tag: request.tag,
                            shown,
                        });
                        listener(key, NotificationEvent::Shown);
                    }
                    Err(reason) => listener(key, NotificationEvent::Failed(reason)),
                }
            }
            Command::Close(key) => {
                if let Some(index) = live.iter().position(|shown| shown.key == key) {
                    desktop.close(live.remove(index).shown);
                }
            }
            Command::Happened(id, event) => {
                let Some(index) = live.iter().position(|shown| D::id(&shown.shown) == id) else {
                    continue;
                };
                let key = live[index].key;
                if event != NotificationEvent::Clicked {
                    live.remove(index);
                }
                listener(key, event);
            }
            Command::Stop => break,
        }
    }
}

/// The file with `icon`'s bytes in `folder`, written if it is not there. Its
/// time of modification is that of its last use.
#[cfg(any(test, target_os = "linux", target_os = "windows"))]
fn icon_file(folder: &Path, icon: &NotificationIcon) -> std::io::Result<PathBuf> {
    let path = folder.join(&icon.file_name);
    let there = path
        .metadata()
        .is_ok_and(|file| file.is_file() && file.len() == icon.bytes.len() as u64);
    if there {
        // If this fails, the file can go too early and is written again.
        let _ = std::fs::File::options()
            .write(true)
            .open(&path)
            .and_then(|file| file.set_modified(SystemTime::now()));
    } else {
        std::fs::create_dir_all(folder)?;
        // Another instance of the app may read the file at the same time.
        let unfinished = folder.join(format!("{}.{}.part", icon.file_name, std::process::id()));
        std::fs::write(&unfinished, &icon.bytes)?;
        std::fs::rename(&unfinished, &path)?;
    }
    Ok(path)
}

/// Delete the images in `folder` that were last used before `before`, except
/// `keep`. The folder is in the app's own cache, so only files with the name
/// of an image are touched ([`NotificationIcon::file_name`]).
fn delete_old_icons(folder: &Path, keep: Option<&str>, before: SystemTime) {
    let Ok(files) = std::fs::read_dir(folder) else {
        return;
    };
    for file in files.flatten() {
        let name = file.file_name();
        let Some(name) = name.to_str().filter(|name| Some(*name) != keep) else {
            continue;
        };
        let image = name.split_once('.').is_some_and(|(digest, _)| {
            digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit())
        });
        let old = || {
            file.metadata()
                .is_ok_and(|file| file.is_file() && file.modified().is_ok_and(|used| used < before))
        };
        if image && old() {
            // Another instance of the app may have deleted it first.
            let _ = std::fs::remove_file(file.path());
        }
    }
}

/// The `file:` URI of an absolute path (RFC 8089).
#[cfg(target_os = "linux")]
fn file_uri(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    crate::shell::file_uri(path.as_os_str().as_bytes())
}

/// The `file:` URI of an absolute path (RFC 8089, with the drive letter as
/// its appendix E.2 has it).
#[cfg(target_os = "windows")]
fn file_uri(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let text = match text.strip_prefix("//?/") {
        Some(rest) => match rest.strip_prefix("UNC/") {
            Some(share) => format!("//{share}"),
            None => rest.to_owned(),
        },
        None => text,
    };
    let (drive, rest) = text.split_at(text.find(':').map_or(0, |colon| colon + 1));
    let encoded = crate::shell::file_uri(rest.as_bytes());
    let encoded = &encoded["file://".len()..];
    if drive.is_empty() {
        // `//server/share/icon.png`
        format!("file:{encoded}")
    } else {
        format!("file:///{drive}{encoded}")
    }
}

#[cfg(test)]
#[path = "notification/tests.rs"]
mod tests;
