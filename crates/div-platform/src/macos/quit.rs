//! The system's request to quit: Quit in the Dock's menu, a logout, or a script.
//!
//! macOS sends it as an Apple event. AppKit's own answer ends the process at
//! once, without asking the windows, so the runtime takes the event itself.
//! The windows answer later, when the event loop has asked them, so the event
//! is suspended until then. If one of them stays, its sender hears that the
//! user canceled, and macOS gives up a logout at once instead of waiting.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_foundation::{
    NSAppleEventDescriptor, NSAppleEventManager, NSAppleEventManagerSuspensionID,
};
use std::cell::RefCell;

/// `kCoreEventClass` and `kAEQuitApplication`, the codes Apple's "Apple Events
/// Programming Guide" lists for the event every app gets.
const CORE_EVENT_CLASS: u32 = u32::from_be_bytes(*b"aevt");
const QUIT_APPLICATION: u32 = u32::from_be_bytes(*b"quit");
/// `keyErrorNumber`, where a reply says what went wrong, and
/// `userCanceledErr`, which is no failure but an answer.
const ERROR_NUMBER: u32 = u32::from_be_bytes(*b"errn");
const USER_CANCELED: i32 = -128;

struct Requests {
    notify: Box<dyn Fn()>,
    /// Those without an answer yet.
    waiting: RefCell<Vec<NSAppleEventManagerSuspensionID>>,
}

define_class!(
    // SAFETY:
    // - `NSObject` has no requirements for its subclasses.
    // - `QuitHandler` does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Requests]
    struct QuitHandler;

    impl QuitHandler {
        // SAFETY: the event manager calls its handlers with the event and
        // the reply, two objects, and expects no result.
        #[unsafe(method(quit:reply:))]
        fn quit(&self, _event: &AnyObject, _reply: &AnyObject) {
            let manager = NSAppleEventManager::sharedAppleEventManager();
            let suspended = manager.suspendCurrentAppleEvent();
            if !suspended.is_null() {
                self.ivars().waiting.borrow_mut().push(suspended);
            }
            (self.ivars().notify)();
        }
    }
);

/// Takes the system's requests to quit until it is dropped.
pub(crate) struct QuitRequests {
    manager: Retained<NSAppleEventManager>,
    /// The manager does not keep its handler alive.
    handler: Retained<QuitHandler>,
}

impl QuitRequests {
    /// Call `notify` for every request. AppKit installs its own answer while
    /// the app starts, so this has to come after that.
    pub(crate) fn take(notify: impl Fn() + 'static, mtm: MainThreadMarker) -> Self {
        let handler = QuitHandler::alloc(mtm).set_ivars(Requests {
            notify: Box::new(notify),
            waiting: RefCell::default(),
        });
        // SAFETY: `init` of `NSObject` has this signature.
        let handler: Retained<QuitHandler> = unsafe { msg_send![super(handler), init] };
        let manager = NSAppleEventManager::sharedAppleEventManager();
        // SAFETY: the two codes are `FourCharCode`s, 32-bit integers, and
        // `handler` has the method; `drop` takes it back while it lives.
        let () = unsafe {
            msg_send![
                &*manager,
                setEventHandler: &*handler,
                andSelector: sel!(quit:reply:),
                forEventClass: CORE_EVENT_CLASS,
                andEventID: QUIT_APPLICATION,
            ]
        };
        Self { manager, handler }
    }

    /// Say that the app stays open.
    pub(crate) fn refuse(&self) {
        for request in self.handler.ivars().waiting.take() {
            // SAFETY: the manager gave this identifier for an event that has
            // not been resumed, and it is not used again.
            unsafe {
                let reply = self.manager.replyAppleEventForSuspensionID(request);
                let canceled = NSAppleEventDescriptor::descriptorWithInt32(USER_CANCELED);
                // The keyword is a `FourCharCode`, a 32-bit integer.
                let () = msg_send![
                    &*reply,
                    setParamDescriptor: &*canceled,
                    forKeyword: ERROR_NUMBER,
                ];
                self.manager.resumeWithSuspensionID(request);
            }
        }
    }
}

impl Drop for QuitRequests {
    fn drop(&mut self) {
        // SAFETY: as in `take`.
        let () = unsafe {
            msg_send![
                &*self.manager,
                removeEventHandlerForEventClass: CORE_EVENT_CLASS,
                andEventID: QUIT_APPLICATION,
            ]
        };
    }
}
