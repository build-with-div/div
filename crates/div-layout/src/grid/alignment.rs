//! Gutters, content distribution, self-alignment and grid area geometry.

use div_geometry::{LayoutUnit, Length};
use div_style::{
    ContentAlignment, ContentDistribution, ContentPosition, ItemAlignment, ItemPosition,
    OverflowAlignment,
};

use crate::length_resolver::resolve_length;

use super::template::Track;
use super::track_sizing::distribute_space_to_growable_tracks;

pub(super) fn resolve_gap(value: &Option<Length>, percentage_base: LayoutUnit) -> LayoutUnit {
    value.as_ref().map_or(LayoutUnit::zero(), |length| {
        resolve_length(
            length,
            percentage_base,
            LayoutUnit::zero(),
            LayoutUnit::zero(),
        )
        .clamp_negative_to_zero()
    })
}

/// Tracks that are not collapsed.
pub(super) fn visible_track_count(tracks: &[Track]) -> i32 {
    tracks.iter().filter(|track| !track.collapsed).count() as i32
}

/// The gutters between `tracks`. A collapsed track has none of its own, so the
/// gutters on its two sides count once.
pub(super) fn gutters_size(tracks: &[Track], gap: LayoutUnit) -> LayoutUnit {
    gap * (visible_track_count(tracks) - 1).max(0)
}

pub(super) fn tracks_used_size(tracks: &[Track], gap: LayoutUnit) -> LayoutUnit {
    tracks
        .iter()
        .map(|track| track.base)
        .fold(gutters_size(tracks, gap), |sum, value| sum + value)
}

pub(super) fn align_tracks_in_container(
    alignment: ContentAlignment,
    available: LayoutUnit,
    tracks: &mut [Track],
    gap: LayoutUnit,
) -> (LayoutUnit, LayoutUnit) {
    let raw_free = available - tracks_used_size(tracks, gap);
    let free = raw_free.clamp_negative_to_zero();
    let stretch = match alignment.distribution {
        ContentDistribution::Stretch => true,
        ContentDistribution::Default => alignment.position == ContentPosition::Normal,
        _ => false,
    };
    if stretch && free > LayoutUnit::zero() {
        let stretchable: Vec<usize> = tracks
            .iter()
            .enumerate()
            .filter_map(|(index, track)| track.stretchable.then_some(index))
            .collect();
        if !stretchable.is_empty() {
            // Stretch auto tracks (CSS Grid 2 §12.8) by sharing free space
            // equally; the last track takes the remainder.
            let mut extra = free;
            let mut increases = vec![LayoutUnit::zero(); tracks.len()];
            distribute_space_to_growable_tracks(&mut extra, &stretchable, |_| None, &mut increases);
            for (track, increase) in tracks.iter_mut().zip(increases) {
                track.base = track.base + increase;
            }
            return (LayoutUnit::zero(), LayoutUnit::zero());
        }
    }
    let count = visible_track_count(tracks);
    match alignment.distribution {
        ContentDistribution::SpaceBetween if count > 1 => (LayoutUnit::zero(), free / (count - 1)),
        ContentDistribution::SpaceAround => {
            let between = free / count.max(1);
            (between / 2, between)
        }
        ContentDistribution::SpaceEvenly => {
            let between = free / (count + 1);
            (between, between)
        }
        _ => {
            let start = match alignment.position {
                ContentPosition::Center => raw_free / 2,
                ContentPosition::End | ContentPosition::FlexEnd | ContentPosition::Right => {
                    raw_free
                }
                _ => LayoutUnit::zero(),
            };
            (start, LayoutUnit::zero())
        }
    }
}

/// The start and end edge of every track in one axis.
pub(super) struct TrackPositions {
    edges: Vec<(LayoutUnit, LayoutUnit)>,
    collapsed: Vec<bool>,
    end: LayoutUnit,
    /// The end of the last track, or the start of the tracks if there is none.
    last_line: LayoutUnit,
    /// The tracks whose size isn't known yet. An area on one is indefinite.
    unknown: Vec<bool>,
}

impl TrackPositions {
    /// Lay out `tracks` from `initial`, with `between` after each one: the
    /// gutter and the space that content distribution adds to it. A collapsed
    /// track sits where the next track starts and adds nothing.
    pub(super) fn new(tracks: &[Track], initial: LayoutUnit, between: LayoutUnit) -> Self {
        let mut start = initial;
        let mut last_line = initial;
        let mut edges = Vec::with_capacity(tracks.len());
        for track in tracks {
            let end = start + track.base;
            // A clearance follows the area of an item that ends on the track.
            edges.push((start, end - track.fragmentation_clearance));
            last_line = end;
            if !track.collapsed {
                start = end + between;
            }
        }
        Self {
            edges,
            collapsed: tracks.iter().map(|track| track.collapsed).collect(),
            end: start,
            last_line,
            unknown: Vec::new(),
        }
    }

