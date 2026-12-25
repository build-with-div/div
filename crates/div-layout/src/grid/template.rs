//! Track lists: the tracks and line names that a template and the
//! implicit track patterns expand to.

use div_geometry::{LayoutUnit, Length, LengthType};
use div_style::{
    GridRepetition, GridTrackBreadth, GridTrackComponent, GridTrackList, GridTrackSize,
};

use crate::length_resolver::resolve_length;

use super::placement::GridItem;

#[derive(Clone, Copy)]
pub(super) struct Track {
    pub(super) sizing: GridTrackSize,
    pub(super) base: LayoutUnit,
    /// Fragmentainer remainder inserted after this track. It contributes to
    /// subsequent line positions and the grid's fragmented used size, but it
    /// is not part of an item whose grid area ends on this track.
    pub(super) fragmentation_clearance: LayoutUnit,
    pub(super) flexible: f32,
    pub(super) stretchable: bool,
    pub(super) intrinsic_minimum: bool,
    pub(super) auto_fit: bool,
    /// An empty `auto-fit` track: it has no size, and its gutters collapse.
    pub(super) collapsed: bool,
}

impl Track {
    pub(super) fn new(sizing: GridTrackSize, percentage_base: LayoutUnit, auto_fit: bool) -> Self {
        let (base, flexible, stretchable) = initial_track_values(sizing, percentage_base);
        let intrinsic_minimum = match sizing {
            GridTrackSize::Breadth(GridTrackBreadth::Length(length)) => {
                fixed_track_length(length, percentage_base).is_none()
            }
            GridTrackSize::Breadth(_) => true,
            GridTrackSize::MinMax { min, .. } => !matches!(
                min,
                GridTrackBreadth::Length(length)
                    if fixed_track_length(length, percentage_base).is_some()
            ),
        };
        Self {
            sizing,
            base,
            fragmentation_clearance: LayoutUnit::zero(),
            flexible,
            stretchable,
            intrinsic_minimum,
            auto_fit,
            collapsed: false,
        }
    }

    /// Whether the size of the track depends on the size of the grid.
    pub(super) fn has_percentage(self) -> bool {
        let percentage = |breadth| {
            matches!(
                breadth,
                GridTrackBreadth::Length(length) | GridTrackBreadth::FitContent(length)
                    if length.is_percent() || length.length_type() == LengthType::Calculated
            )
        };
        match self.sizing {
            GridTrackSize::Breadth(breadth) => percentage(breadth),
            GridTrackSize::MinMax { min, max } => percentage(min) || percentage(max),
        }
    }

    /// Start sizing over against a grid of size `percentage_base`.
    pub(super) fn reset(&mut self, percentage_base: LayoutUnit) {
        if !self.collapsed {
            *self = Self::new(self.sizing, percentage_base, self.auto_fit);
        }
    }

    /// Treat the track as `0px` wide, without gutters of its own.
    fn collapse(&mut self) {
        *self = Self {
            collapsed: true,
            ..Self::new(
                GridTrackSize::Breadth(GridTrackBreadth::Length(Length::zero())),
                LayoutUnit::zero(),
                self.auto_fit,
            )
        };
    }

    pub(super) fn is_definite(self) -> bool {
        self.flexible == 0.0 && !self.stretchable && !self.intrinsic_minimum
    }
}

#[derive(Clone)]
pub(super) struct AxisTracks {
    pub(super) tracks: Vec<Track>,
    pub(super) line_names: Vec<Vec<String>>,
}

pub(super) fn fixed_track_length(
    length: Length,
    percentage_base: LayoutUnit,
) -> Option<LayoutUnit> {
    match length.length_type() {
        LengthType::Fixed => Some(LayoutUnit::from_f32(length.value())),
        LengthType::Percent | LengthType::Calculated if !percentage_base.is_indefinite() => {
            Some(resolve_length(
                &length,
                percentage_base,
                LayoutUnit::zero(),
                LayoutUnit::zero(),
            ))
        }
        _ => None,
    }
}

pub(super) fn initial_track_values(
    sizing: GridTrackSize,
    percentage_base: LayoutUnit,
) -> (LayoutUnit, f32, bool) {
    match sizing {
        GridTrackSize::Breadth(GridTrackBreadth::Length(length)) => {
            fixed_track_length(length, percentage_base)
                .map_or((LayoutUnit::zero(), 0.0, true), |value| (value, 0.0, false))
        }
        GridTrackSize::Breadth(GridTrackBreadth::Flex(value)) => {
            (LayoutUnit::zero(), value.max(0.0), false)
        }
        GridTrackSize::Breadth(GridTrackBreadth::FitContent(length)) => {
            fixed_track_length(length, percentage_base)
                .map_or((LayoutUnit::zero(), 0.0, false), |_| {
                    (LayoutUnit::zero(), 0.0, false)
                })
        }
        GridTrackSize::Breadth(GridTrackBreadth::Auto) => (LayoutUnit::zero(), 0.0, true),
        GridTrackSize::Breadth(_) => (LayoutUnit::zero(), 0.0, false),
        GridTrackSize::MinMax { min, max } => {
            let base = match min {
                GridTrackBreadth::Length(length) => {
                    fixed_track_length(length, percentage_base).unwrap_or(LayoutUnit::zero())
                }
                _ => LayoutUnit::zero(),
            };
            let flexible = match max {
                GridTrackBreadth::Flex(value) => value.max(0.0),
                _ => 0.0,
            };
            let stretchable = flexible == 0.0 && matches!(max, GridTrackBreadth::Auto);
            (base, flexible, stretchable)
        }
    }
}

