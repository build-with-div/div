//! Owned scroll notifications shared by all native offset producers.
use crate::{Engine, NodeHandle};
use div_dom::NodeId;
use std::collections::{HashSet, VecDeque};

/// What a scroller has to report (CSSOM View, "scrolling events").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScrollNotification {
    /// Its offset changed: `scroll`.
    Moved,
    /// Its scroll is over: `scrollend`.
    Ended,
}

/// The reports that wait for an event turn, in the order they were made. One
/// that waits already is not made again.
#[derive(Default)]
pub(crate) struct ScrollNotifications {
    pending: VecDeque<(NodeHandle, ScrollNotification)>,
    known: HashSet<(NodeHandle, ScrollNotification)>,
}

impl ScrollNotifications {
    /// How many entries it holds, for tests that look for leaks.
    pub(crate) fn retained(&self) -> usize {
        self.pending.len() + self.known.len()
    }

    fn enqueue(&mut self, target: NodeHandle, notification: ScrollNotification) {
        if self.known.insert((target, notification)) {
            self.pending.push_back((target, notification));
        }
    }

    pub(crate) fn retire(&mut self, removed: &[NodeHandle]) {
        self.pending.retain(|(target, _)| !removed.contains(target));
        self.known.retain(|(target, _)| !removed.contains(target));
    }
}

impl Engine {
    pub(crate) fn enqueue_scroll_notification(&mut self, node: NodeId) {
        if let Some(index) = self.node_slots.get(&node).copied() {
            let target = self.handle_for_slot(index);
            self.scroll_notifications
                .enqueue(target, ScrollNotification::Moved);
        }
    }

    /// Report that the scroll of `target` is over: it reached its offset, or
    /// it was stopped on the way.
    pub(crate) fn end_scroll(&mut self, target: NodeHandle) {
        self.scroll_notifications
            .enqueue(target, ScrollNotification::Ended);
    }

    /// Stop the animated scroll of `target`. Whether there was one, which has
    /// then ended without reaching its offset.
    pub(crate) fn stop_scroll_animation(&mut self, target: NodeHandle) -> bool {
        let before = self.scroll_animations.len();
        self.scroll_animations
            .retain(|_, animation| animation.target != target);
        self.scroll_animations.len() != before
    }

    /// Whether native offset changes await an owning-thread event turn.
    /// This query does no layout or paint and invokes no application callback.
    pub fn has_pending_scroll_events(&self) -> bool {
        !self.scroll_notifications.pending.is_empty()
    }

    /// Transfer ordered, coalesced scroll reports to the native event owner.
    /// Handles retain their document and generation identity. This operation
    /// invokes no callbacks; consumers deliver only to live targets after the
    /// Engine borrow has ended. A later offset change can schedule a new turn.
    pub fn drain_scroll_notifications(&mut self) -> Vec<(NodeHandle, ScrollNotification)> {
        self.scroll_notifications.known.clear();
        self.scroll_notifications.pending.drain(..).collect()
    }

