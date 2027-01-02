//! Notifications through the system's `UNUserNotificationCenter`.
//!
//! macOS knows an app that shows them by its bundle, so only a program in an
//! `.app` folder has any: `div build` makes one. In a program without a
//! bundle, such as one that `cargo run` starts, the permission is denied and
//! every notification fails with a reason.
//!
//! The crate has no bindings for the framework. The few messages it needs are
//! written out here, as Apple documents them:
//! <https://developer.apple.com/documentation/usernotifications>.

use super::{
    icon_file, Command, Desktop, NotificationApp, NotificationEvent, NotificationPermission,
    NotificationRequest,
};
use block2::{DynBlock, RcBlock};
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject};
use objc2::{class, define_class, msg_send, sel, AnyThread, DefinedClass};
use objc2_foundation::{NSArray, NSBundle, NSError, NSString, NSURL};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[link(name = "UserNotifications", kind = "framework")]
extern "C" {}

/// How long macOS may take to say what the user's settings are, or to take a
/// notification. The user's answer to a question has no limit.
const ANSWER_LIMIT: Duration = Duration::from_secs(5);

// `UNAuthorizationOptions`.
const ASK_FOR_SOUND: usize = 1 << 1;
const ASK_FOR_ALERT: usize = 1 << 2;
// `UNNotificationPresentationOptions`: what to do while the app is in front.
const PRESENT_SOUND: usize = 1 << 1;
const PRESENT_LIST: usize = 1 << 3;
const PRESENT_BANNER: usize = 1 << 4;
/// `UNNotificationCategoryOptionCustomDismissAction`: say when the user
/// dismisses one.
const SAY_DISMISSED: usize = 1;
/// `UNNotificationInterruptionLevelPassive`: into the list, without a banner.
const PASSIVE: usize = 0;

/// The category that all of Div's notifications are in.
const CATEGORY: &str = "div";

/// The identifiers of the two answers a notification without buttons has.
const OPENED: &str = "com.apple.UNNotificationDefaultActionIdentifier";
const DISMISSED: &str = "com.apple.UNNotificationDismissActionIdentifier";

const NO_BUNDLE: &str = "macOS shows notifications only for an app in an .app folder, \
     which `div build` makes";

type Center = Retained<AnyObject>;

/// The app's notification center, if it has a bundle. macOS ends a program
/// without one that asks for it.
fn center() -> Option<Center> {
    NSBundle::mainBundle().bundleIdentifier()?;
    // SAFETY: the method takes nothing and returns the one center, which is
    // never null in a bundle.
    unsafe { msg_send![class!(UNUserNotificationCenter), currentNotificationCenter] }
}

define_class!(
    // SAFETY:
    // - `NSObject` has no requirements for its subclasses.
    // - `NotificationDelegate` does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[ivars = Mutex<Sender<Command<System>>>]
    struct NotificationDelegate;

    impl NotificationDelegate {
        /// Without this nothing appears while the app is in front.
        // SAFETY: the signature is that of
        // `UNUserNotificationCenterDelegate`, whose block takes the options.
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &AnyObject,
            _notification: &AnyObject,
            present: &DynBlock<dyn Fn(usize)>,
        ) {
            present.call((PRESENT_SOUND | PRESENT_LIST | PRESENT_BANNER,));
        }

        // SAFETY: as above; the block takes nothing.
        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive(
            &self,
            _center: &AnyObject,
            response: &AnyObject,
            done: &DynBlock<dyn Fn()>,
        ) {
            // SAFETY: a response has a notification, that one a request, and
            // the request and the response have these strings.
            let (id, action): (Retained<NSString>, Retained<NSString>) = unsafe {
                let notification: Retained<AnyObject> = msg_send![response, notification];
                let request: Retained<AnyObject> = msg_send![&notification, request];
                (
                    msg_send![&request, identifier],
                    msg_send![response, actionIdentifier],
                )
            };
            self.report(&id.to_string(), &action.to_string());
            done.call(());
        }
    }
);

impl NotificationDelegate {
    fn new(commands: Sender<Command<System>>) -> Retained<Self> {
        let delegate = Self::alloc().set_ivars(Mutex::new(commands));
        // SAFETY: `init` of `NSObject` has this signature.
        unsafe { msg_send![super(delegate), init] }
    }

    fn report(&self, id: &str, action: &str) {
        let commands = self.ivars().lock().unwrap_or_else(|e| e.into_inner());
        for event in events(action) {
            // The notifier may have ended.
            let _ = commands.send(Command::Happened(id.to_owned(), event.clone()));
        }
    }
}

/// What an action says. macOS removes a notification that the user clicked.
fn events(action: &str) -> &'static [NotificationEvent] {
    match action {
        OPENED => &[NotificationEvent::Clicked, NotificationEvent::Closed],
        DISMISSED => &[NotificationEvent::Closed],
        _ => &[],
    }
}

