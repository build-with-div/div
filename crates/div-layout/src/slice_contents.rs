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
    more_than_one: bool,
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
        Self {
            ends,
            more_than_one: true,
        }
    }

    pub(crate) fn more_than_one(&self) -> bool {
        self.more_than_one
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
    /// The size of the column. Content can stand below a piece that is lower
    /// than its column and does not clip.
    pub column_block_size: LayoutUnit,
    /// Which column the piece goes to, and how many boxes stand in it before.
    pub place: (usize, usize),
}

/// The pieces of one box, while they are made.
#[derive(Default)]
pub(crate) struct Pieces {
    places: Vec<(usize, usize)>,
    /// What was dropped from a piece, each column once.
    dropped: Vec<Dropped>,
    /// The columns that `dropped` has or had, by their node and children.
    left_out: HashSet<(NodeId, *const Fragment)>,
    /// What was dropped from the piece that is being made.
    without_place: Vec<Fragment>,
}

struct Dropped {
    place: (usize, usize),
    /// `fragment` with its offset from the edge of the piece.
    fragment: Fragment,
}

impl Pieces {
    /// Drops the columns of `part` in rows that are not between `start` and
    /// `end` of the whole box, or `margin` around them, before a piece copies
    /// and changes them all. With `restores` they come back if no piece has
    /// them.
    pub(crate) fn drop_rows_of_others(
        &mut self,
        part: &mut Fragment,
        rows: &ColumnRows,
        (start, end): (LayoutUnit, LayoutUnit),
        margin: LayoutUnit,
        restores: bool,
    ) {
        let (first, last) = (start - margin, end + margin);
        let stays = |child: &Fragment| {
            let top = child.offset.top;
            !is_column(child)
                || top < last
                    && Contents::of(child).moved_by(top).all.1 > first
                    && !rows.is_over_at(child, first)
        };
        if restores {
            for child in part.children.iter().filter(|child| !stays(child)) {
                let key = (child.node_id, child.children.as_ptr());
                if self.left_out.insert(key) {
                    let mut child = child.clone();
                    child.offset.top = child.offset.top - start;
                    self.without_place.push(child);
                }
            }
        }
        part.children.keep(stays);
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
        let without_place = std::mem::take(&mut self.without_place);
        self.dropped
            .extend(without_place.into_iter().map(|fragment| Dropped {
                place: piece.place,
                fragment,
            }));
        let end = if part.has_overflow_clip {
            part.size.height
        } else {
            part.size.height.max_of(piece.column_block_size)
        };
        let window = Window {
            start: if piece.is_first { i64::MIN / 2 } else { 0 },
            end: if piece.is_last {
                i64::MAX / 2
            } else {
                i64::from(end.raw())
            },
        };
        window.drop_outside(
            part,
            doc,
            PhysicalOffset::zero(),
            &mut |fragment, offset| {
                let key = (fragment.node_id, fragment.children.as_ptr());
                if self.left_out.insert(key) {
                    let mut fragment = fragment.clone();
                    fragment.offset = offset;
                    self.dropped.push(Dropped {
                        place: piece.place,
                        fragment,
                    });
                }
            },
        );
    }

    /// Puts back what is in none of the pieces, so that each box keeps a
    /// place. A piece that shows other columns than the ones before it leaves
    /// out what the earlier ones have too low.
    pub(crate) fn restore_lost(self, columns: &mut [Vec<Fragment>]) {
        let mut missing = HashSet::new();
        for dropped in &self.dropped {
            for_each_box(&dropped.fragment, &mut |piece| {
                missing.insert(piece);
                true
            });
        }
        for (column, index) in self.places {
            if missing.is_empty() {
                return;
            }
            for_each_box(&columns[column][index], &mut |piece| {
                missing.remove(&piece);
                !missing.is_empty()
            });
        }
        for Dropped { place, fragment } in self.dropped {
            let mut lost = Vec::new();
            take_lost(&fragment, PhysicalOffset::zero(), &mut missing, &mut lost);
            if !lost.is_empty() {
                columns[place.0][place.1].children.splice(0..0, lost);
            }
        }
    }
}

/// A box, or one of its pieces in the columns inside: its node and how much of
/// the box is in the pieces before.
type BoxPiece = (NodeId, LayoutUnit);

fn box_piece(fragment: &Fragment) -> BoxPiece {
    let before = |geometry: crate::FragmentBoxGeometry| geometry.consumed_block_size;
    (
        fragment.node_id,
        fragment.box_geometry.map_or(LayoutUnit::zero(), before),
    )
}

/// Calls `each` with the boxes in `fragment` until it returns false.
fn for_each_box(fragment: &Fragment, each: &mut dyn FnMut(BoxPiece) -> bool) -> bool {
    (fragment.node_id.is_none() || each(box_piece(fragment)))
        && fragment
            .children
            .iter()
            .all(|child| for_each_box(child, each))
}

/// Collects the highest boxes in `fragment` that are `missing`, with their
/// offsets from where `offset` starts. They are not missing then.
fn take_lost(
    fragment: &Fragment,
    offset: PhysicalOffset,
    missing: &mut HashSet<BoxPiece>,
    lost: &mut Vec<Fragment>,
) {
    let offset = offset + fragment.offset;
    if fragment.node_id.is_none() || !missing.contains(&box_piece(fragment)) {
        for child in &fragment.children {
            take_lost(child, offset, missing, lost);
        }
    } else {
        for_each_box(fragment, &mut |piece| {
            missing.remove(&piece);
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

    /// Drops what is outside, after telling `note` about it with its offset
    /// from the box that `offset` starts at. A list of children is shared with
    /// the whole box until it changes, so this changes only the lists that
    /// something is dropped from.
    fn drop_outside(
        self,
        parent: &mut Fragment,
        doc: &dyn LayoutDocument,
        offset: PhysicalOffset,
        note: &mut dyn FnMut(&Fragment, PhysicalOffset),
    ) {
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
                note(child, offset + child.offset);
                return false;
            }
            if !is_unbreakable(child, doc) {
                let offset = offset + child.offset;
                self.inside(child).drop_outside(child, doc, offset, note);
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
