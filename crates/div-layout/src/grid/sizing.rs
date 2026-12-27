//! The track sizing algorithm for one axis (CSS Grid 2, section 12.3 to 12.7),
//! driven by the contributions of the items.

use div_geometry::LayoutUnit;

use super::alignment::gutters_size;
use super::contribution::Contribution;
use super::template::Track;
use super::track_sizing::{
    distribute_flexible_tracks, distribute_space_to_growable_tracks,
    expand_flexible_tracks_to_content, grow_base_sizes_to_limits, initial_growth_limits,
    max_sizing, resolve_intrinsic_growth_limits, sort_by_growth_potential, MaxSizing,
};

/// What the grid is sized for in this axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum SizingConstraint {
    /// Its content box has this size.
    Definite(LayoutUnit),
    /// Its size follows from the tracks.
    Indefinite,
    MinContent,
    MaxContent,
}

/// The steps that raise base sizes for the items of one group.
#[derive(Clone, Copy, PartialEq)]
enum BaseStep {
    Minimum,
    ContentMinimum,
    LimitedMaxContent,
    MaxContentMinimum,
}

/// The gutters and the basis of percentages that every step needs.
#[derive(Clone, Copy)]
pub(super) struct Axis {
    pub(super) gap: LayoutUnit,
    pub(super) percentage_base: LayoutUnit,
}

/// Size `tracks` to `contributions`. The result holds the size of each track
/// before flexible tracks were expanded.
pub(super) fn size_tracks(
    tracks: &mut [Track],
    contributions: &[Contribution],
    axis: Axis,
    constraint: SizingConstraint,
) -> Vec<LayoutUnit> {
    let mut ordered: Vec<&Contribution> = contributions.iter().collect();
    ordered.sort_by_key(|item| (item.spans_flexible(tracks), item.span()));
    let flexible_from = ordered.partition_point(|item| !item.spans_flexible(tracks));
    let (inflexible, flexible) = ordered.split_at(flexible_from);
    let mut limits = initial_growth_limits(tracks, axis.percentage_base);
    for group in inflexible.chunk_by(|left, right| left.span() == right.span()) {
        raise_base_sizes(tracks, &limits, group, axis, constraint, false);
        floor_limits(tracks, &mut limits);
        resolve_intrinsic_growth_limits(tracks, &mut limits, group, axis.gap, axis.percentage_base);
        floor_limits(tracks, &mut limits);
    }
    if !flexible.is_empty() {
        raise_base_sizes(tracks, &limits, flexible, axis, constraint, true);
        floor_limits(tracks, &mut limits);
    }
    let limits: Vec<LayoutUnit> = limits
        .iter()
        .zip(tracks.iter())
        .map(|(limit, track)| limit.unwrap_or(track.base))
        .collect();
    match constraint {
        SizingConstraint::Definite(size) => {
            grow_base_sizes_to_limits(tracks, &limits, size, axis.gap);
        }
        SizingConstraint::MinContent => {}
        SizingConstraint::Indefinite | SizingConstraint::MaxContent => {
            for (track, limit) in tracks.iter_mut().zip(&limits) {
                track.base = *limit;
            }
        }
    }
    let inflexible_sizes = tracks.iter().map(|track| track.base).collect();
    match constraint {
        SizingConstraint::Definite(size) => distribute_flexible_tracks(tracks, size, axis.gap),
        SizingConstraint::MinContent => {}
        SizingConstraint::Indefinite | SizingConstraint::MaxContent => {
            let items: Vec<_> = flexible
                .iter()
                .map(|item| (item.start..item.end, item.max_content))
                .collect();
            expand_flexible_tracks_to_content(tracks, &items, axis.gap);
        }
    }
    inflexible_sizes
}

fn floor_limits(tracks: &[Track], limits: &mut [Option<LayoutUnit>]) {
    for (limit, track) in limits.iter_mut().zip(tracks) {
        *limit = limit.map(|limit| limit.max_of(track.base));
    }
}

/// Whether a step raises the base size of `track`.
fn is_raised(track: &Track, step: BaseStep, constraint: SizingConstraint) -> bool {
    match step {
        BaseStep::Minimum => track.intrinsic_minimum,
        BaseStep::ContentMinimum => track.intrinsic_minimum && !track.has_auto_minimum(),
        BaseStep::LimitedMaxContent => {
            constraint == SizingConstraint::MaxContent
                && (track.has_auto_minimum() || track.has_max_content_minimum())
                && track.intrinsic_minimum
        }
        BaseStep::MaxContentMinimum => track.has_max_content_minimum(),
    }
}

