//! What the Linux runtime asks the X server for beyond winit.

use crate::PlatformError;
use std::time::Duration;

/// How long a paste waits for the program that owns the clipboard. The time
/// covers the whole transfer: a large text comes in pieces, and each one takes
/// a wait of [`PIECE_WAIT`]. A paste blocks the window, so a program that hangs
/// must not hold it for longer.
pub(crate) const PASTE_LIMIT: Duration = Duration::from_secs(2);

/// How long x11-clipboard sleeps when a piece has not come yet.
#[cfg(test)]
const PIECE_WAIT: Duration = Duration::from_millis(50);

/// The text of a clipboard transfer. A clipboard without an owner, or whose
/// owner has no text to give, transfers nothing, which is no empty text:
/// pasting that would delete the selection.
pub(crate) fn clipboard_text(bytes: Vec<u8>) -> Result<String, PlatformError> {
    if bytes.is_empty() {
        return Err(PlatformError::Application(
            "the clipboard holds no text".into(),
        ));
    }
    String::from_utf8(bytes).map_err(|error| PlatformError::Application(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clipboard_without_text_is_an_error() {
        assert!(clipboard_text(Vec::new()).is_err());
        assert!(clipboard_text(vec![0xff]).is_err());
        assert_eq!(clipboard_text("a ü".into()).unwrap(), "a ü");
        assert_eq!(clipboard_text(" ".into()).unwrap(), " ");
    }

    #[test]
    fn a_paste_waits_for_a_text_in_pieces_but_not_for_ever() {
        // 8 MiB, in the 256 KiB that fit in one plain X11 request.
        let pieces = 32;
        assert!(PASTE_LIMIT > PIECE_WAIT * (pieces + 1));
        assert!(PASTE_LIMIT <= Duration::from_secs(2));
    }
}
