//! Give a scheduled callback its own event. A system repaint can arrive
//! at any time and must still paint, even when the document hasn't changed.

use super::{
    ActiveEventLoop, EventLoopProxy, Instant, OwnedDisplayHandle, PlatformError, Runtime,
    UserEvent, WindowController, WindowState,
};

/// A repaint for input, resizing or recovery takes precedence over an
/// animation tick, even if both requests reach the window in one round.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Pending {
    #[default]
    Idle,
    Callback(u64),
    Repaint,
}

impl Pending {
    fn request(self, callback_only: bool, round: u64) -> Self {
        match (self, callback_only) {
            (Self::Repaint, _) | (_, false) => Self::Repaint,
            (Self::Idle, true) => Self::Callback(round),
            (Self::Callback(_), true) => self,
        }
    }
}

impl WindowState {
    pub(super) fn frame_to_present(
        &mut self,
        time_ms: f64,
        allow_skip: bool,
    ) -> Option<super::SoftwareFrame> {
        let frame =
            super::window_recovery::call(self.application.as_mut(), "rendering a frame", |app| {
                if allow_skip {
                    app.render_frame(time_ms, true)
                } else {
                    app.render(time_ms).map(Some)
                }
            });
        match frame {
            Some(frame) => frame,
            None => {
                self.discarded_frame = true;
                None
            }
        }
    }

    fn callback_only(&self) -> bool {
        self.presented_frames > 0
            && !self.discarded_frame
            && self.application.has_frame_callbacks()
            && !self.application.needs_redraw()
    }

    pub(super) fn request_frame(&self, proxy: &EventLoopProxy<UserEvent>, round: u64) {
        let old = self.pending_frame.get();
        let request = old.request(self.callback_only(), round);
        if let Pending::Callback(round) = request {
            if request == old {
                return;
            }
            self.pending_frame.set(request);
            if proxy
                .send_event(UserEvent::Callback(self.window.id(), round))
                .is_ok()
            {
                return;
            }
        }
        self.pending_frame.set(Pending::Repaint);
        self.window.request_redraw();
    }

    pub(super) fn redraw(
        &mut self,
        display: &OwnedDisplayHandle,
        started: Instant,
    ) -> Result<(), PlatformError> {
        // A native repaint runs the callbacks too. A queued event for
        // this round must not also run callbacks for the next frame.
        self.pending_frame.set(Pending::Idle);
        self.draw_frame(display, started, false)
    }
}

impl<C: WindowController> Runtime<C> {
    pub(super) fn callback_frame(
        &mut self,
        event_loop: &ActiveEventLoop,
        window: super::WindowId,
        round: u64,
    ) {
        let Some(index) = self.index_of(window) else {
            return;
        };
        let state = &mut self.windows[index];
        if state.pending_frame.get() != Pending::Callback(round) {
            return;
        }
        state.pending_frame.set(Pending::Idle);
        if !state.in_frame_round() {
            return;
        }
        if !state.callback_only() {
            state.request_redraw();
            return;
        }
        let result = state.draw_frame(&self.display, self.started, true);
        state.drawn_round = self.frame_round;
        state.sync_popups(event_loop, &self.display);
        if self.check(event_loop, result) {
            self.apply_commands(event_loop);
            self.exit_if_requested(event_loop);
        }
        // Let about_to_wait schedule another round after queued input
        // and other windows have had a turn.
    }
}

#[cfg(test)]
mod tests {
    use super::Pending::*;

    #[test]
    fn callbacks_coalesce_and_never_replace_a_repaint() {
        let queued = Idle.request(true, 3);
        assert_eq!(queued, Callback(3));
        assert_eq!(queued.request(true, 4), queued);
        assert_eq!(queued.request(false, 4), Repaint);
        assert_eq!(Repaint.request(true, 4), Repaint);
        assert_eq!(Idle.request(false, 5), Repaint);
        assert_ne!(Idle.request(true, 5), queued);
    }
}