    /// The start of the first track and the size of all of them together.
    pub(super) fn extent(&self) -> Option<(LayoutUnit, LayoutUnit)> {
        let (start, _) = *self.edges.first()?;
        Some((start, self.last_line - start))
    }

    /// The positions before the tracks are sized, when only the definite ones
    /// have a size. `None` if there is no definite track.
    pub(super) fn before_sizing(tracks: &[Track], between: LayoutUnit) -> Option<Self> {
        tracks
            .iter()
            .any(|track| track.is_definite())
            .then(|| Self {
                unknown: tracks.iter().map(|track| !track.is_definite()).collect(),
                ..Self::new(tracks, LayoutUnit::zero(), between)
            })
    }

    /// Whether the size of the area of `span` tracks from `start` is known.
    pub(super) fn is_known(&self, start: usize, span: usize) -> bool {
        !self
            .unknown
            .iter()
            .skip(start)
            .take(span)
            .any(|unknown| *unknown)
    }

    /// Tracks between the given edges, in order. The tracks of a subgrid can
    /// have gutters of different sizes.
    pub(super) fn from_edges(edges: Vec<(LayoutUnit, LayoutUnit)>, collapsed: Vec<bool>) -> Self {
        let end = edges.last().map_or(LayoutUnit::zero(), |edge| edge.1);
        Self {
            edges,
            collapsed,
            end,
            last_line: end,
            unknown: Vec::new(),
        }
    }

    /// The edges of `span` tracks from `start`, from the start of their area.
    /// `reversed` counts from its end.
    pub(super) fn edges_from(
        &self,
        start: usize,
        span: usize,
        reversed: bool,
    ) -> Vec<(LayoutUnit, LayoutUnit)> {
        let (offset, size) = self.area(start, span);
        let edges = self.edges.iter().skip(start).take(span);
        if reversed {
            let end = offset + size;
            edges
                .rev()
                .map(|edge| (end - edge.1, end - edge.0))
                .collect()
        } else {
            edges
                .map(|edge| (edge.0 - offset, edge.1 - offset))
                .collect()
        }
    }

    /// Where an area that starts at `line` begins: after the gutter, except at
    /// the end of the grid, which has none.
    pub(super) fn area_start(&self, line: usize) -> LayoutUnit {
        self.edges
            .get(line)
            .map_or(self.last_line, |(start, _)| *start)
    }

    /// Where an area that ends at `line` stops: before the gutter.
    pub(super) fn area_end(&self, line: usize) -> LayoutUnit {
        (0..line)
            .rev()
            .find(|index| !self.collapsed[*index])
            .map(|index| self.edges[index].1)
            .or(self.edges.first().map(|(start, _)| *start))
            .unwrap_or(self.last_line)
    }

    /// The offset and the size of the area of `span` tracks from `start`. It
    /// ends on its last track that is not collapsed.
    pub(super) fn area(&self, start: usize, span: usize) -> (LayoutUnit, LayoutUnit) {
        let end = (start + span).min(self.edges.len());
        let Some(&(offset, _)) = self.edges.get(start) else {
            return (self.end, LayoutUnit::zero());
        };
        let area_end = (start..end)
            .rev()
            .find(|index| !self.collapsed[*index])
            .map_or(offset, |index| self.edges[index].1);
        let size = if self.is_known(start, span) {
            (area_end - offset).clamp_negative_to_zero()
        } else {
            div_geometry::INDEFINITE_SIZE
        };
        (offset, size)
    }
}

pub(super) fn resolved_self_alignment(
    item: ItemAlignment,
    parent: ItemAlignment,
    replaced: bool,
) -> ItemPosition {
    let mut position = if item.position == ItemPosition::Auto {
        parent.position
    } else {
        item.position
    };
    if position == ItemPosition::Normal {
        position = if replaced {
            ItemPosition::Start
        } else {
            ItemPosition::Stretch
        };
    }
    position
}

pub(super) fn item_alignment_offset(
    position: ItemPosition,
    free: LayoutUnit,
    overflow: OverflowAlignment,
) -> LayoutUnit {
    let free = if overflow == OverflowAlignment::Safe {
        free.clamp_negative_to_zero()
    } else {
        free
    };
    match position {
        ItemPosition::Center => free / 2,
        ItemPosition::End
        | ItemPosition::SelfEnd
        | ItemPosition::FlexEnd
        | ItemPosition::Right
        | ItemPosition::LastBaseline => free,
        _ => LayoutUnit::zero(),
    }
}
