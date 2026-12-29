//! Baseline alignment of the items that share a row or a column (CSS Grid 2,
//! section 10.6; CSS Align 3, section 9).

use div_dom::NodeId;
use div_geometry::{LayoutUnit, PhysicalSize};
use div_style::{ComputedStyle, TextOrientation, WritingMode};

use crate::fragment::Fragment;
use crate::layout_context::LayoutDocument;

use super::contribution::Contribution;
use super::placement::GridItem;
use super::solver::Grid;

/// A first or a last baseline, and the group that shares it: at the start of
/// the first track an item spans, or at the end of the last one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum BaselineKind {
    First,
    Last,
}

/// The baseline that an item aligns, and the group it aligns it with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct ItemBaseline {
    pub(super) line: BaselineKind,
    pub(super) group: BaselineKind,
}

/// The first and the last baseline of an item, from the left or the top edge
/// of its border box, in an axis of the grid.
#[derive(Debug, Clone, Copy)]
pub(super) struct ItemBaselines {
    first: LayoutUnit,
    last: LayoutUnit,
    size: LayoutUnit,
    forward: bool,
}

impl ItemBaselines {
    /// The distance of a baseline from the edge of the item's border box on
    /// the side of its group.
    pub(super) fn distance(&self, baseline: ItemBaseline) -> LayoutUnit {
        let position = match baseline.line {
            BaselineKind::First => self.first,
            BaselineKind::Last => self.last,
        };
        if (baseline.group == BaselineKind::First) == self.forward {
            position
        } else {
            self.size - position
        }
    }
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
    /// What the items of subgrids share, with the tracks they span.
    nested: Vec<(usize, usize, BaselinePosition)>,
    first: Vec<Option<LayoutUnit>>,
    last: Vec<Option<LayoutUnit>>,
}

impl TrackBaselines {
    fn empty(tracks: usize) -> Self {
        Self {
            nested: Vec::new(),
            first: vec![None; tracks],
            last: vec![None; tracks],
        }
    }

    pub(super) fn new(contributions: &[Contribution], tracks: usize) -> Self {
        let mut result = Self::empty(tracks);
        for item in contributions {
            let Some(position) = item.baseline else {
                continue;
            };
            result.share(item.start, item.end, position);
            if item.nested {
                result.nested.push((item.start, item.end, position));
            }
        }
        result
    }

    /// The groups of items that have been laid out in their areas. Those of
    /// subgrids stay as they were measured.
    pub(super) fn with_items(
        &self,
        items: impl Iterator<Item = (usize, usize, BaselinePosition)>,
    ) -> Self {
        let mut result = Self::empty(self.first.len());
        for (start, end, position) in self.nested.iter().copied().chain(items) {
            result.share(start, end, position);
        }
        result.nested.clone_from(&self.nested);
        result
    }

