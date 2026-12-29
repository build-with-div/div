//! Each native window owns its renderer. Keep the software first frame
//! visible during Vulkan startup, and release its buffers after handoff.

use super::*;

#[cfg(all(feature = "vulkan", not(target_os = "macos")))]
mod vulkan;

impl WindowState {
    pub(super) fn draw_application(
        &mut self,
        time: f64,
    ) -> Result<Option<SoftwareFrame>, PlatformError> {
        #[cfg(all(feature = "vulkan", not(target_os = "macos")))]
        if self.presented_frames > 0 && self.gpu.enabled() {
            return self.draw_direct(time);
        }
        #[cfg(all(feature = "vulkan", not(target_os = "macos")))]
        let animation = self.options.backend == BackendPreference::Auto
            && self
                .application
                .window_workload()
                .is_some_and(|work| work.animation);
        let frame = window_recovery::call(self.application.as_mut(), "rendering a frame", |app| {
            app.render(time)
        });
        #[cfg(all(feature = "vulkan", not(target_os = "macos")))]
        if let Some(frame) = &frame {
            self.note_workload(frame, animation);
        }
        if frame.is_none() {
            self.discarded_frame = true;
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

#[cfg(all(feature = "vulkan", not(target_os = "macos")))]
pub(super) use vulkan::Drawing;
