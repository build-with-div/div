//! Reading the scale of the primary monitor before the event loop starts.
//! Alone in its file: the awareness of a process is set once.
#![cfg(all(feature = "windows", target_os = "windows"))]

use div_platform::initial_scale_factor;
use windows_sys::Win32::UI::HiDpi::{
    GetDpiForSystem, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};

#[test]
fn the_scale_is_known_before_the_process_is_aware_of_it() {
    let before = initial_scale_factor();
    assert!((1.0..=5.0).contains(&before), "{before}");
    // SAFETY: neither call takes a pointer.
    unsafe {
        // The thread is as unaware as it was, so the event loop's own call,
        // which only works in a process without a setting, still works.
        assert_eq!(GetDpiForSystem(), 96);
        assert_ne!(
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2),
            0
        );
    }
    assert_eq!(initial_scale_factor(), before);
}