    /// [`Self::drain_scroll_notifications`] for a caller that only follows
    /// offsets: the scrollers that moved. The ends of scrolls are dropped.
    pub fn drain_scroll_events(&mut self) -> Vec<NodeHandle> {
        self.drain_scroll_notifications()
            .into_iter()
            .filter(|(_, notification)| *notification == ScrollNotification::Moved)
            .map(|(target, _)| target)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::ScrollNotification::{Ended, Moved};
    use crate::{Engine, NodeHandle, ViewportMetrics};
    use div_dom::ElementTag;

    fn scroller() -> (Engine, NodeHandle) {
        let viewport = ViewportMetrics::from_logical_size(400.0, 300.0, 1.0).unwrap();
        let mut engine = Engine::new(viewport).unwrap();
        let root = engine.root();
        let make = |engine: &mut Engine, parent, style: &str| {
            let node = engine.create_native_element(ElementTag::Div).unwrap();
            engine.set_attribute(node, "style", style).unwrap();
            engine.append_child(parent, node).unwrap();
            node
        };
        let port = make(&mut engine, root, "width:100px;height:100px;overflow:auto");
        make(&mut engine, port, "height:900px");
        engine.update().unwrap();
        (engine, port)
    }

    /// `scroll_inputs` of `observer-events-v1`: the scroll of a finger ends
    /// when it leaves, not while it rests.
    #[test]
    fn a_pan_ends_when_the_finger_leaves() {
        let (mut engine, port) = scroller();
        engine.begin_pan(port, 0.0, 10.0).unwrap();
        for _ in 0..3 {
            engine.pan_by(0.0, 10.0).unwrap();
            assert_eq!(engine.drain_scroll_notifications(), [(port, Moved)]);
        }
        engine.end_pan(0.0, 0.0).unwrap();
        assert_eq!(engine.drain_scroll_notifications(), [(port, Ended)]);

        // A finger that moved nothing ends nothing.
        engine.begin_pan(port, 0.0, 10.0).unwrap();
        engine.end_pan(0.0, 0.0).unwrap();
        assert!(!engine.has_pending_scroll_events());
    }

    #[test]
    fn a_fling_ends_when_it_has_run_out_or_is_stopped() {
        for stopped in [false, true] {
            let (mut engine, port) = scroller();
            engine.begin_pan(port, 0.0, 10.0).unwrap();
            engine.pan_by(0.0, 10.0).unwrap();
            engine.end_pan(0.0, 900.0).unwrap();
            assert_eq!(engine.drain_scroll_notifications(), [(port, Moved)]);
            let mut time = 0.0;
            for _ in 0..3 {
                time += 16.0;
                engine.set_animation_time(time).unwrap();
            }
            assert_eq!(engine.drain_scroll_notifications(), [(port, Moved)]);
            if stopped {
                assert!(engine.stop_fling());
                assert_eq!(engine.drain_scroll_notifications(), [(port, Ended)]);
                continue;
            }
            engine.set_animation_time(time + 60_000.0).unwrap();
            assert_eq!(
                engine.drain_scroll_notifications(),
                [(port, Moved), (port, Ended)]
            );
        }
    }

    /// `smooth_nowhere` of `observer-events-v1`, for a scroll with a time of
    /// its own.
    #[test]
    fn a_timed_scroll_that_goes_nowhere_has_no_end() {
        let (mut engine, port) = scroller();
        let scroll = |engine: &mut Engine, to: f64| {
            engine
                .smooth_scroll_to(port, 0.0, to, 100.0, Default::default())
                .unwrap()
        };
        scroll(&mut engine, 0.0);
        engine.set_animation_time(200.0).unwrap();
        let nowhere = scroll(&mut engine, 0.0);
        engine.cancel_smooth_scroll(nowhere).unwrap();
        assert!(!engine.has_pending_scroll_events());

        // It takes over the end of a scroll that it stops.
        scroll(&mut engine, 50.0);
        engine.set_animation_time(250.0).unwrap();
        assert_eq!(engine.drain_scroll_notifications(), [(port, Moved)]);
        let (_, here) = engine.scroll_offset(port).unwrap();
        scroll(&mut engine, here);
        engine.set_animation_time(400.0).unwrap();
        assert_eq!(engine.drain_scroll_notifications(), [(port, Ended)]);
    }

    /// `scroll_inputs`: each turn of the wheel is a scroll of its own.
    #[test]
    fn each_turn_of_the_wheel_ends() {
        let (mut engine, port) = scroller();
        for _ in 0..2 {
            engine.scroll_wheel(port, 0.0, 100.0).unwrap();
            assert_eq!(
                engine.drain_scroll_notifications(),
                [(port, Moved), (port, Ended)]
            );
        }
        // At the end nothing moves.
        engine.scroll_to(port, 0.0, 9000.0).unwrap();
        engine.drain_scroll_notifications();
        engine.scroll_wheel(port, 0.0, 100.0).unwrap();
        assert!(!engine.has_pending_scroll_events());
    }
}
