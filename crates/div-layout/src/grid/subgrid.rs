//! Subgrids: a grid item whose tracks in one or both axes are its parent
//! grid's (CSS Grid 2, section 9).
//!
//! A parent grid hands a subgrid a [`SubgridSpace`]. While the parent sizes
//! its tracks, the subgrid answers with the contributions of its items, in the
//! parent's tracks. When the tracks have their sizes, it is laid out in them.

use std::cell::RefCell;
use std::sync::{Arc, Mutex};

use div_dom::NodeId;
use div_geometry::{LayoutUnit, WritingDirectionMode};
use div_style::{ComputedStyle, GridTrackList};

use crate::layout_context::LayoutDocument;

use super::alignment::TrackPositions;
use super::baseline::TrackBaselines;
use super::contribution::Contribution;
use super::lines::AxisLines;
use super::template::{AxisTracks, Track};

/// What a subgrid takes from its parent grid, in its own axes.
#[derive(Debug, Clone, Default)]
pub struct SubgridSpace {
    pub(super) columns: Option<InheritedAxis>,
    pub(super) rows: Option<InheritedAxis>,
    /// Set while the parent sizes the tracks that are the subgrid's rows. The
    /// subgrid then answers with the contributions of its items.
    pub(super) report: Option<Report>,
}

/// Where a subgrid leaves the contributions of its items.
pub(super) type Report = Arc<Mutex<Vec<Contribution>>>;

/// The tracks of the parent that a subgrid spans in one of its own axes.
#[derive(Debug, Clone)]
pub(super) struct InheritedAxis {
    lines: AxisLines,
    /// The first line the subgrid spans, counted from the parent's explicit
    /// grid, and the first track in the parent's list.
    first_line: i64,
    first_track: usize,
    span: usize,
    /// The axis runs against the parent's.
    reversed: bool,
    /// The parent's gutter.
    gap: LayoutUnit,
    collapsed: Vec<bool>,
    /// The edges of the tracks from the start of the subgrid's grid area, once
    /// they are sized.
    edges: Option<Vec<(LayoutUnit, LayoutUnit)>>,
    baselines: TrackBaselines,
}

/// The margins, borders and padding, and the gutter, with which a subgrid
/// differs from its parent's tracks.
#[derive(Debug, Clone, Copy)]
pub(super) struct SubgridEdges {
    pub(super) start: LayoutUnit,
    pub(super) end: LayoutUnit,
    /// `None` for `normal`, which keeps the parent's gutter.
    pub(super) gap: Option<LayoutUnit>,
}

impl InheritedAxis {
    /// The tracks `first_track..first_track + span` of `axis`.
    pub(super) fn new(
        axis: &AxisTracks,
        first_track: usize,
        span: usize,
        reversed: bool,
        gap: LayoutUnit,
        sized: Option<(&TrackPositions, &TrackBaselines)>,
    ) -> Self {
        let mut collapsed: Vec<bool> = axis.tracks[first_track..first_track + span]
            .iter()
            .map(|track| track.collapsed)
            .collect();
        if reversed {
            collapsed.reverse();
        }
        Self {
            lines: axis.lines.clone(),
            first_line: first_track as i64 - axis.before as i64,
            first_track,
            span,
            reversed,
            gap,
            collapsed,
            edges: sized.map(|(positions, _)| positions.edges_from(first_track, span, reversed)),
            baselines: sized
                .map(|(_, baselines)| baselines.clone())
                .unwrap_or_default(),
        }
    }

    /// The subgrid's own axis. Its tracks have no size yet; those that the
    /// parent hasn't sized either follow their items for now.
    pub(super) fn axis(&self, style: &ComputedStyle, columns: bool) -> AxisTracks {
        let list = if columns {
            &style.grid_template_columns
        } else {
            &style.grid_template_rows
        };
        let names = line_names(list, self.span + 1);
        AxisTracks {
            tracks: self
                .collapsed
                .iter()
                .map(|collapsed| Track::inherited(self.is_sized(), *collapsed))
                .collect(),
            lines: self.lines.subgrid(
                self.first_line,
                self.span,
                self.reversed,
                names,
                &style.grid_template_areas,
                columns,
            ),
            template: self.span,
            before: 0,
        }
    }

    pub(super) fn is_sized(&self) -> bool {
        self.edges.is_some()
    }

    /// The gutter of the subgrid.
    pub(super) fn gap(&self, own: Option<LayoutUnit>) -> LayoutUnit {
        own.unwrap_or(self.gap)
    }

    /// The space that the subgrid takes from a track before and after it, in
    /// a parent with gutters of `gap`.
    fn insets(&self, index: usize, edges: SubgridEdges) -> (LayoutUnit, LayoutUnit) {
        let gutter = edges
            .gap
            .map_or(LayoutUnit::zero(), |gap| (gap - self.gap) / 2);
        (
            if index == 0 { edges.start } else { gutter },
            if index + 1 == self.span {
                edges.end
            } else {
                gutter
            },
        )
    }

    /// Size the subgrid's `tracks` and place them in its content box.
    pub(super) fn positions(&self, tracks: &mut [Track], edges: SubgridEdges) -> TrackPositions {
        let parent = self.edges.as_deref().unwrap_or_default();
        let mut own = parent.to_vec();
        let count = own.len();
        for index in 1..count {
            let gutter = parent[index].0 - parent[index - 1].1;
            if let Some(gap) = edges.gap {
                let difference = (gap - gutter) / 2;
                own[index - 1].1 = own[index - 1].1 - difference;
                own[index].0 = own[index - 1].1 + gap;
            }
        }
        if let Some(first) = own.first_mut() {
            first.0 = first.0 + edges.start;
        }
        if let Some(last) = own.last_mut() {
            last.1 = last.1 - edges.end;
        }
        for (track, edge) in tracks.iter_mut().zip(&mut own) {
            edge.1 = edge.1.max_of(edge.0);
            *edge = (edge.0 - edges.start, edge.1 - edges.start);
            track.base = edge.1 - edge.0;
        }
        TrackPositions::from_edges(own, self.collapsed.clone())
    }

