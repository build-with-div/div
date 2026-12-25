//! The track sizing algorithm: base sizes, growth limits and flexible tracks.

use std::ops::Range;

use div_dom::NodeId;
use div_geometry::{LayoutUnit, LengthType};
use div_style::{BoxSizing, GridTrackBreadth, GridTrackSize};

use crate::block::{resolve_border, resolve_margins, resolve_padding};
use crate::intrinsic_sizing::IntrinsicSizes;
use crate::layout_context::LayoutDocument;
use crate::length_resolver::resolve_length;

use super::alignment::{gutters_size, tracks_used_size};
use super::container::is_replaced_box;
use super::contribution::Contribution;
use super::template::{fixed_track_length, Track};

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
            // A percentage maximum width compresses it whatever its width.
            || if columns {
                style.max_width.is_percent()
                    || style.max_width.length_type() == LengthType::Calculated
            } else {
                preferred.is_auto()
                    && (style.max_height.is_percent()
                        || style.max_height.length_type() == LengthType::Calculated)
            })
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

/// The growth limits before any item: a fixed maximum, and none otherwise.
pub(super) fn initial_growth_limits(
    tracks: &[Track],
    percentage_base: LayoutUnit,
) -> Vec<Option<LayoutUnit>> {
    tracks
        .iter()
        .map(|track| match max_sizing(*track, percentage_base) {
            MaxSizing::Fixed(value) => Some(value.max_of(track.base)),
            _ => None,
        })
        .collect()
}

/// Resolve each track's growth limit, following Blink's
/// `ResolveIntrinsicTrackSizes` for the two maximum steps: items not spanning
/// a flexible track, grouped by span, first raise intrinsic maximums by their
/// min-content contribution, then `auto`, `max-content` and `fit-content`
/// maximums by their max-content contribution. The base sizes are the ones
/// `size_intrinsic_tracks` already resolved. A limit that stays infinite
/// becomes the base size, and no limit is below its base size.
pub(super) fn intrinsic_growth_limits(
    tracks: &[Track],
    limits: &mut [Option<LayoutUnit>],
    items: &[&Contribution],
    gap: LayoutUnit,
    percentage_base: LayoutUnit,
) {
    // `size_tracks` calls this for one group of items at a time, all of the
    // same span, once the base sizes are resolved for that group.
    let sizing: Vec<MaxSizing> = tracks
        .iter()
        .map(|track| max_sizing(*track, percentage_base))
        .collect();

    // (span, start, end, min-content contribution, max-content contribution)
    let mut contributions = Vec::new();
    for item in items {
        // Blink gives an item whose writing mode is orthogonal to the grid's
        // one contribution to both maximum steps, its `BlockContributionSize`:
        // its block size laid out at the size of the tracks it spans in the
        // other axis. The intrinsic sizes here are not measured that way, so
        // such an item contributes the size it gave the base sizes, and does
        // not grow its tracks past them.
        // `items.rs` now measures such an item that way, for both.
        contributions.push((
            item.span(),
            item.start,
            item.end,
            item.min_content,
            item.max_content,
        ));
    }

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

/// The size of `1fr` with which `tracks` fill `space` (CSS Grid 2, section
/// 12.7.1). A track whose base size is larger than its share counts as
/// inflexible, and factors that add up to less than 1 leave space over.
fn flex_fraction(tracks: &[Track], space: LayoutUnit, gap: LayoutUnit) -> f32 {
    let mut inflexible: Vec<bool> = tracks.iter().map(|track| track.flexible <= 0.0).collect();
    loop {
        let mut remaining = space - gutters_size(tracks, gap);
        let mut factors = 0.0;
        for (track, inflexible) in tracks.iter().zip(&inflexible) {
            if *inflexible {
                remaining = remaining - track.base;
            } else {
                factors += track.flexible;
            }
        }
        if factors <= 0.0 {
            return 0.0;
        }
        let fraction = remaining.clamp_negative_to_zero().to_f32() / factors.max(1.0);
        let mut changed = false;
        for (track, inflexible) in tracks.iter().zip(&mut inflexible) {
            if !*inflexible && track.base.to_f32() > fraction * track.flexible {
                *inflexible = true;
                changed = true;
            }
        }
        if !changed {
            return fraction;
        }
    }
}

/// Give each flexible track its share. What truncation to layout units takes
/// from a track goes to the next one.
fn expand_flexible_tracks(tracks: &mut [Track], fraction: f32) {
    let mut carry = 0.0;
    for track in tracks.iter_mut().filter(|track| track.flexible > 0.0) {
        if fraction * track.flexible >= track.base.to_f32() {
            track.base = flexible_share(fraction * track.flexible, &mut carry);
        }
    }
}

/// `share` in layout units, with `carry`, what truncation took from the shares
/// before it. The sums are in single precision: the fixture's `rounding` cases
/// depend on it.
pub(super) fn flexible_share(share: f32, carry: &mut f32) -> LayoutUnit {
    let exact = share + *carry;
    let size = LayoutUnit::from_f32(exact);
    *carry = exact - size.to_f32();
    size
}

/// Expand the flexible tracks of a grid of definite size into its free space.
pub(super) fn distribute_flexible_tracks(
    tracks: &mut [Track],
    available: LayoutUnit,
    gap: LayoutUnit,
) {
    if !available.is_indefinite() {
        let fraction = flex_fraction(tracks, available, gap);
        expand_flexible_tracks(tracks, fraction);
    }
}

/// Expand the flexible tracks of a grid sized by its content: `1fr` is large
/// enough for every track and for the content of every item in `items`, given
/// with the tracks it spans (CSS Grid 2, section 12.7).
pub(super) fn expand_flexible_tracks_to_content(
    tracks: &mut [Track],
    items: &[(Range<usize>, LayoutUnit)],
    gap: LayoutUnit,
) {
    let from_tracks = tracks
        .iter()
        .filter(|track| track.flexible > 0.0)
        .map(|track| track.base.to_f32() / track.flexible.max(1.0));
    let from_items = items
        .iter()
        .map(|(range, contribution)| flex_fraction(&tracks[range.clone()], *contribution, gap));
    let fraction = from_tracks.chain(from_items).fold(0.0, f32::max);
    expand_flexible_tracks(tracks, fraction);
}
