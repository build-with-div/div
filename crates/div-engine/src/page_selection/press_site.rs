//! A caret can use the nearest rendered position, including an empty block.
//! That position alone tells us neither where the press went nor what to scroll.

use super::{Engine, NodeHandle, NodeId, Origin, PagePress, PageSelection};
use crate::page_text::{Item, ItemKind};

impl Engine {
    /// Only text in the pressed subtree can start selection autoscroll.
    /// Start the ancestor walk at the hit, even when a nearby run belongs
    /// to a different scroll box.
    pub(super) fn selection_scroll_origin(
        &self,
        target: NodeId,
        item: &Item,
    ) -> Option<NodeHandle> {
        if !item.selectable
            || !matches!(
                item.kind,
                ItemKind::Char | ItemKind::Space | ItemKind::Newline
            )
        {
            return None;
        }
        let pressed = self.node_handle(target)?;
        self.subtree_contains(pressed, self.node_handle(item.node)?)
            .then_some(pressed)
    }
}

impl PagePress {
    pub(super) fn new(
        selection: PageSelection,
        origin: Origin,
        select_start: Option<NodeHandle>,
    ) -> Self {
        Self {
            change: Some((selection, origin)),
            select_start,
        }
    }

    /// An inert empty block behind the hit doesn't supply a caret. The
    /// selectable element actually pressed still gets its cancelable event.
    pub(super) fn beside_empty(item: &Item, target: NodeHandle) -> Option<Self> {
        (item.kind == ItemKind::Empty).then_some(Self {
            change: None,
            select_start: Some(target),
        })
    }
}
