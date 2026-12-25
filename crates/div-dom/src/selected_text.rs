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

/// By text node and the piece's start in its inline formatting context.
pub type SelectedPieces = HashMap<(NodeId, usize), SelectedText>;

impl Document {
    /// The selected part of a piece of `node`'s text.
    pub fn selected_text(&self, node: NodeId, text_start: usize) -> Option<&SelectedText> {
        if self.selected_text.is_empty() {
            return None;
        }
        self.selected_text.get(&(node, text_start))
    }

    /// Every selected piece.
    pub fn selected_pieces(&self) -> &SelectedPieces {
        &self.selected_text
    }

    /// Replace what is painted as selected.
    pub fn set_selected_pieces(&mut self, pieces: SelectedPieces) {
        self.selected_text = pieces;
    }
}
