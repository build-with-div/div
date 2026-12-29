//! The room a line box has beside floats.
//!
//! CSS 2.2, section 9.5 (Floats): line boxes next to a float are shortened to
//! make room for the float's margin box, and a shortened line box that is too
//! small for its content moves down, its width recomputed, until either the
//! content fits or no more floats are present. Section 9.4.2 (Inline
//! formatting contexts) places the edges of a line box at the edges of its
//! containing block unless floats come between them.
//!
//! Coordinates follow the exclusion space handed to the inline layout: the
//! line axis starts at the container's content edge (line offset zero) and the
//! block axis is the block offset in the exclusion space. The `float` values
//! `left` and `right` mean line-left and line-right, taken in the writing mode
//! of the containing block (CSS Writing Modes 4, section 7.5, Line-Relative
//! Mappings): a `Left` exclusion sits on the line-left side and pushes the
//! line's start edge to its line-end edge, a `Right` exclusion sits on the
//! line-right side and pulls the line's end edge to its line-start edge.
//!
//! The exclusion space stores the float margin boxes as rectangles and carries
//! no `shape-outside` area. With `shape-outside: none` the float area is
//! unaffected (CSS Shapes 1, section 6.1), so lines make room for the margin
//! box of the float (CSS 2.2, section 9.5).

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::exclusions::{ExclusionArea, ExclusionSpace, ExclusionType};
use div_geometry::LayoutUnit;

/// Where a line box starts and how much inline room it has once floats are
/// taken out.
///
/// `block_offset` is the block offset the line box is placed at: the requested
/// offset, or a lower one when the line had to move down past floats (CSS 2.2,
/// section 9.5). `inline_start` is the line-left edge of the room, measured
/// from the container's content edge, and `available_inline_size` is the
/// distance from that edge to the line-right edge of the room.
#[derive(Debug, Clone, Copy)]
pub struct LineAvailability {
    pub block_offset: LayoutUnit,
    pub inline_start: LayoutUnit,
    pub available_inline_size: LayoutUnit,
}

/// The room for a line box whose block-start is at `line_block_offset`.
///
/// Only floats next to the top of the line count (CSS 2.2, section 9.5): a
/// float whose margin box starts at or above the line's block-start and ends
/// below it. Floats that start lower are the business of
/// [`compute_line_availability_for_block_size`], once the line's block size is
/// known.
///
/// When the room left beside those floats is narrower than `min_inline_size`,
/// the line moves down to the next block offset where a float ends and the room
/// is recomputed there, until the room is at least `min_inline_size` or no
/// float shortens the line any more (CSS 2.2, section 9.5). Crossing floats
/// leave a negative room, which never holds content, so a line beside them
/// moves down even when `min_inline_size` is zero.
///
/// Without an exclusion space, or without floats, the line keeps its offset
/// and the whole `container_inline_size`.
pub fn compute_line_availability(
    exclusion_space: Option<&ExclusionSpace>,
    line_block_offset: LayoutUnit,
    container_inline_size: LayoutUnit,
    min_inline_size: LayoutUnit,
) -> LineAvailability {
    find_room(
        exclusion_space,
        line_block_offset,
        container_inline_size,
        min_inline_size,
        LayoutUnit::zero(),
    )
}

/// The room for a line box of block size `line_block_size` whose block-start
/// is at `line_block_offset`.
///
/// A line box is next to a float when some block position is both within the
/// line box (top and bottom included) and strictly inside the float's margin
/// box (CSS 2.2, section 9.5). Every such float shortens the line, so the room
/// is the narrowest one over the whole block extent of the line: the start
/// edge is the furthest line-end edge of the line-left floats and the end edge
/// the nearest line-start edge of the line-right floats.
///
/// When that room is narrower than `min_inline_size` the line moves down to the
/// next block offset where a float ends, with the room recomputed over the
/// line's new extent, until the room is at least `min_inline_size` or no float
/// shortens the line any more (CSS 2.2, section 9.5).
///
/// A block size below one layout unit is taken as one layout unit, the
/// smallest extent a line box can have: a line box at a block offset then sees
/// exactly the floats [`compute_line_availability`] sees there, so both agree
/// for a line that no lower float reaches.
pub fn compute_line_availability_for_block_size(
    exclusion_space: Option<&ExclusionSpace>,
    line_block_offset: LayoutUnit,
    container_inline_size: LayoutUnit,
    min_inline_size: LayoutUnit,
    line_block_size: LayoutUnit,
) -> LineAvailability {
    find_room(
        exclusion_space,
        line_block_offset,
        container_inline_size,
        min_inline_size,
        line_block_size,
    )
}

