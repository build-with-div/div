//! The system's request to quit: Quit in the Dock's menu, a logout, or a script.
//!
//! macOS sends it as an Apple event. AppKit's own answer ends the process at
//! once, without asking the windows, so the runtime takes the event itself.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_foundation::NSAppleEventManager;

/// `kCoreEventClass` and `kAEQuitApplication`, the codes Apple's "Apple Events
/// Programming Guide" lists for the event every app gets.
const CORE_EVENT_CLASS: u32 = u32::from_be_bytes(*b"aevt");
const QUIT_APPLICATION: u32 = u32::from_be_bytes(*b"quit");

define_class!(
    // SAFETY:
    // - `NSObject` has no requirements for its subclasses.
    // - `QuitHandler` does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Box<dyn Fn()>]
    struct QuitHandler;

    impl QuitHandler {
        // SAFETY: the event manager calls its handlers with the event and
        // the reply, two objects, and expects no result.
        #[unsafe(method(quit:reply:))]
        fn quit(&self, _event: &AnyObject, _reply: &AnyObject) {
            (self.ivars())();
        }
    }
);

/// Takes the system's requests to quit until it is dropped.
pub(crate) struct QuitRequests {
    manager: Retained<NSAppleEventManager>,
    /// The manager does not keep its handler alive.
    _handler: Retained<QuitHandler>,
}

impl QuitRequests {
    /// Call `notify` for every request. AppKit installs its own answer while
    /// the app starts, so this has to come after that.
    pub(crate) fn take(notify: impl Fn() + 'static, mtm: MainThreadMarker) -> Self {
        let handler = QuitHandler::alloc(mtm).set_ivars(Box::new(notify));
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
        Self {
            manager,
            _handler: handler,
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
