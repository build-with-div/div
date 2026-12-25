//! The track sizing algorithm: base sizes, growth limits and flexible tracks.

use std::collections::HashMap;

use div_dom::NodeId;
use div_geometry::{LayoutUnit, Length, LengthType, INDEFINITE_SIZE};
use div_style::{BoxSizing, GridTrackBreadth, GridTrackSize};

use crate::block::{resolve_border, resolve_margins, resolve_padding};
use crate::constraint_space::ConstraintSpace;
use crate::intrinsic_sizing::{compute_child_intrinsic_contribution_with_layout, IntrinsicSizes};
use crate::layout_context::LayoutDocument;
use crate::length_resolver::resolve_length;

use super::alignment::{gutters_size, tracks_used_size, visible_track_count, TrackPositions};
use super::container::{
    container_writing_direction, is_replaced_box, layout_grid_child, style_axis_size,
};
use super::fragmentation::fragmented_inline_content_extent;
use super::placement::GridItem;
use super::template::{fixed_track_length, Track};

pub(super) fn track_limit(track: Track, percentage_base: LayoutUnit) -> Option<LayoutUnit> {
    match track.sizing {
        GridTrackSize::Breadth(GridTrackBreadth::FitContent(length)) => {
            fixed_track_length(length, percentage_base)
        }
        GridTrackSize::MinMax {
            max: GridTrackBreadth::Length(length),
            ..
        } => fixed_track_length(length, percentage_base),
        _ => None,
    }
}

pub(super) fn grow_track(track: &mut Track, contribution: LayoutUnit, percentage_base: LayoutUnit) {
    if track.is_definite() {
        return;
    }
    // An intrinsic minimum floors the growth limit. In
    // `minmax(min-content, 10px)`, for example, the fixed maximum is raised
    // to the min-content contribution rather than capping the track at 10px.
    let value = if track.intrinsic_minimum {
        contribution
    } else {
        track_limit(*track, percentage_base)
            .map_or(contribution, |limit| contribution.min_of(limit))
    };
    track.base = track.base.max_of(value);
}

pub(super) fn grow_spanning_tracks(
    tracks: &mut [Track],
    start: usize,
    span: usize,
    contribution: LayoutUnit,
    gap: LayoutUnit,
    percentage_base: LayoutUnit,
) {
    let end = (start + span).min(tracks.len());
    if start >= end {
        return;
    }
    let current = tracks[start..end]
        .iter()
        .map(|track| track.base)
        .fold(LayoutUnit::zero(), |sum, value| sum + value)
        + gutters_size(&tracks[start..end], gap);
    let deficit = contribution - current;
    if deficit <= LayoutUnit::zero() {
        return;
    }
    let growable: Vec<usize> = (start..end)
        .filter(|index| !tracks[*index].is_definite())
        .collect();
    if growable.is_empty() {
        return;
    }
    // Tracks with a fixed maximum grow up to it first, and share what is left.
    let potential = |index: usize| match tracks[index].sizing {
        GridTrackSize::MinMax {
            max: GridTrackBreadth::Length(length),
            ..
        } => fixed_track_length(length, percentage_base)
            .map(|limit| (limit - tracks[index].base).clamp_negative_to_zero()),
        _ => None,
    };
    let mut rest = deficit;
    let mut increases = vec![LayoutUnit::zero(); tracks.len()];
    if growable.iter().any(|index| potential(*index).is_some()) {
        let mut order = growable.clone();
        sort_by_growth_potential(&mut order, potential);
        equal_extra_space_shares(&mut rest, &order, potential, &mut increases);
    }
    let share = rest / growable.len() as i32;
    for index in growable {
        let target = tracks[index].base + increases[index] + share;
        grow_track(&mut tracks[index], target, percentage_base);
    }
}

pub(super) fn axis_contribution(
    intrinsic: IntrinsicSizes,
    columns: bool,
    max_content: bool,
) -> LayoutUnit {
    match (columns, max_content) {
        (true, true) => intrinsic.max_content_inline_size,
        (true, false) => intrinsic.min_content_inline_size,
        (false, true) => intrinsic.max_content_block_size,
        (false, false) => intrinsic.min_content_block_size,
    }
}

