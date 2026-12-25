//! Baseline alignment of the items that share a row or a column (CSS Grid 2,
//! section 10.6; CSS Align 3, section 9).

use div_geometry::LayoutUnit;

use crate::fragment::Fragment;
use crate::layout_context::LayoutDocument;

use super::contribution::Contribution;
use super::placement::GridItem;
use super::solver::Grid;

/// Which baseline of an item is aligned. A first baseline is aligned in the
/// first track the item spans, a last baseline in the last one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum BaselineKind {
    First,
    Last,
}

/// An item's part in a baseline-sharing group.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct BaselinePosition {
    pub(super) kind: BaselineKind,
    /// From the start edge of the item's margin box to its first baseline, or
    /// from its last baseline to the end edge.
    pub(super) distance: LayoutUnit,
}

impl BaselinePosition {
    /// Count space before and after the item's margin box.
    pub(super) fn extend(&mut self, before: LayoutUnit, after: LayoutUnit) {
        self.distance = self.distance
            + match self.kind {
                BaselineKind::First => before,
                BaselineKind::Last => after,
            };
    }

    /// See the item from the other end of the axis.
    pub(super) fn reverse(&mut self) {
        self.kind = match self.kind {
            BaselineKind::First => BaselineKind::Last,
            BaselineKind::Last => BaselineKind::First,
        };
    }
}

/// The largest distance in the two baseline-sharing groups of each track.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct TrackBaselines {
    first: Vec<Option<LayoutUnit>>,
    last: Vec<Option<LayoutUnit>>,
}

impl TrackBaselines {
    pub(super) fn new(contributions: &[Contribution], tracks: usize) -> Self {
        let mut result = Self {
            first: vec![None; tracks],
            last: vec![None; tracks],
        };
        for item in contributions {
            let Some(position) = item.baseline else {
                continue;
            };
            let group = result.group_mut(position.kind, item.start, item.end);
            *group = Some(group.map_or(position.distance, |distance| {
                distance.max_of(position.distance)
            }));
        }
        result
    }

    fn group_mut(
        &mut self,
        kind: BaselineKind,
        start: usize,
        end: usize,
    ) -> &mut Option<LayoutUnit> {
        match kind {
            BaselineKind::First => &mut self.first[start],
            BaselineKind::Last => &mut self.last[end - 1],
        }
    }

    /// The distance that an item over `start..end` shares.
    pub(super) fn group(&self, kind: BaselineKind, start: usize, end: usize) -> Option<LayoutUnit> {
        match kind {
            BaselineKind::First => self.first.get(start).copied().flatten(),
            BaselineKind::Last => self.last.get(end.checked_sub(1)?).copied().flatten(),
        }
    }

    /// Make room in every contribution for the item to move to the baseline
    /// of its group.
    pub(super) fn add_shims(&self, contributions: &mut [Contribution]) {
        for item in contributions {
            if let Some(position) = item.baseline {
                if let Some(group) = self.group(position.kind, item.start, item.end) {
                    item.add(group - position.distance);
                }
            }
        }
    }

    /// The groups of a subgrid over the tracks `start..start + span`, whose
    /// own edges take `edges(track)` before and after each of its tracks.
    pub(super) fn subgrid(
        &self,
        start: usize,
        span: usize,
        reversed: bool,
        edges: impl Fn(usize) -> (LayoutUnit, LayoutUnit),
    ) -> Self {
        let mut result = Self {
            first: vec![None; span],
            last: vec![None; span],
        };
        for index in 0..span {
            let (before, after) = edges(index);
            let track = start + if reversed { span - 1 - index } else { index };
            let (first, last) = if reversed {
                (&self.last, &self.first)
            } else {
                (&self.first, &self.last)
            };
            result.first[index] = first
                .get(track)
                .copied()
                .flatten()
                .map(|value| value - before);
            result.last[index] = last
                .get(track)
                .copied()
                .flatten()
                .map(|value| value - after);
        }
        result
    }
}

/// The distance from the start edge of an item's border box to its first
/// baseline, and from its last baseline to the end edge, in one axis of the
/// grid. `horizontal` is the direction of that axis, and `forward` whether it
/// runs toward larger coordinates. An item without a baseline in this axis has
/// one at the edge under its content.
pub(super) fn item_baseline(
    doc: &dyn LayoutDocument,
    child: &Fragment,
    horizontal: bool,
    forward: bool,
) -> (LayoutUnit, LayoutUnit) {
    let size = if horizontal {
        child.size.width
    } else {
        child.size.height
    };
    // Lines stack along the block axis, so only that axis has baselines.
    let has_baselines = child.node_id.is_none()
        || doc.node(child.node_id).style.writing_mode.is_horizontal() != horizontal;
    let under = if horizontal && !forward {
        LayoutUnit::zero()
    } else {
        size
    };
    let first = child
        .first_baseline
        .or(child.last_baseline)
        .filter(|_| has_baselines)
        .unwrap_or(under);
    let last = child
        .last_baseline
        .or(child.first_baseline)
        .filter(|_| has_baselines)
        .unwrap_or(under);
    if forward {
        (first, size - last)
    } else {
        (size - first, last)
    }
}

/// The first and the last baseline of a grid container: that of the items
/// aligned in its first or last row with items, else that of the first or last
/// item there in grid order (CSS Grid 2, section 10.6).
pub(super) fn container_baselines(
    doc: &dyn LayoutDocument,
    grid: &Grid<'_>,
    items: &[(GridItem, Fragment)],
) -> (Option<LayoutUnit>, Option<LayoutUnit>) {
    let aligned = |item: &GridItem, kind| grid.baseline_kind(item, false) == Some(kind);
    let first_row = items.iter().map(|(item, _)| item.row_start).min();
    let last_row = items
        .iter()
        .map(|(item, _)| item.row_start + item.row_span)
        .max();
    let first = items
        .iter()
        .filter(|(item, _)| Some(item.row_start) == first_row)
        .min_by_key(|(item, _)| (!aligned(item, BaselineKind::First), item.column_start))
        .map(|(_, child)| child.offset.top + item_baseline(doc, child, false, true).0);
    let last = items
        .iter()
        .filter(|(item, _)| Some(item.row_start + item.row_span) == last_row)
        .min_by_key(|(item, _)| {
            (
                !aligned(item, BaselineKind::Last),
                std::cmp::Reverse(item.column_start),
            )
        })
        .map(|(_, child)| {
            child.offset.top + child.size.height - item_baseline(doc, child, false, true).1
        });
    (first, last)
}
