//! What a piece of a box in one column holds.
//!
//! A box that is higher than a column is laid out once and cut into pieces.
//! A piece starts as a copy of the whole box, moved up by what the columns
//! before it hold. Each box inside belongs to the pieces it stands in (CSS
//! Fragmentation 3, section 4.1), and the copies in the others show nothing.
//! With columns inside columns they multiply: each level would hold as many
//! copies of all of the next as it has columns.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::Bound;

use div_dom::NodeId;
use div_geometry::{LayoutUnit, PhysicalOffset};

use crate::block::node_is_monolithic_for_fragmentation;
use crate::layout_context::LayoutDocument;
use crate::{Fragment, FragmentKind};

/// The rows that the columns of a multi-column container stand in.
///
/// Columns inside a column that is lower than their content go on in the next
/// one (CSS Multi-column Layout 1, section 8.2), so there is a row for each of
/// them. A piece holds its own rows, moved like all else in it.
#[derive(Default)]
pub(crate) struct ColumnRows {
    /// Where the next row starts, for each column that shows nothing of its
    /// own below that. The key is the column's offset.
    ends: HashMap<(LayoutUnit, LayoutUnit), LayoutUnit>,
    /// Where the rows start. Empty with a single row.
    tops: BTreeSet<LayoutUnit>,
}

impl ColumnRows {
    pub(crate) fn of(container: &Fragment) -> Self {
        let columns: Vec<_> = container
            .children
            .iter()
            .filter(|child| child.kind == FragmentKind::ColumnBox)
            .collect();
        let tops: BTreeSet<_> = columns.iter().map(|column| column.offset.top).collect();
        if tops.len() < 2 {
            return Self::default();
        }
        let mut ends = HashMap::new();
        for pair in columns.windows(2) {
            let (column, next) = (pair[0], pair[1]);
            let top = column.offset.top;
            let after = (Bound::Excluded(top), Bound::Unbounded);
            let Some(&end) = tops.range(after).next() else {
                continue;
            };
            let continued: HashSet<_> = next.children.iter().map(|child| child.node_id).collect();
            // What is lower than the row either goes on in the next column,
            // and is seen again there, or cannot break and is only here.
            let goes_on = |child: &Fragment| {
                let extents = Contents::of(child).moved_by(top + child.offset.top);
                extents.seen.1 <= end
                    || !child.node_id.is_none() && continued.contains(&child.node_id)
            };
            if column.children.iter().all(goes_on) {
                ends.insert((column.offset.left, top), end);
            }
        }
        Self { ends, tops }
    }

    pub(crate) fn more_than_one(&self) -> bool {
        !self.tops.is_empty()
    }

    /// Where the first row starts that is not above `offset`.
    pub(crate) fn first_from(&self, offset: LayoutUnit) -> Option<LayoutUnit> {
        self.tops.range(offset..).next().copied()
    }

    /// Whether the row of `column`, still where the container has it, is over
    /// at `offset`.
    pub(crate) fn is_over_at(&self, column: &Fragment, offset: LayoutUnit) -> bool {
        (self.ends)
            .get(&(column.offset.left, column.offset.top))
            .is_some_and(|end| *end <= offset)
    }
}

/// Puts the columns of `container` in rows if they stand in one but are cut
/// where the columns around them end, which are `room` high, and returns the
/// height of the rows.
///
/// Columns inside a column that is lower than their content go on in the next
/// one (CSS Multi-column Layout 1, section 8.2). Where they stand beside each
/// other instead, each piece would hold them all, with nothing to see in most.
pub(crate) fn stand_in_rows(container: &mut Fragment, room: LayoutUnit) -> Option<LayoutUnit> {
    let geometry = container.multicol_fragmentation?;
    let row = geometry.fragmentainer_block_size;
    let count = geometry.declared_column_count.max(1) as usize;
    let columns: Vec<_> = container
        .children
        .iter()
        .filter(|child| child.kind == FragmentKind::ColumnBox)
        .map(|column| (column.offset, column.size.height))
        .collect();
    if columns.len() <= count
        || columns.len() != container.children.len()
        || row != room
        || row <= LayoutUnit::zero()
        || (columns.iter()).any(|(offset, height)| offset.top != columns[0].0.top || *height > row)
    {
        return None;
    }
    for (index, column) in container.children.iter_mut().enumerate() {
        column.offset.left = columns[index % count].0.left;
        column.offset.top = column.offset.top + row * (index / count) as i32;
    }
    Some(row * columns.len().div_ceil(count) as i32)
}