/// Resolve the preferred-ratio contribution that survives a cyclic percentage
/// in the axis being intrinsically sized. CSS Grid treats the percentage as
/// auto for the intrinsic pass, but a definite opposite-axis size still
/// transfers through the preferred aspect ratio.
pub(super) fn cyclic_ratio_contribution_with_opposite_basis(
    doc: &dyn LayoutDocument,
    node_id: NodeId,
    columns: bool,
    opposite_percentage_basis: Option<LayoutUnit>,
) -> Option<LayoutUnit> {
    let style = &doc.node(node_id).style;
    let ratio = style.aspect_ratio.as_ref()?;
    if ratio.ratio.0 <= 0.0 || ratio.ratio.1 <= 0.0 {
        return None;
    }
    let (cyclic, opposite) = if columns {
        (&style.width, &style.height)
    } else {
        (&style.height, &style.width)
    };
    if !(cyclic.is_percent() || cyclic.length_type() == LengthType::Calculated) {
        return None;
    }

    let opposite_used = if opposite.is_fixed() {
        LayoutUnit::from_f32(opposite.value())
    } else if (opposite.is_percent() || opposite.length_type() == LengthType::Calculated)
        && opposite_percentage_basis.is_some_and(|basis| !basis.is_indefinite())
    {
        let basis = opposite_percentage_basis.unwrap();
        resolve_length(opposite, basis, basis, basis)
    } else {
        return None;
    };

    let border = resolve_border(style);
    let padding = resolve_padding(style, LayoutUnit::zero());
    let margin = resolve_margins(style, LayoutUnit::zero());
    let opposite_border_padding = if columns {
        border.block_sum() + padding.block_sum()
    } else {
        border.inline_sum() + padding.inline_sum()
    };
    let result_border_padding = if columns {
        border.inline_sum() + padding.inline_sum()
    } else {
        border.block_sum() + padding.block_sum()
    };
    let opposite_border_box = if style.box_sizing == BoxSizing::BorderBox {
        opposite_used.max_of(opposite_border_padding)
    } else {
        opposite_used + opposite_border_padding
    };
    let ratio_uses_border_box = !ratio.auto_flag && style.box_sizing == BoxSizing::BorderBox;
    let transferred = if ratio_uses_border_box {
        if columns {
            LayoutUnit::from_f32(opposite_border_box.to_f32() * ratio.ratio.0 / ratio.ratio.1)
        } else {
            LayoutUnit::from_f32(opposite_border_box.to_f32() * ratio.ratio.1 / ratio.ratio.0)
        }
    } else {
        let opposite_content =
            (opposite_border_box - opposite_border_padding).clamp_negative_to_zero();
        let content = if columns {
            LayoutUnit::from_f32(opposite_content.to_f32() * ratio.ratio.0 / ratio.ratio.1)
        } else {
            LayoutUnit::from_f32(opposite_content.to_f32() * ratio.ratio.1 / ratio.ratio.0)
        };
        content + result_border_padding
    };
    Some(
        transferred
            + if columns {
                margin.inline_sum()
            } else {
                margin.block_sum()
            },
    )
}

pub(super) fn cyclic_ratio_contribution(
    doc: &dyn LayoutDocument,
    node_id: NodeId,
    columns: bool,
) -> Option<LayoutUnit> {
    cyclic_ratio_contribution_with_opposite_basis(doc, node_id, columns, None)
}

/// Return the Grid item's minimum contribution in the physical axis used by
/// this deterministic surface. A definite minimum replaces the content-based
/// minimum contribution when the preferred size is automatic or cyclic. This
/// is what permits an auto track containing `min-width: 0` replaced content
/// to shrink as a flex item's Grid container shrinks, while its max-content
/// contribution continues to expose the resource's natural size.
pub(super) fn grid_item_min_contribution(
    doc: &dyn LayoutDocument,
    node_id: NodeId,
    intrinsic: IntrinsicSizes,
    columns: bool,
) -> LayoutUnit {
    let style = &doc.node(node_id).style;
    if !columns
        && doc.node(node_id).replaced.is_some()
        && style.min_height.is_content_or_intrinsic()
        && (style.height.is_percent() || style.height.length_type() == LengthType::Calculated)
    {
        // A cyclic percentage is zero while resolving the replaced item's
        // used min-height, but the explicit intrinsic minimum still exposes
        // its natural max-content block contribution to Grid track sizing.
        // Keeping those two phases distinct lets the finished row resolve the
        // percentage without incorrectly clamping the control back to its
        // natural height.
        return intrinsic.max_content_block_size;
    }
    if let Some(transferred) = cyclic_ratio_contribution(doc, node_id, columns) {
        return transferred;
    }
    let (minimum, preferred, intrinsic_value, border_padding, margin) = if columns {
        let border = resolve_border(style);
        let padding = resolve_padding(style, LayoutUnit::zero());
        let margin = resolve_margins(style, LayoutUnit::zero());
        (
            &style.min_width,
            &style.width,
            intrinsic.min_content_inline_size,
            border.inline_sum() + padding.inline_sum(),
            margin.inline_sum(),
        )
    } else {
        let border = resolve_border(style);
        let padding = resolve_padding(style, LayoutUnit::zero());
        let margin = resolve_margins(style, LayoutUnit::zero());
        (
            &style.min_height,
            &style.height,
            intrinsic.min_content_block_size,
            border.block_sum() + padding.block_sum(),
            margin.block_sum(),
        )
    };
    if minimum.is_fixed()
        && (preferred.is_auto()
            || preferred.is_percent()
            || preferred.length_type() == LengthType::Calculated)
    {
        let raw = LayoutUnit::from_f32(minimum.value());
        let border_box = if style.box_sizing == BoxSizing::BorderBox {
            raw.max_of(border_padding)
        } else {
            raw + border_padding
        };
        border_box + margin
    } else if minimum.is_auto()
        && is_replaced_box(doc, node_id)
        && ((preferred.is_percent() || preferred.length_type() == LengthType::Calculated)
            || (preferred.is_auto()
                && if columns {
                    style.max_width.is_percent()
                        || style.max_width.length_type() == LengthType::Calculated
                } else {
                    style.max_height.is_percent()
                        || style.max_height.length_type() == LengthType::Calculated
                }))
    {
        // A percentage behaves as `auto` while the tracks that it depends on
        // are sized, and resolves against the finished grid area. A replaced
        // box with one is compressible: it contributes no content size (CSS
        // Sizing 3, section 5.2.2).
        border_padding + margin
    } else {
        intrinsic_value
    }
}