/// The next block offset below `block_offset` where the room beside the floats
/// at `block_offset` can grow: the nearest block-end edge of a float whose
/// margin box contains `block_offset` (it starts at or above it and ends below
/// it).
///
/// A line that does not fit beside those floats moves down to this offset and
/// has its width recomputed (CSS 2.2, section 9.5). Floats that start lower
/// only narrow the room further, so their ends are not candidates; a float
/// without a block size contains no offset. `None` when no float contains
/// `block_offset`.
pub fn next_float_bottom(
    exclusion_space: Option<&ExclusionSpace>,
    block_offset: LayoutUnit,
) -> Option<LayoutUnit> {
    next_float_bottom_for_block_size(exclusion_space, block_offset, LayoutUnit::zero())
}

/// The next block offset below `block_offset` where the room of a line of block
/// size `line_block_size` can grow: the nearest block-end edge of a float next
/// to the line (CSS 2.2, section 9.5), among the ones that start inside it too.
/// `None` when no float is next to the line.
pub fn next_float_bottom_for_block_size(
    exclusion_space: Option<&ExclusionSpace>,
    block_offset: LayoutUnit,
    line_block_size: LayoutUnit,
) -> Option<LayoutUnit> {
    let space = exclusion_space.filter(|space| space.has_floats())?;
    let extent = line_block_size.max_of(LayoutUnit::epsilon());
    space
        .all_exclusions()
        .iter()
        .map(FloatBox::from_area)
        .filter(|float| float.is_next_to(block_offset, extent))
        .map(|float| float.block_end)
        .min()
}

/// One float margin box in the coordinates of the exclusion space.
#[derive(Debug, Clone, Copy)]
struct FloatBox {
    side: ExclusionType,
    line_start: LayoutUnit,
    line_end: LayoutUnit,
    block_start: LayoutUnit,
    block_end: LayoutUnit,
}

impl FloatBox {
    fn from_area(area: &ExclusionArea) -> Self {
        Self {
            side: area.exclusion_type,
            line_start: area.rect.line_start_offset(),
            line_end: area.rect.line_end_offset(),
            block_start: area.rect.block_start_offset(),
            block_end: area.rect.block_end_offset(),
        }
    }

    /// CSS 2.2, section 9.5: a float is next to a line box spanning
    /// `[top, top + extent]` when a block position at or below the line's top
    /// and at or above its bottom lies strictly inside the float's margin box.
    /// In layout units, with `extent` at least one unit, that is
    /// `block_start < top + extent` and `block_end > top`.
    ///
    /// By a note in that section a float with no outer height is next to no
    /// line. Chromium shortens a line that such a float lies strictly within,
    /// and not one whose top or bottom it is at (`float-lines-v1`), and so
    /// does the same comparison here.
    fn is_next_to(&self, top: LayoutUnit, extent: LayoutUnit) -> bool {
        self.block_start < top + extent && self.block_end > top
    }
}

/// The edges of a line box between the floats next to it (CSS 2.2, section
/// 9.4.2: the line box spans its containing block unless floats come between).
#[derive(Debug, Clone, Copy)]
struct Room {
    block_offset: LayoutUnit,
    start: LayoutUnit,
    end: LayoutUnit,
}

impl Room {
    fn size(&self) -> LayoutUnit {
        self.end - self.start
    }

    /// Whether the line box can stay here: its room holds `min_inline_size`,
    /// or no float shortens it, so moving down cannot widen it (CSS 2.2,
    /// section 9.5: the line moves down until something fits or no float is
    /// left beside it).
    fn accepts(&self, min_inline_size: LayoutUnit, container_inline_size: LayoutUnit) -> bool {
        self.size() >= min_inline_size
            || (self.start == LayoutUnit::zero() && self.end == container_inline_size)
    }

