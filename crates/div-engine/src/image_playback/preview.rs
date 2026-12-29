//! A still preview keeps looping pictures on their first frame.

use super::ImagePlayback;

impl ImagePlayback {
    pub(crate) fn has_finite_animation(&self, now: f64) -> bool {
        self.shown.iter().any(|id| {
            self.known
                .get(id)
                .and_then(Option::as_ref)
                .is_some_and(|image| image.animation.plays.is_some() && image.at(now).1.is_some())
        })
    }

    pub(crate) fn defer_loops(&mut self, delta: f64) {
        for image in self.known.values_mut().flatten() {
            if image.animation.plays.is_none() {
                image.began += delta;
            }
        }
    }
}
