//! The first line of a list item whose marker is `inside`.
//!
//! The marker is the first content of that line (CSS Lists 3, section 3.4), so
//! the text after it can start the next line where there is no room beside it.
//! What Chromium 147 does is the group `inside` of
//! `tests/fidelity/fixtures/text-details-v1`.

use div_dom::NodeId;
use div_geometry::{LayoutUnit, PhysicalOffset, PhysicalSize};
use div_style::{ComputedStyle, Direction, OverflowWrap, WhiteSpace};

use super::items::InlineItemType;
use super::items_builder::InlineItemsData;
use super::line_breaker::{find_break_opportunities, LineBreaker};
use super::line_info::LineInfo;
use super::line_width::compute_line_availability;
use crate::layout_context::LayoutDocument;
use crate::list_marker::{InsideMarker, MarkerEnd};
use crate::{ConstraintSpace, Fragment};

/// What stands on an item's first line before its text.
#[derive(Clone, Default)]
pub(crate) struct FirstLineStart {
    /// `text-indent`.
    pub(crate) indent: LayoutUnit,
    pub(crate) marker: Option<InsideMarker>,
}

impl FirstLineStart {
    /// The start of the first line of `node`, in a box of the width `basis`.
    pub(crate) fn of(
        doc: &dyn LayoutDocument,
        node: NodeId,
        style: &ComputedStyle,
        basis: LayoutUnit,
    ) -> Self {
        let zero = LayoutUnit::zero();
        Self {
            indent: crate::length_resolver::resolve_length(&style.text_indent, basis, zero, zero),
            marker: crate::list_marker::inside(doc.source_document(), node, style),
        }
    }

    /// Where an inside marker starts on a line that it has alone, in a space of
    /// `width`: its edge away from the text, from the left.
    fn alone_at(&self, style: &ComputedStyle, width: LayoutUnit) -> LayoutUnit {
        let mut info = LineInfo::new(width);
        info.used_width = self
            .marker
            .as_ref()
            .map_or(LayoutUnit::zero(), |marker| marker.visible);
        info.text_align = style.text_align;
        let align = super::algorithm::compute_text_align_offset(
            &info,
            width - self.indent,
            style.direction,
            style.text_align_last,
        );
        match style.direction {
            Direction::Ltr => align + self.indent,
            Direction::Rtl => align + info.used_width,
        }
    }

    /// The width that a first line without text has.
    pub(crate) fn empty_width(&self) -> LayoutUnit {
        self.marker
            .as_ref()
            .map_or(LayoutUnit::zero(), |marker| self.indent + marker.visible)
            .clamp_negative_to_zero()
    }

    /// Whether a line can end after the marker and before `text`.
    pub(crate) fn breaks_before(&self, text: &str, style: &ComputedStyle) -> bool {
        let Some(marker) = &self.marker else {
            return false;
        };
        if matches!(style.white_space, WhiteSpace::Nowrap | WhiteSpace::Pre) {
            return false;
        }
        match &marker.end {
            MarkerEnd::Box => true,
            MarkerEnd::Text(before) => {
                // Two characters settle every rule about a break before them.
                let all: String = before.chars().chain(text.chars().take(2)).collect();
                find_break_opportunities(
                    &all,
                    style.word_break,
                    OverflowWrap::Normal,
                    style.line_break,
                )
                .contains(&before.len())
            }
        }
    }

    /// The width that the text on the marker's line starts at.
    pub(crate) fn advance(&self) -> LayoutUnit {
        self.indent + (self.marker.as_ref()).map_or(LayoutUnit::zero(), |marker| marker.advance)
    }
}

/// Where the inside marker of `node` starts on a line that it has alone or that
/// is empty but for it, in a content box of `width`: its edge away from the
/// text, from the left of the box.
pub(crate) fn marker_edge(
    doc: &dyn LayoutDocument,
    node: NodeId,
    style: &ComputedStyle,
    width: LayoutUnit,
) -> LayoutUnit {
    FirstLineStart::of(doc, node, style, width).alone_at(style, width)
}