    fn availability(&self) -> LineAvailability {
        LineAvailability {
            block_offset: self.block_offset,
            inline_start: self.start,
            available_inline_size: self.size(),
        }
    }
}

/// Narrows the full line `[0, container_inline_size]` by one float.
fn narrow(start: &mut LayoutUnit, end: &mut LayoutUnit, float: &FloatBox) {
    match float.side {
        ExclusionType::Left => *start = (*start).max_of(float.line_end),
        ExclusionType::Right => *end = (*end).min_of(float.line_start),
    }
}

/// Shared search for both public room queries.
///
/// The line is tried at `line_block_offset`, then at each block-end edge of a
/// float below it, in order, and stays at the first offset its room accepts
/// (see [`Room::accepts`]). Only float ends are tried: between two of them the
/// set of floats next to the line only grows as the line moves down, so the
/// room only narrows. Below the last float end no float is next to the line,
/// so the search always ends.
///
/// The first offset costs one pass over the floats. Moving down sorts the
/// float ends and sweeps them once, keeping the furthest line-left edge and
/// the nearest line-right edge in heaps, so the whole search is
/// `O(n log n)` in the number of floats.
fn find_room(
    exclusion_space: Option<&ExclusionSpace>,
    line_block_offset: LayoutUnit,
    container_inline_size: LayoutUnit,
    min_inline_size: LayoutUnit,
    line_block_size: LayoutUnit,
) -> LineAvailability {
    // A negative minimum asks for no content at all; a room is never required
    // to be below zero.
    let min_inline_size = min_inline_size.max_of(LayoutUnit::zero());
    let extent = line_block_size.max_of(LayoutUnit::epsilon());
    let full = Room {
        block_offset: line_block_offset,
        start: LayoutUnit::zero(),
        end: container_inline_size,
    };
    let Some(space) = exclusion_space.filter(|space| space.has_floats()) else {
        return full.availability();
    };

    // Floats that end at or above the line's offset are never next to it at
    // that offset or below.
    let floats: Vec<FloatBox> = space
        .all_exclusions()
        .iter()
        .map(FloatBox::from_area)
        .filter(|float| float.block_end > line_block_offset)
        .collect();

    let mut room = full;
    for float in floats
        .iter()
        .filter(|float| float.is_next_to(line_block_offset, extent))
    {
        narrow(&mut room.start, &mut room.end, float);
    }
    if room.accepts(min_inline_size, container_inline_size) {
        return room.availability();
    }

    let mut sweep = Sweep::new(&floats);
    let mut candidates: Vec<LayoutUnit> = floats.iter().map(|float| float.block_end).collect();
    candidates.sort_unstable();
    candidates.dedup();
    for offset in candidates {
        room = sweep.room_at(offset, extent, container_inline_size);
        if room.accepts(min_inline_size, container_inline_size) {
            break;
        }
    }
    room.availability()
}

/// The floats next to a line box as it moves down, kept incrementally.
///
/// Floats join when their block-start rises above the line's bottom and are
/// dropped lazily once their block-end is at or above the line's top; both
/// only happen as the line moves down, so each float joins and leaves once.
struct Sweep {
    left: Vec<FloatBox>,
    right: Vec<FloatBox>,
    next_left: usize,
    next_right: usize,
    /// Line-left floats by line-end edge, furthest first, with their block-end.
    left_edges: BinaryHeap<(LayoutUnit, LayoutUnit)>,
    /// Line-right floats by line-start edge, nearest first, with their
    /// block-end.
    right_edges: BinaryHeap<Reverse<(LayoutUnit, LayoutUnit)>>,
}

impl Sweep {
    fn new(floats: &[FloatBox]) -> Self {
        let mut left: Vec<FloatBox> = floats
            .iter()
            .copied()
            .filter(|float| float.side == ExclusionType::Left)
            .collect();
        let mut right: Vec<FloatBox> = floats
            .iter()
            .copied()
            .filter(|float| float.side == ExclusionType::Right)
            .collect();
        left.sort_unstable_by_key(|float| float.block_start);
        right.sort_unstable_by_key(|float| float.block_start);
        Self {
            left,
            right,
            next_left: 0,
            next_right: 0,
            left_edges: BinaryHeap::new(),
            right_edges: BinaryHeap::new(),
        }
    }

