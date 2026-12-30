//! What painting needs of the page's text selection: for each laid-out piece
//! of text, the box to highlight and the colours in it.

use crate::{Document, NodeId};
use div_style::Color;
use std::collections::HashMap;

/// The selected part of one piece of text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SelectedText {
    /// Left, top, right and bottom of the highlight, from the top left corner
    /// of the text's fragment.
    pub rect: [f32; 4],
    /// The line runs down the page.
    pub vertical: bool,
    /// The highlight.
    pub background: Color,
    /// The colour of the text on it, unless it keeps its own.
    pub color: Option<Color>,
}

/// The colours of a selection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SelectionColors {
    /// The highlight.
    pub background: Color,
    /// The colour of the text on it, unless it keeps its own.
    pub color: Option<Color>,
}

impl SelectionColors {
    /// Chromium's colours where no rule sets others and the user has none of
    /// their own. The highlight is opaque
    /// over white, and lets other backgrounds show.
    pub fn initial() -> Self {
        Self {
            background: Color::from_rgba8(0, 65, 198, 204),
            color: Some(Color::from_rgba8(255, 255, 255, 255)),
        }
    }
}

/// By text node and the piece's start in its inline formatting context.
pub type SelectedPieces = HashMap<(NodeId, usize), SelectedText>;

/// The part of a piece of text that an input method composes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ComposedText {
    /// Where it starts along the line, from the start of the text's fragment.
    pub from: f32,
    /// Where it ends.
    pub to: f32,
    /// The line runs down the page.
    pub vertical: bool,
}

/// By the same keys.
pub type ComposedPieces = HashMap<(NodeId, usize), ComposedText>;

/// The fragment that owns the editing caret's paint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageCaretOwner {
    /// A shaped piece of text, identified by its start in the inline context.
    Text(NodeId, usize),
    /// A line's forced break, whose position is available in the line fragment.
    Break(NodeId),
    /// An empty element's own box.
    Box(NodeId),
}

/// A collapsed editing selection to paint in the document's normal paint order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageCaret {
    /// The fragment or break place this rectangle is relative to.
    pub owner: PageCaretOwner,
    /// Left, top, right and bottom in layout coordinates.
    pub rect: [f32; 4],
    /// Resolved CSS `caret-color`.
    pub color: Color,
}

impl Document {
    /// The visible editing caret, if any.
    pub fn page_caret(&self) -> Option<PageCaret> {
        self.page_caret
    }

    /// Update the caret for the next paint recording.
    pub fn set_page_caret(&mut self, caret: Option<PageCaret>) {
        self.page_caret = caret;
    }

    /// The selected part of a piece of `node`'s text.
    pub fn selected_text(&self, node: NodeId, text_start: usize) -> Option<&SelectedText> {
        if self.selected_text.is_empty() {
            return None;
        }
        self.selected_text.get(&(node, text_start))
    }

    /// The part of a piece of `node`'s text that an input method composes.
    pub fn composed_text(&self, node: NodeId, text_start: usize) -> Option<ComposedText> {
        if self.composed_text.is_empty() {
            return None;
        }
        self.composed_text.get(&(node, text_start)).copied()
    }

    /// Every composed piece.
    pub fn composed_pieces(&self) -> &ComposedPieces {
        &self.composed_text
    }

    /// Replace what is painted as composed.
    pub fn set_composed_pieces(&mut self, pieces: ComposedPieces) {
        self.composed_text = pieces;
    }

    /// Every selected piece.
    pub fn selected_pieces(&self) -> &SelectedPieces {
        &self.selected_text
    }

    /// Replace what is painted as selected.
    pub fn set_selected_pieces(&mut self, pieces: SelectedPieces) {
        self.selected_text = pieces;
    }

    /// The colours of a selection that no rule gives others.
    pub fn initial_selection_colors(&self) -> SelectionColors {
        match &self.forced_colors {
            Some(forced) => SelectionColors {
                background: forced.highlight_color(),
                color: Some(forced.highlight_text_color()),
            },
            None => SelectionColors::initial(),
        }
    }

    /// The text field with a selection, and the colours of that.
    pub fn field_selection(&self) -> Option<(NodeId, SelectionColors)> {
        self.field_selection
    }

    /// Replace the text field with a selection.
    pub fn set_field_selection(&mut self, field: Option<(NodeId, SelectionColors)>) {
        self.field_selection = field;
    }
}
