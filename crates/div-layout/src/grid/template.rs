//! Track lists: the tracks and line names that a template and the
//! implicit track patterns expand to.

use div_geometry::{LayoutUnit, Length, LengthType, INDEFINITE_SIZE};
use div_style::{
    GridRepetition, GridTemplateAreas, GridTrackBreadth, GridTrackComponent, GridTrackList,
    GridTrackSize,
};

use crate::length_resolver::resolve_length;

use super::lines::{area_track_count, AxisLines};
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

    /// A track of the parent grid, in a subgrid.
    pub(super) fn inherited(sized: bool, collapsed: bool) -> Self {
        let sizing = if sized || collapsed {
            GridTrackSize::Breadth(GridTrackBreadth::Length(Length::zero()))
        } else {
            GridTrackSize::auto()
        };
        Self {
            collapsed,
            ..Self::new(sizing, LayoutUnit::zero(), false)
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

    /// Whether the minimum track sizing function is `auto`, as it is for a
    /// flexible track and for `fit-content()`.
    pub(super) fn has_auto_minimum(self) -> bool {
        matches!(
            self.sizing,
            GridTrackSize::Breadth(
                GridTrackBreadth::Auto
                    | GridTrackBreadth::Flex(_)
                    | GridTrackBreadth::FitContent(_)
            ) | GridTrackSize::MinMax {
                min: GridTrackBreadth::Auto,
                ..
            }
        )
    }

    /// Whether the minimum track sizing function is `max-content`.
    pub(super) fn has_max_content_minimum(self) -> bool {
        matches!(
            self.sizing,
            GridTrackSize::Breadth(GridTrackBreadth::MaxContent)
                | GridTrackSize::MinMax {
                    min: GridTrackBreadth::MaxContent,
                    ..
                }
        )
    }

    /// Whether the track has a size that no item changes.
    pub(super) fn is_definite(self) -> bool {
        let intrinsic_maximum = matches!(
            self.sizing,
            GridTrackSize::MinMax {
                max: GridTrackBreadth::MinContent
                    | GridTrackBreadth::MaxContent
                    | GridTrackBreadth::FitContent(_),
                ..
            }
        );
        self.flexible == 0.0 && !self.stretchable && !self.intrinsic_minimum && !intrinsic_maximum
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
}

/// The tracks of one axis with the lines between them.
#[derive(Clone)]
pub(super) struct AxisTracks {
    pub(super) tracks: Vec<Track>,
    pub(super) lines: AxisLines,
    /// The number of tracks from the template, without those that areas add.
    pub(super) template: usize,
    /// The number of implicit tracks before the explicit grid.
    pub(super) before: usize,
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

/// The content-box sizes of a grid container in one axis that settle how often
/// `auto-fill` and `auto-fit` repeat their tracks.
#[derive(Clone, Copy)]
pub(super) struct RepeatSpace {
    /// The used size, or an indefinite size when it depends on the tracks.
    pub(super) available: LayoutUnit,
    /// The minimum size, if it is definite.
    pub(super) minimum: Option<LayoutUnit>,
    /// The maximum size, if it is definite.
    pub(super) maximum: Option<LayoutUnit>,
}

/// The size of a track for counting automatic repetitions: its definite
/// maximum, floored by a definite minimum, else its definite minimum. A
/// percentage that can't be resolved counts as zero, and a track without a
/// length has no such size.
fn repetition_track_size(sizing: GridTrackSize, percentage_base: LayoutUnit) -> Option<LayoutUnit> {
    let definite = |breadth| match breadth {
        GridTrackBreadth::Length(length) => {
            Some(fixed_track_length(length, percentage_base).unwrap_or(LayoutUnit::zero()))
        }
        _ => None,
    };
    match sizing {
        GridTrackSize::Breadth(breadth) => definite(breadth),
        GridTrackSize::MinMax { min, max } => match (definite(min), definite(max)) {
            (Some(min), Some(max)) => Some(max.max_of(min)),
            (min, max) => max.or(min),
        },
    }
}

/// The number of `auto-fill` or `auto-fit` repetitions (CSS Grid 2, section
/// 7.2.3.2): the most that fit in a definite size or maximum size, else the
/// fewest that fill a definite minimum size, else one.
fn automatic_repetitions(
    components: &[GridTrackComponent],
    gap: LayoutUnit,
    space: RepeatSpace,
) -> usize {
    let (limit, fill) = if !space.available.is_indefinite() {
        (space.available, false)
    } else if let Some(maximum) = space.maximum {
        (
            maximum.max_of(space.minimum.unwrap_or(LayoutUnit::zero())),
            false,
        )
    } else if let Some(minimum) = space.minimum {
        (minimum, true)
    } else {
        return 1;
    };
    let percentage_base = if space.available.is_indefinite() {
        space.minimum.unwrap_or(INDEFINITE_SIZE)
    } else {
        space.available
    };
    // The size of the tracks with a gutter after each one.
    let extent = |tracks: &[GridTrackComponent], floor: LayoutUnit| {
        tracks
            .iter()
            .filter_map(|component| match component {
                GridTrackComponent::Track(sizing) => Some(*sizing),
                _ => None,
            })
            .try_fold(LayoutUnit::zero(), |sum, sizing| {
                repetition_track_size(sizing, percentage_base)
                    .map(|size| sum + size.max_of(floor) + gap)
            })
    };
    let mut free = limit + gap;
    let mut repeated = None;
    for component in components {
        match component {
            GridTrackComponent::LineNames(_) => {}
            GridTrackComponent::Track(_) => {
                free = free
                    - extent(std::slice::from_ref(component), LayoutUnit::zero()).unwrap_or(gap);
            }
            GridTrackComponent::Repeat {
                repetition: GridRepetition::Count(count),
                tracks,
            } => {
                let size = extent(tracks, LayoutUnit::zero()).unwrap_or(LayoutUnit::zero());
                free = free - size * (*count).min(i32::MAX as u32) as i32;
            }
            // A floor of 1px keeps the number of repetitions finite.
            GridTrackComponent::Repeat { tracks, .. } => {
                repeated = extent(tracks, LayoutUnit::from_i32(1));
            }
        }
    }
    let Some(stride) = repeated.filter(|stride| *stride > LayoutUnit::zero()) else {
        return 1;
    };
    let (free, stride) = (free.raw().max(0) as usize, stride.raw() as usize);
    let repetitions = if fill {
        free.div_ceil(stride)
    } else {
        free / stride
    };
    repetitions.max(1)
}

fn append_components(
    components: &[GridTrackComponent],
    percentage_base: LayoutUnit,
    automatic_repetitions: usize,
    output: &mut ExpandedTemplate,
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
                let repetitions = match repetition {
                    GridRepetition::Count(count) => (*count as usize).max(1),
                    GridRepetition::AutoFill | GridRepetition::AutoFit => automatic_repetitions,
                };
                let auto_fit = inherited_auto_fit || matches!(repetition, GridRepetition::AutoFit);
                for _ in 0..repetitions {
                    append_components(
                        tracks,
                        percentage_base,
                        automatic_repetitions,
                        output,
                        auto_fit,
                    );
                }
            }
        }
    }
}