pub(super) struct System {
    /// None in a program without a bundle.
    center: Option<Center>,
    /// The center doesn't keep it alive.
    _delegate: Option<Retained<NotificationDelegate>>,
    icons: PathBuf,
}

impl System {
    pub(super) fn new(_: NotificationApp, icons: PathBuf, commands: Sender<Command<Self>>) -> Self {
        let center = center();
        let delegate = center.as_deref().map(|center| {
            let delegate = NotificationDelegate::new(commands);
            // SAFETY: the delegate lives as long as `System`, and its weak
            // reference is cleared by the runtime. The category's arrays are
            // empty, and the set holds one category.
            unsafe {
                let _: () = msg_send![center, setDelegate: &*delegate];
                let none = NSArray::<NSString>::new();
                let category: Retained<AnyObject> = msg_send![
                    class!(UNNotificationCategory),
                    categoryWithIdentifier: &*NSString::from_str(CATEGORY),
                    actions: &*none,
                    intentIdentifiers: &*none,
                    options: SAY_DISMISSED,
                ];
                let categories: Retained<AnyObject> =
                    msg_send![class!(NSSet), setWithObject: &*category];
                let _: () = msg_send![center, setNotificationCategories: &*categories];
            }
            delegate
        });
        Self {
            center,
            _delegate: delegate,
            icons,
        }
    }

    /// The picture as an attachment. macOS moves the file away, so it gets a
    /// copy of its own.
    fn attachment(&self, id: &str, request: &NotificationRequest) -> Option<Retained<AnyObject>> {
        let file = icon_file(&self.icons, request.icon.as_ref()?).ok()?;
        let mut copy = self.icons.join(id);
        copy.set_extension(file.extension()?);
        std::fs::copy(&file, &copy).ok()?;
        let url = NSURL::fileURLWithPath(&NSString::from_str(copy.to_str()?));
        // SAFETY: the options may be null, and so may the place for an error.
        let attachment: Option<Retained<AnyObject>> = unsafe {
            msg_send![
                class!(UNNotificationAttachment),
                attachmentWithIdentifier: &*NSString::from_str("icon"),
                URL: &*url,
                options: std::ptr::null::<AnyObject>(),
                error: std::ptr::null_mut::<*mut NSError>(),
            ]
        };
        if attachment.is_none() {
            let _ = std::fs::remove_file(&copy);
        }
        attachment
    }
}

impl Desktop for System {
    /// The identifier that the app gave it.
    type Id = String;
    type Shown = String;

    /// Ask the user, who answers once. After that the answer is the one in
    /// the system's settings.
    fn request_permission(&mut self) -> NotificationPermission {
        let Some(center) = &self.center else {
            return NotificationPermission::Denied;
        };
        match settings(center) {
            Some(NotificationPermission::Default) | None => {}
            Some(answered) => return answered,
        }
        let (sender, answer) = channel();
        let answered = RcBlock::new(move |granted: Bool, _error: *mut NSError| {
            let _ = sender.send(granted.as_bool());
        });
        // SAFETY: the block has the signature of the method's handler. The
        // center copies it.
        unsafe {
            let _: () = msg_send![
                center,
                requestAuthorizationWithOptions: ASK_FOR_SOUND | ASK_FOR_ALERT,
                completionHandler: &*answered,
            ];
        }
        drop(answered);
        match answer.recv() {
            Ok(true) => NotificationPermission::Granted,
            _ => NotificationPermission::Denied,
        }
    }