/// Whether the first word or box of the item does not fit in `room`, the space
/// beside the marker. `breaker` is put back to where it was.
pub(super) fn starts_next_line(
    breaker: &mut LineBreaker<'_>,
    data: &InlineItemsData,
    room: LayoutUnit,
) -> bool {
    let origin = breaker.checkpoint();
    let line = breaker.next_line(room);
    let finished = breaker.is_finished();
    breaker.restore(origin);
    let Some(line) = line else {
        return false;
    };
    if line.used_width > room {
        return true;
    }
    if finished || line.has_forced_break {
        return false;
    }
    // `overflow-wrap` cuts a word only where it has a line of its own.
    let Some(last) = line.items.last() else {
        return false;
    };
    let item = &data.items[last.item_index];
    if last.item_type != InlineItemType::Text || last.text_range.end >= item.text_range.end {
        return false;
    }
    let style = &data.styles[item.style_index];
    // The line can leave out the spaces that hang at its end.
    let after = &data.text[last.text_range.end..];
    let end = last.text_range.end + after.len() - after.trim_start_matches([' ', '\t']).len();
    !line.has_forced_hyphen
        && !find_break_opportunities(
            &data.text,
            style.word_break,
            OverflowWrap::Normal,
            style.line_break,
        )
        .contains(&end)
}

/// A line that holds only the marker.
pub(super) struct Alone {
    pub(super) line: Fragment,
    pub(super) info: LineInfo,
    /// Where the line's content starts, without the marker.
    pub(super) inline_start: LayoutUnit,
}

/// The line that holds only the marker, in the space of `width` from `left`.
/// The line's own box has no width and stands where text beside the marker
/// would start.
pub(super) fn alone(
    doc: &dyn LayoutDocument,
    style: &ComputedStyle,
    start: &FirstLineStart,
    (left, width): (LayoutUnit, LayoutUnit),
) -> Option<Alone> {
    let marker = start.marker.as_ref()?;
    let mut info = LineInfo::new(width);
    info.used_width = marker.visible;
    info.text_align = style.text_align;
    let edge = left + start.alone_at(style, width);
    let (at, inline_start) = match style.direction {
        Direction::Ltr => (edge + marker.advance, edge - start.indent),
        // The text's side of the marker is on the left.
        Direction::Rtl => (edge - marker.advance, edge - marker.visible),
    };
    let (ascent, descent) = crate::list_marker::own_line(doc.source_document(), style);
    let height = LayoutUnit::from_f32(ascent + descent);
    let mut line = Fragment::new_box(NodeId::NONE, PhysicalSize::new(LayoutUnit::zero(), height));
    line.offset = PhysicalOffset::new(at, LayoutUnit::zero());
    line.baseline_offset = ascent;
    Some(Alone {
        line,
        info,
        inline_start,
    })
}

/// The line of an inside marker that has no room for the item's text beside
/// it, in the exclusions of `space`.
pub(super) fn before_text(
    doc: &dyn LayoutDocument,
    style: &ComputedStyle,
    space: &ConstraintSpace,
    start: &FirstLineStart,
    data: &InlineItemsData,
    breaker: &mut LineBreaker<'_>,
) -> Option<Alone> {
    if !start.breaks_before(&data.text, style) {
        return None;
    }
    let top = space.bfc_offset.block_offset;
    let line = compute_line_availability(
        space.exclusion_space.as_deref(),
        top,
        space.available_inline_size,
        LayoutUnit::zero(),
    );
    let width = line.available_inline_size;
    let room = (width - start.advance()).clamp_negative_to_zero();
    if !starts_next_line(breaker, data, room) {
        return None;
    }
    let mut alone = alone(doc, style, start, (line.inline_start, width))?;
    alone.line.offset.top = (line.block_offset - top).clamp_negative_to_zero();
    Some(alone)
}
