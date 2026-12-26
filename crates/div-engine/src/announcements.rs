//! What an app tells a screen reader without showing it: `ariaNotify()`
//! (WAI-ARIA 1.3, section 10.3).
//!
//! AccessKit has no notification of its own, but its adapters announce a live
//! region when it appears. So each announcement is one, a child of the window,
//! which stays until the next announcement replaces it. A new one always is a
//! new node, so the same words twice are said twice.

use crate::Engine;
use accesskit::{Live, Node, NodeId, Role};
use div_style::InvalidationClass;

/// More than these can't wait for a screen reader that isn't there.
const WAITING: usize = 16;

/// How soon a screen reader says an announcement: `AriaNotificationOptions`'
/// `priority`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum NotificationPriority {
    /// After what is being said now.
    #[default]
    Normal,
    /// At once.
    High,
}

#[derive(Debug, Default)]
pub(crate) struct Announcements {
    waiting: Vec<(NodeId, Node)>,
    /// How many of them a screen reader has been told.
    told: usize,
    next: u64,
}

impl Announcements {
    pub fn nodes(&self) -> &[(NodeId, Node)] {
        &self.waiting
    }

    /// Everything so far is in the tree an adapter has.
    pub fn mark_told(&mut self) {
        self.told = self.waiting.len();
    }

    fn add(&mut self, text: &str, priority: NotificationPriority) {
        self.waiting.drain(..self.told);
        self.told = 0;
        if self.waiting.len() == WAITING {
            self.waiting.remove(0);
        }
        let mut node = Node::new(Role::Label);
        node.set_value(text);
        node.set_live(match priority {
            NotificationPriority::Normal => Live::Polite,
            NotificationPriority::High => Live::Assertive,
        });
        node.set_live_atomic();
        self.next += 1;
        // Bits 61 to 63 tell an element, its text, its marker and a run
        // apart; an announcement has the one that is left.
        self.waiting
            .push((NodeId(1 << 61 | self.next & 0xffff_ffff), node));
    }
}

impl Engine {
    /// Have a screen reader say `text`, which the page does not show. Text of
    /// white space alone says nothing.
    pub fn aria_notify(&mut self, text: &str, priority: NotificationPriority) {
        if text.trim().is_empty() {
            return;
        }
        self.announcements.add(text, priority);
        self.mark_dirty(InvalidationClass::Accessibility);
    }
}
