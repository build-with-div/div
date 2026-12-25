//! Gutters, content distribution, self-alignment and grid area geometry.

use div_geometry::{LayoutUnit, Length};
use div_style::{
    ContentAlignment, ContentDistribution, ContentPosition, ItemAlignment, ItemPosition,
    OverflowAlignment,
};

use crate::length_resolver::resolve_length;

use super::template::Track;
use super::track_sizing::equal_extra_space_shares;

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

pub(super) fn tracks_used_size(tracks: &[Track], gap: LayoutUnit) -> LayoutUnit {
    tracks
        .iter()
        .map(|track| track.base)
        .fold(LayoutUnit::zero(), |sum, value| sum + value)
        + gap * (tracks.len().saturating_sub(1) as i32)
}

pub(super) fn content_alignment(
    alignment: ContentAlignment,
    available: LayoutUnit,
    tracks: &mut [Track],
    gap: LayoutUnit,
) -> (LayoutUnit, LayoutUnit) {
    let raw_free = available - tracks_used_size(tracks, gap);
    let free = raw_free.clamp_negative_to_zero();
    let stretch = alignment.position == ContentPosition::Normal
        || alignment.distribution == ContentDistribution::Stretch;
    if stretch && free > LayoutUnit::zero() {
        let stretchable: Vec<usize> = tracks
            .iter()
            .enumerate()
            .filter_map(|(index, track)| track.stretchable.then_some(index))
            .collect();
        if !stretchable.is_empty() {
            // Blink's StretchAutoTracks shares the free space with
            // DistributeExtraSpaceToSetsEqually: each track takes an equal
            // share of what is left, so the last takes the remainder.
            let mut extra = free;
            let mut increases = vec![LayoutUnit::zero(); tracks.len()];
            equal_extra_space_shares(&mut extra, &stretchable, |_| None, &mut increases);
            for (track, increase) in tracks.iter_mut().zip(increases) {
                track.base = track.base + increase;
            }
            return (LayoutUnit::zero(), LayoutUnit::zero());
        }
    }
    match alignment.distribution {
        ContentDistribution::SpaceBetween if tracks.len() > 1 => {
            (LayoutUnit::zero(), free / (tracks.len() as i32 - 1))
        }
        ContentDistribution::SpaceAround if !tracks.is_empty() => {
            let between = free / tracks.len() as i32;
            (between / 2, between)
        }
        ContentDistribution::SpaceEvenly if !tracks.is_empty() => {
            let between = free / (tracks.len() as i32 + 1);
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

pub(super) fn track_offsets(
    tracks: &[Track],
    gap: LayoutUnit,
    initial: LayoutUnit,
    extra_between: LayoutUnit,
) -> Vec<LayoutUnit> {
    let mut output = Vec::with_capacity(tracks.len() + 1);
    let mut cursor = initial;
    output.push(cursor);
    for (index, track) in tracks.iter().enumerate() {
        cursor = cursor + track.base;
        output.push(cursor);
        if index + 1 < tracks.len() {
            cursor = cursor + gap + extra_between;
        }
    }
    output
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
    // The default overflow alignment for Grid self-alignment is safe.  An
    // oversized item therefore falls back to start rather than being
    // centered equally outside both edges of its grid area.
    let free = if overflow != OverflowAlignment::Unsafe {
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

pub(super) fn axis_area(
    offsets: &[LayoutUnit],
    start: usize,
    span: usize,
    between: LayoutUnit,
) -> (LayoutUnit, LayoutUnit) {
    let start = start.min(offsets.len().saturating_sub(1));
    let end = (start + span).min(offsets.len().saturating_sub(1));
    let track_start = offsets[start]
        + if start == 0 {
            LayoutUnit::zero()
        } else {
            between
        };
    (track_start, offsets[end] - track_start)
}

pub(super) fn row_area(
    offsets: &[LayoutUnit],
    tracks: &[Track],
    start: usize,
    span: usize,
    between: LayoutUnit,
) -> (LayoutUnit, LayoutUnit) {
    let (track_start, area) = axis_area(offsets, start, span, between);
    let start = start.min(tracks.len());
    let end = (start + span).min(tracks.len());
    let trailing_clearance = end
        .checked_sub(1)
        .filter(|end| *end >= start)
        .map_or(LayoutUnit::zero(), |end| {
            tracks[end].fragmentation_clearance
        });
    (
        track_start,
        (area - trailing_clearance).clamp_negative_to_zero(),
    )
}