pub(super) fn size_intrinsic_tracks(
    doc: &dyn LayoutDocument,
    items: &[GridItem],
    tracks: &mut [Track],
    columns: bool,
    gap: LayoutUnit,
    percentage_base: LayoutUnit,
    cache: &mut HashMap<NodeId, IntrinsicSizes>,
) {
    let mut ordered: Vec<&GridItem> = items.iter().collect();
    ordered.sort_by_key(|item| {
        if columns {
            item.column_span
        } else {
            item.row_span
        }
    });
    for item in ordered {
        let (start, span) = if columns {
            (item.column_start, item.column_span)
        } else {
            (item.row_start, item.row_span)
        };
        if start >= tracks.len() {
            continue;
        }
        let intrinsic = *cache
            .entry(item.node_id)
            .or_insert_with(|| compute_child_intrinsic_contribution_with_layout(doc, item.node_id));
        let contribution = base_size_contribution(
            doc,
            item.node_id,
            intrinsic,
            &tracks[start..(start + span).min(tracks.len())],
            columns,
            gap,
            percentage_base,
        );
        grow_spanning_tracks(tracks, start, span, contribution, gap, percentage_base);
    }
}

/// The contribution with which `size_intrinsic_tracks` grows the base sizes
/// of the tracks `slice` that an item spans.
pub(super) fn base_size_contribution(
    doc: &dyn LayoutDocument,
    node_id: NodeId,
    intrinsic: IntrinsicSizes,
    slice: &[Track],
    columns: bool,
    gap: LayoutUnit,
    percentage_base: LayoutUnit,
) -> LayoutUnit {
    let fixed_max_cap = fixed_maximum_size(slice, gap, percentage_base);
    let auto_minimum = slice
        .iter()
        .all(|track| track.is_definite() || track.has_auto_minimum());
    let minimum_contribution = || {
        let margins = resolve_margins(&doc.node(node_id).style, LayoutUnit::zero());
        definite_minimum_contribution(
            doc,
            node_id,
            columns,
            if columns {
                margins.inline_sum()
            } else {
                margins.block_sum()
            },
            LayoutUnit::zero(),
            fixed_max_cap,
        )
    };
    let mut min = grid_item_min_contribution(doc, node_id, intrinsic, columns);
    if !percentage_base.is_indefinite() {
        let content = axis_contribution(intrinsic, columns, false);
        if auto_minimum {
            min = minimum_contribution().map_or(min, |minimum| minimum.min_of(min.max_of(content)));
        } else if !is_replaced_box(doc, node_id) {
            min = min.max_of(content);
        }
    } else if auto_minimum && fixed_max_cap.is_some() {
        min = minimum_contribution().map_or(min, |minimum| minimum.min_of(min));
    }
    let max = cyclic_ratio_contribution(doc, node_id, columns)
        .unwrap_or_else(|| axis_contribution(intrinsic, columns, true));
    if let Some(cap) = fixed_max_cap.filter(|_| percentage_base.is_indefinite()) {
        // Under a max-content constraint a fixed max track grows through
        // its growth limit, while an intrinsic minimum may still raise
        // that limit.  This is the maximize-tracks step for
        // `minmax(min-content|auto, <length>)`.
        min.max_of(max.min_of(cap))
    } else if slice.iter().any(|track| {
        matches!(
            track.sizing,
            GridTrackSize::Breadth(GridTrackBreadth::MaxContent)
                | GridTrackSize::MinMax {
                    max: GridTrackBreadth::MaxContent,
                    ..
                }
        ) || (percentage_base.is_indefinite()
            && matches!(
                track.sizing,
                GridTrackSize::Breadth(GridTrackBreadth::Auto)
                    | GridTrackSize::MinMax {
                        max: GridTrackBreadth::Auto,
                        ..
                    }
            ))
    }) {
        max
    } else {
        min
    }
}

