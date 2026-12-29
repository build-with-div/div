//! The animation events that an application may take by polling, besides the
//! listeners that get them at once.

use crate::AnimationEvent;
use std::collections::VecDeque;

/// How many events an [`AnimationEventQueue`] keeps. A screen where every one
/// of 60,000 rows starts an animation in one frame stays below it, and full it
/// takes a few megabytes. An endless animation adds up to one event a frame,
/// so an application that never polls would otherwise keep them for ever.
pub const ANIMATION_EVENT_QUEUE_LIMIT: usize = 65_536;

/// The newest [`ANIMATION_EVENT_QUEUE_LIMIT`] events nobody has taken yet,
/// oldest first.
#[derive(Debug, Default)]
pub struct AnimationEventQueue(VecDeque<AnimationEvent>);

impl AnimationEventQueue {
    /// Take the oldest event.
    pub fn pop(&mut self) -> Option<AnimationEvent> {
        self.0.pop_front()
    }

    /// How many events wait to be taken.
    #[allow(clippy::len_without_is_empty)]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Take all events, oldest first.
    pub fn take(&mut self) -> Vec<AnimationEvent> {
        std::mem::take(&mut self.0).into()
    }
}

/// Adds events at the end. Beyond the limit the oldest ones are dropped.
impl Extend<AnimationEvent> for AnimationEventQueue {
    fn extend<I: IntoIterator<Item = AnimationEvent>>(&mut self, events: I) {
        for event in events {
            if self.0.len() == ANIMATION_EVENT_QUEUE_LIMIT {
                self.0.pop_front();
            }
            self.0.push_back(event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AnimationEventKind, AnimationId, Engine};
    use div_geometry::ViewportMetrics;
    use div_style::StyleProperty;

    fn iterations(range: std::ops::Range<usize>) -> impl Iterator<Item = AnimationEvent> {
        let viewport = ViewportMetrics::from_logical_size(10.0, 10.0, 1.0).unwrap();
        let target = Engine::new(viewport).unwrap().root();
        range.map(move |iteration| AnimationEvent {
            animation: AnimationId(1),
            target,
            property: StyleProperty::Opacity,
            kind: AnimationEventKind::Iteration,
            elapsed_time_ms: 0.0,
            iteration: iteration as u64,
        })
    }

    #[test]
    fn the_queue_keeps_everything_up_to_its_limit_and_then_the_newest() {
        const LIMIT: usize = ANIMATION_EVENT_QUEUE_LIMIT;
        let mut queue = AnimationEventQueue::default();
        queue.extend(iterations(0..LIMIT));
        assert_eq!(queue.0.len(), LIMIT);
        assert_eq!(queue.0[0].iteration, 0);

        queue.extend(iterations(LIMIT..LIMIT + 1));
        assert_eq!(queue.0.len(), LIMIT);
        assert_eq!(queue.pop().unwrap().iteration, 1);
        let rest = queue.take();
        assert_eq!(rest.len(), LIMIT - 1);
        assert_eq!(rest[0].iteration, 2);
        assert_eq!(rest[LIMIT - 2].iteration, LIMIT as u64);
        assert!(queue.pop().is_none());
    }
}