struct ExpandedTemplate {
    tracks: Vec<Track>,
    /// One list for each line.
    line_names: Vec<Vec<String>>,
}

/// The explicit grid of one axis: the tracks of its template, and those that
/// `areas` adds, which `automatic` sizes (CSS Grid 2, section 7.1).
pub(super) fn expand_tracks(
    list: &GridTrackList,
    areas: &GridTemplateAreas,
    automatic: &[GridTrackSize],
    columns: bool,
    percentage_base: LayoutUnit,
    gap: LayoutUnit,
    space: RepeatSpace,
) -> AxisTracks {
    let mut template = ExpandedTemplate {
        tracks: Vec::new(),
        line_names: vec![Vec::new()],
    };
    if let GridTrackList::Tracks(components) = list {
        append_components(
            components,
            percentage_base,
            automatic_repetitions(components, gap, space),
            &mut template,
            false,
        );
    }
    let ExpandedTemplate {
        mut tracks,
        line_names,
    } = template;
    let template = tracks.len();
    let implicit = area_track_count(areas, columns).saturating_sub(template);
    append_automatic_tracks(&mut tracks, implicit, 0, automatic, percentage_base);
    let explicit = tracks.len();
    AxisTracks {
        tracks,
        lines: AxisLines::new(line_names, explicit, areas, columns),
        template,
        before: 0,
    }
}

/// Add `count` tracks that `automatic` sizes, from its size number `first`.
fn append_automatic_tracks(
    tracks: &mut Vec<Track>,
    count: usize,
    first: usize,
    automatic: &[GridTrackSize],
    percentage_base: LayoutUnit,
) {
    tracks.extend((0..count).map(|index| {
        Track::new(
            repeated_auto_track(automatic, first + index),
            percentage_base,
            false,
        )
    }));
}

pub(super) fn repeated_auto_track(pattern: &[GridTrackSize], index: usize) -> GridTrackSize {
    pattern
        .get(index % pattern.len().max(1))
        .copied()
        .unwrap_or_else(GridTrackSize::auto)
}

/// Add the implicit tracks: `before` of them before the explicit grid, and as
/// many after it as `total` tracks need. The pattern of automatic sizes runs
/// outward from the explicit grid on both sides (CSS Grid 2, section 7.6).
pub(super) fn add_implicit_tracks(
    axis: &mut AxisTracks,
    before: usize,
    total: usize,
    automatic: &[GridTrackSize],
    percentage_base: LayoutUnit,
) {
    let count = automatic.len().max(1);
    let mut tracks = Vec::with_capacity(total);
    let first = (count - before % count) % count;
    append_automatic_tracks(&mut tracks, before, first, automatic, percentage_base);
    let after = total.saturating_sub(before + axis.tracks.len());
    let first = axis.tracks.len() - axis.template;
    tracks.append(&mut axis.tracks);
    append_automatic_tracks(&mut tracks, after, first, automatic, percentage_base);
    axis.tracks = tracks;
    axis.before = before;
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