/// CSS Grid track sizing's maximize step for intrinsic-minimum tracks with a
/// fixed maximum. Grow toward each fixed growth limit, bounded by the
/// container when its size is definite.
pub(super) fn maximize_fixed_max_tracks(
    tracks: &mut [Track],
    available: LayoutUnit,
    gap: LayoutUnit,
    percentage_base: LayoutUnit,
) {
    let mut free = if available.is_indefinite() {
        LayoutUnit::max()
    } else {
        (available - tracks_used_size(tracks, gap)).clamp_negative_to_zero()
    };
    for track in tracks {
        if free <= LayoutUnit::zero() {
            break;
        }
        if !matches!(
            track.sizing,
            GridTrackSize::MinMax {
                max: GridTrackBreadth::Length(_),
                ..
            }
        ) {
            continue;
        }
        let Some(limit) = track_limit(*track, percentage_base) else {
            continue;
        };
        let growth = (limit - track.base).clamp_negative_to_zero().min_of(free);
        track.base = track.base + growth;
        if !available.is_indefinite() {
            free = free - growth;
        }
    }
}

/// A track's max track sizing function, as the growth limit steps of CSS
/// Grid track sizing see it.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum MaxSizing {
    Fixed(LayoutUnit),
    Flexible,
    MinContent,
    /// `auto` or `max-content`.
    MaxContent,
    /// `fit-content(<limit>)`; `None` when a percentage limit cannot resolve,
    /// which Blink treats as `max-content`.
    FitContent(Option<LayoutUnit>),
}

pub(super) fn max_sizing(track: Track, percentage_base: LayoutUnit) -> MaxSizing {
    let max = match track.sizing {
        GridTrackSize::Breadth(breadth) => breadth,
        GridTrackSize::MinMax { max, .. } => max,
    };
    match max {
        GridTrackBreadth::Length(length) => fixed_track_length(length, percentage_base)
            .map_or(MaxSizing::MaxContent, MaxSizing::Fixed),
        GridTrackBreadth::Flex(_) => MaxSizing::Flexible,
        GridTrackBreadth::MinContent => MaxSizing::MinContent,
        GridTrackBreadth::Auto | GridTrackBreadth::MaxContent => MaxSizing::MaxContent,
        GridTrackBreadth::FitContent(length) => {
            MaxSizing::FitContent(fixed_track_length(length, percentage_base))
        }
    }
}

/// Blink's `ExtraSpaceShare` for one-track sets: each growable track in
/// `order` takes an equal share of what is left, capped by its growth
/// potential (`None` is unbounded). Shares are truncated in layout units and
/// the last growable track takes the remainder.
pub(super) fn equal_extra_space_shares(
    extra: &mut LayoutUnit,
    order: &[usize],
    potential: impl Fn(usize) -> Option<LayoutUnit>,
    increases: &mut [LayoutUnit],
) {
    let mut growable = order
        .iter()
        .filter(|index| potential(**index) != Some(LayoutUnit::zero()))
        .count() as i32;
    for &index in order {
        if growable == 0 {
            break;
        }
        let limit = potential(index);
        if limit == Some(LayoutUnit::zero()) {
            continue;
        }
        let mut share = if growable == 1 {
            *extra
        } else {
            *extra / growable
        };
        growable -= 1;
        if let Some(limit) = limit {
            share = share.min_of(limit);
        }
        *extra = *extra - share;
        increases[index] = increases[index] + share;
    }
}

/// Sort track indices by growth potential, smallest first and unbounded
/// last, keeping the source order of ties.
pub(super) fn sort_by_growth_potential(
    order: &mut [usize],
    potential: impl Fn(usize) -> Option<LayoutUnit>,
) {
    order.sort_by(|left, right| match (potential(*left), potential(*right)) {
        (Some(left), Some(right)) => left.raw().cmp(&right.raw()),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    });
}

