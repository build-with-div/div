//! Desktop notifications, in the form of the web's
//! [Notifications API](https://notifications.spec.whatwg.org/).
//!
//! Ask for permission, then make a [`Notification`]: that shows it. Its
//! listeners run on the UI thread.
//!
//! ```no_run
//! use div::notification::{Notification, NotificationOptions, NotificationPermission};
//! use div::task;
//!
//! task::spawn_local(async {
//!     if Notification::request_permission().await != NotificationPermission::Granted {
//!         return;
//!     }
//!     let options = NotificationOptions {
//!         body: "12 files, no errors".into(),
//!         tag: "build".into(),
//!         ..Default::default()
//!     };
//!     let done = Notification::new("Build finished", options).expect("the options fit");
//!     done.on_click(|_| println!("show the build"));
//! })
//! .detach();
//! ```
//!
//! # What an app needs
//!
//! The app has to run through [`App::new`](crate::App::new) with its id:
//! Windows and Linux know an app that shows notifications by that name.
//! Without one the permission is `Denied`.
//!
//! On **Windows** they are toast notifications. Windows shows them for an app
//! that is registered under `HKEY_CURRENT_USER\Software\Classes\AppUserModelId\<id>`
//! (or the same path under `HKEY_LOCAL_MACHINE`) with a `DisplayName` and an
//! `IconUri`. An installer writes that key;
//! [`request_permission`](Notification::request_permission) writes it for the
//! user where none has. On **Linux** they go to the desktop's notification
//! service, `org.freedesktop.Notifications`, and `<id>.desktop` is the
//! installed file that names the app.
//!
//! A notification stays when the app ends. A click on it then reaches nobody.
//!
//! While a thread has a [`HeadlessApp`](crate::HeadlessApp) nothing appears
//! on the desktop. A test sees the notifications with
//! `TestApp::notifications`, and clicks and dismisses them.

use crate::document::{Document, DocumentInner};
use crate::window::{self, WindowHandle};
use crate::{DomException, Image};
use div_platform::notification as platform;
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// Whether the app may show notifications: the web's
/// `NotificationPermission`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum NotificationPermission {
    /// Nobody has asked yet: call [`Notification::request_permission`].
    #[default]
    Default,
    /// Notifications appear.
    Granted,
    /// They do not: the user turned them off for the app or for all apps, or
    /// the desktop has no notifications.
    Denied,
}

impl From<platform::NotificationPermission> for NotificationPermission {
    fn from(permission: platform::NotificationPermission) -> Self {
        match permission {
            platform::NotificationPermission::Default => Self::Default,
            platform::NotificationPermission::Granted => Self::Granted,
            platform::NotificationPermission::Denied => Self::Denied,
        }
    }
}

/// How a [`Notification`] looks and behaves: the web's
/// `NotificationOptions`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NotificationOptions {
    /// The text below the title.
    pub body: String,
    /// A PNG, JPEG or GIF image beside the text. A notification appears
    /// without an icon that the desktop cannot show, such as an SVG image.
    pub icon: Option<Image>,
    /// A new notification takes the place of the one that has the same tag,
    /// which is then closed. An empty tag is none.
    pub tag: String,
    /// Alert the user again when this notification replaces another. Needs a
    /// [`tag`](Self::tag).
    pub renotify: bool,
    /// Make no sound. `None` leaves it to the desktop.
    pub silent: Option<bool>,
    /// Stay on the screen until the user acts, where the desktop does that.
    pub require_interaction: bool,
}

/// What a [`NotificationEvent`] reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NotificationEventKind {
    /// The desktop took the notification.
    Show,
    /// The user clicked it.
    Click,
    /// It could not be shown.
    Error,
    /// It is gone: dismissed, replaced, or closed by the app.
    Close,
}

impl NotificationEventKind {
    /// The event's `type`, such as `click`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Show => "show",
            Self::Click => "click",
            Self::Error => "error",
            Self::Close => "close",
        }
    }
}

/// An event of a [`Notification`].
#[derive(Debug)]
pub struct NotificationEvent {
    kind: NotificationEventKind,
    target: Notification,
    reason: Option<String>,
    default_prevented: Cell<bool>,
}

impl NotificationEvent {
    /// What happened.
    pub fn kind(&self) -> NotificationEventKind {
        self.kind
    }

    /// The notification it happened to.
    pub fn target(&self) -> &Notification {
        &self.target
    }

