//! The look of scroll bars, their parts, and what is drawn of them now.

use crate::NodeId;
use std::collections::HashMap;

/// How scroll bars look, and whether they take room from the content.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ScrollBarLook {
    /// Chromium's on Windows and Linux, with arrow buttons. They take room.
    #[default]
    Fluent,
    /// Those of macOS that always show. They take room.
    MacClassic,
    /// Those of macOS that lie over the content, show while it scrolls and
    /// then fade.
    MacOverlay,
}

impl ScrollBarLook {
    /// Whether the bars lie over the content.
    pub fn is_overlay(self) -> bool {
        self == Self::MacOverlay
    }
}

/// What shows of an overlay scroll bar. A hidden one has none.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OverlayBar {
    /// 1 where it shows in full, down to 0 as it fades.
    pub opacity: f32,
    /// 0 for a thin thumb alone, up to 1 for the wide thumb on its track that
    /// the mouse brings.
    pub expansion: f32,
}

/// The overlay scroll bars that show, each with its scroller and whether it
/// scrolls sideways.
pub type OverlayBars = HashMap<(NodeId, bool), OverlayBar>;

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
