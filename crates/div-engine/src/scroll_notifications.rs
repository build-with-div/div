//! Owned scroll notifications shared by all native offset producers.
use crate::{Engine, NodeHandle};
use div_dom::NodeId;
use std::collections::{HashSet, VecDeque};

#[derive(Default)]
pub(crate) struct ScrollNotifications {
    pending: VecDeque<NodeHandle>,
    targets: HashSet<NodeHandle>,
    /// Scrollers that moved and have not had their `scrollend` yet, in the
    /// order they first moved.
    unsettled: Vec<NodeHandle>,
}

impl ScrollNotifications {
    fn enqueue(&mut self, target: NodeHandle) {
        if self.targets.insert(target) {
            self.pending.push_back(target);
        }
        if !self.unsettled.contains(&target) {
            self.unsettled.push(target);
        }
    }

    pub(crate) fn retire(&mut self, removed: &[NodeHandle]) {
        self.pending.retain(|target| !removed.contains(target));
        self.targets.retain(|target| !removed.contains(target));
        self.unsettled.retain(|target| !removed.contains(target));
    }
}

impl Engine {
    pub(crate) fn enqueue_scroll_notification(&mut self, node: NodeId) {
        if let Some(index) = self.node_slots.get(&node).copied() {
            let target = self.handle_for_slot(index);
            self.scroll_notifications.enqueue(target);
        }
    }

    /// Whether native offset changes await an owning-thread event turn.
    /// This query does no layout or paint and invokes no application callback.
    pub fn has_pending_scroll_events(&self) -> bool {
        !self.scroll_notifications.pending.is_empty()
    }

    /// Transfer ordered, coalesced scroll targets to the native event owner.
    /// Handles retain their document and generation identity. This operation
    /// invokes no callbacks; consumers deliver only to live targets after the
    /// Engine borrow has ended. A later offset change can schedule a new turn.
    pub fn drain_scroll_events(&mut self) -> Vec<NodeHandle> {
        self.scroll_notifications.targets.clear();
        self.scroll_notifications.pending.drain(..).collect()
    }

    /// Whether a scroll of `target` is still under way: its new offset has not
    /// been reported, an animation or a fling moves it, or a finger holds it.
    fn scroll_is_under_way(&self, target: NodeHandle) -> bool {
        self.scroll_notifications.targets.contains(&target)
            || self
                .scroll_animations
                .values()
                .any(|animation| animation.target == target)
            || self.scroll_motion.holds(target)
    }

    /// Whether a scroller came to rest and its `scrollend` waits for an event
    /// turn. This query does no layout and invokes no callback.
    pub fn has_pending_scroll_end_events(&self) -> bool {
        self.scroll_notifications
            .unsettled
            .iter()
            .any(|target| !self.scroll_is_under_way(*target))
    }

    /// Take the scrollers that came to rest since they last moved, in the order
    /// they started (CSSOM View, "scrolling events"). Drain the scroll events
    /// first: a scroller whose new offset is not reported yet stays behind.
    pub fn drain_scroll_end_events(&mut self) -> Vec<NodeHandle> {
        let unsettled = std::mem::take(&mut self.scroll_notifications.unsettled);
        let (moving, settled) = unsettled
            .into_iter()
            .partition(|target| self.scroll_is_under_way(*target));
        self.scroll_notifications.unsettled = moving;
        settled
    }
}