    fn show(
        &mut self,
        key: u64,
        request: &NotificationRequest,
        replaced: Option<&String>,
    ) -> Result<String, String> {
        let center = self.center.as_ref().ok_or(NO_BUNDLE)?;
        if settings(center) != Some(NotificationPermission::Granted) {
            return Err("the user has not allowed this app's notifications".into());
        }
        // One with the identifier of another takes its place.
        let id = replaced.cloned().unwrap_or_else(|| new_id(key));
        let quiet = replaced.is_some() && !request.renotify;
        let (sender, answer) = channel();
        let taken = RcBlock::new(move |error: *mut NSError| {
            // SAFETY: the error is null or one that lives during the call.
            let error = unsafe { error.as_ref() };
            let _ = sender.send(error.map(|error| error.localizedDescription().to_string()));
        });
        // SAFETY: these are the initializers and properties of the
        // framework's classes with the types that Apple documents, and the
        // block is the method's handler, which the center copies.
        unsafe {
            let content: Allocated<AnyObject> =
                msg_send![class!(UNMutableNotificationContent), alloc];
            let content: Retained<AnyObject> = msg_send![content, init];
            let _: () = msg_send![&content, setTitle: &*NSString::from_str(&request.title)];
            let _: () = msg_send![&content, setBody: &*NSString::from_str(&request.body)];
            let _: () = msg_send![&content, setCategoryIdentifier: &*NSString::from_str(CATEGORY)];
            if !request.silent && !quiet {
                let class: &AnyClass = class!(UNNotificationSound);
                let sound: Retained<AnyObject> = msg_send![class, defaultSound];
                let _: () = msg_send![&content, setSound: &*sound];
            }
            // Since macOS 12.
            let level = sel!(setInterruptionLevel:);
            let has_levels: bool = msg_send![&content, respondsToSelector: level];
            if quiet && has_levels {
                let _: () = msg_send![&content, setInterruptionLevel: PASSIVE];
            }
            if let Some(attachment) = self.attachment(&id, request) {
                let attachments: Retained<AnyObject> =
                    msg_send![class!(NSArray), arrayWithObject: &*attachment];
                let _: () = msg_send![&content, setAttachments: &*attachments];
            }
            let request: Retained<AnyObject> = msg_send![
                class!(UNNotificationRequest),
                requestWithIdentifier: &*NSString::from_str(&id),
                content: &*content,
                trigger: std::ptr::null::<AnyObject>(),
            ];
            let _: () = msg_send![
                center,
                addNotificationRequest: &*request,
                withCompletionHandler: &*taken,
            ];
        }
        match answer.recv_timeout(ANSWER_LIMIT) {
            Ok(None) => Ok(id),
            Ok(Some(reason)) => Err(reason),
            Err(_) => Err("macOS does not answer".into()),
        }
    }

    fn close(&mut self, shown: String) {
        if let Some(center) = &self.center {
            let ids = NSArray::from_retained_slice(&[NSString::from_str(&shown)]);
            // SAFETY: both take an array of strings.
            unsafe {
                let _: () =
                    msg_send![center, removePendingNotificationRequestsWithIdentifiers: &*ids];
                let _: () = msg_send![center, removeDeliveredNotificationsWithIdentifiers: &*ids];
            }
        }
    }

    fn id(shown: &String) -> String {
        shown.clone()
    }
}

/// An identifier that no notification of this or an earlier run has.
fn new_id(key: u64) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_nanos());
    format!("div-{}-{now:x}-{key}", std::process::id())
}

/// What the user has set, or `None` if macOS does not say.
fn settings(center: &AnyObject) -> Option<NotificationPermission> {
    let (sender, answer) = channel();
    let read = RcBlock::new(move |settings: *mut AnyObject| {
        // SAFETY: the center passes its settings, which have this property.
        let status: isize = unsafe { msg_send![settings, authorizationStatus] };
        let _ = sender.send(status);
    });
    // SAFETY: the block has the signature of the method's handler. The center
    // copies it, and calls it on a thread of its own.
    unsafe {
        let _: () = msg_send![center, getNotificationSettingsWithCompletionHandler: &*read];
    }
    answer.recv_timeout(ANSWER_LIMIT).ok().map(permission_of)
}

/// A `UNAuthorizationStatus`.
fn permission_of(status: isize) -> NotificationPermission {
    match status {
        0 => NotificationPermission::Default,
        1 => NotificationPermission::Denied,
        // Authorized, or provisional: quietly, until the user decides.
        _ => NotificationPermission::Granted,
    }
}

pub(super) fn permission(_id: &str) -> Option<NotificationPermission> {
    match center() {
        Some(center) => settings(&center),
        None => Some(NotificationPermission::Denied),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A test program has no bundle. Asking the system all the same would end
    /// the program.
    #[test]
    fn a_program_without_a_bundle_shows_none_and_says_why() {
        let app = NotificationApp {
            id: "dev.example.notes".into(),
            name: "Notes".into(),
            icon: None,
        };
        let mut system = System::new(app, std::env::temp_dir(), channel().0);
        assert_eq!(system.request_permission(), NotificationPermission::Denied);
        assert_eq!(permission(""), Some(NotificationPermission::Denied));
        let refused = system.show(1, &NotificationRequest::default(), None);
        assert_eq!(refused, Err(NO_BUNDLE.to_owned()));
        system.close("nothing".into());
    }

    #[test]
    fn answers_and_settings_have_the_meaning_of_the_web() {
        use NotificationEvent::{Clicked, Closed};
        assert_eq!(events(OPENED), [Clicked, Closed]);
        assert_eq!(events(DISMISSED), [Closed]);
        assert!(events("other").is_empty());
        let statuses = [0, 1, 2, 3].map(permission_of);
        use NotificationPermission::{Default, Denied, Granted};
        assert_eq!(statuses, [Default, Denied, Granted, Granted]);
        assert_ne!(new_id(1), new_id(1));
    }
}
