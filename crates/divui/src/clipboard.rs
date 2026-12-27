//! The system clipboard's text.
//!
//! While an app runs on a native runtime these read and write the system
//! clipboard (Win32 or X11). Without one, for example in headless
//! tests, they use a clipboard private to the UI thread, so the same code
//! runs in both.
//!
//! Under a native runtime a document's own copy, cut and paste commands use
//! the system clipboard too: paste reads it, and copy and cut write it.
//!
//! ```no_run
//! div::clipboard::write_text("Hello").unwrap();
//! assert_eq!(div::clipboard::read_text().unwrap(), "Hello");
//! ```

use crate::style::Error;
use std::cell::RefCell;

enum Backend {
    /// No native runtime: a clipboard for this thread only.
    Memory(String),
    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    Native(div_platform::Clipboard),
    /// A system clipboard that another program keeps in use.
    #[cfg(test)]
    InUse,
}

thread_local! {
    static CLIPBOARD: RefCell<Backend> = const { RefCell::new(Backend::Memory(String::new())) };
}

/// The clipboard's text. Fails if it holds no text or another program is
/// using it.
pub fn read_text() -> Result<String, Error> {
    CLIPBOARD.with(|clipboard| match &*clipboard.borrow() {
        Backend::Memory(text) => Ok(text.clone()),
        #[cfg(any(
            all(feature = "linux", target_os = "linux"),
            all(feature = "macos", target_os = "macos"),
            all(feature = "windows", target_os = "windows")
        ))]
        Backend::Native(native) => native
            .read_text()
            .map_err(|error| Error::Platform(error.to_string())),
        #[cfg(test)]
        Backend::InUse => Err(Error::Platform("the clipboard is in use".into())),
    })
}

/// Replace the clipboard's contents with `text`. Fails if another program
/// keeps using the clipboard.
pub fn write_text(text: impl Into<String>) -> Result<(), Error> {
    let text = text.into();
    CLIPBOARD.with(|clipboard| match &mut *clipboard.borrow_mut() {
        Backend::Memory(stored) => {
            *stored = text;
            Ok(())
        }
        #[cfg(any(
            all(feature = "linux", target_os = "linux"),
            all(feature = "macos", target_os = "macos"),
            all(feature = "windows", target_os = "windows")
        ))]
        Backend::Native(native) => native
            .write_text(text)
            .map_err(|error| Error::Platform(error.to_string())),
        #[cfg(test)]
        Backend::InUse => Err(Error::Platform("the clipboard is in use".into())),
    })
}

/// Whether [`read_text`] and [`write_text`] use the system's clipboard.
pub(crate) fn is_native() -> bool {
    CLIPBOARD.with(|clipboard| !matches!(&*clipboard.borrow(), Backend::Memory(_)))
}

/// Use the native clipboard while a runtime runs on this thread, or go back
/// to the private one.
#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
pub(crate) fn set_native(native: Option<div_platform::Clipboard>) {
    CLIPBOARD.with(|clipboard| {
        *clipboard.borrow_mut() = match native {
            Some(native) => Backend::Native(native),
            None => Backend::Memory(String::new()),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{Backend, CLIPBOARD};
    use crate::{Document, Element, KeyEventType, Modifiers};

    /// The keys of cut: Ctrl+X, and Shift+Delete as the older one.
    const CUT_KEYS: [(i32, &str, Modifiers); 2] =
        [(88, "x", Modifiers::CTRL), (46, "Delete", Modifiers::SHIFT)];

    #[test]
    fn cut_in_a_field_keeps_the_text_that_did_not_reach_the_clipboard() {
        for (code, key, modifiers) in CUT_KEYS {
            let document = Document::new(200, 100).unwrap();
            let input = Element::create(&document, "input").unwrap();
            document.body().append_child(&input).unwrap();
            input.focus().unwrap();
            document.dispatch_text_input("keep me").unwrap();
            input.set_selection(0, 4).unwrap();
            let cut =
                || document.dispatch_key_event(KeyEventType::Down, code, Some(key), modifiers);

            CLIPBOARD.set(Backend::InUse);
            assert!(cut().is_err(), "{key}: the failure is reported");
            assert_eq!(input.control_value().unwrap().as_deref(), Some("keep me"));
            assert_eq!(input.selection().unwrap(), Some((0, 4)));

            CLIPBOARD.set(Backend::Memory(String::new()));
            cut().unwrap();
            assert_eq!(input.control_value().unwrap().as_deref(), Some(" me"));
        }
    }

    #[test]
    fn cut_in_an_editing_host_keeps_the_text_that_did_not_reach_the_clipboard() {
        for (code, key, modifiers) in CUT_KEYS {
            let document = Document::new(200, 100).unwrap();
            let host = Element::create(&document, "div").unwrap();
            host.set_attribute("contenteditable", "true").unwrap();
            document.body().append_child(&host).unwrap();
            host.append_text_node("keep me").unwrap();
            host.focus().unwrap();
            document.selection().select_all_children(&host).unwrap();
            let inputs = std::rc::Rc::new(std::cell::Cell::new(0));
            let seen = inputs.clone();
            host.on("input", move |_| seen.set(seen.get() + 1)).unwrap();
            let cut =
                || document.dispatch_key_event(KeyEventType::Down, code, Some(key), modifiers);

            CLIPBOARD.set(Backend::InUse);
            assert!(cut().is_err(), "{key}: the failure is reported");
            assert_eq!(host.text_content().unwrap(), "keep me");
            assert_eq!(inputs.get(), 0, "{key}: nothing was edited");

            CLIPBOARD.set(Backend::Memory(String::new()));
            cut().unwrap();
            assert_eq!(host.text_content().unwrap(), "");
            assert_eq!(inputs.get(), 1);
            assert_eq!(document.clipboard_text().unwrap(), "keep me");
        }
    }

    #[test]
    fn without_a_runtime_text_round_trips_on_this_thread() {
        super::write_text("first").unwrap();
        super::write_text(String::from("second")).unwrap();
        assert_eq!(super::read_text().unwrap(), "second");
        let other = std::thread::spawn(super::read_text)
            .join()
            .unwrap()
            .unwrap();
        assert_eq!(other, "", "each thread has its own private clipboard");
    }
}
