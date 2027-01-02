mod cost;
mod recovery;
mod startup;
use super::*;
use crate::WindowDrawing;
use div_compositor::{GpuPreference, SceneSnapshot, WindowFrame, WindowOverlay};
#[cfg(target_os = "macos")]
use div_compositor::{MetalPreparation as Preparation, MetalWindow as Renderer};
#[cfg(not(target_os = "macos"))]
use div_compositor::{VulkanPreparation as Preparation, VulkanWindow as Renderer};

/// What draws on the graphics card here, and its name in messages.
#[cfg(target_os = "macos")]
const ACTIVE: (BackendPreference, &str) = (BackendPreference::Metal, "Metal");
#[cfg(not(target_os = "macos"))]
const ACTIVE: (BackendPreference, &str) = (BackendPreference::Vulkan, "Vulkan");

fn disabled() -> String {
    format!("{} disabled", ACTIVE.1)
}

pub(in crate::desktop) struct Drawing {
    cost: cost::Cost,
    requested: bool,
    preparing: Option<Preparation>,
    preference: Option<GpuPreference>,
    device: Option<Renderer>,
    /// The device is ready, and the next lasting work changes to it.
    waiting: bool,
    recovery: recovery::Recovery,
    retries: u8,
    viewport: Option<(u32, u32, f64)>,
}

impl Drawing {
    pub(in crate::desktop) fn new(backend: BackendPreference) -> Self {
        let preference = match backend {
            BackendPreference::Auto | BackendPreference::Metal | BackendPreference::Vulkan => {
                Some(GpuPreference::LowPower)
            }
            BackendPreference::VulkanHighPerformance => Some(GpuPreference::HighPerformance),
            _ => None,
        };
        Self {
            cost: Default::default(),
            requested: false,
            preparing: None,
            preference,
            device: None,
            waiting: false,
            recovery: Default::default(),
            retries: 0,
            viewport: None,
        }
    }

    #[cfg(windows)]
    pub(in crate::desktop) fn monitor_changed(&mut self) -> bool {
        self.device.as_mut().is_some_and(Renderer::monitor_changed)
    }

    pub(super) fn enabled(&self) -> bool {
        self.device.is_some() && !self.waiting
    }

    fn draw(
        &mut self,
        window: &Arc<Window>,
        scale: f64,
        scene: &SceneSnapshot,
        overlays: &[WindowOverlay],
    ) -> Result<WindowFrame, String> {
        let size = window.inner_size();
        self.track_size(size.width, size.height, scale);
        if size.width == 0 || size.height == 0 {
            return Ok(WindowFrame::Suspended);
        }
        if scene.viewport().device_scale_factor() != scale
            || scene.viewport().physical_size() != (size.width, size.height)
        {
            return Ok(WindowFrame::Retry);
        }
        if (cfg!(windows) || self.device.is_none()) && remote_session() {
            return Err("remote desktop session".into());
        }
        let preference = self.preference.ok_or_else(disabled)?;
        self.recovery.render(
            &mut self.device,
            || {
                // SAFETY: this renderer retains winit's window on the event thread
                // and drops before it. Recovery releases the old chain first.
                #[cfg(not(target_os = "macos"))]
                return unsafe { Renderer::new(Arc::clone(window), preference) };
                // The Macs that Div supports have one graphics card.
                #[cfg(target_os = "macos")]
                {
                    let _ = preference;
                    // SAFETY: as above; winit's event thread is the main one.
                    unsafe { Renderer::new(Arc::clone(window)) }
                }
            },
            |device| device.render_with_overlays(scene, (size.width, size.height), overlays),
            Renderer::is_device_lost,
        )
    }

    fn track_size(&mut self, width: u32, height: u32, scale: f64) {
        if self.viewport != Some((width, height, scale)) {
            self.retries = 0;
            self.viewport = Some((width, height, scale));
        }
    }

    fn attempt(&mut self, result: Result<WindowFrame, String>) -> Result<WindowFrame, String> {
        match result {
            Ok(WindowFrame::Retry) if self.retries >= 2 => {
                Err(format!("{} surface remained out of date", ACTIVE.1))
            }
            Ok(WindowFrame::Retry) => {
                self.retries += 1;
                result
            }
            Ok(_) => {
                self.retries = 0;
                result
            }
            Err(_) => result,
        }
    }

    fn disable(&mut self) {
        self.device = None;
        self.waiting = false;
        self.preference = None;
        self.preparing = None;
        self.requested = false;
    }
}