/// How much content a piece takes that repeats the block-axis borders and
/// padding of its box (`box-decoration-break: clone`), `edges` in all, with
/// `room` left in the column.
///
/// Each piece takes some content even when none fits (CSS Fragmentation 3,
/// section 4.5). In Chrome that is at least 1px, and the edges then overflow
/// the column (`tests/fidelity/fixtures/nested-columns-v1`). Where the column
/// has no given size, its size comes from the content with the edges counted
/// once. So a piece takes the room as if they were not repeated, or the
/// content would need columns that nothing asked for.
pub(crate) fn content_beside_cloned_edges(
    room: LayoutUnit,
    edges: LayoutUnit,
    has_given_size: bool,
) -> LayoutUnit {
    let least = LayoutUnit::from_i32(1);
    if room - edges >= least {
        room - edges
    } else if has_given_size {
        least
    } else {
        room.max_of(least)
    }
}

/// Where a piece is in its box.
#[derive(Clone, Copy)]
pub(crate) struct Piece {
    pub is_first: bool,
    pub is_last: bool,
    /// How much of the box it takes. The piece itself can be lower while it is
    /// made, and gets its final size last.
    pub taken_block_size: LayoutUnit,
    /// The size of the column. Content can stand below a piece that is lower
    /// than its column and does not clip.
    pub column_block_size: LayoutUnit,
    /// Which column the piece goes to, and how many boxes stand in it before.
    pub place: (usize, usize),
}

/// The pieces of one box, while they are made.
pub(crate) struct Pieces {
    /// The box before it was cut, if there are columns in it.
    whole: Option<Fragment>,
    places: Vec<(usize, usize)>,
}

impl Pieces {
    pub(crate) fn of(whole: &Fragment) -> Self {
        Self {
            whole: holds_columns(whole).then(|| whole.clone()),
            places: Vec::new(),
        }
    }

    /// Drops the columns of `part` in rows that are not between `start` and
    /// `end` of the whole box, before a piece copies and changes them all.
    pub(crate) fn drop_rows_of_others(
        part: &mut Fragment,
        rows: &ColumnRows,
        (start, end): (LayoutUnit, LayoutUnit),
    ) {
        part.children.keep(|child| {
            let top = child.offset.top;
            !is_column(child)
                || top < end
                    && Contents::of(child).moved_by(top).all.1 > start
                    && !rows.is_over_at(child, start)
        });
    }

    /// Drops the columns in `part` that stand wholly in other pieces.
    ///
    /// What stands above the first piece or below the last one is in no other
    /// piece, so it stays there.
    pub(crate) fn drop_contents_of_others(
        &mut self,
        part: &mut Fragment,
        doc: &dyn LayoutDocument,
        piece: Piece,
    ) {
        self.places.push(piece.place);
        let end = part.size.height.max_of(if part.has_overflow_clip {
            piece.taken_block_size
        } else {
            piece.column_block_size
        });
        let window = Window {
            start: if piece.is_first { i64::MIN / 2 } else { 0 },
            end: if piece.is_last {
                i64::MAX / 2
            } else {
                i64::from(end.raw())
            },
        };
        window.drop_outside(part, doc);
    }

    /// Puts what was in a column of the box and is in none of its pieces into
    /// the first one, where it stands in the whole box, so that each box keeps
    /// a place. A container may keep only its first `columns`, so ask when
    /// they are final.
    pub(crate) fn restore_lost(self, columns: &mut [Vec<Fragment>]) {
        let Some(whole) = self.whole else {
            return;
        };
        let mut missing = HashSet::new();
        for_each_box(&whole, false, &mut |node| {
            missing.insert(node);
            true
        });
        let kept = |&(column, _): &(usize, usize)| column < columns.len();
        let places: Vec<_> = self.places.into_iter().filter(kept).collect();
        for &(column, index) in &places {
            for_each_box(&columns[column][index], true, &mut |node| {
                missing.remove(&node);
                !missing.is_empty()
            });
            if missing.is_empty() {
                return;
            }
        }
        if let Some(&(column, index)) = places.first() {
            let mut lost = Vec::new();
            for child in &whole.children {
                take_lost(child, PhysicalOffset::zero(), &mut missing, &mut lost);
            }
            columns[column][index].children.splice(0..0, lost);
        }
    }
}

/// Calls `each` with the boxes in `fragment` that are in a column, or with
/// all of them if it is `in_column` itself, until `each` returns false.
fn for_each_box(
    fragment: &Fragment,
    in_column: bool,
    each: &mut dyn FnMut(NodeId) -> bool,
) -> bool {
    if in_column && !fragment.node_id.is_none() && !each(fragment.node_id) {
        return false;
    }
    let inside = in_column || is_column(fragment);
    !(inside || holds_columns(fragment))
        || (fragment.children.iter()).all(|child| for_each_box(child, inside, each))
}

/// Collects the highest boxes in `fragment` that are `missing`, with their
/// offsets from where `offset` starts. They are not missing then.
fn take_lost(
    fragment: &Fragment,
    offset: PhysicalOffset,
    missing: &mut HashSet<NodeId>,
    lost: &mut Vec<Fragment>,
) {
    let offset = offset + fragment.offset;
    if fragment.node_id.is_none() || !missing.contains(&fragment.node_id) {
        for child in &fragment.children {
            take_lost(child, offset, missing, lost);
        }
    } else {
        for_each_box(fragment, true, &mut |node| {
            missing.remove(&node);
            true
        });
        let mut fragment = fragment.clone();
        fragment.offset = offset;
        lost.push(fragment);
    }
}

