//! Recoverable failures of one native window, independent of the OS event loop.

use crate::{PlatformApplication, PlatformEvent, SoftwareFrame};
use div_geometry::ViewportMetrics;
use winit::dpi::PhysicalSize;

pub(super) fn stderr(operation: &str, error: &str) {
    use std::io::Write;
    let _ = writeln!(std::io::stderr(), "div: {operation} failed: {error}");
}

pub(super) fn call<T>(
    app: &mut dyn PlatformApplication,
    operation: &str,
    callback: impl FnOnce(&mut dyn PlatformApplication) -> Result<T, String>,
) -> Option<T> {
    match callback(app) {
        Ok(value) => Some(value),
        Err(error) => {
            app.report_application_error(operation, &error);
            None
        }
    }
}

pub(super) fn send(app: &mut dyn PlatformApplication, event: PlatformEvent) {
    call(app, "a window event", |app| app.event(event));
}

pub(super) fn viewport(size: PhysicalSize<u32>, scale: f64) -> Option<ViewportMetrics> {
    ViewportMetrics::from_physical_size(size.width, size.height, scale).ok()
}

/// An outstanding resize can be discovered after rendering. Neither a
/// zero-sized surface nor a stale frame is a presentation-backend failure.
pub(super) enum FrameFit {
    Hidden,
    Stale(ViewportMetrics),
    Fits,
}

pub(super) fn frame_fit(frame: &SoftwareFrame, size: PhysicalSize<u32>, scale: f64) -> FrameFit {
    let Some(viewport) = viewport(size, scale) else {
        return FrameFit::Hidden;
    };
    if (frame.width, frame.height) == (size.width, size.height)
        && frame.viewport.device_scale_factor() == scale
    {
        FrameFit::Fits
    } else {
        FrameFit::Stale(viewport)
    }
}

/// Three consecutive presentation errors on the selected last backend are
/// fatal. A successful presentation or a new backend starts a new streak.
#[derive(Default)]
pub(super) struct PresentationFailures(u8);

impl PresentationFailures {
    pub(super) fn reset(&mut self) {
        self.0 = 0;
    }

    pub(super) fn fatal(&mut self) -> bool {
        self.0 = self.0.saturating_add(1);
        self.0 >= 3
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ActionRequest, TreeUpdate};

    #[derive(Default)]
    struct App(Vec<String>);

    impl PlatformApplication for App {
        fn event(&mut self, event: PlatformEvent) -> Result<(), String> {
            match event {
                PlatformEvent::Focused(false) => Err("focus handler failed".into()),
                PlatformEvent::Focused(true) => {
                    self.0.push("focused".into());
                    Ok(())
                }
                _ => unreachable!(),
            }
        }

        fn report_application_error(&mut self, operation: &str, message: &str) {
            self.0.push(format!("{operation}: {message}"));
        }

        fn render(&mut self, _: f64) -> Result<SoftwareFrame, String> {
            unreachable!()
        }
        fn exit_requested(&self) -> bool {
            false
        }
        fn accessibility_update(&mut self) -> Result<TreeUpdate, String> {
            unreachable!()
        }
        fn accessibility_action(&mut self, _: ActionRequest) -> Result<(), String> {
            unreachable!()
        }
    }

    #[test]
    fn a_failed_event_is_reported_once_and_the_next_event_runs() {
        let mut app = App::default();
        send(&mut app, PlatformEvent::Focused(false));
        send(&mut app, PlatformEvent::Focused(true));
        assert_eq!(app.0, ["a window event: focus handler failed", "focused"]);
    }

    #[test]
    fn a_hidden_surface_skips_metrics_and_resize_does_not_fail_the_backend() {
        let original = PhysicalSize::new(2, 1);
        let frame = SoftwareFrame {
            width: 2,
            height: 1,
            viewport: viewport(original, 1.0).unwrap(),
            stride: 8,
            pixels: vec![255; 8].into(),
            damage: None,
        };
        let zero = PhysicalSize::new(0, 0);
        assert!(viewport(zero, 2.0).is_none());
        assert!(matches!(frame_fit(&frame, zero, 2.0), FrameFit::Hidden));
        let new_size = PhysicalSize::new(4, 2);
        let FrameFit::Stale(metrics) = frame_fit(&frame, new_size, 2.0) else {
            panic!("expected updated surface metrics");
        };
        assert_eq!(
            metrics,
            ViewportMetrics::from_physical_size(4, 2, 2.0).unwrap()
        );
        assert!(matches!(frame_fit(&frame, original, 1.0), FrameFit::Fits));
    }

    #[test]
    fn the_last_backend_requires_consecutive_failures() {
        let mut failures = PresentationFailures::default();
        assert!(!failures.fatal());
        failures.reset();
        assert!(!failures.fatal());
        assert!(!failures.fatal());
        assert!(failures.fatal());
    }
}