    /// For an `error` event, why the notification could not be shown. The web
    /// does not say.
    pub fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }

    /// Do not bring the app's window to the front, which is what a `click`
    /// does otherwise. The other events have no default action.
    pub fn prevent_default(&self) {
        if self.kind == NotificationEventKind::Click {
            self.default_prevented.set(true);
        }
    }

    /// Whether a listener called [`prevent_default`](Self::prevent_default).
    pub fn default_prevented(&self) -> bool {
        self.default_prevented.get()
    }
}

type Listener = Rc<dyn Fn(&NotificationEvent)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// Asked for; the desktop has not answered.
    Waiting,
    Shown,
    /// Gone, or never shown.
    Ended,
}

struct Inner {
    key: u64,
    title: String,
    options: NotificationOptions,
    state: Cell<State>,
    /// `close` was called while waiting.
    close_when_shown: Cell<bool>,
    /// The app closed it, and its `close` event is still to come.
    closing: Cell<bool>,
    listeners: RefCell<Vec<(NotificationEventKind, Listener)>>,
    /// The document and the window whose code made it.
    document: Option<Weak<DocumentInner>>,
    window: Option<WindowHandle>,
}

/// A desktop notification: the web's `Notification`. Copies are the same
/// notification.
///
/// Dropping it does not close it, and its listeners stay while it is there.
#[derive(Clone)]
pub struct Notification {
    inner: Rc<Inner>,
}

impl std::fmt::Debug for Notification {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Notification")
            .field("title", &self.inner.title)
            .field("options", &self.inner.options)
            .field("state", &self.inner.state.get())
            .finish_non_exhaustive()
    }
}

impl PartialEq for Notification {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.inner, &other.inner)
    }
}

impl Eq for Notification {}

impl Notification {
    /// Show a notification. `show` or `error` says later what came of it;
    /// without permission it is `error`.
    ///
    /// Fails with a `TypeError` for `renotify` without a tag, as the
    /// constructor does on the web.
    pub fn new(
        title: impl Into<String>,
        options: NotificationOptions,
    ) -> Result<Self, DomException> {
        static NEXT_KEY: AtomicU64 = AtomicU64::new(1);
        if options.renotify && options.tag.is_empty() {
            return Err(DomException::TYPE);
        }
        let key = NEXT_KEY.fetch_add(1, Ordering::Relaxed);
        let notification = Self {
            inner: Rc::new(Inner {
                key,
                title: title.into(),
                options,
                state: Cell::new(State::Waiting),
                close_when_shown: Cell::new(false),
                closing: Cell::new(false),
                listeners: RefCell::default(),
                document: crate::context::current_document_weak(),
                window: window::current(),
            }),
        };
        CENTER.with_borrow_mut(|center| center.waiting.push(notification.clone()));
        match desk() {
            Desk::Headless => queue(move || show_headless(key)),
            Desk::Native(notifier) => notifier.show(key, notification.request()),
            Desk::Missing(reason) => queue(move || {
                happened(key, platform::NotificationEvent::Failed(reason));
            }),
        }
        Ok(notification)
    }

    /// Whether the app may show notifications now.
    ///
    /// On Linux this is `Default` in every run of the app until
    /// [`request_permission`](Self::request_permission) has found the
    /// desktop's notification service.
    pub fn permission() -> NotificationPermission {
        match desk() {
            Desk::Headless => CENTER.with_borrow(|center| center.headless.permission),
            Desk::Native(notifier) => notifier.permission().into(),
            Desk::Missing(_) => NotificationPermission::Denied,
        }
    }

    /// Ask for permission to show notifications. Call it each time the app
    /// starts to use them.
    ///
    /// Neither Windows nor a Linux desktop asks the user a question, so the
    /// answer comes at once: `Granted`, unless the user turned the app's
    /// notifications off in the system's settings or the desktop has none.
    /// On Windows this also registers the app for the user where no
    /// installer has; see the [module's page](self).
    pub fn request_permission() -> impl Future<Output = NotificationPermission> {
        enum Asked {
            Answered(NotificationPermission),
            Waiting(std::sync::mpsc::Receiver<platform::NotificationPermission>),
        }
        let asked = match desk() {
            Desk::Headless => Asked::Answered(CENTER.with_borrow_mut(|center| {
                let headless = &mut center.headless;
                if headless.permission == NotificationPermission::Default {
                    headless.permission = headless.answer;
                }
                headless.permission
            })),
            Desk::Native(notifier) => Asked::Waiting(notifier.request_permission()),
            Desk::Missing(_) => Asked::Answered(NotificationPermission::Denied),
        };
        async move {
            match asked {
                Asked::Answered(permission) => permission,
                Asked::Waiting(answer) => {
                    crate::task::spawn_blocking(move || {
                        answer
                            .recv()
                            .map_or(NotificationPermission::Denied, Into::into)
                    })
                    .await
                }
            }
        }
    }

