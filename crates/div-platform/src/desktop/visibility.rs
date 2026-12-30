//! A hidden client may still have a nonzero extent and receive redraw events.
use super::*;

#[cfg(any(test, not(target_os = "macos")))]
fn drawable(
    occluded: bool,
    presented_frames: u64,
    visible: Option<bool>,
    minimized: Option<bool>,
    size: PhysicalSize<u32>,
) -> bool {
    // A window that opens under another one draws its first frame, so it has
    // something to show when it is uncovered.
    (!occluded || presented_frames == 0)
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
                self.presented_frames,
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
    assert!(drawable(false, 0, None, None, size));
    assert!(!drawable(false, 0, Some(false), Some(false), size));
    assert!(!drawable(true, 1, Some(true), None, size));
    assert!(!drawable(false, 1, Some(true), Some(true), size));
    assert!(!drawable(
        false,
        1,
        Some(true),
        None,
        PhysicalSize::new(0, 800)
    ));
}

#[test]
fn a_window_that_opens_covered_draws_one_frame() {
    let size = PhysicalSize::new(320, 200);
    assert!(drawable(true, 0, Some(true), None, size));
    assert!(!drawable(true, 1, Some(true), None, size));
    assert!(!drawable(true, 0, Some(false), None, size));
    assert!(!drawable(true, 0, Some(true), Some(true), size));
}
