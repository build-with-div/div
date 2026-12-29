//! The room of a line whose floats start between its top and its bottom.
//!
//! CSS 2.2, section 9.5: a line box is shortened by every float next to it,
//! and a float is next to a line box when any part of the line's height is
//! beside the float. The height is known only after the line has been broken,
//! so the inline layout breaks a line in the room at its top first. When the
//! finished line reaches down to a float that leaves less room,
//! [`LineExtent::grown`] says so, and the line is broken again in the room of
//! that height. The height never shrinks again: Chrome 147 keeps the narrower
//! room when the content that made the line tall moves to the next line
//! (`tests/fidelity/fixtures/inline-gaps-v1/floats-linux.json`,
//! `tall-word-drops`).
//!
//! The floats of the same inline content are placed before its lines are, some
//! of them at an estimated height. A float that comes after the start of a
//! line in the source therefore takes room from that line only when it is
//! beside the line's top.

use div_geometry::LayoutUnit;

use super::items::InlineItemType;
use super::items_builder::{FloatPlaceholder, InlineItemsData};
use super::line_info::LineInfo;
use super::line_width::{
    compute_line_availability, compute_line_availability_for_block_size, next_float_bottom,
    next_float_bottom_for_block_size, LineAvailability,
};
use crate::exclusions::ExclusionSpace;

/// The height of a line as far as it is known while the line is being broken.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct LineExtent {
    /// Zero before the first attempt.
    block_size: LayoutUnit,
    /// Whether a float of the same inline content follows the line's start.
    before_own_float: bool,
}

impl LineExtent {
    /// The room for a line of this height at `block_offset`.
    ///
    /// The returned offset is lower than `block_offset` when floats from both
    /// sides cross there, as in [`compute_line_availability`].
    pub(super) fn room(
        &self,
        floats: Option<&ExclusionSpace>,
        block_offset: LayoutUnit,
        container_inline_size: LayoutUnit,
    ) -> LineAvailability {
        let at_top = compute_line_availability(
            floats,
            block_offset,
            container_inline_size,
            LayoutUnit::zero(),
        );
        if self.block_size == LayoutUnit::zero() || at_top.block_offset > block_offset {
            return at_top;
        }
        let earlier = self.floats_beside_whole_line(floats);
        let whole = compute_line_availability_for_block_size(
            earlier.as_ref().or(floats),
            block_offset,
            container_inline_size,
            LayoutUnit::zero(),
            self.block_size,
        );
        if whole.block_offset > block_offset {
            return whole;
        }
        let start = at_top.inline_start.max_of(whole.inline_start);
        let end = (at_top.inline_start + at_top.available_inline_size)
            .min_of(whole.inline_start + whole.available_inline_size);
        LineAvailability {
            block_offset,
            inline_start: start,
            available_inline_size: (end - start).clamp_negative_to_zero(),
        }
    }

    /// The next offset below `block_offset` where the room of this line can
    /// grow: the nearest end of a float beside it.
    pub(super) fn next_float_end(
        &self,
        floats: Option<&ExclusionSpace>,
        block_offset: LayoutUnit,
    ) -> Option<LayoutUnit> {
        let earlier = self.floats_beside_whole_line(floats);
        let beside_line = next_float_bottom_for_block_size(
            earlier.as_ref().or(floats),
            block_offset,
            self.block_size,
        );
        [next_float_bottom(floats, block_offset), beside_line]
            .into_iter()
            .flatten()
            .min()
    }