    /// Close the notification and fire `close`. One that the desktop has not
    /// shown yet closes as soon as it has.
    pub fn close(&self) {
        match self.inner.state.get() {
            State::Waiting => self.inner.close_when_shown.set(true),
            State::Shown => {
                let key = self.inner.key;
                self.inner.state.set(State::Ended);
                self.inner.closing.set(true);
                CENTER.with_borrow_mut(|center| take(&mut center.shown, key));
                if let Desk::Native(notifier) = desk() {
                    notifier.close(key);
                }
                let closed = self.clone();
                crate::task::spawn_local_unscoped(async move {
                    closed.fire(NotificationEventKind::Close, None);
                })
                .detach();
            }
            State::Ended => {}
        }
    }

    /// Run `listener` when the desktop has taken the notification.
    pub fn on_show(&self, listener: impl Fn(&NotificationEvent) + 'static) {
        self.on(NotificationEventKind::Show, listener);
    }

    /// Run `listener` when the user clicks the notification. Afterwards the
    /// window that made it comes to the front, unless the listener calls
    /// [`NotificationEvent::prevent_default`].
    pub fn on_click(&self, listener: impl Fn(&NotificationEvent) + 'static) {
        self.on(NotificationEventKind::Click, listener);
    }

    /// Run `listener` when the notification could not be shown.
    pub fn on_error(&self, listener: impl Fn(&NotificationEvent) + 'static) {
        self.on(NotificationEventKind::Error, listener);
    }

    /// Run `listener` when the notification is gone: the user dismissed it,
    /// another one replaced it, or the app closed it.
    pub fn on_close(&self, listener: impl Fn(&NotificationEvent) + 'static) {
        self.on(NotificationEventKind::Close, listener);
    }

    /// Add a listener. Each call adds one, and they run in that order. Events
    /// come from the UI thread's queue, so a listener added right after
    /// [`new`](Self::new) misses none.
    ///
    /// It outlives the component that adds it. A signal it uses has to live
    /// as long: create it outside the component, or close the notification in
    /// [`on_cleanup`](crate::on_cleanup).
    pub fn on(&self, kind: NotificationEventKind, listener: impl Fn(&NotificationEvent) + 'static) {
        // Nothing happens to a notification that is gone.
        if self.inner.state.get() != State::Ended || self.inner.closing.get() {
            self.inner
                .listeners
                .borrow_mut()
                .push((kind, Rc::new(listener)));
        }
    }

    /// The title.
    pub fn title(&self) -> &str {
        &self.inner.title
    }

    /// The text below the title.
    pub fn body(&self) -> &str {
        &self.inner.options.body
    }

    /// The image beside the text.
    pub fn icon(&self) -> Option<&Image> {
        self.inner.options.icon.as_ref()
    }

    /// The tag, or an empty string.
    pub fn tag(&self) -> &str {
        &self.inner.options.tag
    }

    /// Whether it alerts the user again when it replaces another.
    pub fn renotify(&self) -> bool {
        self.inner.options.renotify
    }

    /// Whether it makes no sound; `None` leaves it to the desktop.
    pub fn silent(&self) -> Option<bool> {
        self.inner.options.silent
    }

    /// Whether it stays on the screen until the user acts.
    pub fn require_interaction(&self) -> bool {
        self.inner.options.require_interaction
    }

    fn request(&self) -> platform::NotificationRequest {
        let options = &self.inner.options;
        platform::NotificationRequest {
            title: self.inner.title.clone(),
            body: options.body.clone(),
            icon: options.icon.as_ref().and_then(icon_file),
            tag: options.tag.clone(),
            renotify: options.renotify,
            silent: options.silent == Some(true),
            require_interaction: options.require_interaction,
        }
    }

