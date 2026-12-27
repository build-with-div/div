//! Plain text on the general pasteboard.

use objc2::rc::Retained;
use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
use objc2_foundation::NSString;

/// The pasteboard belongs to the system; this owns a reference to it.
pub(crate) struct MacClipboard(Retained<NSPasteboard>);

impl MacClipboard {
    /// The pasteboard that Copy and Paste use in every app.
    pub(crate) fn general() -> Self {
        Self(NSPasteboard::generalPasteboard())
    }

    pub(crate) fn load(&self) -> Result<String, String> {
        // SAFETY: AppKit defines this constant for the life of the process.
        let kind = unsafe { NSPasteboardTypeString };
        self.0
            .stringForType(kind)
            .map(|text| text.to_string())
            .ok_or_else(|| "the clipboard holds no text".into())
    }

    pub(crate) fn store(&self, text: &str) -> Result<(), String> {
        // SAFETY: as in `load`.
        let kind = unsafe { NSPasteboardTypeString };
        // Taking the pasteboard over also empties it.
        self.0.clearContents();
        if self.0.setString_forType(&NSString::from_str(text), kind) {
            Ok(())
        } else {
            // AppKit's one reason: another app took the pasteboard over in
            // between.
            Err("the clipboard went to another app".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On a pasteboard of its own, so the user's clipboard stays as it is.
    #[test]
    fn unicode_text_round_trips() {
        let clipboard = MacClipboard(NSPasteboard::pasteboardWithUniqueName());
        assert!(clipboard.load().is_err());
        for text in ["Div ✓ 日本語 \u{1F600}", "", "two\nlines"] {
            clipboard.store(text).unwrap();
            assert_eq!(clipboard.load().as_deref(), Ok(text));
        }
    }
}
