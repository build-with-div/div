//! One-shot private desktop probe of cancellation and restore.
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use winit::window::Window;

static REQUEST: AtomicBool = AtomicBool::new(false);

/// Minimize the first window to start Vulkan and restore it after 250 ms.
/// Only for the private desktop probe with a visible window.
pub fn minimize_during_preparation() {
    assert!(!super::hidden());
    REQUEST.store(true, Ordering::Relaxed);
}

pub(crate) fn minimize_if_requested(window: &Arc<Window>) {
    if !REQUEST.swap(false, Ordering::Relaxed) {
        return;
    }
    assert!(!super::hidden());
    assert_eq!(window.is_visible(), Some(true));
    window.set_minimized(true);
    let window = window.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(250));
        window.set_minimized(false);
    });
}