    /// Run the listeners of `kind`, as code of the document and the window
    /// that made the notification. They run without them when those are gone.
    fn fire(&self, kind: NotificationEventKind, reason: Option<String>) -> NotificationEvent {
        let event = NotificationEvent {
            kind,
            target: self.clone(),
            reason,
            default_prevented: Cell::new(false),
        };
        // A listener may add listeners.
        let listeners: Vec<Listener> = self
            .inner
            .listeners
            .borrow()
            .iter()
            .filter(|(listened, _)| *listened == kind)
            .map(|(_, listener)| listener.clone())
            .collect();
        let document = self
            .inner
            .document
            .as_ref()
            .and_then(Weak::upgrade)
            .map(|inner| Document { inner });
        let context = || format!("the `{}` listener of a notification", kind.name());
        for listener in listeners {
            let run = || match &document {
                Some(document) => {
                    crate::context::run_callback(document, context, || listener(&event));
                }
                None => {
                    crate::panics::guard(None, context, || {
                        crate::runtime::unowned(|| listener(&event))
                    });
                }
            };
            match self.open_window() {
                Some(window) => window::with_current(window.key(), run),
                None => run(),
            }
        }
        if matches!(
            kind,
            NotificationEventKind::Error | NotificationEventKind::Close
        ) {
            // The last event. A listener may hold the notification itself.
            self.inner.closing.set(false);
            self.forget_listeners();
        }
        event
    }

    fn forget_listeners(&self) {
        drop(self.inner.listeners.take());
    }

    fn open_window(&self) -> Option<&WindowHandle> {
        self.inner.window.as_ref().filter(|window| window.is_open())
    }

    /// Bring the app's window to the front: the one that made this, or the
    /// app's first when a task did or that one is closed.
    fn focus_window(&self) {
        let first = || window::all().into_iter().next();
        let Some(window) = self.open_window().cloned().or_else(first) else {
            return;
        };
        if window.state().is_some_and(|state| state.minimized) {
            window.restore();
        }
        window.focus();
    }
}

/// The notifications of this thread's app.
#[derive(Default)]
struct Center {
    /// The app the event loop runs, once it runs.
    app: Option<platform::NotificationApp>,
    notifier: Option<Rc<platform::Notifier>>,
    waiting: Vec<Notification>,
    /// The standard's "list of notifications".
    shown: Vec<Notification>,
    headless: Headless,
}

impl Drop for Center {
    fn drop(&mut self) {
        for notification in self.waiting.iter().chain(&self.shown) {
            notification.forget_listeners();
        }
    }
}

/// The desktop of a headless app.
struct Headless {
    permission: NotificationPermission,
    /// What the user answers when asked.
    answer: NotificationPermission,
}

impl Default for Headless {
    fn default() -> Self {
        Self {
            permission: NotificationPermission::Default,
            answer: NotificationPermission::Granted,
        }
    }
}

thread_local! {
    static CENTER: RefCell<Center> = RefCell::default();
}

/// Who shows this thread's notifications.
enum Desk {
    Headless,
    Native(Rc<platform::Notifier>),
    /// Nobody, and why.
    Missing(String),
}

fn desk() -> Desk {
    if crate::shell::keeps_opened() {
        return Desk::Headless;
    }
    CENTER.with_borrow_mut(|center| {
        if let Some(notifier) = &center.notifier {
            return Desk::Native(notifier.clone());
        }
        let Some(app) = center.app.clone() else {
            return Desk::Missing(
                "no app with an id runs on this thread: start it with `App::new(id)`".into(),
            );
        };
        let queue = crate::task::ui_queue();
        let listener: platform::Listener = Arc::new(move |key, event| {
            queue.push_job(Box::new(move || happened(key, event)));
        });
        match platform::Notifier::start(app, listener) {
            Ok(notifier) => {
                let notifier = Rc::new(notifier);
                center.notifier = Some(notifier.clone());
                Desk::Native(notifier)
            }
            Err(reason) => Desk::Missing(reason),
        }
    })
}

/// Run `job` from the UI thread's queue.
fn queue(job: impl FnOnce() + Send + 'static) {
    crate::task::ui_queue().push_job(Box::new(job));
}

fn take(list: &mut Vec<Notification>, key: u64) -> Option<Notification> {
    let index = list
        .iter()
        .position(|notification| notification.inner.key == key)?;
    Some(list.remove(index))
}