/// Resolve each track's growth limit, following Blink's
/// `ResolveIntrinsicTrackSizes` for the two maximum steps: items not spanning
/// a flexible track, grouped by span, first raise intrinsic maximums by their
/// min-content contribution, then `auto`, `max-content` and `fit-content`
/// maximums by their max-content contribution. The base sizes are the ones
/// `size_intrinsic_tracks` already resolved. A limit that stays infinite
/// becomes the base size, and no limit is below its base size.
pub(super) fn intrinsic_growth_limits(
    doc: &dyn LayoutDocument,
    items: &[GridItem],
    tracks: &[Track],
    columns: bool,
    horizontal: bool,
    gap: LayoutUnit,
    percentage_base: LayoutUnit,
    cache: &mut HashMap<NodeId, IntrinsicSizes>,
) -> Vec<LayoutUnit> {
    let sizing: Vec<MaxSizing> = tracks
        .iter()
        .map(|track| max_sizing(*track, percentage_base))
        .collect();
    let mut limits: Vec<Option<LayoutUnit>> = tracks
        .iter()
        .zip(&sizing)
        .map(|(track, sizing)| match sizing {
            MaxSizing::Fixed(value) => Some(value.max_of(track.base)),
            _ => None,
        })
        .collect();

    // (span, start, end, min-content contribution, max-content contribution)
    let mut contributions = Vec::new();
    for item in items {
        let (start, span) = if columns {
            (item.column_start, item.column_span)
        } else {
            (item.row_start, item.row_span)
        };
        let end = (start + span).min(tracks.len());
        if start >= end
            || sizing[start..end]
                .iter()
                .any(|sizing| *sizing == MaxSizing::Flexible)
        {
            continue;
        }
        let intrinsic = *cache
            .entry(item.node_id)
            .or_insert_with(|| compute_child_intrinsic_contribution_with_layout(doc, item.node_id));
        // Blink gives an item whose writing mode is orthogonal to the grid's
        // one contribution to both maximum steps, its `BlockContributionSize`:
        // its block size laid out at the size of the tracks it spans in the
        // other axis. The intrinsic sizes here are not measured that way, so
        // such an item contributes the size it gave the base sizes, and does
        // not grow its tracks past them.
        let item_style = &doc.node(item.node_id).style;
        let orthogonal = item_style
            .direction
            .writing_direction(item_style.writing_mode)
            .is_horizontal()
            != horizontal;
        let (min, max) = if orthogonal {
            let base = base_size_contribution(
                doc,
                item.node_id,
                intrinsic,
                &tracks[start..end],
                columns,
                gap,
                percentage_base,
            );
            (base, base)
        } else {
            let cyclic = cyclic_ratio_contribution(doc, item.node_id, columns);
            (
                cyclic.unwrap_or_else(|| axis_contribution(intrinsic, columns, false)),
                cyclic.unwrap_or_else(|| axis_contribution(intrinsic, columns, true)),
            )
        };
        contributions.push((span, start, end, min, max));
    }
    contributions.sort_by_key(|contribution| contribution.0);

    let count = tracks.len();
    let mut group_start = 0;
    while group_start < contributions.len() {
        let span = contributions[group_start].0;
        let group_end = contributions[group_start..]
            .iter()
            .position(|contribution| contribution.0 != span)
            .map_or(contributions.len(), |offset| group_start + offset);
        let group = &contributions[group_start..group_end];
        let mut infinitely_growable = vec![false; count];
        for max_content_step in [false, true] {
            let mut planned: Vec<Option<LayoutUnit>> = vec![None; count];
            for &(_, start, end, min, max) in group {
                let definite = |index: usize| limits[index].unwrap_or(tracks[index].base);
                let applies = |sizing: MaxSizing| {
                    if max_content_step {
                        matches!(sizing, MaxSizing::MaxContent | MaxSizing::FitContent(_))
                    } else {
                        !matches!(sizing, MaxSizing::Fixed(_) | MaxSizing::Flexible)
                    }
                };
                let mut order: Vec<usize> = (start..end)
                    .filter(|index| applies(sizing[*index]))
                    .collect();
                if order.is_empty() {
                    continue;
                }
                for &index in &order {
                    planned[index].get_or_insert(LayoutUnit::zero());
                }
                let spanned = (start..end)
                    .map(definite)
                    .fold(LayoutUnit::zero(), |sum, value| sum + value)
                    + gutters_size(&tracks[start..end], gap);
                let contribution = if max_content_step { max } else { min };
                let mut extra = (contribution - spanned).clamp_negative_to_zero();
                if extra <= LayoutUnit::zero() {
                    continue;
                }
                let mut increases = vec![LayoutUnit::zero(); count];
                // The potential of a growth limit ignoring "infinitely
                // growable": unbounded, except a `fit-content` limit.
                let beyond = |index: usize, incurred: LayoutUnit| match sizing[index] {
                    MaxSizing::FitContent(Some(cap)) => {
                        Some((cap - definite(index) - incurred).clamp_negative_to_zero())
                    }
                    _ => None,
                };
                sort_by_growth_potential(&mut order, |index| beyond(index, LayoutUnit::zero()));
                // Up to limits: only a limit that is still infinite, or was
                // infinite before this group's intrinsic maximum step, grows.
                equal_extra_space_shares(
                    &mut extra,
                    &order,
                    |index| {
                        if limits[index].is_some() && !infinitely_growable[index] {
                            Some(LayoutUnit::zero())
                        } else {
                            beyond(index, LayoutUnit::zero())
                        }
                    },
                    &mut increases,
                );
                // Beyond limits: every affected track, up to `fit-content`.
                if extra > LayoutUnit::zero() {
                    let incurred = increases.clone();
                    equal_extra_space_shares(
                        &mut extra,
                        &order,
                        |index| beyond(index, incurred[index]),
                        &mut increases,
                    );
                }
                for &index in &order {
                    let planned = planned[index].as_mut().unwrap();
                    *planned = (*planned).max_of(increases[index]);
                }
            }
            for index in 0..count {
                let was_infinite = limits[index].is_none();
                infinitely_growable[index] = false;
                if let Some(increase) = planned[index] {
                    infinitely_growable[index] = !max_content_step && was_infinite;
                    limits[index] = Some(limits[index].unwrap_or(tracks[index].base) + increase);
                }
            }
        }
        group_start = group_end;
    }

    limits
        .into_iter()
        .zip(tracks)
        .map(|(limit, track)| limit.unwrap_or(track.base).max_of(track.base))
        .collect()
}

