//! Text that the system inserts without a key and without composing it first:
//! a character from the emoji picker (Control-Command-Space), and dictation.
//!
//! macOS hands every text to the view's `insertText:replacementRange:`. winit
//! has one, and passes on what ends a composition; text that comes with a key
//! it takes from the key. The rest stops there. So the two methods of winit's
//! view are wrapped: the rest goes to the runtime, and winit's own code runs
//! as before.
//!
//! The methods are those of the view's class, which all windows of the app
//! share, so they are wrapped once and the text arrives with its window.

use objc2::ffi::{class_getInstanceMethod, method_getImplementation, method_setImplementation};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Imp, Sel};
use objc2::{class, msg_send, sel};
use objc2_app_kit::NSView;
use objc2_foundation::{NSRange, NSString};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::OnceLock;

type KeyDown = unsafe extern "C-unwind" fn(&NSView, Sel, *mut AnyObject);
type InsertText = unsafe extern "C-unwind" fn(&NSView, Sel, *mut AnyObject, NSRange);
type Notify = Box<dyn Fn(*const c_void, String)>;

struct Wrapped {
    key_down: KeyDown,
    insert_text: InsertText,
}

static WINIT: OnceLock<Wrapped> = OnceLock::new();

thread_local! {
    static NOTIFY: RefCell<Option<Notify>> = const { RefCell::new(None) };
    /// Whether winit is handling a key, and the text belongs to it.
    static IN_A_KEY: Cell<bool> = const { Cell::new(false) };
}

/// Call `notify` with the view and the text from now on, on this thread.
pub(crate) fn watch(view: &NSView, notify: impl Fn(*const c_void, String) + 'static) {
    NOTIFY.set(Some(Box::new(notify)));
    WINIT.get_or_init(|| {
        // SAFETY: the wrappers have the signatures that AppKit documents for
        // `keyDown:` and `insertText:replacementRange:`. The view has both
        // methods, its own or its superclass's, and they are wrapped before
        // the view gets a key, on the one thread that uses views.
        unsafe {
            Wrapped {
                key_down: std::mem::transmute::<Imp, KeyDown>(wrap(
                    view,
                    sel!(keyDown:),
                    std::mem::transmute::<KeyDown, Imp>(key_down),
                )),
                insert_text: std::mem::transmute::<Imp, InsertText>(wrap(
                    view,
                    sel!(insertText:replacementRange:),
                    std::mem::transmute::<InsertText, Imp>(insert_text),
                )),
            }
        }
    });
}

/// Put `wrapper` in the place of the method that `view` has.
///
/// # Safety
///
/// `view` has a method `selector`, of `wrapper`'s signature.
unsafe fn wrap(view: &NSView, selector: Sel, wrapper: Imp) -> Imp {
    // SAFETY: the class is a live one, and the caller vouches for the method.
    unsafe {
        let method = class_getInstanceMethod(view.class(), selector);
        assert!(!method.is_null(), "winit's view has {selector:?}");
        let own = method_getImplementation(method).expect("a method has an implementation");
        method_setImplementation(method, wrapper);
        own
    }
}

unsafe extern "C-unwind" fn key_down(view: &NSView, selector: Sel, event: *mut AnyObject) {
    let outer = IN_A_KEY.replace(true);
    if let Some(winit) = WINIT.get() {
        // SAFETY: AppKit called with these arguments.
        unsafe { (winit.key_down)(view, selector, event) };
    }
    IN_A_KEY.set(outer);
}

unsafe extern "C-unwind" fn insert_text(
    view: &NSView,
    selector: Sel,
    text: *mut AnyObject,
    replaced: NSRange,
) {
    // SAFETY: every `NSTextInputClient` answers this, and winit's view is one.
    let composing: bool = unsafe { msg_send![view, hasMarkedText] };
    if let Some(winit) = WINIT.get() {
        // SAFETY: AppKit called with these arguments.
        unsafe { (winit.insert_text)(view, selector, text, replaced) };
    }
    if IN_A_KEY.get() {
        return;
    }
    if composing {
        // winit takes the next key for the one that ended the composition
        // and drops it. Here no key did, but a click on a candidate, or
        // dictation. This lets winit forget the composition.
        // SAFETY: as above.
        let _: () = unsafe { msg_send![view, unmarkText] };
        return;
    }
    // SAFETY: the text lives during the call.
    let Some(text) = unsafe { text.as_ref() }.and_then(plain) else {
        return;
    };
    NOTIFY.with_borrow(|notify| {
        if let Some(notify) = notify {
            notify(std::ptr::from_ref(view).cast(), text);
        }
    });
}

/// The characters of an `NSString` or an `NSAttributedString`.
fn plain(text: &AnyObject) -> Option<String> {
    // SAFETY: `isKindOfClass:` is a method of every object, and an
    // `NSAttributedString` has `string`.
    let text: Retained<NSString> = unsafe {
        let attributed: bool = msg_send![text, isKindOfClass: class!(NSAttributedString)];
        if attributed {
            msg_send![text, string]
        } else {
            text.downcast_ref::<NSString>()?.to_owned()
        }
    };
    let text = text.to_string();
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2::AnyThread;

    #[test]
    fn text_is_read_with_and_without_attributes() {
        let text = NSString::from_str("👋🏽 hi");
        assert_eq!(plain(&text).as_deref(), Some("👋🏽 hi"));
        // SAFETY: the initializer takes a string.
        let attributed: Retained<AnyObject> = unsafe {
            let new: objc2::rc::Allocated<AnyObject> = msg_send![class!(NSAttributedString), alloc];
            msg_send![new, initWithString: &*text]
        };
        assert_eq!(plain(&attributed).as_deref(), Some("👋🏽 hi"));
        assert_eq!(plain(&NSString::new()), None);
        assert_eq!(
            plain(&objc2_foundation::NSObject::init(
                objc2_foundation::NSObject::alloc()
            )),
            None
        );
    }
}
