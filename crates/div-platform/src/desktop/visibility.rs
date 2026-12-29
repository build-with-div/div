//! A hidden client may still have a nonzero extent and receive redraw events.
use super::*;

#[cfg(any(test, not(target_os = "macos")))]
fn drawable(
    occluded: bool,
    visible: Option<bool>,
    minimized: Option<bool>,
    size: PhysicalSize<u32>,
) -> bool {
    !occluded
        && visible != Some(false)
        && minimized != Some(true)
        && size.width != 0
        && size.height != 0
}

impl WindowState {
    pub(super) fn drawable(&self) -> bool {
        #[cfg(target_os = "macos")]
        return self.window.is_minimized() != Some(true);
        #[cfg(not(target_os = "macos"))]
        {
            let visible = self.window.is_visible();
            // The explicit probe simulates a mapped window through its own
            // redraw events without showing a window on the desktop.
            #[cfg(all(feature = "startup-timing", windows))]
            let visible = if crate::startup::hidden() {
                Some(true)
            } else {
                visible
            };
            drawable(
                self.occluded,
                visible,
                self.window.is_minimized(),
                self.window.inner_size(),
            )
        }
    }
    pub(super) fn pause_drawing(&mut self) {
        self.redraw_wanted.set(false);
        self.discarded_frame = true;
        #[cfg(all(feature = "vulkan", not(target_os = "macos")))]
        self.gpu.suspend(self.presenter.is_some());
    }

    pub(super) fn occlusion_changed(&mut self, hidden: bool) {
        self.occluded = hidden;
        self.send_status();
        if !self.drawable() {
            self.pause_drawing();
        } else {
            self.request_redraw();
        }
    }
}

#[test]
fn hidden_even_with_a_valid_extent() {
    let size = PhysicalSize::new(1000, 800);
    assert!(drawable(false, None, None, size));
    assert!(!drawable(false, Some(false), Some(false), size));
    assert!(!drawable(true, Some(true), None, size));
    assert!(!drawable(false, Some(true), Some(true), size));
    assert!(!drawable(
        false,
        Some(true),
        None,
        PhysicalSize::new(0, 800)
    ));
}
