//! The first successful software present always precedes driver loading.
//! Subsequent frames keep using software until a complete device is ready.
use super::*;

impl Drawing {
    pub(in crate::desktop) fn pending(&self) -> bool {
        self.requested || self.preparing.is_some()
    }

    pub(in crate::desktop) fn suspend(&mut self, on_software: bool) {
        self.requested = false;
        self.cost = Default::default();
        #[cfg(all(feature = "startup-timing", windows))]
        if self.preparing.is_some() {
            crate::startup::mark("suspended");
        }
        self.preparing = None;
        if on_software {
            self.device = None;
            self.waiting = false;
        }
    }

    /// Whether the last frame was part of work that calls for the graphics card: get the
    /// device ready, or change to the one that is.
    pub(super) fn note(&mut self, busy: bool) {
        if self.waiting {
            self.waiting = !busy;
        } else if !self.pending() {
            self.requested = busy;
        }
    }
}

impl WindowState {
    pub(in crate::desktop) fn note_workload(&mut self, frame: &SoftwareFrame) {
        if self.gpu.preference.is_none() {
            return;
        }
        let workload = self.application.window_workload();
        if self.options.backend == BackendPreference::Auto && workload.is_none() {
            return;
        }
        let work = workload.unwrap_or_default();
        let pixels = u64::from(frame.width) * u64::from(frame.height);
        let changed = frame.damage.as_ref().map_or(pixels, |rects| {
            rects.iter().fold(0u64, |sum, r| {
                sum.saturating_add(u64::from(r.width) * u64::from(r.height))
            })
        });
        let busy = self.gpu.cost.observe(
            self.options.backend,
            std::time::Instant::now(),
            self.presented_frames == 0,
            pixels,
            changed,
            work.raster,
        );
        self.gpu.note(busy);
    }

    fn advance(&mut self, proxy: &EventLoopProxy<UserEvent>) -> Result<(), String> {
        if self.gpu.pending() && !self.drawable() {
            self.pause_drawing();
            return Ok(());
        }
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
                // Auto changes in the middle of lasting work, where the whole
                // window drawn again goes unseen, and not when a menu opens
                // an hour later. An explicit request also takes effect on a
                // completely static window.
                if self.options.backend == BackendPreference::Auto {
                    self.gpu.waiting = true;
                } else {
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
            let preference = self.gpu.preference.ok_or_else(disabled)?;
            #[cfg(target_os = "macos")]
            let preparation = {
                let _ = preference;
                Preparation::start(self.application.window_recording(), wake)?
            };
            #[cfg(not(target_os = "macos"))]
            let preparation = Preparation::start(self.window.as_ref(), preference, wake)?;
            #[cfg(windows)]
            let preparation = preparation.with_recording(self.application.window_recording());
            self.gpu.preparing = Some(preparation);
            #[cfg(all(feature = "startup-timing", windows))]
            crate::startup::minimize_if_requested(&self.window);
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