/// CSS Grid track sizing's maximize step for a definite available size, as
/// Blink's `MaximizeTracks`: distribute the free space equally to the base
/// sizes of all tracks, freezing each at its growth limit.
pub(super) fn maximize_tracks(
    tracks: &mut [Track],
    limits: &[LayoutUnit],
    available: LayoutUnit,
    gap: LayoutUnit,
) {
    let mut free = (available - tracks_used_size(tracks, gap)).clamp_negative_to_zero();
    if free <= LayoutUnit::zero() {
        return;
    }
    let potential =
        |index: usize| Some((limits[index] - tracks[index].base).clamp_negative_to_zero());
    let mut order: Vec<usize> = (0..tracks.len()).collect();
    sort_by_growth_potential(&mut order, potential);
    let mut increases = vec![LayoutUnit::zero(); tracks.len()];
    equal_extra_space_shares(&mut free, &order, potential, &mut increases);
    for (track, increase) in tracks.iter_mut().zip(increases) {
        track.base = track.base + increase;
    }
}

/// The size of `tracks` at their maximum sizes, if those are all fixed.
fn fixed_maximum_size(
    tracks: &[Track],
    gap: LayoutUnit,
    percentage_base: LayoutUnit,
) -> Option<LayoutUnit> {
    tracks
        .iter()
        .map(|track| match track.sizing {
            GridTrackSize::MinMax {
                max: GridTrackBreadth::Length(length),
                ..
            }
            | GridTrackSize::Breadth(GridTrackBreadth::Length(length)) => {
                fixed_track_length(length, percentage_base)
            }
            _ => None,
        })
        .try_fold(gutters_size(tracks, gap), |sum, size| Some(sum + size?))
}

/// The minimum contribution of an item to `auto` tracks (CSS Grid 2, section
/// 6.6) where it isn't its content size: the minimum size of an item whose
/// preferred size is `auto` or a percentage. A percentage counts as zero, and
/// so does the automatic minimum size of a scroll container. `maximum_area` is
/// the size of the grid area at the fixed maximum sizes of its tracks.
fn definite_minimum_contribution(
    doc: &dyn LayoutDocument,
    node_id: NodeId,
    columns: bool,
    margins: LayoutUnit,
    percentage_inline: LayoutUnit,
    maximum_area: Option<LayoutUnit>,
) -> Option<LayoutUnit> {
    let style = &doc.node(node_id).style;
    // The tracks follow the writing mode of the grid, not the item's.
    let writing_direction = container_writing_direction(doc, node_id);
    let (preferred, minimum) = if columns == writing_direction.is_horizontal() {
        (&style.width, &style.min_width)
    } else {
        (&style.height, &style.min_height)
    };
    let percentage =
        |length: &Length| length.is_percent() || length.length_type() == LengthType::Calculated;
    if is_replaced_box(doc, node_id) || !(preferred.is_auto() || percentage(preferred)) {
        return None;
    }
    let minimum = if minimum.is_fixed() {
        LayoutUnit::from_f32(minimum.value())
    } else if minimum.is_auto() && !crate::scroll_area::is_scroll_container(doc, node_id) {
        // The automatic minimum size is the content size, but not more than
        // fits into tracks that all have a fixed maximum.
        return maximum_area;
    } else if percentage(minimum) || minimum.is_auto() {
        LayoutUnit::zero()
    } else {
        return None;
    };
    let border = resolve_border(style).to_logical(writing_direction);
    let padding = resolve_padding(style, percentage_inline).to_logical(writing_direction);
    let border_padding = if columns {
        border.inline_sum() + padding.inline_sum()
    } else {
        border.block_sum() + padding.block_sum()
    };
    let border_box = if style.box_sizing == BoxSizing::BorderBox {
        minimum.max_of(border_padding)
    } else {
        minimum + border_padding
    };
    Some(border_box + margins)
}

