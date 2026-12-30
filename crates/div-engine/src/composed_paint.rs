//! The part of an editing host's text that an input method composes, which
//! painting underlines. A text field has its own (`text_control_painter`).

use super::*;
use crate::page_text::PageText;
use crate::InvalidationClass;
use div_dom::{ComposedPieces, ComposedText, NodeId};

impl Engine {
    /// Give painting the composed part of every piece of text, and name the
    /// text nodes whose part changed.
    pub(crate) fn sync_composed_text(&mut self) {
        let composing = self.page_selection.host_history.composition.is_some();
        if !composing && self.document.composed_pieces().is_empty() {
            return;
        }
        let pieces = self.composed_pieces().unwrap_or_default();
        let shown = self.document.composed_pieces();
        let changed: Vec<NodeId> = pieces
            .iter()
            .filter(|(key, piece)| shown.get(key) != Some(piece))
            .chain(shown.iter().filter(|(key, _)| !pieces.contains_key(key)))
            .map(|((node, _), _)| *node)
            .filter(|node| self.node_slots.contains_key(node))
            .collect();
        for node in changed {
            self.paint_changes
                .note(InvalidationClass::Paint, Some(node));
        }
        self.document.set_composed_pieces(pieces);
    }

    fn composed_pieces(&self) -> Option<ComposedPieces> {
        let composition = self.page_selection.host_history.composition.as_ref()?;
        let preview = composition.preview.filter(|range| !range.is_collapsed())?;
        let page = PageText::build(self)?;
        let gap = |point: PagePoint| {
            let node = self.resolve(point.node).ok()?;
            page.gap_of(&self.document, (node, point.offset))
        };
        let (from, to) = (gap(preview.anchor)?, gap(preview.focus)?);
        let mut pieces = ComposedPieces::new();
        for run in &page.runs {
            let Some(piece) = &run.piece else {
                continue;
            };
            let (first, last) = (run.first.max(from), run.last.min(to));
            if first >= last {
                continue;
            }
            let glyph = |gap: usize| {
                if gap == run.last {
                    piece.characters
                } else {
                    page.items[gap].glyph
                }
            };
            let [left, top, right, bottom] = piece.highlight(glyph(first), glyph(last), 0.0);
            let vertical = piece.is_vertical();
            let (from, to) = if vertical {
                (top, bottom)
            } else {
                (left, right)
            };
            let composed = ComposedText { from, to, vertical };
            pieces.insert((run.node, run.text_start), composed);
        }
        Some(pieces)
    }
}