    /// The baseline groups of the parent's tracks, from the subgrid's own.
    pub(super) fn baselines(&self, edges: SubgridEdges) -> TrackBaselines {
        self.baselines
            .subgrid(self.first_track, self.span, self.reversed, |index| {
                self.insets(index, edges)
            })
    }

    /// Turn contributions to the subgrid's tracks into ones to the parent's.
    /// The edges of the subgrid count as an extra margin of the items beside
    /// them, and its edge tracks hold them without items too.
    pub(super) fn to_parent(
        &self,
        mut contributions: Vec<Contribution>,
        edges: SubgridEdges,
    ) -> Vec<Contribution> {
        for item in &mut contributions {
            let before = self.insets(item.start, edges).0;
            let after = self.insets(item.end - 1, edges).1;
            if let Some(position) = &mut item.baseline {
                position.extend(before, after);
            }
            item.add(before + after);
        }
        if self.span == 1 {
            contributions.push(Contribution::edge(0, edges.start + edges.end));
        } else {
            contributions.push(Contribution::edge(0, edges.start));
            contributions.push(Contribution::edge(self.span - 1, edges.end));
        }
        for item in &mut contributions {
            if self.reversed {
                (item.start, item.end) = (self.span - item.end, self.span - item.start);
                if let Some(position) = &mut item.baseline {
                    position.reverse();
                }
            }
            item.start += self.first_track;
            item.end += self.first_track;
        }
        contributions
    }
}

/// Whether `node`, an item of a grid container, takes its columns and its rows
/// from it. An absolutely positioned box and one with layout containment do
/// not (CSS Grid 2, section 9).
pub(super) fn subgridded_axes(doc: &dyn LayoutDocument, node: NodeId) -> (bool, bool) {
    let style = &doc.node(node).style;
    if !style.display.is_grid()
        || style.position.is_absolutely_positioned()
        || style.has_layout_containment()
    {
        return (false, false);
    }
    let subgrid = |list: &GridTrackList| {
        matches!(
            list,
            GridTrackList::Subgrid(_) | GridTrackList::RepeatedSubgrid { .. }
        )
    };
    (
        subgrid(&style.grid_template_columns),
        subgrid(&style.grid_template_rows),
    )
}

/// The names a subgrid gives to its `lines` lines. `repeat(auto-fill)` repeats
/// as often as that leaves room for.
fn line_names(list: &GridTrackList, lines: usize) -> Vec<Vec<String>> {
    let mut names = match list {
        GridTrackList::Subgrid(names) => names.clone(),
        GridTrackList::RepeatedSubgrid {
            before,
            repeated,
            after,
        } => {
            let room = lines.saturating_sub(before.len() + after.len());
            let mut names = before.clone();
            for _ in 0..room / repeated.len().max(1) {
                names.extend(repeated.iter().cloned());
            }
            names.extend(after.iter().cloned());
            names
        }
        _ => Vec::new(),
    };
    names.truncate(lines);
    names
}

/// How many tracks a subgrid spans where its placement does not say: one for
/// each pair of lines that its line names name.
pub(super) fn automatic_span(list: &GridTrackList) -> Option<usize> {
    let lines = match list {
        GridTrackList::Subgrid(names) => names.len(),
        GridTrackList::RepeatedSubgrid { before, after, .. } => before.len() + after.len(),
        _ => return None,
    };
    Some(lines.saturating_sub(1).max(1))
}

/// Whether the inline or the block axis of a box runs toward larger
/// coordinates.
pub(super) fn runs_forward(direction: WritingDirectionMode, inline: bool) -> bool {
    if inline {
        if direction.is_horizontal() {
            !direction.is_rtl()
        } else {
            direction.is_rtl() == direction.is_flipped_lines()
        }
    } else {
        direction.is_horizontal() || !direction.is_flipped_blocks()
    }
}

thread_local! {
    /// The subgrids being measured. Intrinsic sizing has no constraint space
    /// that could carry what a subgrid takes from its parent.
    static MEASURED: RefCell<Vec<(NodeId, Arc<SubgridSpace>)>> = const { RefCell::new(Vec::new()) };
}

/// Run `measure` while the intrinsic sizes of `node` see `space`.
pub(super) fn with_subgrid<T>(
    node: NodeId,
    space: Option<&Arc<SubgridSpace>>,
    measure: impl FnOnce() -> T,
) -> T {
    struct Scope(bool);
    impl Drop for Scope {
        fn drop(&mut self) {
            if self.0 {
                MEASURED.with_borrow_mut(Vec::pop);
            }
        }
    }
    let _scope = Scope(space.is_some());
    if let Some(space) = space {
        MEASURED.with_borrow_mut(|measured| measured.push((node, space.clone())));
    }
    measure()
}

/// What `node` takes from its parent grid while its intrinsic sizes are
/// measured.
pub(super) fn measured_subgrid(node: NodeId) -> Option<Arc<SubgridSpace>> {
    MEASURED.with_borrow(|measured| {
        measured
            .iter()
            .rev()
            .find(|(candidate, _)| *candidate == node)
            .map(|(_, space)| space.clone())
    })
}