pub(super) fn size_row_tracks_from_layout(
    doc: &dyn LayoutDocument,
    items: &[GridItem],
    rows: &mut [Track],
    columns: &TrackPositions,
    row_gap: LayoutUnit,
    container_inline: LayoutUnit,
    percentage_block_size: LayoutUnit,
    space: &ConstraintSpace,
    writing_direction: div_geometry::WritingDirectionMode,
) {
    let mut ordered: Vec<&GridItem> = items.iter().collect();
    ordered.sort_by_key(|item| item.row_span);
    // The rows sized by content contributions alone. They differ from `rows`
    // when an item may be smaller than its content; the free space then grows
    // the rows towards them.
    let mut content_rows: Option<Vec<Track>> = None;
    for item in ordered {
        if item.row_start >= rows.len() {
            continue;
        }
        let (_, area_inline) = columns.area(item.column_start, item.column_span);
        let margins = resolve_margins(&doc.node(item.node_id).style, container_inline)
            .to_logical(writing_direction);
        let available_inline =
            (area_inline - margins.inline_start - margins.inline_end).clamp_negative_to_zero();
        let row_flow_start = rows[..item.row_start]
            .iter()
            .map(|track| track.base)
            .fold(LayoutUnit::zero(), |sum, value| sum + value)
            + row_gap * visible_track_count(&rows[..item.row_start]);
        let mut child = layout_grid_child(
            doc,
            item.node_id,
            space,
            available_inline,
            INDEFINITE_SIZE,
            area_inline,
            INDEFINITE_SIZE,
            false,
            false,
        );
        if writing_direction.is_horizontal() && space.has_block_fragmentation() {
            crate::block::apply_forced_descendant_offsets_at(
                &mut child,
                doc,
                space.fragmentainer_block_size,
                row_flow_start,
            );
        }
        let child_block = if writing_direction.is_horizontal() {
            child.size.height
        } else {
            child.size.width
        };
        let fragmented_block = if percentage_block_size.is_indefinite()
            && style_axis_size(&doc.node(item.node_id).style, false).is_auto()
        {
            fragmented_inline_content_extent(&child, space.fragmentainer_block_size, row_flow_start)
                .unwrap_or(child_block)
        } else {
            child_block
        };
        let child_block_size = style_axis_size(&doc.node(item.node_id).style, false);
        // A percentage depends on the row, so it behaved as `auto` in the
        // layout above. In a grid of definite block size a replaced box with
        // one is compressible (CSS Sizing 3, section 5.2.2).
        let compressible = !percentage_block_size.is_indefinite()
            && is_replaced_box(doc, item.node_id)
            && (child_block_size.is_percent()
                || child_block_size.length_type() == LengthType::Calculated);
        let contribution = if compressible {
            if doc
                .node(item.node_id)
                .style
                .min_height
                .is_content_or_intrinsic()
            {
                let intrinsic = compute_child_intrinsic_contribution_with_layout(doc, item.node_id);
                grid_item_min_contribution(doc, item.node_id, intrinsic, false)
            } else {
                cyclic_ratio_contribution_with_opposite_basis(
                    doc,
                    item.node_id,
                    false,
                    Some(area_inline),
                )
                .unwrap_or(margins.block_start + margins.block_end)
            }
        } else {
            fragmented_block + margins.block_start + margins.block_end
        };
        let spanned = &rows[item.row_start..(item.row_start + item.row_span).min(rows.len())];
        let minimum = if spanned
            .iter()
            .all(|track| track.is_definite() || track.has_auto_minimum())
        {
            definite_minimum_contribution(
                doc,
                item.node_id,
                false,
                margins.block_start + margins.block_end,
                area_inline,
                fixed_maximum_size(spanned, row_gap, percentage_block_size),
            )
            .map(|minimum| minimum.min_of(contribution))
        } else {
            None
        };
        if minimum.is_some_and(|minimum| minimum < contribution) && content_rows.is_none() {
            content_rows = Some(rows.to_vec());
        }
        if let Some(content_rows) = &mut content_rows {
            grow_spanning_tracks(
                content_rows,
                item.row_start,
                item.row_span,
                contribution,
                row_gap,
                percentage_block_size,
            );
        }
        grow_spanning_tracks(
            rows,
            item.row_start,
            item.row_span,
            minimum.unwrap_or(contribution),
            row_gap,
            percentage_block_size,
        );
    }
    if let Some(content_rows) = content_rows {
        let limits: Vec<LayoutUnit> = rows
            .iter()
            .zip(&content_rows)
            .map(|(row, content)| {
                if row.flexible > 0.0 && !percentage_block_size.is_indefinite() {
                    row.base
                } else {
                    track_limit(*row, percentage_block_size)
                        .map_or(content.base, |limit| content.base.min_of(limit))
                        .max_of(row.base)
                }
            })
            .collect();
        if percentage_block_size.is_indefinite() {
            for (row, limit) in rows.iter_mut().zip(limits) {
                row.base = limit;
            }
        } else {
            maximize_tracks(rows, &limits, percentage_block_size, row_gap);
        }
    }
}

