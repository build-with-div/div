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

/// How long an app that ends waits for the clipboard manager to take over the
/// text it copied.
const HAND_OVER_LIMIT: Duration = Duration::from_secs(1);

/// Whether a clipboard manager should take over the clipboard before the app
/// ends: the app still owns it, and there is a manager. Each argument is a
/// window, 0 for none.
fn hands_over(owner: u32, own: u32, manager: u32) -> bool {
    owner == own && manager != 0
}

/// The pointer's place in a window in logical pixels, from its place in
/// physical ones. None if it is on another screen, where the server gives none.
fn pointer_position(same_screen: bool, x: i16, y: i16, scale_factor: f64) -> Option<(f64, f64)> {
    same_screen.then(|| (f64::from(x) / scale_factor, f64::from(y) / scale_factor))
}

#[cfg(all(feature = "linux", target_os = "linux"))]
pub(crate) use server::{hand_over, load_content, pointer, CONNECTION};

#[cfg(all(feature = "linux", target_os = "linux"))]
mod server {
    use super::{hands_over, pointer_position, HAND_OVER_LIMIT, PASTE_LIMIT};
    use crate::clipboard_formats::{
        decode_custom, decode_linux_target, ClipboardContent, LINUX_CUSTOM_TARGET,
        LINUX_HTML_TARGETS,
    };
    use crate::x11_selection::SelectionOwner;
    use std::time::Instant;
    use x11_clipboard::error::Error;
    use x11rb::errors::ReplyError;
    use x11rb::protocol::xproto::{Atom, AtomEnum, ConnectionExt as _, PropMode, Window};
    use x11rb::rust_connection::RustConnection;
    use x11rb::wrapper::ConnectionExt as _;

    thread_local! {
        /// Opened when the first file is dragged over a window. winit's own
        /// connection is not for others to read answers from.
        pub(crate) static CONNECTION: Option<RustConnection> =
            RustConnection::connect(None).ok().map(|(connection, _)| connection);
    }

    /// Where the pointer is in `window`, in logical pixels.
    pub(crate) fn pointer(window: Window, scale_factor: f64) -> Option<(f64, f64)> {
        CONNECTION.with(|connection| {
            let answer = connection.as_ref()?.query_pointer(window).ok()?;
            let answer = answer.reply().ok()?;
            pointer_position(answer.same_screen, answer.win_x, answer.win_y, scale_factor)
        })
    }

    /// The clipboard's text and HTML. All of it together takes at most
    /// [`PASTE_LIMIT`].
    pub(crate) fn load_content(
        clipboard: &x11_clipboard::Clipboard,
    ) -> Result<ClipboardContent, Error> {
        let started = Instant::now();
        let client = &clipboard.getter;
        let load = |target: Atom| {
            let left = PASTE_LIMIT.saturating_sub(started.elapsed());
            match clipboard.load(client.atoms.clipboard, target, client.atoms.property, left) {
                // An owner without the target answers with nothing.
                Ok(data) => Ok(Some(data).filter(|data| !data.is_empty())),
                Err(Error::UnexpectedType(_)) => Ok(None),
                Err(error) => Err(error),
            }
        };
        let text =
            load(client.atoms.utf8_string)?.map(|data| decode_linux_target("UTF8_STRING", &data));
        let mut html = None;
        for target in LINUX_HTML_TARGETS {
            // A late answer costs the formatting, and not the text.
            if let Ok(Some(data)) = load(client.get_atom(target)?) {
                html = Some(decode_linux_target(target, &data));
                break;
            }
        }
        let custom = match load(client.get_atom(LINUX_CUSTOM_TARGET)?) {
            Ok(Some(data)) => decode_custom(&data),
            _ => Vec::new(),
        };
        Ok(ClipboardContent { text, html, custom })
    }

    /// Ask the desktop's clipboard manager, if there is one, to keep what
    /// this process copied, and wait until it has it. X11 has the owner of the
    /// clipboard serve it, so without this the content ends with the process.
    pub(crate) fn hand_over(
        clipboard: &x11_clipboard::Clipboard,
        own: &SelectionOwner,
    ) -> Result<(), Error> {
        let client = &clipboard.getter;
        let manager = client.get_atom("CLIPBOARD_MANAGER")?;
        let owner = owner(&client.connection, client.atoms.clipboard)?;
        let manager_window = self::owner(&client.connection, manager)?;
        if !hands_over(owner, own.window(), manager_window) {
            return Ok(());
        }
        let save = client.get_atom("SAVE_TARGETS")?;
        let property = client.get_atom("DIV_SAVE_TARGETS")?;
        let mut targets = Vec::new();
        for name in own.targets() {
            targets.push(client.get_atom(name)?);
        }
        name_targets(&client.connection, client.window, property, &targets)?;
        // The clipboard's own thread serves the content meanwhile.
        match clipboard.load(manager, save, property, HAND_OVER_LIMIT) {
            // The manager answers without data, which is no text to load.
            Ok(_) | Err(Error::UnexpectedType(_)) => Ok(()),
            Err(error) => Err(error),
        }
    }

    /// The window that owns `selection`, 0 for none.
    fn owner(connection: &RustConnection, selection: Atom) -> Result<Window, ReplyError> {
        Ok(connection.get_selection_owner(selection)?.reply()?.owner)
    }

    /// List `targets`, the formats to save, in `property` of `window`.
    fn name_targets(
        connection: &RustConnection,
        window: Window,
        property: Atom,
        targets: &[Atom],
    ) -> Result<(), ReplyError> {
        connection
            .change_property32(PropMode::REPLACE, window, property, AtomEnum::ATOM, targets)?
            .check()
    }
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

    #[test]
    fn the_pointer_is_found_in_logical_pixels() {
        assert_eq!(pointer_position(true, 300, 150, 1.0), Some((300.0, 150.0)));
        assert_eq!(pointer_position(true, 300, 150, 1.5), Some((200.0, 100.0)));
        // Left of the window, while it was already dragged out.
        assert_eq!(pointer_position(true, -30, 0, 2.0), Some((-15.0, 0.0)));
        assert_eq!(pointer_position(false, 0, 0, 1.0), None);
    }

    #[test]
    fn only_a_text_of_our_own_is_handed_to_a_manager() {
        assert!(hands_over(7, 7, 9));
        // Another program copied since, or nobody owns the clipboard.
        assert!(!hands_over(8, 7, 9));
        assert!(!hands_over(0, 7, 9));
        // No clipboard manager runs.
        assert!(!hands_over(7, 7, 0));
        assert!(HAND_OVER_LIMIT <= Duration::from_secs(1));
    }
}