pub(super) fn component_fixed_minimum(
    component: &GridTrackComponent,
    percentage_base: LayoutUnit,
) -> LayoutUnit {
    match component {
        GridTrackComponent::LineNames(_) => LayoutUnit::zero(),
        GridTrackComponent::Track(size) => initial_track_values(*size, percentage_base).0,
        GridTrackComponent::Repeat { tracks, .. } => tracks
            .iter()
            .map(|component| component_fixed_minimum(component, percentage_base))
            .fold(LayoutUnit::zero(), |sum, value| sum + value),
    }
}

pub(super) fn append_components(
    components: &[GridTrackComponent],
    percentage_base: LayoutUnit,
    gap: LayoutUnit,
    output: &mut AxisTracks,
    inherited_auto_fit: bool,
) {
    for component in components {
        match component {
            GridTrackComponent::LineNames(names) => {
                output
                    .line_names
                    .last_mut()
                    .unwrap()
                    .extend(names.iter().cloned());
            }
            GridTrackComponent::Track(size) => {
                output
                    .tracks
                    .push(Track::new(*size, percentage_base, inherited_auto_fit));
                output.line_names.push(Vec::new());
            }
            GridTrackComponent::Repeat { repetition, tracks } => {
                let track_count = tracks
                    .iter()
                    .filter(|component| matches!(component, GridTrackComponent::Track(_)))
                    .count()
                    .max(1);
                let repetitions = match repetition {
                    GridRepetition::Count(count) => (*count as usize).max(1),
                    GridRepetition::AutoFill | GridRepetition::AutoFit => {
                        let group = component_fixed_minimum(
                            &GridTrackComponent::Repeat {
                                repetition: GridRepetition::Count(1),
                                tracks: tracks.clone(),
                            },
                            percentage_base,
                        );
                        if percentage_base.is_indefinite() || group <= LayoutUnit::zero() {
                            1
                        } else {
                            let group_with_internal_gaps =
                                group + gap * (track_count.saturating_sub(1) as i32);
                            let stride = group_with_internal_gaps + gap;
                            (((percentage_base + gap).to_f32() / stride.to_f32()).floor() as usize)
                                .max(1)
                        }
                    }
                };
                let auto_fit = inherited_auto_fit || matches!(repetition, GridRepetition::AutoFit);
                for _ in 0..repetitions {
                    append_components(tracks, percentage_base, gap, output, auto_fit);
                }
            }
        }
    }
}

pub(super) fn expand_tracks(
    list: &GridTrackList,
    percentage_base: LayoutUnit,
    gap: LayoutUnit,
    fallback: GridTrackSize,
) -> AxisTracks {
    let mut output = AxisTracks {
        tracks: Vec::new(),
        line_names: vec![Vec::new()],
    };
    match list {
        GridTrackList::Tracks(components) => {
            append_components(components, percentage_base, gap, &mut output, false)
        }
        GridTrackList::Subgrid(_) | GridTrackList::None => {}
    }
    if output.tracks.is_empty() {
        output
            .tracks
            .push(Track::new(fallback, percentage_base, false));
        output.line_names.push(Vec::new());
    }
    output
}

pub(super) fn repeated_auto_track(pattern: &[GridTrackSize], index: usize) -> GridTrackSize {
    pattern
        .get(index % pattern.len().max(1))
        .copied()
        .unwrap_or_else(GridTrackSize::auto)
}

pub(super) fn ensure_tracks(
    tracks: &mut AxisTracks,
    required: usize,
    auto_pattern: &[GridTrackSize],
    percentage_base: LayoutUnit,
) {
    while tracks.tracks.len() < required.max(1) {
        let index = tracks.tracks.len();
        tracks.tracks.push(Track::new(
            repeated_auto_track(auto_pattern, index),
            percentage_base,
            false,
        ));
        tracks.line_names.push(Vec::new());
    }
}

/// Collapse the `auto-fit` tracks that no in-flow item occupies (CSS Grid 2,
/// section 7.2.3.2).
pub(super) fn collapse_empty_auto_fit_tracks(
    tracks: &mut [Track],
    items: &[GridItem],
    columns: bool,
) {
    let mut occupied = vec![false; tracks.len()];
    for item in items {
        let (start, span) = if columns {
            (item.column_start, item.column_span)
        } else {
            (item.row_start, item.row_span)
        };
        let end = (start + span).min(tracks.len());
        occupied[start.min(end)..end].fill(true);
    }
    for (track, occupied) in tracks.iter_mut().zip(occupied) {
        if track.auto_fit && !occupied {
            track.collapse();
        }
    }
}