pub(super) fn distribute_flexible_tracks(
    tracks: &mut [Track],
    available: LayoutUnit,
    gap: LayoutUnit,
) {
    if available.is_indefinite() {
        return;
    }
    let gaps = gutters_size(tracks, gap);
    let non_flex = tracks
        .iter()
        .filter(|track| track.flexible <= 0.0)
        .map(|track| track.base)
        .fold(LayoutUnit::zero(), |sum, value| sum + value);
    let flex_space = (available - gaps - non_flex).clamp_negative_to_zero();
    let flex_base_sum = tracks
        .iter()
        .filter(|track| track.flexible > 0.0)
        .map(|track| track.base)
        .fold(LayoutUnit::zero(), |sum, value| sum + value);
    let mut flex_sum: f32 = tracks
        .iter()
        .filter(|track| track.flexible > 0.0)
        .map(|track| track.flexible)
        .sum();
    if flex_sum <= 0.0 || flex_space <= flex_base_sum {
        return;
    }

    // Resolve the flex fraction against the whole space, freezing any track
    // whose intrinsic base is larger than its fraction. Adding an equal share
    // to each base makes equal `1fr` tracks unequal whenever their content
    // minima differ.
    let mut frozen = vec![false; tracks.len()];
    let mut remaining = flex_space;
    loop {
        let fraction = remaining.to_f32() / flex_sum;
        let newly_frozen: Vec<usize> = tracks
            .iter()
            .enumerate()
            .filter_map(|(index, track)| {
                (track.flexible > 0.0
                    && !frozen[index]
                    && track.base.to_f32() > fraction * track.flexible)
                    .then_some(index)
            })
            .collect();
        if newly_frozen.is_empty() {
            for (index, track) in tracks.iter_mut().enumerate() {
                if track.flexible > 0.0 && !frozen[index] {
                    track.base = LayoutUnit::from_f32(fraction * track.flexible).max_of(track.base);
                }
            }
            break;
        }
        for index in newly_frozen {
            frozen[index] = true;
            remaining = (remaining - tracks[index].base).clamp_negative_to_zero();
            flex_sum -= tracks[index].flexible;
        }
        if flex_sum <= 0.0 {
            break;
        }
    }
}

pub(super) fn shrink_fixed_minmax_tracks(
    tracks: &mut [Track],
    available: LayoutUnit,
    gap: LayoutUnit,
) {
    if available.is_indefinite() {
        return;
    }
    let used = tracks_used_size(tracks, gap);
    let mut excess = used - available;
    if excess <= LayoutUnit::zero() {
        return;
    }
    let candidates: Vec<usize> = tracks
        .iter()
        .enumerate()
        .filter_map(|(index, track)| {
            matches!(
                track.sizing,
                GridTrackSize::MinMax {
                    min: GridTrackBreadth::Length(_),
                    max: GridTrackBreadth::Auto | GridTrackBreadth::Flex(_),
                }
            )
            .then_some(index)
        })
        .collect();
    for (position, index) in candidates.iter().copied().enumerate() {
        let floor = match tracks[index].sizing {
            GridTrackSize::MinMax {
                min: GridTrackBreadth::Length(length),
                ..
            } => fixed_track_length(length, available).unwrap_or(LayoutUnit::zero()),
            _ => LayoutUnit::zero(),
        };
        let reducible = (tracks[index].base - floor).clamp_negative_to_zero();
        let remaining = candidates.len().saturating_sub(position).max(1) as i32;
        let reduction = reducible.min_of(excess / remaining);
        tracks[index].base = tracks[index].base - reduction;
        excess = excess - reduction;
    }
}
