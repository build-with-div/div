//! Each native window owns its renderer. Keep the software first frame
//! visible while the graphics card starts, and release its buffers after handoff.

use super::*;

#[cfg(any(
    all(feature = "metal", target_os = "macos"),
    all(feature = "vulkan", not(target_os = "macos"))
))]
mod gpu;

impl WindowState {
    pub(super) fn draw_application(
        &mut self,
        time: f64,
        allow_skip: bool,
    ) -> Result<Option<SoftwareFrame>, PlatformError> {
        #[cfg(any(
            all(feature = "metal", target_os = "macos"),
            all(feature = "vulkan", not(target_os = "macos"))
        ))]
        if self.presented_frames > 0 && self.gpu.enabled() {
            return self.draw_direct(time, allow_skip);
        }
        let frame = self.frame_to_present(time, allow_skip);
        #[cfg(any(
            all(feature = "metal", target_os = "macos"),
            all(feature = "vulkan", not(target_os = "macos"))
        ))]
        if let Some(frame) = &frame {
            self.note_workload(frame);
        }
        Ok(frame)
    }

    pub(super) fn presented(&mut self, elapsed_ms: f64) -> Result<(), PlatformError> {
        self.presentation_failures.reset();
        self.discarded_frame = false;
        self.retry_viewport = None;
        self.presented_frames = self.presented_frames.saturating_add(1);
        self.update_text_input()?;
        self.send(PlatformEvent::Presented {
            frame_number: self.presented_frames,
            time_ms: elapsed_ms,
        })?;
        #[cfg(all(feature = "startup-timing", windows))]
        crate::startup::check_frame(&self.window, self.presented_frames);
        self.update_accessibility()
    }
}

#[cfg(any(
    all(feature = "metal", target_os = "macos"),
    all(feature = "vulkan", not(target_os = "macos"))
))]
pub(super) use gpu::Drawing;