    /// The extent to break `line` again with, when a line of `block_size` has
    /// less room than it was broken in.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn grown(
        &self,
        floats: Option<&ExclusionSpace>,
        block_offset: LayoutUnit,
        container_inline_size: LayoutUnit,
        block_size: LayoutUnit,
        line: &LineInfo,
        items: &InlineItemsData,
        own_floats: &[FloatPlaceholder],
    ) -> Option<Self> {
        if !floats.is_some_and(ExclusionSpace::has_floats) || block_size <= self.block_size {
            return None;
        }
        let taller = Self {
            block_size,
            before_own_float: self.before_own_float || precedes_a_float(line, items, own_floats),
        };
        let room = self.room(floats, block_offset, container_inline_size);
        let less = taller.room(floats, block_offset, container_inline_size);
        (less.block_offset != room.block_offset
            || less.inline_start != room.inline_start
            || less.available_inline_size != room.available_inline_size)
            .then_some(taller)
    }

    /// The floats that count for the whole height of the line, when they are
    /// not all of `floats`.
    fn floats_beside_whole_line(&self, floats: Option<&ExclusionSpace>) -> Option<ExclusionSpace> {
        floats
            .filter(|_| self.before_own_float)
            .map(ExclusionSpace::before_inline_content)
    }
}

/// Whether one of `floats` comes after the first text or box of `line`.
fn precedes_a_float(line: &LineInfo, items: &InlineItemsData, floats: &[FloatPlaceholder]) -> bool {
    let Some(start) = line
        .items
        .iter()
        .filter(|result| {
            matches!(
                result.item_type,
                InlineItemType::Text | InlineItemType::AtomicInline
            )
        })
        .map(|result| match result.item_type {
            InlineItemType::Text => result.text_range.start,
            _ => items.items[result.item_index].text_range.start,
        })
        .min()
    else {
        return false;
    };
    floats.iter().any(|float| float.text_offset > start)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exclusions::{ExclusionArea, ExclusionType};
    use div_geometry::{BfcOffset, BfcRect};

    fn px(value: i32) -> LayoutUnit {
        LayoutUnit::from_i32(value)
    }

    fn left(top: i32, end: i32, bottom: i32) -> ExclusionArea {
        ExclusionArea {
            rect: BfcRect::new(
                BfcOffset::new(px(0), px(top)),
                BfcOffset::new(px(end), px(bottom)),
            ),
            exclusion_type: ExclusionType::Left,
        }
    }

    /// A float at the line's top and a wider one that starts inside a 20px
    /// line, as in the capture's `left` boxes.
    fn floats() -> ExclusionSpace {
        let mut space = ExclusionSpace::new();
        space.add(left(0, 40, 10));
        space.add(left(10, 100, 40));
        space
    }

    fn extent(block_size: i32, before_own_float: bool) -> LineExtent {
        LineExtent {
            block_size: px(block_size),
            before_own_float,
        }
    }

    fn start_and_room(extent: LineExtent, space: &ExclusionSpace, top: i32) -> (i32, i32) {
        let room = extent.room(Some(space), px(top), px(200));
        assert_eq!(room.block_offset, px(top));
        (
            room.inline_start.to_i32(),
            room.available_inline_size.to_i32(),
        )
    }

    #[test]
    fn the_room_narrows_with_the_height() {
        let space = floats();
        assert_eq!(start_and_room(LineExtent::default(), &space, 0), (40, 160));
        assert_eq!(start_and_room(extent(10, false), &space, 0), (40, 160));
        assert_eq!(start_and_room(extent(20, false), &space, 0), (100, 100));
    }

    #[test]
    fn a_later_float_of_the_content_counts_only_at_the_top() {
        let mut space = ExclusionSpace::new();
        space.add(left(0, 40, 10));
        space.begin_inline_content();
        space.add(left(10, 100, 40));
        assert_eq!(start_and_room(extent(20, true), &space, 0), (40, 160));
        assert_eq!(start_and_room(extent(20, true), &space, 10), (100, 100));
        assert_eq!(start_and_room(extent(20, false), &space, 0), (100, 100));
    }

    #[test]
    fn a_line_moves_to_the_nearest_float_end_beside_it() {
        let mut space = ExclusionSpace::new();
        space.add(left(0, 40, 50));
        space.add(left(10, 100, 15));
        let end = |extent: LineExtent| extent.next_float_end(Some(&space), px(0));
        assert_eq!(end(LineExtent::default()), Some(px(50)));
        assert_eq!(end(extent(20, false)), Some(px(15)));
    }
}
