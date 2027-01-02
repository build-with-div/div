//! What a focused text field needs from the system: how fast its caret
//! blinks, and where an input method puts its window.

use std::time::Duration;

/// The caret of the focused text field, in the window's logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextInputArea {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// The field hides its text, so no input method may show or learn it.
    pub password: bool,
}

/// How long the caret stays shown, and then hidden. `None` if it doesn't
/// blink. On Windows and macOS this is the user's setting, elsewhere half a
/// second.
pub fn caret_blink_interval() -> Option<Duration> {
    #[cfg(all(feature = "windows", target_os = "windows"))]
    {
        // SAFETY: the call takes no arguments and only reads a setting.
        let milliseconds =
            unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetCaretBlinkTime() };
        // `INFINITE` is a caret that stays shown; zero reports a failure.
        match milliseconds {
            u32::MAX => None,
            0 => Some(Duration::from_millis(500)),
            milliseconds => Some(Duration::from_millis(u64::from(milliseconds))),
        }
    }
    #[cfg(all(feature = "macos", target_os = "macos"))]
    {
        crate::macos::caret::blink_interval()
    }
    #[cfg(not(any(
        all(feature = "windows", target_os = "windows"),
        all(feature = "macos", target_os = "macos")
    )))]
    {
        Some(Duration::from_millis(500))
    }
}