impl WindowState {
    pub(super) fn draw_direct(
        &mut self,
        time: f64,
        allow_skip: bool,
    ) -> Result<Option<SoftwareFrame>, PlatformError> {
        let mut failure = None;
        let gpu = &mut self.gpu;
        let window = &self.window;
        let scale = self.scale_factor;
        let frame = window_recovery::call(self.application.as_mut(), "rendering a frame", |app| {
            app.render_window(time, allow_skip, &mut |scene, overlays| {
                let result = gpu.draw(window, scale, scene, overlays);
                match gpu.attempt(result) {
                    Ok(outcome) => Some(outcome),
                    Err(error) => {
                        gpu.disable();
                        failure = Some(error);
                        None
                    }
                }
            })
        });
        if let Some(reason) = failure {
            self.discarded_frame = true;
            self.send(PlatformEvent::BackendChanged(BackendStatus {
                active: BackendPreference::Software,
                fallback_reason: Some(reason),
            }))?;
        }
        match frame {
            Some(WindowDrawing::Software(mut frame)) => {
                // A custom application can also decline direct drawing.
                self.gpu.disable();
                frame.damage = None;
                return Ok(Some(frame));
            }
            Some(WindowDrawing::Direct(WindowFrame::Presented)) => {
                if self.presenter.take().is_some() {
                    #[cfg(all(feature = "startup-timing", windows))]
                    crate::startup::mark("vulkan");
                    if let Some(device) = &self.gpu.device {
                        use std::io::Write;
                        let _ = writeln!(
                            std::io::stderr(),
                            "div: drawing with {} on {} ({:?})",
                            ACTIVE.1,
                            device.device_name(),
                            self.gpu.preference.unwrap_or_default()
                        );
                    }
                    self.send(PlatformEvent::BackendChanged(BackendStatus {
                        active: ACTIVE.0,
                        fallback_reason: None,
                    }))?;
                }
                self.presented(time)?;
                #[cfg(windows)]
                self.pacer.after_vulkan_present(std::time::Instant::now());
            }
            Some(WindowDrawing::Unchanged) => {}
            Some(WindowDrawing::Direct(WindowFrame::Retry)) => {
                self.discarded_frame = true;
                self.resize(self.window.inner_size());
            }
            Some(WindowDrawing::Direct(WindowFrame::Suspended)) | None => {
                self.discarded_frame = true
            }
        }
        Ok(None)
    }
}

#[cfg(target_os = "windows")]
fn remote_session() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_REMOTESESSION};
    // SAFETY: a system metric query takes no pointers.
    unsafe { GetSystemMetrics(SM_REMOTESESSION) != 0 }
}

/// Screen sharing shows a Mac's own screen, drawn as without it.
#[cfg(target_os = "macos")]
fn remote_session() -> bool {
    false
}

#[cfg(target_os = "linux")]
fn remote_session() -> bool {
    std::env::var_os("SSH_CONNECTION").is_some()
        || std::env::var("DISPLAY").is_ok_and(|d| {
            !d.starts_with(':') && !d.starts_with("unix:") && !d.starts_with("unix/:")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_surface_retries_are_bounded_and_reset_on_success() {
        let mut state = Drawing::new(BackendPreference::Vulkan);
        for _ in 0..2 {
            assert_eq!(
                state.attempt(Ok(WindowFrame::Retry)),
                Ok(WindowFrame::Retry)
            );
            assert_eq!(
                state.attempt(Ok(WindowFrame::Retry)),
                Ok(WindowFrame::Retry)
            );
            assert!(state.attempt(Ok(WindowFrame::Retry)).is_err());
            assert_eq!(
                state.attempt(Ok(WindowFrame::Presented)),
                Ok(WindowFrame::Presented)
            );
        }
        for width in 600..650 {
            state.track_size(width, 400, 1.0);
            assert_eq!(
                state.attempt(Ok(WindowFrame::Retry)),
                Ok(WindowFrame::Retry)
            );
        }
        state.track_size(649, 400, 1.5);
        assert_eq!(state.retries, 0);
        state.disable();
        assert!(!state.enabled());
    }

    #[test]
    fn only_scene_applications_opt_in() {
        for preference in [
            BackendPreference::OpenGl,
            BackendPreference::Auto,
            BackendPreference::Software,
        ] {
            assert!(!Drawing::new(preference).enabled());
        }
        assert_eq!(
            Drawing::new(BackendPreference::Vulkan).preference,
            Some(GpuPreference::LowPower)
        );
        assert_eq!(
            Drawing::new(BackendPreference::VulkanHighPerformance).preference,
            Some(GpuPreference::HighPerformance)
        );
    }
}
