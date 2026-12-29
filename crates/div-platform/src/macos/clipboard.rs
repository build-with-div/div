//! Text, formatted text and an app's own data on the general pasteboard.

use crate::clipboard_formats::{
    decode_custom, encode_custom, html_with_encoding, ClipboardContent, MACOS_CUSTOM_TYPE,
};
use objc2::rc::Retained;
use objc2_app_kit::{NSPasteboard, NSPasteboardType, NSPasteboardTypeHTML, NSPasteboardTypeString};
use objc2_foundation::{NSData, NSString};

/// The pasteboard belongs to the system; this owns a reference to it.
pub(crate) struct MacClipboard(Retained<NSPasteboard>);

/// The type of plain text.
fn text_type() -> &'static NSPasteboardType {
    // SAFETY: AppKit defines this constant for the life of the process.
    unsafe { NSPasteboardTypeString }
}

/// The type of HTML, `public.html`.
fn html_type() -> &'static NSPasteboardType {
    // SAFETY: as in `text_type`.
    unsafe { NSPasteboardTypeHTML }
}

impl MacClipboard {
    /// The pasteboard that Copy and Paste use in every app.
    pub(crate) fn general() -> Self {
        Self(NSPasteboard::generalPasteboard())
    }

    fn string(&self, kind: &NSPasteboardType) -> Option<String> {
        self.0.stringForType(kind).map(|text| text.to_string())
    }

    pub(crate) fn load(&self) -> Result<String, String> {
        self.string(text_type())
            .ok_or_else(|| "the clipboard holds no text".into())
    }

    /// The text, the HTML and an app's own data, each if it is there.
    pub(crate) fn load_content(&self) -> ClipboardContent {
        let custom = self.0.dataForType(&NSString::from_str(MACOS_CUSTOM_TYPE));
        ClipboardContent {
            text: self.string(text_type()),
            html: self.string(html_type()),
            custom: custom
                .map(|data| decode_custom(&data.to_vec()))
                .unwrap_or_default(),
        }
    }

    /// Replace everything on the pasteboard with `content`. An error means
    /// that not all of it is there.
    pub(crate) fn store_content(&self, content: &ClipboardContent) -> Result<(), String> {
        // Taking the pasteboard over also empties it.
        self.0.clearContents();
        let string = |text: &str, kind| self.0.setString_forType(&NSString::from_str(text), kind);
        let mut taken = true;
        if let Some(text) = &content.text {
            taken &= string(text, text_type());
        }
        if let Some(html) = &content.html {
            taken &= string(&html_with_encoding(html), html_type());
        }
        if let Some(custom) = encode_custom(&content.custom) {
            taken &= self.0.setData_forType(
                Some(&NSData::with_bytes(&custom)),
                &NSString::from_str(MACOS_CUSTOM_TYPE),
            );
        }
        if taken {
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
            clipboard
                .store_content(&ClipboardContent::from_text(text))
                .unwrap();
            assert_eq!(clipboard.load().as_deref(), Ok(text));
            assert_eq!(clipboard.load_content(), ClipboardContent::from_text(text));
        }
    }

    #[test]
    fn html_and_an_apps_own_data_round_trip() {
        let clipboard = MacClipboard(NSPasteboard::pasteboardWithUniqueName());
        assert!(clipboard.load_content().is_empty());
        let content = ClipboardContent {
            text: Some("✓ done".into()),
            html: Some("<b>✓</b> done".into()),
            custom: vec![("application/x-list".into(), "[1]".into())],
        };
        clipboard.store_content(&content).unwrap();
        let loaded = clipboard.load_content();
        assert_eq!(loaded.text, content.text);
        assert_eq!(loaded.html, Some(html_with_encoding("<b>✓</b> done")));
        assert_eq!(loaded.custom, content.custom);
        // The next one replaces all of it.
        clipboard
            .store_content(&ClipboardContent::from_text("text"))
            .unwrap();
        assert_eq!(
            clipboard.load_content(),
            ClipboardContent::from_text("text")
        );
    }
}
