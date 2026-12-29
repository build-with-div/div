//! Time steps for a still picture of the app. Only the PNG hook uses these.

use crate::{Engine, EngineError};
use div_style::{IterationCount, PlayState};

impl Engine {
    /// Whether advancing the document clock can finish a running effect.
    #[doc(hidden)]
    pub fn has_finite_preview_animation(&self) -> bool {
        !self.scroll_animations.is_empty()
            || self.animations.values().any(|effect| {
                !effect.ended
                    && effect.timeline.is_document()
                    && effect.options.play_state == PlayState::Running
                    && effect.options.playback_rate != 0.0
                    && effect.options.iterations != IterationCount::Infinite
            })
            || self
                .image_playback
                .has_finite_animation(self.animation_time_ms)
    }

    /// Advance an app preview without moving looping effects or images.
    /// Reanchor loops so they can continue from the same position afterwards.
    #[doc(hidden)]
    pub fn set_preview_time(&mut self, time_ms: f64) -> Result<(), EngineError> {
        if !time_ms.is_finite() || time_ms < self.animation_time_ms {
            return Err(EngineError::InvalidInput(
                "preview time must be finite and monotonic",
            ));
        }
        let now = self.animation_time_ms / 1000.0;
        let next = time_ms / 1000.0;
        for effect in self.animations.values_mut() {
            if effect.timeline.is_document()
                && effect.options.iterations == IterationCount::Infinite
                && effect.hold_time_seconds.is_none()
            {
                let current = effect.current_time(now);
                effect.set_document_current_time_start(next, current);
                effect.reanchor(next, current);
            }
        }
        self.image_playback
            .defer_loops(time_ms - self.animation_time_ms);
        self.set_animation_time(time_ms)
    }
}
