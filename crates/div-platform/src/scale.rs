//! The scale of a window that is not open yet.

/// The scale factor a window opened now on the primary monitor gets, where
/// the system tells it before there is a window (Windows), else 1.
///
/// An application lays its page out before its window opens. At the scale of
/// that window, opening it lays nothing out again. The window's own size and
/// scale still follow, as [`PlatformEvent::Resized`](crate::PlatformEvent::Resized).
pub fn initial_scale_factor() -> f64 {
    #[cfg(all(feature = "windows", target_os = "windows"))]
    {
        windows::primary_monitor_scale().unwrap_or(1.0)
    }
    #[cfg(not(all(feature = "windows", target_os = "windows")))]
    {
        1.0
    }
}

#[cfg(all(feature = "windows", target_os = "windows"))]
mod windows {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
    use windows_sys::Win32::UI::HiDpi::{
        GetDpiForMonitor, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        MDT_EFFECTIVE_DPI,
    };

    pub(super) fn primary_monitor_scale() -> Option<f64> {
        // The process becomes aware of scales when the event loop starts.
        // Until then every answer is 96, so ask as a thread that is aware.
        // This changes nothing for the process.
        // SAFETY: the calls take no pointers but the two outputs, which are
        // live u32s, and the thread gets its earlier context back.
        unsafe {
            let earlier = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            if earlier.is_null() {
                return None;
            }
            let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
            let (mut x, mut y) = (0u32, 0u32);
            let result = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            SetThreadDpiAwarenessContext(earlier);
            (result >= 0 && x > 0).then(|| f64::from(x) / 96.0)
        }
    }
}
