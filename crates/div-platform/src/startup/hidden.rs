//! Optional hidden mode for the one-window startup probe. Keep the real
//! presenter and frame loop, without measuring display or focus changes.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use winit::window::Window;

static HIDDEN: OnceLock<()> = OnceLock::new();
static REQUESTED: AtomicBool = AtomicBool::new(false);

pub(crate) fn hidden() -> bool {
    HIDDEN.get().is_some()
}

// Windows does not deliver WM_PAINT for a hidden window. Coalesce
// requests until the probe's event loop dispatches the next redraw.
pub(crate) fn request_redraw(send: impl FnOnce()) {
    if !REQUESTED.swap(true, Ordering::Relaxed) {
        send();
    }
}

pub(crate) fn begin_redraw() {
    assert!(hidden());
    REQUESTED.store(false, Ordering::Relaxed);
}

/// Select before entering the probe's event loop. Lasts for the process.
pub fn keep_window_hidden() {
    HIDDEN.set(()).expect("already running a hidden probe");
}

pub(crate) fn show_unless_hidden(window: &Window) {
    if HIDDEN.get().is_some() {
        assert_eq!(window.is_visible(), Some(false));
        super::mark("hidden");
    } else {
        window.set_visible(true);
    }
}

pub(crate) fn check_frame(window: &Window, count: u64) {
    if HIDDEN.get().is_some() {
        assert_eq!(window.is_visible(), Some(false));
    }
    if count == 1 && super::OBSERVER.get().is_some() {
        let hz = window
            .current_monitor()
            .and_then(|m| m.refresh_rate_millihertz());
        println!("probe refresh_millihertz={hz:?}");
    }
}