/// Steps 1 to 3 of section 12.5 for the items of one group. The items of a
/// group don't see each other's growth, so a track grows by the largest
/// increase that one of them needs.
fn raise_base_sizes(
    tracks: &mut [Track],
    limits: &[Option<LayoutUnit>],
    group: &[&Contribution],
    axis: Axis,
    constraint: SizingConstraint,
    flexible: bool,
) {
    for step in [
        BaseStep::Minimum,
        BaseStep::ContentMinimum,
        BaseStep::LimitedMaxContent,
        BaseStep::MaxContentMinimum,
    ] {
        // What an item adds to a flexible track of a grid that is as large as
        // its max-content size comes from the size of `1fr` alone.
        if flexible && step == BaseStep::LimitedMaxContent {
            continue;
        }
        let mut planned = vec![LayoutUnit::zero(); tracks.len()];
        for item in group {
            let raised: Vec<usize> = (item.start..item.end)
                .filter(|index| {
                    is_raised(&tracks[*index], step, constraint)
                        && (!flexible || tracks[*index].flexible > 0.0)
                })
                .collect();
            if raised.is_empty() {
                continue;
            }
            let limited = |size| item.limited(size, tracks, axis.gap, axis.percentage_base);
            let contribution = match step {
                // Chromium 147 has the minimum contribution also in a grid
                // that is sized by its content, where the specification has
                // the limited min-content contribution.
                BaseStep::Minimum => item.minimum(tracks, axis.gap, axis.percentage_base),
                BaseStep::ContentMinimum => item.base_content,
                BaseStep::LimitedMaxContent => limited(item.max_content),
                BaseStep::MaxContentMinimum => item.max_content,
            };
            let spanned = item.tracks(tracks);
            let used = spanned
                .iter()
                .fold(gutters_size(spanned, axis.gap), |sum, track| {
                    sum + track.base
                });
            let extra = contribution - used;
            if extra <= LayoutUnit::zero() {
                continue;
            }
            let increases = if flexible {
                share_by_factor(tracks, &raised, extra)
            } else {
                share_equally(tracks, limits, &raised, step, extra, axis)
            };
            for index in raised {
                planned[index] = planned[index].max_of(increases[index]);
            }
        }
        for (track, increase) in tracks.iter_mut().zip(planned) {
            track.base = track.base + increase;
        }
    }
}

/// Share `extra` among flexible tracks by their factors, each time from what
/// is left, so that the shares add up to `extra`.
fn share_by_factor(tracks: &[Track], raised: &[usize], extra: LayoutUnit) -> Vec<LayoutUnit> {
    let mut increases = vec![LayoutUnit::zero(); tracks.len()];
    let mut factors: f32 = raised.iter().map(|index| tracks[*index].flexible).sum();
    let mut left = extra;
    for (position, &index) in raised.iter().enumerate() {
        let factor = tracks[index].flexible;
        increases[index] = if position + 1 == raised.len() {
            left
        } else {
            LayoutUnit::from_f32(left.to_f32() * factor / factors)
        };
        left = left - increases[index];
        factors -= factor;
    }
    increases
}

/// Share `extra` equally: up to the growth limits first, then among the tracks
/// whose maximum follows the content too, or among all if there are none
/// (section 12.5.1).
fn share_equally(
    tracks: &[Track],
    limits: &[Option<LayoutUnit>],
    raised: &[usize],
    step: BaseStep,
    mut extra: LayoutUnit,
    axis: Axis,
) -> Vec<LayoutUnit> {
    let mut increases = vec![LayoutUnit::zero(); tracks.len()];
    let maximum = |index: usize| max_sizing(tracks[index], axis.percentage_base);
    let potential = |index: usize| {
        let limit = limits[index].or(match maximum(index) {
            MaxSizing::FitContent(limit) => limit,
            _ => None,
        });
        limit.map(|limit| (limit - tracks[index].base).clamp_negative_to_zero())
    };
    let mut order = raised.to_vec();
    sort_by_growth_potential(&mut order, potential);
    distribute_space_to_growable_tracks(&mut extra, &order, potential, &mut increases);
    if extra <= LayoutUnit::zero() {
        return increases;
    }
    let follows_content = |index: &usize| match maximum(*index) {
        MaxSizing::Fixed(_) | MaxSizing::Flexible => false,
        MaxSizing::MinContent => !matches!(
            step,
            BaseStep::LimitedMaxContent | BaseStep::MaxContentMinimum
        ),
        MaxSizing::MaxContent | MaxSizing::FitContent(_) => true,
    };
    let mut beyond: Vec<usize> = raised.iter().copied().filter(follows_content).collect();
    if beyond.is_empty() {
        beyond = raised.to_vec();
    }
    distribute_space_to_growable_tracks(&mut extra, &beyond, |_| None, &mut increases);
    increases
}
