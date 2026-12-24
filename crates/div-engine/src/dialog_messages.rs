//! The `InvalidStateError` messages of `<dialog>`'s `show()` and
//! `showModal()`, ported from Chromium 147's `html_dialog_element.cc`
//! (BSD-2-Clause; its notice is `licensing/notices/chromium-html-dialog-element-cc.txt`
//! and the ledger row is L0030). Scripts can read these messages, so they
//! are Chrome's.

pub(crate) const SHOW_ON_MODAL: &str =
    "The dialog is already open as a modal dialog, and therefore cannot be opened as a non-modal dialog.";
pub(crate) const SHOW_MODAL_ON_NON_MODAL: &str =
    "The dialog is already open as a non-modal dialog, and therefore cannot be opened as a modal dialog.";
pub(crate) const SHOW_MODAL_DISCONNECTED: &str = "The element is not in a Document.";