/// The part of the block axis that a piece holds, in layout units from the
/// edge of the box it is asked about.
#[derive(Clone, Copy)]
struct Window {
    start: i64,
    end: i64,
}

enum Place {
    Inside,
    Outside,
    Across,
}

impl Window {
    fn inside(self, child: &Fragment) -> Self {
        let offset = i64::from(child.offset.top.raw());
        Self {
            start: self.start - offset,
            end: self.end - offset,
        }
    }

    fn place(self, child: &Fragment) -> Place {
        let extents = Contents::of(child);
        let raw = |(top, bottom): (LayoutUnit, LayoutUnit)| (top.raw().into(), bottom.raw().into());
        let (top, bottom): (i64, i64) = raw(extents.seen);
        let window = self.inside(child);
        let is_outside = if top == bottom {
            bottom < window.start || top > window.end
        } else {
            bottom <= window.start || top >= window.end
        };
        let (first, last): (i64, i64) = raw(extents.all);
        if is_outside {
            Place::Outside
        } else if first >= window.start && last <= window.end {
            Place::Inside
        } else {
            Place::Across
        }
    }

    /// Drops the columns that are outside. A list of children is shared with
    /// the whole box until it changes, so this changes only the lists that
    /// something is dropped from.
    fn drop_outside(self, parent: &mut Fragment, doc: &dyn LayoutDocument) {
        let stays =
            |child: &Fragment| !holds_columns(child) || matches!(self.place(child), Place::Inside);
        if parent.children.iter().all(stays) {
            return;
        }
        parent.children.retain_mut(|child| {
            if stays(child) {
                return true;
            }
            if is_column(child) && matches!(self.place(child), Place::Outside) {
                return false;
            }
            if !is_unbreakable(child, doc) {
                self.inside(child).drop_outside(child, doc);
            }
            true
        });
    }
}

fn is_column(fragment: &Fragment) -> bool {
    matches!(
        fragment.kind,
        FragmentKind::ColumnBox | FragmentKind::ColumnRule
    )
}

/// Whether there is a column in a box, or it is one.
fn holds_columns(fragment: &Fragment) -> bool {
    is_column(fragment)
        || fragment
            .children
            .contents()
            .is_some_and(|extents| extents.has_columns)
}

/// Whether a box stays whole where it is higher than its column: a line, or a
/// box without a place to break (CSS Fragmentation 3, section 4.1). All in it
/// is where the box is.
fn is_unbreakable(fragment: &Fragment, doc: &dyn LayoutDocument) -> bool {
    !is_column(fragment)
        && (fragment.node_id == NodeId::NONE
            || node_is_monolithic_for_fragmentation(doc, fragment.node_id))
}

/// What is in a box, from its own edge, or in a list of boxes, from the edge of
/// the box they are in.
#[derive(Clone, Copy)]
pub(crate) struct Contents {
    /// The block-axis extent of all.
    all: (LayoutUnit, LayoutUnit),
    /// The extent without what is clipped.
    seen: (LayoutUnit, LayoutUnit),
    has_columns: bool,
}

impl Contents {
    pub(crate) fn of(fragment: &Fragment) -> Self {
        let rect = fragment.border_box_rect();
        let own = (
            rect.y().min_of(LayoutUnit::zero()),
            (rect.y() + rect.height()).max_of(fragment.size.height),
        );
        let ink = (fragment.overflow_rect).map_or(own, |ink| (ink.y(), ink.y() + ink.height()));
        let own = Self {
            all: (own.0.min_of(ink.0), own.1.max_of(ink.1)),
            seen: own,
            has_columns: is_column(fragment),
        };
        let Some(inside) = fragment.children.contents() else {
            return own;
        };
        let with_inside = own.and(inside);
        if fragment.has_overflow_clip && !fragment.inline_axis_clip_only {
            Self {
                seen: own.seen,
                ..with_inside
            }
        } else {
            with_inside
        }
    }

    pub(crate) fn moved_by(self, offset: LayoutUnit) -> Self {
        let moved = |(top, bottom)| (top + offset, bottom + offset);
        Self {
            all: moved(self.all),
            seen: moved(self.seen),
            ..self
        }
    }

    pub(crate) fn and(self, other: Self) -> Self {
        let both = |a: (LayoutUnit, LayoutUnit), b: (LayoutUnit, LayoutUnit)| {
            (a.0.min_of(b.0), a.1.max_of(b.1))
        };
        Self {
            all: both(self.all, other.all),
            seen: both(self.seen, other.seen),
            has_columns: self.has_columns || other.has_columns,
        }
    }
}
