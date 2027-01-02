//! How fast the caret blinks on macOS.

use objc2_foundation::{ns_string, NSString, NSUserDefaults};
use std::ffi::{c_char, c_int, c_void, CStr};
use std::time::Duration;

/// How long the caret stays shown, and then hidden, or `None` if it does not
/// blink.
///
/// macOS has two user defaults for AppKit's own text fields,
/// `NSTextInsertionPointBlinkPeriodOn` and `...Off`, in milliseconds.
/// Chromium shows and hides the caret for half of their sum, and for half a
/// second without them (ledger F0086). The accessibility setting "Prefer
/// non-blinking cursor" of macOS 15 stops it.
pub(crate) fn blink_interval() -> Option<Duration> {
    if prefers_still_caret() {
        return None;
    }
    let defaults = NSUserDefaults::standardUserDefaults();
    let read = |key: &NSString| defaults.doubleForKey(key);
    Some(interval_of(
        read(ns_string!("NSTextInsertionPointBlinkPeriodOn")),
        read(ns_string!("NSTextInsertionPointBlinkPeriodOff")),
    ))
}

/// The interval for the two user defaults; a missing one is zero.
fn interval_of(on: f64, off: f64) -> Duration {
    const USUAL: Duration = Duration::from_millis(500);
    let half = (on.max(0.0) + off.max(0.0)) / 2000.0;
    if half > 0.0 {
        // Too long a time for a `Duration` is a caret that stays.
        Duration::try_from_secs_f64(half.min(86_400.0)).unwrap_or(USUAL)
    } else {
        USUAL
    }
}

extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
}

/// `AXPrefersNonBlinkingTextInsertionIndicator` of Apple's Accessibility
/// framework. It is asked for by name, as the macOS versions before 15 don't
/// have it.
fn prefers_still_caret() -> bool {
    const FRAMEWORK: &CStr = c"/System/Library/Frameworks/Accessibility.framework/Accessibility";
    const NAME: &CStr = c"AXPrefersNonBlinkingTextInsertionIndicator";
    const RTLD_LAZY: c_int = 1;
    // SAFETY: both names end in a zero byte, and loading a framework of the
    // system has no side effect an app could see. It stays loaded.
    let function = unsafe {
        let library = dlopen(FRAMEWORK.as_ptr(), RTLD_LAZY);
        if library.is_null() {
            return false;
        }
        dlsym(library, NAME.as_ptr())
    };
    if function.is_null() {
        return false;
    }
    // SAFETY: the framework's header declares a C function without arguments
    // whose result is a `BOOL`, a `bool` on Apple silicon.
    let asked = unsafe { std::mem::transmute::<*mut c_void, extern "C" fn() -> bool>(function) };
    asked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_interval_is_half_of_both_times() {
        let milliseconds = |on, off| interval_of(on, off).as_millis();
        assert_eq!(milliseconds(0.0, 0.0), 500);
        assert_eq!(milliseconds(1500.0, 0.0), 750);
        assert_eq!(milliseconds(0.0, 1500.0), 750);
        assert_eq!(milliseconds(400.0, 1200.0), 800);
        assert_eq!(milliseconds(-1.0, f64::NAN), 500);
        assert_eq!(milliseconds(f64::INFINITY, 0.0), 86_400_000);
    }

    #[test]
    fn the_settings_are_read_without_failing() {
        assert_eq!(blink_interval(), blink_interval());
    }
}
