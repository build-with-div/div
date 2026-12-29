//! The first successful software present always precedes driver loading.
//! Subsequent frames keep using software until a complete device is ready.
use super::*;
use div_compositor::VulkanPreparation;
use std::time::Duration;

#[derive(Default)]
struct Work {
    first: bool,
    animation: bool,
    scroll: bool,
    pixels: u64,
    changed: u64,
    raster: Duration,
}

fn should_prepare(backend: BackendPreference, work: Work) -> bool {
    match backend {
        BackendPreference::Vulkan | BackendPreference::VulkanHighPerformance => true,
        BackendPreference::Auto => {
            // A cold raster includes font and buffer allocation. It cannot
            // predict the cost of a subsequent change to an idle page.
            work.animation
                || work.scroll
                || (!work.first
                    && work.changed > 0
                    && (work.pixels > 1_500_000
                        || (work.changed >= work.pixels / 4
                            && work.raster > Duration::from_millis(2))))
        }
        _ => false,
    }
}

impl WindowState {
    pub(in crate::desktop) fn note_workload(&mut self, frame: &SoftwareFrame, animation: bool) {
        if self.gpu.preference.is_none() || self.gpu.requested || self.gpu.preparing.is_some() {
            return;
        }
        let workload = self.application.window_workload();
        if self.options.backend == BackendPreference::Auto && workload.is_none() {
            return;
        }
        let work = workload.unwrap_or_default();
        let scroll = work.scroll_generation != self.gpu.scroll_generation;
        self.gpu.scroll_generation = work.scroll_generation;
        let pixels = u64::from(frame.width) * u64::from(frame.height);
        let changed = frame.damage.as_ref().map_or(pixels, |rects| {
            rects.iter().fold(0u64, |sum, r| {
                sum.saturating_add(u64::from(r.width) * u64::from(r.height))
            })
        });
        self.gpu.requested = should_prepare(
            self.options.backend,
            Work {
                first: self.presented_frames == 0,
                animation: animation || work.animation,
                scroll,
                pixels,
                changed,
                raster: work.raster,
            },
        );
    }

    fn advance(&mut self, proxy: &EventLoopProxy<UserEvent>) -> Result<(), String> {
        if let Some(pending) = &mut self.gpu.preparing {
            // SAFETY: this state owns the same native window for the whole
            // preparation. Its GPU fields are released before the window.
            if let Some(device) = unsafe { pending.poll(self.window.clone()) }? {
                #[cfg(all(feature = "startup-timing", windows))]
                crate::startup::mark("prepared");
                self.gpu.preparing = None;
                self.gpu.device = Some(device);
                #[cfg(windows)]
                self.gpu.monitor_changed();
                // Auto switches on the next real change. An explicit
                // request also takes effect on a completely static window.
                if self.options.backend != BackendPreference::Auto {
                    self.request_redraw();
                }
            }
        } else if self.gpu.requested && self.presented_frames > 0 {
            self.gpu.requested = false;
            if remote_session() {
                return Err("remote desktop session".into());
            }
            let proxy = std::sync::Mutex::new(proxy.clone());
            let wake = Arc::new(move || {
                if let Ok(proxy) = proxy.lock() {
                    let _ = proxy.send_event(UserEvent::DriverReady);
                }
            });
            #[cfg(all(feature = "startup-timing", windows))]
            crate::startup::mark("preparing");
            self.gpu.preparing = Some(VulkanPreparation::start(
                self.window.as_ref(),
                self.gpu.preference.ok_or("Vulkan disabled")?,
                wake,
            )?);
        }
        Ok(())
    }
}

impl<C: WindowController> Runtime<C> {
    pub(in crate::desktop) fn prepare_windows(&mut self) -> Result<(), PlatformError> {
        // Serialize new devices, never frame drawing. A second window
        // can then find the first one's shared instance and context.
        let start = self
            .windows
            .iter()
            .position(|state| state.gpu.preparing.is_some())
            .unwrap_or(0);
        // A window earlier in the list may have requested setup while a
        // later one was preparing. Its last redraw may be its last wake.
        let (earlier, rest) = self.windows.split_at_mut(start);
        for state in rest.iter_mut().chain(earlier) {
            if let Err(reason) = state.advance(&self.proxy) {
                state.gpu.disable();
                state.send(PlatformEvent::BackendChanged(BackendStatus {
                    active: BackendPreference::Software,
                    fallback_reason: Some(reason),
                }))?;
            }
            if state.gpu.preparing.is_some() {
                break;
            }
        }
        Ok(())
    }
}

#[test]
fn auto_waits_for_useful_work() {
    use BackendPreference::*;
    let update = || Work {
        pixels: 800_000,
        changed: 800_000,
        raster: Duration::from_millis(3),
        ..Work::default()
    };
    assert!(!should_prepare(
        Auto,
        Work {
            first: true,
            ..update()
        }
    ));
    assert!(should_prepare(Auto, update()));
    assert!(!should_prepare(
        Auto,
        Work {
            raster: Duration::from_millis(2),
            ..update()
        }
    ));
    for changed in [0, 60, 800, 40_000] {
        assert!(!should_prepare(
            Auto,
            Work {
                changed,
                ..update()
            }
        ));
    }
    assert!(should_prepare(
        Auto,
        Work {
            animation: true,
            ..Work::default()
        }
    ));
    assert!(should_prepare(
        Auto,
        Work {
            scroll: true,
            ..Work::default()
        }
    ));
    assert!(should_prepare(
        Auto,
        Work {
            pixels: 1_500_001,
            changed: 1,
            ..Work::default()
        }
    ));
    assert!(!should_prepare(
        Auto,
        Work {
            pixels: 1_500_001,
            ..Work::default()
        }
    ));
    for backend in [Software, OpenGl] {
        assert!(!should_prepare(
            backend,
            Work {
                animation: true,
                ..update()
            }
        ));
    }
    for backend in [Vulkan, VulkanHighPerformance] {
        assert!(should_prepare(
            backend,
            Work {
                first: true,
                ..Work::default()
            }
        ));
    }
}
