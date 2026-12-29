//! What an app tells a screen reader without showing it: `ariaNotify()`
//! (WAI-ARIA 1.3, section 10.3).
//!
//! AccessKit has no notification of its own, but its adapters announce a live
//! region when it appears. So what was said since a screen reader last looked is
//! one, a child of the window, which stays until the next announcement replaces
//! it. It always is a new node, so the same words twice are said twice.
//!
//! An adapter announces the new nodes of one update in no order. So there is
//! one for each priority, with a line for each announcement.

use crate::Engine;
use accesskit::{Live, Node, NodeId, Role};
use div_style::InvalidationClass;

/// More than these can't wait for a screen reader that isn't there.
const WAITING: usize = 16;

/// How soon a screen reader says an announcement: `AriaNotificationOptions`'
/// `priority`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum AriaNotifyPriority {
    /// After what is being said now.
    #[default]
    Normal,
    /// At once.
    High,
}

#[derive(Debug, Default)]
pub(crate) struct Announcements {
    waiting: Vec<(AriaNotifyPriority, String)>,
    /// Whether they are in the tree an adapter has.
    told: bool,
    next: u64,
}

impl Announcements {
    /// How many messages it holds, for tests that look for leaks.
    pub(crate) fn retained(&self) -> usize {
        self.waiting.len()
    }

    pub fn nodes(&self) -> Vec<(NodeId, Node)> {
        [
            (AriaNotifyPriority::High, Live::Assertive),
            (AriaNotifyPriority::Normal, Live::Polite),
        ]
        .into_iter()
        .enumerate()
        .filter_map(|(index, (priority, live))| {
            let lines: Vec<&str> = self
                .waiting
                .iter()
                .filter(|(own, _)| *own == priority)
                .map(|(_, text)| text.as_str())
                .collect();
            if lines.is_empty() {
                return None;
            }
            let mut node = Node::new(Role::Label);
            node.set_value(lines.join("\n"));
            node.set_live(live);
            node.set_live_atomic();
            // Bits 61 to 63 tell an element, its text, its marker and a run
            // apart; an announcement has the one that is left.
            let id = 1 << 61 | (self.next * 2 + index as u64) & 0xffff_ffff;
            Some((NodeId(id), node))
        })
        .collect()
    }

    /// Everything so far is in the tree an adapter has.
    pub fn mark_told(&mut self) {
        self.told = true;
    }

    fn add(&mut self, text: &str, priority: AriaNotifyPriority) {
        if self.told {
            self.waiting.clear();
            self.told = false;
            self.next += 1;
        }
        if self.waiting.len() == WAITING {
            self.waiting.remove(0);
        }
        self.waiting.push((priority, text.to_owned()));
    }
}

impl Engine {
    /// Have a screen reader say `text`, which the page does not show. Text of
    /// white space alone says nothing.
    pub fn aria_notify(&mut self, text: &str, priority: AriaNotifyPriority) {
        if text.trim().is_empty() {
            return;
        }
        self.announcements.add(text, priority);
        self.mark_dirty(InvalidationClass::Accessibility);
    }
}
