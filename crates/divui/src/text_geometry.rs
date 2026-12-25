//! Where text is on the screen, and which character is at a point.

use crate::{Document, Error, Rect, TextNode};
use std::ops::Range;

/// A place between two characters of a text node
/// (CSSOM View's `CaretPosition`).
#[derive(Clone, Debug)]
pub struct CaretPosition {
    /// The text node that holds the position.
    pub node: TextNode,
    /// The byte offset in the node's data.
    pub offset: usize,
}

impl TextNode {
    /// The client rectangles of a byte range of this node's text, in logical
    /// viewport coordinates: one for each run of text on each line, as
    /// `Range.getClientRects()` reports them. An empty range gives an
    /// empty rectangle where a caret stands, or two where one run ends and the
    /// next begins. Reading flushes layout.
    ///
    /// Fails if the range does not lie on character boundaries.
    pub fn range_client_rects(&self, range: Range<usize>) -> Result<Vec<Rect>, Error> {
        self.document.with_engine_mut(|engine| {
            engine.text_range_rects(self.handle, range.start, range.end)
        })
    }
}

impl Document {
    /// The caret position nearest to a point of the viewport, as
    /// `document.caretPositionFromPoint()` gives it. `None` outside
    /// every element, or on a page without text. Reading flushes layout.
    pub fn caret_position_from_point(
        &self,
        x: f32,
        y: f32,
    ) -> Result<Option<CaretPosition>, Error> {
        let position = self.with_engine_mut(|engine| engine.caret_position_from_point(x, y))?;
        Ok(position.map(|(handle, offset)| CaretPosition {
            node: TextNode::from_handle(self.clone(), handle),
            offset,
        }))
    }
}