    /// The room for a line box at `top` with block size `extent`. Calls must
    /// come with non-decreasing `top`.
    fn room_at(&mut self, top: LayoutUnit, extent: LayoutUnit, container: LayoutUnit) -> Room {
        let bottom = top + extent;
        while let Some(float) = self.left.get(self.next_left) {
            if float.block_start >= bottom {
                break;
            }
            self.left_edges.push((float.line_end, float.block_end));
            self.next_left += 1;
        }
        while let Some(float) = self.right.get(self.next_right) {
            if float.block_start >= bottom {
                break;
            }
            self.right_edges
                .push(Reverse((float.line_start, float.block_end)));
            self.next_right += 1;
        }
        while self
            .left_edges
            .peek()
            .is_some_and(|&(_, block_end)| block_end <= top)
        {
            self.left_edges.pop();
        }
        while self
            .right_edges
            .peek()
            .is_some_and(|&Reverse((_, block_end))| block_end <= top)
        {
            self.right_edges.pop();
        }
        let start = self
            .left_edges
            .peek()
            .map_or(LayoutUnit::zero(), |&(edge, _)| {
                edge.max_of(LayoutUnit::zero())
            });
        let end = self
            .right_edges
            .peek()
            .map_or(container, |&Reverse((edge, _))| edge.min_of(container));
        Room {
            block_offset: top,
            start,
            end,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_geometry::{BfcOffset, BfcRect};

    fn px(value: i32) -> LayoutUnit {
        LayoutUnit::from_i32(value)
    }

    /// A float margin box from line `start..end` and block `top..bottom`.
    fn float(side: ExclusionType, start: i32, top: i32, end: i32, bottom: i32) -> ExclusionArea {
        ExclusionArea {
            rect: BfcRect::new(
                BfcOffset::new(px(start), px(top)),
                BfcOffset::new(px(end), px(bottom)),
            ),
            exclusion_type: side,
        }
    }

    fn space(floats: &[ExclusionArea]) -> ExclusionSpace {
        let mut space = ExclusionSpace::new();
        for area in floats {
            space.add(area.clone());
        }
        space
    }

    fn triple(availability: LineAvailability) -> (LayoutUnit, LayoutUnit, LayoutUnit) {
        (
            availability.block_offset,
            availability.inline_start,
            availability.available_inline_size,
        )
    }

    // CSS 2.2 §9.4.2: without floats the line box spans the containing block.
    #[test]
    fn no_exclusion_space_keeps_the_full_line() {
        let room = compute_line_availability(None, px(17), px(300), px(0));
        assert_eq!(triple(room), (px(17), px(0), px(300)));
        let room = compute_line_availability_for_block_size(None, px(17), px(300), px(900), px(20));
        assert_eq!(triple(room), (px(17), px(0), px(300)));
        let empty = ExclusionSpace::new();
        let room = compute_line_availability(Some(&empty), px(5), px(300), px(400));
        assert_eq!(triple(room), (px(5), px(0), px(300)));
    }

    // CSS 2.2 §9.5: a line-left float pushes the line's start edge.
    #[test]
    fn left_float_moves_the_start_edge() {
        let floats = space(&[float(ExclusionType::Left, 0, 0, 100, 50)]);
        let room = compute_line_availability(Some(&floats), px(0), px(400), px(0));
        assert_eq!(triple(room), (px(0), px(100), px(300)));
        let room = compute_line_availability(Some(&floats), px(49), px(400), px(0));
        assert_eq!(triple(room), (px(49), px(100), px(300)));
    }

    // CSS 2.2 §9.5: a line-right float pulls the line's end edge.
    #[test]
    fn right_float_moves_the_end_edge() {
        let floats = space(&[float(ExclusionType::Right, 300, 0, 400, 100)]);
        let room = compute_line_availability(Some(&floats), px(20), px(400), px(0));
        assert_eq!(triple(room), (px(20), px(0), px(300)));
    }

    // CSS 2.2 §9.5: floats on both sides narrow the same line from each side,
    // and the widest float on a side wins.
    #[test]
    fn floats_on_both_sides_narrow_from_each_side() {
        let floats = space(&[
            float(ExclusionType::Left, 0, 0, 80, 60),
            float(ExclusionType::Left, 0, 0, 120, 30),
            float(ExclusionType::Right, 340, 0, 400, 40),
        ]);
        let room = compute_line_availability(Some(&floats), px(0), px(400), px(0));
        assert_eq!(triple(room), (px(0), px(120), px(220)));
        let room = compute_line_availability(Some(&floats), px(30), px(400), px(0));
        assert_eq!(triple(room), (px(30), px(80), px(260)));
        let room = compute_line_availability(Some(&floats), px(40), px(400), px(0));
        assert_eq!(triple(room), (px(40), px(80), px(320)));
        let room = compute_line_availability(Some(&floats), px(60), px(400), px(0));
        assert_eq!(triple(room), (px(60), px(0), px(400)));
    }

    // CSS 2.2 §9.5: a float is next to a line only strictly inside its margin
    // box; a line at the float's bottom edge is clear of it, a line starting
    // at the float's top edge is beside it.
    #[test]
    fn float_edges_are_exclusive_at_the_bottom() {
        let floats = space(&[float(ExclusionType::Left, 0, 10, 100, 50)]);
        let above = compute_line_availability(Some(&floats), px(9), px(400), px(0));
        assert_eq!(triple(above), (px(9), px(0), px(400)));
        let top = compute_line_availability(Some(&floats), px(10), px(400), px(0));
        assert_eq!(triple(top), (px(10), px(100), px(300)));
        let bottom = compute_line_availability(Some(&floats), px(50), px(400), px(0));
        assert_eq!(triple(bottom), (px(50), px(0), px(400)));
    }

    // `float-lines-v1`, `inside-0`, `at-line-top-0` and `at-line-bottom-0`: a
    // float without a block size shortens a line that it lies strictly within.
    #[test]
    fn zero_height_float_shortens_only_the_line_around_it() {
        let floats = space(&[float(ExclusionType::Left, 0, 10, 100, 10)]);
        let room = compute_line_availability(Some(&floats), px(10), px(400), px(0));
        assert_eq!(triple(room), (px(10), px(0), px(400)));
        for (top, size, start) in [(0, 30, 100), (0, 10, 0), (10, 20, 0), (9, 2, 100)] {
            let room = compute_line_availability_for_block_size(
                Some(&floats),
                px(top),
                px(400),
                px(0),
                px(size),
            );
            let expected = (px(top), px(start), px(400 - start));
            assert_eq!(triple(room), expected, "line of {size} at {top}");
        }
        assert_eq!(next_float_bottom(Some(&floats), px(10)), None);
    }

    // CSS 2.2 §9.5: a shortened line too small for its content moves down to
    // where a float ends and its width is recomputed there.
    #[test]
    fn line_moves_down_until_the_minimum_fits() {
        let floats = space(&[
            float(ExclusionType::Left, 0, 0, 250, 40),
            float(ExclusionType::Left, 0, 0, 150, 70),
        ]);
        let room = compute_line_availability(Some(&floats), px(0), px(300), px(100));
        assert_eq!(triple(room), (px(40), px(150), px(150)));
        let room = compute_line_availability(Some(&floats), px(0), px(300), px(200));
        assert_eq!(triple(room), (px(70), px(0), px(300)));
    }

    // CSS 2.2 §9.5: "until ... there are no more floats present": content
    // wider than the container ends up below the floats, at full width.
    #[test]
    fn too_wide_content_moves_below_every_shortening_float() {
        let floats = space(&[
            float(ExclusionType::Left, 0, 0, 100, 40),
            float(ExclusionType::Right, 250, 20, 300, 90),
        ]);
        let room = compute_line_availability(Some(&floats), px(0), px(300), px(500));
        assert_eq!(triple(room), (px(90), px(0), px(300)));
        // Once no float shortens the line, it stays where it is.
        let room = compute_line_availability(Some(&floats), px(95), px(300), px(500));
        assert_eq!(triple(room), (px(95), px(0), px(300)));
    }

    // A float outside the container's line range does not shorten the line,
    // so it does not push wide content below it.
    #[test]
    fn float_outside_the_line_does_not_shorten_it() {
        let floats = space(&[
            float(ExclusionType::Left, -80, 0, -10, 100),
            float(ExclusionType::Right, 320, 0, 400, 100),
        ]);
        let room = compute_line_availability(Some(&floats), px(0), px(300), px(500));
        assert_eq!(triple(room), (px(0), px(0), px(300)));
    }

    // Crossing floats leave no room for any content (CSS 2.2 §9.5), so even a
    // zero minimum moves the line; a room of exactly zero is kept.
    #[test]
    fn crossing_floats_move_the_line_even_with_zero_minimum() {
        let floats = space(&[
            float(ExclusionType::Left, 0, 0, 200, 30),
            float(ExclusionType::Right, 150, 0, 300, 60),
        ]);
        let room = compute_line_availability(Some(&floats), px(0), px(300), px(0));
        assert_eq!(triple(room), (px(30), px(0), px(150)));

        let touching = space(&[
            float(ExclusionType::Left, 0, 0, 150, 30),
            float(ExclusionType::Right, 150, 0, 300, 30),
        ]);
        let room = compute_line_availability(Some(&touching), px(0), px(300), px(0));
        assert_eq!(triple(room), (px(0), px(150), px(0)));
    }

    // A negative minimum is treated as zero, so crossing floats still move the
    // line and nothing in the result is inverted.
    #[test]
    fn negative_minimum_behaves_as_zero() {
        let floats = space(&[
            float(ExclusionType::Left, 0, 0, 200, 30),
            float(ExclusionType::Right, 150, 0, 300, 60),
        ]);
        let room = compute_line_availability(Some(&floats), px(0), px(300), px(-500));
        assert_eq!(triple(room), (px(30), px(0), px(150)));
    }

    // CSS 2.2 §9.5: every float next to any part of the line box shortens it,
    // including one that starts below the line's top.
    #[test]
    fn block_size_sees_a_float_starting_inside_the_line() {
        let floats = space(&[
            float(ExclusionType::Left, 0, 0, 100, 20),
            float(ExclusionType::Left, 0, 20, 160, 80),
        ]);
        let shelf = compute_line_availability(Some(&floats), px(0), px(400), px(0));
        assert_eq!(triple(shelf), (px(0), px(100), px(300)));
        let tall =
            compute_line_availability_for_block_size(Some(&floats), px(0), px(400), px(50), px(30));
        assert_eq!(triple(tall), (px(0), px(160), px(240)));
        // A line whose bottom touches the lower float's top is not next to it.
        let short =
            compute_line_availability_for_block_size(Some(&floats), px(0), px(400), px(50), px(20));
        assert_eq!(triple(short), (px(0), px(100), px(300)));
    }

    // CSS 2.2 §9.5: when a tall line does not fit over its whole extent it
    // moves to the float end where it does, with the room recomputed over the
    // new extent.
    #[test]
    fn tall_line_moves_down_to_where_its_whole_extent_fits() {
        let floats = space(&[
            float(ExclusionType::Left, 0, 0, 100, 20),
            float(ExclusionType::Right, 250, 10, 400, 60),
            float(ExclusionType::Left, 0, 70, 50, 90),
        ]);
        // Needs 260: at 0 a 30-tall line has the room [100, 250]; at 20 it has
        // [0, 250]; at 60 it reaches the float at 70 and has [50, 400].
        let room = compute_line_availability_for_block_size(
            Some(&floats),
            px(0),
            px(400),
            px(260),
            px(30),
        );
        assert_eq!(triple(room), (px(60), px(50), px(350)));
        // A 10-tall line at 0 ends where the right float starts, so only the
        // first float is next to it and it stays.
        let room = compute_line_availability_for_block_size(
            Some(&floats),
            px(0),
            px(400),
            px(260),
            px(10),
        );
        assert_eq!(triple(room), (px(0), px(100), px(300)));
    }

    // CSS 2.2 §9.5: a tall line next to floats on both sides at different
    // heights within its extent moves down when the start edge passes the end
    // edge, even with a zero minimum, and the room is recomputed over the new
    // extent.
    #[test]
    fn tall_line_moves_past_floats_that_cross_within_its_extent() {
        let floats = space(&[
            float(ExclusionType::Left, 0, 0, 250, 40),
            float(ExclusionType::Right, 100, 30, 300, 55),
            float(ExclusionType::Left, 0, 50, 120, 90),
        ]);
        // At 0 a 45-tall line has the room [250, 100]; at 40 it has
        // [120, 100]; at 55 the right float has ended and the room is
        // [120, 300].
        let room =
            compute_line_availability_for_block_size(Some(&floats), px(0), px(300), px(0), px(45));
        assert_eq!(triple(room), (px(55), px(120), px(180)));
        // The shelf query at 0 sees only the first float and keeps the line.
        let room = compute_line_availability(Some(&floats), px(0), px(300), px(0));
        assert_eq!(triple(room), (px(0), px(250), px(50)));
        // At 30 the shelf sees the first two floats, which cross, so the
        // one-unit line moves to 40, where only the right float is next to it.
        let room = compute_line_availability(Some(&floats), px(30), px(300), px(0));
        assert_eq!(triple(room), (px(40), px(0), px(100)));
    }

    // `float-lines-v1`, `no-room-0`: a line that a float without a block size
    // leaves too little room starts where that float is. Here a taller float
    // ends lower or at the same place.
    #[test]
    fn tall_line_moves_past_a_zero_height_float() {
        let floats = space(&[
            float(ExclusionType::Left, 0, 0, 200, 40),
            float(ExclusionType::Left, 0, 20, 280, 20),
            float(ExclusionType::Right, 20, 40, 300, 40),
        ]);
        for size in [10, 30] {
            let room = compute_line_availability_for_block_size(
                Some(&floats),
                px(0),
                px(300),
                px(150),
                px(size),
            );
            assert_eq!(triple(room), (px(40), px(0), px(300)), "size {size}");
        }
        let room = compute_line_availability(Some(&floats), px(0), px(300), px(150));
        assert_eq!(triple(room), (px(40), px(0), px(300)));
        assert_eq!(next_float_bottom(Some(&floats), px(0)), Some(px(40)));
        assert_eq!(next_float_bottom(Some(&floats), px(20)), Some(px(40)));
    }

    // The shelf query and a block size of zero or one unit agree, so a line no
    // lower float reaches keeps the same room in both queries.
    #[test]
    fn zero_block_size_matches_the_shelf_query() {
        let floats = space(&[
            float(ExclusionType::Left, 0, 0, 100, 20),
            float(ExclusionType::Left, 0, 20, 160, 80),
            float(ExclusionType::Right, 300, 5, 400, 25),
        ]);
        for offset in [0, 5, 19, 20, 24, 25, 79, 80] {
            for min in [0, 150, 250, 500] {
                let shelf = compute_line_availability(Some(&floats), px(offset), px(400), px(min));
                for size in [LayoutUnit::zero(), LayoutUnit::epsilon(), px(-3)] {
                    let sized = compute_line_availability_for_block_size(
                        Some(&floats),
                        px(offset),
                        px(400),
                        px(min),
                        size,
                    );
                    assert_eq!(triple(shelf), triple(sized), "offset {offset} min {min}");
                }
            }
        }
    }

    // The search stops at its own answer: asking again at the returned offset
    // returns it unchanged (the inline layout re-queries after moving).
    #[test]
    fn returned_offset_is_stable() {
        let floats = space(&[
            float(ExclusionType::Left, 0, 0, 250, 40),
            float(ExclusionType::Right, 100, 30, 300, 55),
            float(ExclusionType::Left, 0, 50, 120, 90),
        ]);
        for min in [0, 60, 150, 280, 400] {
            for size in [0, 15, 45] {
                let first = compute_line_availability_for_block_size(
                    Some(&floats),
                    px(0),
                    px(300),
                    px(min),
                    px(size),
                );
                let again = compute_line_availability_for_block_size(
                    Some(&floats),
                    first.block_offset,
                    px(300),
                    px(min),
                    px(size),
                );
                assert_eq!(triple(first), triple(again), "min {min} size {size}");
            }
        }
    }

    // The fast path and the sweep must agree with a direct evaluation of the
    // rule at every candidate offset.
    #[test]
    fn sweep_matches_direct_evaluation() {
        let areas = [
            float(ExclusionType::Left, 0, 0, 90, 35),
            float(ExclusionType::Left, 0, 12, 140, 28),
            float(ExclusionType::Right, 260, 5, 300, 70),
            float(ExclusionType::Right, 200, 40, 300, 52),
            float(ExclusionType::Left, 0, 45, 30, 120),
            float(ExclusionType::Right, 180, 100, 300, 110),
            float(ExclusionType::Left, 0, 50, 110, 50),
        ];
        let floats = space(&areas);
        let boxes: Vec<FloatBox> = areas.iter().map(FloatBox::from_area).collect();
        let direct = |top: LayoutUnit, extent: LayoutUnit| {
            let mut start = LayoutUnit::zero();
            let mut end = px(300);
            for float in boxes.iter().filter(|float| float.is_next_to(top, extent)) {
                narrow(&mut start, &mut end, float);
            }
            (start, end)
        };
        for from in [0, 10, 30, 47, 100] {
            for min in [0, 100, 170, 230, 290, 301] {
                for size in [1, 8, 25] {
                    let got = compute_line_availability_for_block_size(
                        Some(&floats),
                        px(from),
                        px(300),
                        px(min),
                        px(size),
                    );
                    let mut tops = vec![px(from)];
                    tops.extend(boxes.iter().map(|f| f.block_end).filter(|&e| e > px(from)));
                    tops.sort();
                    let expected = tops
                        .into_iter()
                        .map(|top| {
                            let (start, end) = direct(top, px(size));
                            (top, start, end - start)
                        })
                        .find(|&(_, start, room)| {
                            room >= px(min) || (start == px(0) && start + room == px(300))
                        });
                    assert_eq!(
                        Some(triple(got)),
                        expected,
                        "from {from} min {min} size {size}"
                    );
                }
            }
        }
    }

    // CSS 2.2 §9.5: the next place the room can widen is the nearest bottom of
    // a float beside the line.
    #[test]
    fn next_float_bottom_is_the_nearest_end_of_a_float_beside_the_line() {
        let floats = space(&[
            float(ExclusionType::Left, 0, 0, 100, 60),
            float(ExclusionType::Right, 300, 10, 400, 40),
            float(ExclusionType::Right, 300, 45, 400, 50),
        ]);
        assert_eq!(next_float_bottom(Some(&floats), px(0)), Some(px(60)));
        assert_eq!(next_float_bottom(Some(&floats), px(10)), Some(px(40)));
        // The float from 45 to 50 starts below 40, so it is not beside a line
        // at 40; the next widening is at 60.
        assert_eq!(next_float_bottom(Some(&floats), px(40)), Some(px(60)));
        assert_eq!(next_float_bottom(Some(&floats), px(59)), Some(px(60)));
        assert_eq!(next_float_bottom(Some(&floats), px(60)), None);
        assert_eq!(next_float_bottom(None, px(0)), None);
        assert_eq!(next_float_bottom(Some(&ExclusionSpace::new()), px(0)), None);
    }

    // Extreme values saturate instead of overflowing or panicking.
    #[test]
    fn extreme_values_do_not_panic() {
        let floats = space(&[float(ExclusionType::Left, 0, 0, 100, 50)]);
        let room = compute_line_availability_for_block_size(
            Some(&floats),
            LayoutUnit::max(),
            LayoutUnit::max(),
            LayoutUnit::max(),
            LayoutUnit::max(),
        );
        assert_eq!(room.block_offset, LayoutUnit::max());
        // A line from the lowest offset up to just above zero misses the float.
        let room = compute_line_availability_for_block_size(
            Some(&floats),
            LayoutUnit::min(),
            px(-20),
            LayoutUnit::max(),
            LayoutUnit::max(),
        );
        assert_eq!(triple(room), (LayoutUnit::min(), px(0), px(-20)));
        let room = compute_line_availability_for_block_size(
            Some(&floats),
            px(-1000),
            px(-20),
            LayoutUnit::max(),
            LayoutUnit::max(),
        );
        assert_eq!(triple(room), (px(50), px(0), px(-20)));
        assert_eq!(next_float_bottom(Some(&floats), LayoutUnit::min()), None);
        assert_eq!(next_float_bottom(Some(&floats), LayoutUnit::max()), None);
    }
}
