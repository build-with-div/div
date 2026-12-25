//! What one item asks of the tracks it spans (CSS Grid 2, section 6.6, and the
//! contributions of section 12.5).

use div_geometry::LayoutUnit;

use super::alignment::gutters_size;
use super::baseline::BaselinePosition;
use super::template::Track;
use super::track_sizing::{max_sizing, MaxSizing};

/// An item's minimum contribution.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Minimum {
    /// Its preferred size is definite: the min-content contribution.
    Content,
    /// The outer size at a definite minimum size.
    Definite(LayoutUnit),
    /// The outer size at the automatic minimum size, which depends on the
    /// tracks: content-based, or zero.
    Automatic { scroll_container: bool },
    /// The same for a replaced box.
    AutomaticReplaced,
}

/// The outer sizes with which an item, or an edge of a subgrid, sizes the
/// tracks `start..end`.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Contribution {
    pub(super) start: usize,
    pub(super) end: usize,
    /// The outer size around no content at all.
    pub(super) floor: LayoutUnit,
    pub(super) minimum: Minimum,
    /// The min-content contribution to base sizes. A compressible replaced
    /// box has none of its content in it.
    pub(super) base_content: LayoutUnit,
    /// The min-content contribution to growth limits.
    pub(super) min_content: LayoutUnit,
    pub(super) max_content: LayoutUnit,
    /// The item's place in a baseline-sharing group of this axis.
    pub(super) baseline: Option<BaselinePosition>,
    /// The item is in a subgrid.
    pub(super) nested: bool,
}

impl Contribution {
    /// The edges of a subgrid, which its tracks hold even where it has no
    /// items.
    pub(super) fn edge(track: usize, size: LayoutUnit) -> Self {
        Self {
            start: track,
            end: track + 1,
            floor: size,
            minimum: Minimum::Content,
            base_content: size,
            min_content: size,
            max_content: size,
            baseline: None,
            nested: true,
        }
    }

    /// Add space outside the item: the edges and gutters of the subgrids
    /// around it, or what aligns its baseline.
    pub(super) fn add(&mut self, extra: LayoutUnit) {
        for size in [
            &mut self.floor,
            &mut self.base_content,
            &mut self.min_content,
            &mut self.max_content,
        ] {
            *size = *size + extra;
        }
        if let Minimum::Definite(size) = &mut self.minimum {
            *size = *size + extra;
        }
    }

    pub(super) fn has_definite_minimum(&self) -> bool {
        matches!(self.minimum, Minimum::Definite(_))
    }

    pub(super) fn span(&self) -> usize {
        self.end - self.start
    }

    pub(super) fn tracks<'a>(&self, tracks: &'a [Track]) -> &'a [Track] {
        &tracks[self.start..self.end]
    }

    pub(super) fn spans_flexible(&self, tracks: &[Track]) -> bool {
        self.tracks(tracks).iter().any(|track| track.flexible > 0.0)
    }

    /// The size of the spanned tracks at their maximums, if all are fixed.
    /// `fit_content` counts the argument of `fit-content()` as one.
    fn maximum_area(
        &self,
        tracks: &[Track],
        gap: LayoutUnit,
        percentage_base: LayoutUnit,
        fit_content: bool,
    ) -> Option<LayoutUnit> {
        let spanned = self.tracks(tracks);
        spanned.iter().try_fold(gutters_size(spanned, gap), |sum, track| {
            match max_sizing(*track, percentage_base) {
                MaxSizing::Fixed(size) => Some(sum + size),
                MaxSizing::FitContent(size) if fit_content => Some(sum + size?),
                _ => None,
            }
        })
    }

    /// The minimum contribution (section 6.6). The automatic minimum size is
    /// zero for a scroll container, and for an item that spans several tracks
    /// of which one is flexible; else it is the content size, but not more
    /// than fits into tracks that all have a fixed maximum.
    pub(super) fn minimum(
        &self,
        tracks: &[Track],
        gap: LayoutUnit,
        percentage_base: LayoutUnit,
    ) -> LayoutUnit {
        let spans_flexible = self.span() > 1 && self.spans_flexible(tracks);
        match self.minimum {
            Minimum::Content => self.base_content,
            Minimum::Definite(size) => size,
            Minimum::Automatic { scroll_container } if scroll_container || spans_flexible => {
                self.floor
            }
            Minimum::AutomaticReplaced if spans_flexible => self.floor,
            Minimum::AutomaticReplaced => self.base_content,
            Minimum::Automatic { .. } => self
                .maximum_area(tracks, gap, percentage_base, false)
                .map_or(self.base_content, |area| {
                    self.base_content.min_of(area).max_of(self.floor)
                }),
        }
    }

    /// `size`, a content contribution, limited by the maximums of the tracks
    /// if those are fixed, and floored by the minimum contribution.
    pub(super) fn limited(
        &self,
        size: LayoutUnit,
        tracks: &[Track],
        gap: LayoutUnit,
        percentage_base: LayoutUnit,
    ) -> LayoutUnit {
        self.maximum_area(tracks, gap, percentage_base, true)
            .map_or(size, |area| {
                size.min_of(area)
                    .max_of(self.minimum(tracks, gap, percentage_base))
            })
    }
}