    fn share(&mut self, start: usize, end: usize, position: BaselinePosition) {
        let group = self.group_mut(position.kind, start, end);
        *group = Some(group.map_or(position.distance, |distance| {
            distance.max_of(position.distance)
        }));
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
        let mut result = Self::empty(span);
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

impl ItemBaselines {
    /// The baselines of an item of `container` without lines in this axis.
    pub(super) fn synthesized(
        container: &ComputedStyle,
        horizontal: bool,
        forward: bool,
        size: LayoutUnit,
    ) -> Self {
        let position = synthesized_position(container, horizontal, size);
        Self {
            first: position,
            last: position,
            size,
            forward,
        }
    }
}

fn synthesized_position(
    container: &ComputedStyle,
    horizontal: bool,
    size: LayoutUnit,
) -> LayoutUnit {
    let central = matches!(
        container.writing_mode,
        WritingMode::VerticalRl | WritingMode::VerticalLr
    ) && container.text_orientation != TextOrientation::Sideways;
    if central {
        size / 2
    } else if horizontal {
        LayoutUnit::zero()
    } else {
        size
    }
}

/// The baselines of an item of `container` in one of its axes. `horizontal`
/// is the direction of the axis, and `forward` whether it runs toward larger
/// coordinates.
///
/// An item without a baseline in this axis has an alphabetic one at its left
/// or bottom edge, or a central one in the middle where vertical text stands
/// upright (CSS Align 3, section 9.1).
pub(super) fn item_baselines(
    doc: &dyn LayoutDocument,
    container: &ComputedStyle,
    child: &Fragment,
    horizontal: bool,
    forward: bool,
) -> ItemBaselines {
    let size = if horizontal {
        child.size.width
    } else {
        child.size.height
    };
    // Lines stack along the block axis, so only that axis has baselines. A
    // fragment counts them from its block-start edge.
    let own = (!child.node_id.is_none()).then(|| {
        let style = &doc.node(child.node_id).style;
        style.direction.writing_direction(style.writing_mode)
    });
    let has_baselines = own.is_none_or(|own| own.is_horizontal() != horizontal);
    let from_right = own.is_some_and(|own| !own.is_horizontal() && own.is_flipped_blocks());
    let physical = |baseline: LayoutUnit| {
        if from_right {
            size - baseline
        } else {
            baseline
        }
    };
    let synthesized = synthesized_position(container, horizontal, size);
    let position = |baseline: Option<LayoutUnit>| {
        baseline
            .filter(|_| has_baselines)
            .map_or(synthesized, physical)
    };
    ItemBaselines {
        first: position(child.first_baseline.or(child.last_baseline)),
        last: position(child.last_baseline.or(child.first_baseline)),
        size,
        forward,
    }
}

/// The first and the last baseline of a grid container: that of the items
/// aligned in its first or last row with items, else that of the first or last
/// item there in grid order (CSS Grid 2, section 10.6).
pub(super) fn container_baselines(
    doc: &dyn LayoutDocument,
    grid: &Grid<'_>,
    children: &[Fragment],
    node: NodeId,
    size: PhysicalSize,
) -> (Option<LayoutUnit>, Option<LayoutUnit>) {
    let direction = grid.direction();
    // Baselines are counted from the block-start edge.
    let (vertical, flipped) = (!direction.is_horizontal(), direction.is_flipped_blocks());
    let size = if vertical { size.width } else { size.height };
    let edges = |child: &Fragment| {
        let (offset, extent) = if vertical {
            (child.offset.left, child.size.width)
        } else {
            (child.offset.top, child.size.height)
        };
        if vertical && flipped {
            (size - offset - extent, size - offset)
        } else {
            (offset, offset + extent)
        }
    };
    let aligned = |item: &GridItem, kind| {
        grid.item_baseline(item, false)
            .is_some_and(|baseline| baseline.group == kind)
    };
    let distance = |child: &Fragment, kind| {
        item_baselines(
            doc,
            &doc.node(node).style,
            child,
            vertical,
            !vertical || !flipped,
        )
        .distance(ItemBaseline {
            line: kind,
            group: kind,
        })
    };
    let first_row = grid.items.iter().map(|item| item.row_start).min();
    let last_row = grid
        .items
        .iter()
        .map(|item| item.row_start + item.row_span)
        .max();
    let items = grid.items.iter().zip(children);
    let first = items
        .clone()
        .filter(|(item, _)| Some(item.row_start) == first_row)
        .min_by_key(|(item, _)| (!aligned(item, BaselineKind::First), item.column_start))
        .map(|(_, child)| edges(child).0 + distance(child, BaselineKind::First));
    let last = items
        .filter(|(item, _)| Some(item.row_start + item.row_span) == last_row)
        .min_by_key(|(item, _)| {
            (
                !aligned(item, BaselineKind::Last),
                std::cmp::Reverse(item.column_start),
            )
        })
        .map(|(_, child)| edges(child).1 - distance(child, BaselineKind::Last));
    // A scroll container's baselines are within its border box.
    if crate::scroll_area::is_scroll_container(doc, node) {
        let inside = |baseline: LayoutUnit| baseline.max_of(LayoutUnit::zero()).min_of(size);
        return (first.map(inside), last.map(inside));
    }
    (first, last)
}
