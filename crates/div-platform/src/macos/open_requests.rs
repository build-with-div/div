//! Files and links that the user opens with the app: in the Finder, on the
//! Dock's icon, with `open`, or a link whose scheme the app has.
//!
//! macOS starts the app once and sends an Apple event for what it is to open,
//! also for the file that started it. That one arrives while the app starts,
//! so the handlers have to be there when AppKit has installed its own and
//! before it reads the first event: at
//! `NSApplicationWillFinishLaunchingNotification`.

use crate::OpenRequest;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::NSApplicationWillFinishLaunchingNotification;
use objc2_foundation::{
    NSAppleEventDescriptor, NSAppleEventManager, NSNotification, NSNotificationCenter,
};
use std::path::PathBuf;
use std::ptr::NonNull;

/// The codes of the two events, which Apple's "Apple Events Programming Guide"
/// and the header `AppleEvents.h` list: `kCoreEventClass` with
/// `kAEOpenDocuments`, and `kInternetEventClass` with `kAEGetURL`.
const OPEN_DOCUMENTS: (u32, u32) = (code(b"aevt"), code(b"odoc"));
const GET_URL: (u32, u32) = (code(b"GURL"), code(b"GURL"));
/// `keyDirectObject`, what the event is about.
const DIRECT_OBJECT: u32 = code(b"----");

const fn code(name: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*name)
}

type Notify = Box<dyn Fn(Vec<OpenRequest>)>;

define_class!(
    // SAFETY:
    // - `NSObject` has no requirements for its subclasses.
    // - `OpenHandler` does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Notify]
    struct OpenHandler;

    impl OpenHandler {
        // SAFETY: the event manager calls its handlers with the event and the
        // reply, two descriptors, and expects no result.
        #[unsafe(method(openDocuments:reply:))]
        fn open_documents(&self, event: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
            let files = direct_object(event).map_or_else(Vec::new, |object| {
                each(&object).filter_map(|item| file(&item)).collect()
            });
            self.tell(files);
        }

        // SAFETY: as above.
        #[unsafe(method(getUrl:reply:))]
        fn get_url(&self, event: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
            let links = direct_object(event)
                .and_then(|object| object.stringValue())
                .map(|link| OpenRequest::Link(link.to_string()));
            self.tell(links.into_iter().collect());
        }
    }
);

impl OpenHandler {
    fn tell(&self, requests: Vec<OpenRequest>) {
        if !requests.is_empty() {
            (self.ivars())(requests);
        }
    }
}

fn direct_object(event: &NSAppleEventDescriptor) -> Option<Retained<NSAppleEventDescriptor>> {
    // SAFETY: the keyword is a `FourCharCode`, a 32-bit integer.
    unsafe { msg_send![event, paramDescriptorForKeyword: DIRECT_OBJECT] }
}

/// The items of a list, which count from one, or the one thing that is none.
fn each(
    object: &Retained<NSAppleEventDescriptor>,
) -> impl Iterator<Item = Retained<NSAppleEventDescriptor>> + '_ {
    let count = object.numberOfItems();
    let single = (count == 0).then(|| object.clone());
    (1..=count)
        .filter_map(|index| object.descriptorAtIndex(index))
        .chain(single)
}

/// A file's path. It is a file reference or an alias; both become a URL.
fn file(item: &NSAppleEventDescriptor) -> Option<OpenRequest> {
    let path = item.fileURLValue()?.path()?;
    Some(OpenRequest::File(PathBuf::from(path.to_string())))
}

/// Takes what the system asks the app to open until it is dropped.
pub(crate) struct OpenRequests {
    center: Retained<NSNotificationCenter>,
    observer: Retained<ProtocolObject<dyn NSObjectProtocol>>,
    /// The event manager does not keep its handler alive.
    _handler: Retained<OpenHandler>,
}

impl OpenRequests {
    /// Call `notify` for every request. This has to come before the event
    /// loop runs, which starts the app.
    pub(crate) fn take(notify: impl Fn(Vec<OpenRequest>) + 'static, mtm: MainThreadMarker) -> Self {
        let handler = OpenHandler::alloc(mtm).set_ivars(Box::new(notify) as Notify);
        // SAFETY: `init` of `NSObject` has this signature.
        let handler: Retained<OpenHandler> = unsafe { msg_send![super(handler), init] };
        let center = NSNotificationCenter::defaultCenter();
        let installed = handler.clone();
        let block = RcBlock::new(move |_: NonNull<NSNotification>| install(&installed));
        // SAFETY: AppKit defines the notification's name for the life of the
        // process. It is posted on the main thread, where the handler is from,
        // and without a queue the block runs where it is posted.
        let observer = unsafe {
            center.addObserverForName_object_queue_usingBlock(
                Some(NSApplicationWillFinishLaunchingNotification),
                None,
                None,
                &block,
            )
        };
        // A second event loop of the process finds the app started already.
        install(&handler);
        Self {
            center,
            observer,
            _handler: handler,
        }
    }
}

fn install(handler: &OpenHandler) {
    let manager = NSAppleEventManager::sharedAppleEventManager();
    for ((class, id), method) in [
        (OPEN_DOCUMENTS, sel!(openDocuments:reply:)),
        (GET_URL, sel!(getUrl:reply:)),
    ] {
        // SAFETY: the two codes are `FourCharCode`s, 32-bit integers, and
        // `handler` has both methods; `drop` takes it back while it lives.
        let () = unsafe {
            msg_send![
                &*manager,
                setEventHandler: handler,
                andSelector: method,
                forEventClass: class,
                andEventID: id,
            ]
        };
    }
}

impl Drop for OpenRequests {
    fn drop(&mut self) {
        // SAFETY: `observer` is what this center returned for the block.
        unsafe { self.center.removeObserver((*self.observer).as_ref()) };
        let manager = NSAppleEventManager::sharedAppleEventManager();
        for (class, id) in [OPEN_DOCUMENTS, GET_URL] {
            // SAFETY: as in `install`.
            let () = unsafe {
                msg_send![&*manager, removeEventHandlerForEventClass: class, andEventID: id]
            };
        }
    }
}
