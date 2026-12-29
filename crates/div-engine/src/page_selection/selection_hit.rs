//! Places for selection on the empty parts of a page (pointer-gaps captures).

use super::{
    authored_children, Engine, EngineError, NodeHandle, NodeId, Origin, PagePress, PageSelection,
    PageText, Unit,
};
use crate::page_text::{Item, ItemKind};

impl Engine {
    pub(super) fn selection_hit(
        &self,
        page: &PageText,
        target: Option<NodeId>,
        x: f32,
        y: f32,
    ) -> Option<(usize, usize)> {
        // With only positioned content the body has no lines of its own.
        // On the root background the caret starts at the first rendered
        // place, even if a different positioned line is closer in space.
        if target.is_some()
            && target == self.document.document_element()
            && self
                .document
                .body_element()
                .and_then(|body| self.node_bounds(body))
                .is_some_and(|bounds| bounds.height == 0.0)
        {
            let first = page.runs.iter().find(|run| run.first < run.last)?.first;
            return Some((first, first));
        }
        // An empty block's synthetic item is at the end of its subtree.
        // Give its own box priority over any overlapping text below it.
        if let Some(hit) = target {
            if let Some(run) = page
                .runs
                .iter()
                .find(|run| run.node == hit && run.piece.is_none())
            {
                return Some((run.first, run.first));
            }
        }
        page.gap_at(target, x, y)
    }

    /// A background press beside inert content places the caret just
    /// after the outer inert subtree. It can't extend from its text.
    pub(super) fn press_beside_unselectable(
        &self,
        on: &Item,
        target: NodeHandle,
    ) -> Option<PagePress> {
        let mut node = on.node;
        let mut inert = None;
        while !node.is_none() {
            if self.document.attribute(node, "inert").is_some() {
                inert = Some(node);
            }
            node = self.document.node(node).parent;
        }
        let Some(inert) = inert else {
            return PagePress::beside_empty(on, target);
        };
        let parent = self.document.node(inert).parent;
        let index = authored_children(&self.document, parent).position(|child| child == inert)?;
        let at = self.page_point((parent, index + 1))?;
        Some(PagePress::new(
            PageSelection {
                anchor: at,
                focus: at,
            },
            Origin {
                start: at,
                end: at,
                unit: Unit::Character,
                held: false,
                on_selection: false,
                whole: false,
                scroll_from: None,
            },
            Some(target),
        ))
    }

    /// The frames move the box without sending a scrollend after each
    /// step. The recorded selection drag also has no scrollend on release.
    pub(super) fn move_for_selection(
        &mut self,
        scroller: NodeHandle,
        dx: f64,
        dy: f64,
    ) -> Result<(), EngineError> {
        let (x, y) = self.resolve_native_scroll_displacement(
            scroller,
            self.device_px(dx),
            self.device_px(dy),
        )?;
        self.move_scroller(scroller, x, y)?;
        Ok(())
    }
}

pub(super) fn empty_range(page: &PageText, from: usize, to: usize) -> bool {
    // A boundary between two empty boxes contributes no text. A range
    // from a text line to an empty block still includes its line break.
    let empty = |i| {
        page.items
            .get(i)
            .is_some_and(|item: &Item| item.kind == ItemKind::Empty)
    };
    empty(from)
        && empty(to)
        && page.items[from..to]
            .iter()
            .all(|item| matches!(item.kind, ItemKind::Empty | ItemKind::Break(_)))
}