/// The standard's steps for what the desktop reports: show, activate and
/// close a non-persistent notification.
fn happened(key: u64, event: platform::NotificationEvent) {
    match event {
        platform::NotificationEvent::Shown => {
            let shown = CENTER.with_borrow_mut(|center| {
                let new = take(&mut center.waiting, key)?;
                let old = center
                    .shown
                    .iter_mut()
                    .find(|old| !new.tag().is_empty() && old.tag() == new.tag());
                let replaced = match old {
                    Some(old) => Some(std::mem::replace(old, new.clone())),
                    None => {
                        center.shown.push(new.clone());
                        None
                    }
                };
                Some((new, replaced))
            });
            let Some((new, replaced)) = shown else {
                return;
            };
            new.inner.state.set(State::Shown);
            if let Some(replaced) = replaced {
                replaced.inner.state.set(State::Ended);
                replaced.fire(NotificationEventKind::Close, None);
            }
            new.fire(NotificationEventKind::Show, None);
            if new.inner.close_when_shown.get() {
                new.close();
            }
        }
        platform::NotificationEvent::Failed(reason) => {
            let failed = CENTER.with_borrow_mut(|center| {
                take(&mut center.waiting, key).or_else(|| take(&mut center.shown, key))
            });
            if let Some(failed) = failed {
                failed.inner.state.set(State::Ended);
                failed.fire(NotificationEventKind::Error, Some(reason));
            }
        }
        platform::NotificationEvent::Clicked => {
            let clicked = CENTER.with_borrow(|center| {
                center
                    .shown
                    .iter()
                    .find(|shown| shown.inner.key == key)
                    .cloned()
            });
            if let Some(clicked) = clicked {
                let event = clicked.fire(NotificationEventKind::Click, None);
                if !event.default_prevented() {
                    clicked.focus_window();
                }
            }
        }
        platform::NotificationEvent::Closed => {
            let closed = CENTER.with_borrow_mut(|center| take(&mut center.shown, key));
            if let Some(closed) = closed {
                closed.inner.state.set(State::Ended);
                closed.fire(NotificationEventKind::Close, None);
            }
        }
    }
}

/// `image` as a file that both desktops can read.
fn icon_file(image: &Image) -> Option<platform::NotificationIcon> {
    let extension = match image.mime_type() {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        _ => return None,
    };
    Some(platform::NotificationIcon {
        file_name: format!("{}.{extension}", image.digest()),
        bytes: image.bytes().into(),
    })
}

/// The event loop is about to run this app.
pub(crate) fn app_started(id: Option<&str>, name: &str, icon: Option<&Image>) {
    CENTER.with_borrow_mut(|center| {
        center.app = id.map(|id| platform::NotificationApp {
            id: id.to_owned(),
            name: name.to_owned(),
            icon: icon.and_then(icon_file),
        });
    });
}

/// The event loop has ended. The notifications stay on the desktop.
pub(crate) fn app_ended() {
    // Dropping a notifier waits for it, and dropping a listener runs code of
    // the app, so both happen outside the borrow.
    drop(CENTER.take());
}

/// The thread's last headless app is gone.
pub(crate) fn forget_headless() {
    // It can go after this thread's locals.
    let _ = CENTER.try_with(|center| drop(center.take()));
}

/// The headless desktop shows a notification.
fn show_headless(key: u64) {
    let permission = CENTER.with_borrow(|center| center.headless.permission);
    happened(
        key,
        if permission == NotificationPermission::Granted {
            platform::NotificationEvent::Shown
        } else {
            platform::NotificationEvent::Failed("the permission is not `Granted`".into())
        },
    );
}

#[cfg(feature = "testing")]
pub(crate) mod headless {
    //! What `TestApp` does as the user.

    use super::*;

    pub(crate) fn set_permission(permission: NotificationPermission) {
        CENTER.with_borrow_mut(|center| center.headless.permission = permission);
    }

    pub(crate) fn set_answer(answer: NotificationPermission) {
        CENTER.with_borrow_mut(|center| center.headless.answer = answer);
    }

    pub(crate) fn shown() -> Vec<Notification> {
        CENTER.with_borrow(|center| center.shown.clone())
    }

    /// The user clicks `notification`, which removes it, as on a desktop.
    pub(crate) fn click(notification: &Notification) {
        let key = shown_key(notification);
        queue(move || happened(key, platform::NotificationEvent::Clicked));
        queue(move || happened(key, platform::NotificationEvent::Closed));
    }

    /// The user dismisses `notification`.
    pub(crate) fn dismiss(notification: &Notification) {
        let key = shown_key(notification);
        queue(move || happened(key, platform::NotificationEvent::Closed));
    }

    #[track_caller]
    fn shown_key(notification: &Notification) -> u64 {
        assert!(
            notification.inner.state.get() == State::Shown,
            "the notification {:?} is not on the desktop",
            notification.title()
        );
        notification.inner.key
    }
}

#[cfg(test)]
#[path = "notification_tests.rs"]
mod tests;
