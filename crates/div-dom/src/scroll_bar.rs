//! The parts of a scroll bar, and the one that is drawn as used.

use crate::NodeId;

/// A part of a classic scroll bar, from its start to its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScrollBarPart {
    /// The arrow button that scrolls towards the start.
    BackArrow,
    /// The track before the thumb.
    TrackBefore,
    /// The thumb.
    Thumb,
    /// The track after the thumb.
    TrackAfter,
    /// The arrow button that scrolls towards the end.
    ForwardArrow,
}

/// The thumb or arrow that a pointer is on or holds, which is drawn darker,
/// or lighter in a dark colour scheme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ScrollBarHighlight {
    /// The node that scrolls.
    pub node: NodeId,
    /// Whether the part is in its horizontal bar.
    pub horizontal: bool,
    /// The part.
    pub part: ScrollBarPart,
}
