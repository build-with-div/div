//! A callback can tell the PNG hook it is part of a finite sequence.
//! Ordinary frame callbacks can run forever, for instance a game loop.

use super::{AnimationFrameCallbacks, AnimationFrameHandle, Document, NonZeroU64};

pub(crate) struct PendingFrame {
    finite: bool,
    callback: Box<dyn FnOnce(f64)>,
}

impl Document {
    /// Request one frame of an animation that ends. This works like
    /// [`request_animation_frame`](Self::request_animation_frame), including
    /// cancellation. When drawing a still with `DIV_RENDER_PNG`, the app
    /// also runs these callbacks during the next three seconds of simulated
    /// time. Use this method for each step of the animation.
    pub fn request_finite_animation_frame(
        &self,
        callback: impl FnOnce(f64) + 'static,
    ) -> AnimationFrameHandle {
        self.queue_frame(callback, true)
    }

    pub(super) fn queue_frame(
        &self,
        callback: impl FnOnce(f64) + 'static,
        finite: bool,
    ) -> AnimationFrameHandle {
        let mut frames = self.inner.animation_frames.borrow_mut();
        let id = frames.last + 1;
        frames.last = id;
        frames.callbacks.insert(
            id,
            PendingFrame {
                finite,
                callback: Box::new(callback),
            },
        );
        AnimationFrameHandle(NonZeroU64::new(id).expect("ids start at 1"))
    }
}

impl AnimationFrameCallbacks {
    pub(crate) fn has_finite(&self) -> bool {
        self.callbacks.values().any(|frame| frame.finite)
    }

    pub(super) fn next_due(
        &mut self,
        last: u64,
        finite_only: bool,
    ) -> Option<Box<dyn FnOnce(f64)>> {
        if finite_only {
            let (&id, _) = self
                .callbacks
                .range(..=last)
                .find(|(_, frame)| frame.finite)?;
            return self.callbacks.remove(&id).map(|frame| frame.callback);
        }
        let first = self.callbacks.first_entry()?;
        (*first.key() <= last).then(|| first.remove().callback)
    }
}
