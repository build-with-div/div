//! One grid container with its tracks and placed items, and how the items size
//! the tracks (CSS Grid 2, sections 8, 9 and 12).

use std::collections::HashMap;
use std::sync::Arc;

use div_dom::NodeId;
use div_geometry::{LayoutUnit, LengthType, WritingDirectionMode, INDEFINITE_SIZE};
use div_style::{ComputedStyle, ItemPosition, Overflow};

use crate::block::{resolve_border, resolve_margins, resolve_padding};
use crate::constraint_space::ConstraintSpace;
use crate::intrinsic_sizing::{compute_child_intrinsic_contribution_with_layout, IntrinsicSizes};
use crate::layout_context::LayoutDocument;

use super::alignment::{visible_track_count, TrackPositions};
use super::baseline::{
    item_baselines, BaselineKind, BaselinePosition, ItemBaseline, ItemBaselines, TrackBaselines,
};
use super::container::{is_replaced_box, style_axis_size};
use super::contribution::{Contribution, Minimum};
use super::fragmentation::fragmented_inline_content_extent;
use super::item_layout::layout_grid_child;
use super::place_items;
use super::placement::{collect_grid_children, item_placements, GridItem};
use super::ratio::{contribution_stretches, OwnArea};
use super::self_alignment::item_alignment;
use super::sizing::{size_tracks, Axis, SizingConstraint};
use super::subgrid::{
    runs_forward, subgridded_axes, with_subgrid, InheritedAxis, Report, SubgridEdges, SubgridSpace,
};
use super::template::{
    add_implicit_tracks, collapse_empty_auto_fit_tracks, expand_tracks, AxisTracks, RepeatSpace,
};
use super::text_run::{text_run_sizes, TextRuns};
use super::track_sizing::{cyclic_ratio_contribution, grid_item_min_contribution};
use super::vertical_sizes::vertical_inline_sizes;

#[path = "fixed_tracks.rs"]
mod fixed_tracks;

/// The space of a grid container in one axis, before its tracks have sizes.
#[derive(Clone, Copy)]
pub(super) struct AxisSpace {
    pub(super) repeat: RepeatSpace,
    pub(super) axis: Axis,
}

/// The two axes of a grid whose tracks have sizes.
#[derive(Clone, Copy)]
pub(super) struct SizedAxis<'a> {
    pub(super) positions: &'a TrackPositions,
    pub(super) baselines: &'a TrackBaselines,
}

/// A grid container with its placed items.
pub(super) struct Grid<'a> {
    doc: &'a dyn LayoutDocument,
    style: &'a ComputedStyle,
    direction: WritingDirectionMode,
    pub(super) columns: AxisTracks,
    pub(super) rows: AxisTracks,
    pub(super) column_axis: Axis,
    pub(super) row_axis: Axis,
    pub(super) items: Vec<GridItem>,
    /// The boxes in the container, positioned and anonymous ones included.
    pub(super) children: Vec<NodeId>,
    /// What the anonymous ones hold.
    pub(super) text: TextRuns,
}

/// The layouts that size the tracks of one grid.
pub(super) struct Measure<'a> {
    /// The space of the grid container. Without one its intrinsic sizes are
    /// measured, which come from the intrinsic sizes of the items.
    space: Option<&'a ConstraintSpace>,
    /// The size percentages of rows resolve against, if the grid has one.
    definite_block: bool,
    blocks: HashMap<NodeId, MeasuredBlock>,
    intrinsic: HashMap<NodeId, IntrinsicSizes>,
}

/// An item's outer size in an axis that follows its block axis.
#[derive(Clone, Copy)]
struct MeasuredBlock {
    /// The area it was laid out in, in the other axis.
    area: LayoutUnit,
    size: LayoutUnit,
    /// The size with its lines moved to whole fragmentainers.
    fragmented: LayoutUnit,
    baselines: ItemBaselines,
}

impl<'a> Measure<'a> {
    pub(super) fn new(space: Option<&'a ConstraintSpace>) -> Self {
        Self {
            space,
            definite_block: false,
            blocks: HashMap::new(),
            intrinsic: HashMap::new(),
        }
    }

    /// The rows' percentages have a definite basis from now on.
    pub(super) fn set_definite_block(&mut self, definite: bool) {
        self.definite_block = definite;
    }

    /// The intrinsic sizes of an item, which is anonymous if it has `text`.
    fn intrinsic(
        &mut self,
        doc: &dyn LayoutDocument,
        node: NodeId,
        text: &[NodeId],
    ) -> IntrinsicSizes {
        *self.intrinsic.entry(node).or_insert_with(|| {
            if text.is_empty() {
                return compute_child_intrinsic_contribution_with_layout(doc, node);
            }
            let sizes = text_run_sizes(doc, node, text);
            IntrinsicSizes {
                min_content_inline_size: sizes.min,
                max_content_inline_size: sizes.max,
                ..IntrinsicSizes::zero()
            }
        })
    }
}

/// Whether `overflow` makes the automatic minimum size of a replaced box zero.
/// Its computed value counts, although such a box is no scroll container;
/// form controls are the exception (see the caller).
fn clips_by_computed_value(style: &ComputedStyle) -> bool {
    let (x, y) = crate::scroll_area::overflow_pair(style);
    [x, y]
        .iter()
        .any(|value| matches!(value, Overflow::Hidden | Overflow::Auto | Overflow::Scroll))
}

impl<'a> Grid<'a> {
    /// Expand the template and place the items.
    pub(super) fn new(
        doc: &'a dyn LayoutDocument,
        node_id: NodeId,
        style: &'a ComputedStyle,
        columns: AxisSpace,
        rows: AxisSpace,
        inherited: Option<&SubgridSpace>,
    ) -> Self {
        let direction = style.direction.writing_direction(style.writing_mode);
        let axis = |inherited: Option<&InheritedAxis>, space: AxisSpace, is_columns: bool| {
            if let Some(inherited) = inherited {
                return inherited.axis(style, is_columns);
            }
            let (template, automatic) = if is_columns {
                (&style.grid_template_columns, &style.grid_auto_columns)
            } else {
                (&style.grid_template_rows, &style.grid_auto_rows)
            };
            expand_tracks(
                template,
                &style.grid_template_areas,
                automatic,
                is_columns,
                space.axis.percentage_base,
                space.axis.gap,
                space.repeat,
            )
        };
        let mut column_tracks = axis(
            inherited.and_then(|space| space.columns.as_ref()),
            columns,
            true,
        );
        let mut row_tracks = axis(inherited.and_then(|space| space.rows.as_ref()), rows, false);
        let mut children = Vec::new();
        collect_grid_children(doc, node_id, &mut children);
        let (children, text) = TextRuns::group(doc, &children);
        let (placements, before_columns, before_rows) =
            item_placements(doc, &children, &column_tracks.lines, &row_tracks.lines);
        let mut items = place_items(
            doc,
            style,
            before_columns + column_tracks.tracks.len(),
            before_rows + row_tracks.tracks.len(),
            &placements,
        );
        // A subgrid has no implicit tracks, so what doesn't fit is in its last
        // ones.
        for item in &mut items {
            if column_tracks.lines.is_bounded() {
                let count = column_tracks.tracks.len();
                item.column_start = item.column_start.min(count - item.column_span.min(count));
            }
            if row_tracks.lines.is_bounded() {
                let count = row_tracks.tracks.len();
                item.row_start = item.row_start.min(count - item.row_span.min(count));
            }
        }
        let column_count = items
            .iter()
            .map(|item| item.column_start + item.column_span);
        add_implicit_tracks(
            &mut column_tracks,
            before_columns,
            column_count.max().unwrap_or(0),
            &style.grid_auto_columns,
            columns.axis.percentage_base,
        );
        let row_count = items.iter().map(|item| item.row_start + item.row_span);
        add_implicit_tracks(
            &mut row_tracks,
            before_rows,
            row_count.max().unwrap_or(0),
            &style.grid_auto_rows,
            rows.axis.percentage_base,
        );
        collapse_empty_auto_fit_tracks(&mut column_tracks.tracks, &items, true);
        collapse_empty_auto_fit_tracks(&mut row_tracks.tracks, &items, false);
        Self {
            doc,
            style,
            direction,
            columns: column_tracks,
            rows: row_tracks,
            column_axis: columns.axis,
            row_axis: rows.axis,
            items,
            children,
            text,
        }
    }

    pub(super) fn direction(&self) -> WritingDirectionMode {
        self.direction
    }

    fn axis(&self, columns: bool) -> (&AxisTracks, Axis) {
        if columns {
            (&self.columns, self.column_axis)
        } else {
            (&self.rows, self.row_axis)
        }
    }

    /// Whether the inline axis of an item is the grid's.
    pub(super) fn is_parallel(&self, node: NodeId) -> bool {
        self.doc.node(node).style.writing_mode.is_horizontal() == self.direction.is_horizontal()
    }

    /// Whether the columns depend on the sizes of the rows: an item with a
    /// perpendicular writing mode has the rows as its inline measure.
    pub(super) fn columns_need_rows(&self) -> bool {
        self.items.iter().any(|item| {
            let node = item.node_id;
            !self.is_parallel(node)
                || super::ratio::depends_on_area(
                    self.doc,
                    node,
                    contribution_stretches(self.doc, node, self.style, self.direction, false),
                )
        })
    }

    /// Size the tracks of one axis. `other` holds the tracks of the other one
    /// once they have sizes. Returns the baseline groups, and the sizes of the
    /// tracks before flexible ones were expanded.
    pub(super) fn size_axis(
        &mut self,
        columns: bool,
        other: Option<SizedAxis<'_>>,
        constraint: SizingConstraint,
        measure: &mut Measure<'_>,
    ) -> (TrackBaselines, Vec<LayoutUnit>) {
        let mut contributions = self.sizing_contributions(columns, other, measure);
        let axis = self.axis(columns).1;
        let tracks = if columns {
            &mut self.columns.tracks
        } else {
            &mut self.rows.tracks
        };
        let baselines = TrackBaselines::new(&contributions, tracks.len());
        baselines.add_shims(&mut contributions);
        let sizes = size_tracks(tracks, &contributions, axis, constraint);
        (baselines, sizes)
    }

    /// What the items ask of the tracks of one axis. A subgrid answers for its
    /// own items.
    pub(super) fn contributions(
        &self,
        columns: bool,
        other: Option<SizedAxis<'_>>,
        measure: &mut Measure<'_>,
    ) -> Vec<Contribution> {
        let (tracks, axis) = self.axis(columns);
        let fragmented = !columns
            && self.direction.is_horizontal()
            && measure
                .space
                .is_some_and(ConstraintSpace::has_block_fragmentation);
        let range = |item: &GridItem| {
            if columns {
                (item.column_start, item.column_start + item.column_span)
            } else {
                (item.row_start, item.row_start + item.row_span)
            }
        };
        let mut items: Vec<&GridItem> = self.items.iter().collect();
        // The rows as far as they are known, which fragmentation needs.
        let mut flow: Vec<LayoutUnit> = Vec::new();
        if fragmented {
            items.sort_by_key(|item| {
                let (start, end) = range(item);
                let spanned = &tracks.tracks[start..end];
                (
                    spanned.iter().any(|track| track.flexible > 0.0),
                    end - start,
                )
            });
            flow = tracks.tracks.iter().map(|track| track.base).collect();
        }
        let mut result = Vec::with_capacity(items.len());
        for item in items {
            let (start, end) = range(item);
            let subgridded = subgridded_axes(self.doc, item.node_id);
            let own_columns = columns == self.is_parallel(item.node_id);
            if if own_columns {
                subgridded.0
            } else {
                subgridded.1
            } {
                result.extend(self.subgrid_contributions(item, columns, other, measure));
                continue;
            }
            let flow_start = flow[..start.min(flow.len())]
                .iter()
                .fold(LayoutUnit::zero(), |sum, size| sum + *size)
                + axis.gap * visible_track_count(&tracks.tracks[..start]);
            let contribution = if own_columns {
                self.inline_contribution(item, columns, other, measure)
            } else {
                self.block_contribution(item, columns, other, flow_start, measure)
            };
            if fragmented && end == start + 1 && !tracks.tracks[start].is_definite() {
                flow[start] = flow[start].max_of(contribution.min_content);
            }
            result.push(contribution);
        }
        result
    }

    /// The space for a grid item that is a subgrid.
    pub(super) fn subgrid_space(
        &self,
        item: &GridItem,
        columns: Option<SizedAxis<'_>>,
        rows: Option<SizedAxis<'_>>,
        report: Option<Report>,
    ) -> Option<Arc<SubgridSpace>> {
        let own = subgridded_axes(self.doc, item.node_id);
        if own == (false, false) {
            return None;
        }
        let parallel = self.is_parallel(item.node_id);
        let style = &self.doc.node(item.node_id).style;
        let direction = style.direction.writing_direction(style.writing_mode);
        let inherit = |own_columns: bool| {
            let along_columns = own_columns == parallel;
            let (tracks, axis) = self.axis(along_columns);
            let (start, span, sized) = if along_columns {
                (item.column_start, item.column_span, columns)
            } else {
                (item.row_start, item.row_span, rows)
            };
            InheritedAxis::new(
                tracks,
                start,
                span,
                runs_forward(direction, own_columns) != runs_forward(self.direction, along_columns),
                axis.gap,
                sized
                    .filter(|sized| sized.positions.is_known(start, span))
                    .map(|sized| (sized.positions, sized.baselines)),
            )
        };
        Some(Arc::new(SubgridSpace {
            columns: own.0.then(|| inherit(true)),
            rows: own.1.then(|| inherit(false)),
            report,
        }))
    }

    fn subgrid_contributions(
        &self,
        item: &GridItem,
        columns: bool,
        other: Option<SizedAxis<'_>>,
        measure: &Measure<'_>,
    ) -> Vec<Contribution> {
        let sized = if columns {
            (None, other)
        } else {
            (other, None)
        };
        if columns == self.is_parallel(item.node_id) {
            return self
                .subgrid_space(item, sized.0, sized.1, None)
                .map(|space| super::subgrid_column_contributions(self.doc, item.node_id, &space))
                .unwrap_or_default();
        }
        let report = Report::default();
        let space = self.subgrid_space(item, sized.0, sized.1, Some(report.clone()));
        self.layout_item(item, sized.0, sized.1, space, measure);
        let mut contributions = report
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        std::mem::take(&mut *contributions)
    }

    /// Lay an item out to measure it, in the area that is known so far.
    fn layout_item(
        &self,
        item: &GridItem,
        columns: Option<SizedAxis<'_>>,
        rows: Option<SizedAxis<'_>>,
        subgrid: Option<Arc<SubgridSpace>>,
        measure: &Measure<'_>,
    ) -> crate::fragment::Fragment {
        let unlimited;
        let space = match measure.space {
            Some(space) => space,
            None => {
                unlimited = ConstraintSpace::for_block_child_with_writing_direction(
                    INDEFINITE_SIZE,
                    INDEFINITE_SIZE,
                    LayoutUnit::zero(),
                    INDEFINITE_SIZE,
                    true,
                    self.direction,
                );
                &unlimited
            }
        };
        let area_inline = columns.map_or(INDEFINITE_SIZE, |sized| {
            sized.positions.area(item.column_start, item.column_span).1
        });
        let area_block = rows.map_or(INDEFINITE_SIZE, |sized| {
            sized.positions.area(item.row_start, item.row_span).1
        });
        layout_grid_child(
            self.doc,
            item.node_id,
            self.text.of(item.node_id),
            space,
            self.style,
            (area_inline, area_block),
            subgrid,
        )
    }

    /// An item's margins in the grid's axes. Percentages resolve against the
    /// inline size of its area.
    pub(super) fn margins(
        &self,
        node: NodeId,
        area_inline: LayoutUnit,
    ) -> div_geometry::LogicalBoxStrut {
        let base = if area_inline.is_indefinite() {
            LayoutUnit::zero()
        } else {
            area_inline
        };
        resolve_margins(&self.doc.node(node).style, base).to_logical(self.direction)
    }

    /// The contribution in an axis along the item's inline axis, which comes
    /// from its intrinsic sizes.
    fn inline_contribution(
        &self,
        item: &GridItem,
        columns: bool,
        other: Option<SizedAxis<'_>>,
        measure: &mut Measure<'_>,
    ) -> Contribution {
        let node = item.node_id;
        let area_inline = match other {
            Some(sized) if !columns => sized.positions.area(item.column_start, item.column_span).1,
            _ => INDEFINITE_SIZE,
        };
        let margins = self.margins(node, area_inline);
        let (before, after) = if columns {
            (margins.inline_start, margins.inline_end)
        } else {
            (margins.block_start, margins.block_end)
        };
        let margins = before + after;
        let sized = if columns {
            (None, other)
        } else {
            (other, None)
        };
        let subgrid = self.subgrid_space(item, sized.0, sized.1, None);
        let horizontal = self.doc.node(node).style.writing_mode.is_horizontal();
        let text = self.text.of(node);
        let (base_content, min_content, max_content) = with_subgrid(node, subgrid.as_ref(), || {
            if horizontal {
                let intrinsic = measure.intrinsic(self.doc, node, text);
                let minimum = grid_item_min_contribution(self.doc, node, intrinsic, true);
                let cyclic = cyclic_ratio_contribution(self.doc, node, true);
                let min = cyclic.unwrap_or(intrinsic.min_content_inline_size);
                let max = cyclic.unwrap_or(intrinsic.max_content_inline_size);
                let base = if is_replaced_box(self.doc, node) {
                    minimum
                } else {
                    minimum.max_of(intrinsic.min_content_inline_size)
                };
                (base, min, max)
            } else {
                let (min, max) = if text.is_empty() {
                    vertical_inline_sizes(self.doc, node)
                } else {
                    let sizes = text_run_sizes(self.doc, node, text);
                    (sizes.min, sizes.max)
                };
                (min + margins, min + margins, max + margins)
            }
        });
        let own_area = self.own_area(item, columns, other, area_inline);
        let (floor, minimum) = self.minimum(node, columns, true, area_inline, margins);
        let (base_content, min_content, max_content) =
            match super::ratio::inline_contribution(self.doc, node, own_area) {
                Some((min, max)) => (
                    self.replaced_minimum(node, min + margins, floor, base_content),
                    min + margins,
                    max + margins,
                ),
                None => (base_content, min_content, max_content),
            };
        let (start, span) = if columns {
            (item.column_start, item.column_span)
        } else {
            (item.row_start, item.row_span)
        };
        // Lines do not stack along this axis, so the item's baseline follows
        // from its size.
        let baseline = self.item_baseline(item, columns).map(|baseline| {
            let baselines = ItemBaselines::synthesized(
                self.style,
                columns == self.direction.is_horizontal(),
                runs_forward(self.direction, columns),
                max_content - margins,
            );
            BaselinePosition {
                kind: baseline.group,
                distance: baselines.distance(baseline)
                    + match baseline.group {
                        BaselineKind::First => before,
                        BaselineKind::Last => after,
                    },
            }
        });
        Contribution {
            start,
            end: start + span,
            floor,
            minimum,
            base_content,
            min_content,
            max_content,
            baseline,
            nested: false,
        }
    }

    /// The outer minimum contribution of an item with a min-content
    /// contribution of `min_content` that is `empty` without its content. A
    /// replaced box can be compressed below that size unless
    /// its minimum size is automatic (CSS Sizing 3, section 5.2.2).
    fn replaced_minimum(
        &self,
        node: NodeId,
        min_content: LayoutUnit,
        empty: LayoutUnit,
        natural: LayoutUnit,
    ) -> LayoutUnit {
        let sizes = crate::ResolvedLogicalBox::from_style(&self.doc.node(node).style).sizes;
        let is_percentage = [sizes.inline_size, sizes.max_inline_size]
            .into_iter()
            .any(|size| size.is_percent() || size.length_type() == LengthType::Calculated);
        if !is_replaced_box(self.doc, node) {
            min_content
        } else if is_percentage {
            empty
        } else if sizes.min_inline_size.is_auto() {
            if clips_by_computed_value(&self.doc.node(node).style) {
                empty
            } else {
                min_content
            }
        } else {
            natural
        }
    }

    /// The area of an item in its own axes, as far as the tracks along its
    /// block axis, `other`, have sizes.
    fn own_area(
        &self,
        item: &GridItem,
        columns: bool,
        other: Option<SizedAxis<'_>>,
        area_inline: LayoutUnit,
    ) -> OwnArea {
        let node = item.node_id;
        let block = other.map(|sized| {
            let (start, span) = if columns {
                (item.row_start, item.row_span)
            } else {
                (item.column_start, item.column_span)
            };
            sized.positions.area(start, span).1
        });
        let margins = self.margins(node, area_inline);
        let margins = if columns {
            margins.block_sum()
        } else {
            margins.inline_sum()
        };
        let stretches =
            contribution_stretches(self.doc, node, self.style, self.direction, !columns);
        OwnArea {
            inline: INDEFINITE_SIZE,
            block: block.unwrap_or(INDEFINITE_SIZE),
            stretched_block: block
                .filter(|size| stretches && !size.is_indefinite())
                .map(|size| (size - margins).clamp_negative_to_zero()),
        }
    }

    /// The outer size of an item without content, and what its minimum
    /// contribution is (CSS Grid 2, section 6.6). `along_inline` tells
    /// whether the tracks are along the item's inline axis.
    fn minimum(
        &self,
        node: NodeId,
        columns: bool,
        along_inline: bool,
        area_inline: LayoutUnit,
        margins: LayoutUnit,
    ) -> (LayoutUnit, Minimum) {
        let style = &self.doc.node(node).style;
        let base = if area_inline.is_indefinite() {
            LayoutUnit::zero()
        } else {
            area_inline
        };
        let border = resolve_border(style).to_logical(self.direction);
        let padding = resolve_padding(style, base).to_logical(self.direction);
        let edges = if columns {
            border.inline_sum() + padding.inline_sum()
        } else {
            border.block_sum() + padding.block_sum()
        };
        let floor = edges + margins;
        let (preferred, minimum) = if columns == self.direction.is_horizontal() {
            (&style.width, &style.min_width)
        } else {
            (&style.height, &style.min_height)
        };
        let is_percentage = |length: &div_geometry::Length| {
            length.is_percent() || length.length_type() == LengthType::Calculated
        };
        if !preferred.is_auto() && !is_percentage(preferred) {
            return (floor, Minimum::Content);
        }
        let replaced = is_replaced_box(self.doc, node);
        let minimum = if replaced && along_inline {
            if minimum.is_auto() {
                Minimum::AutomaticReplaced
            } else {
                Minimum::Content
            }
        } else if minimum.is_fixed() {
            let size = LayoutUnit::from_f32(minimum.value());
            Minimum::Definite(
                margins
                    + if style.box_sizing == div_style::BoxSizing::BorderBox {
                        size.max_of(edges)
                    } else {
                        size + edges
                    },
            )
        } else if is_percentage(minimum) {
            Minimum::Definite(floor)
        } else if minimum.is_auto() {
            Minimum::Automatic {
                // A form control keeps its content-based minimum whatever
                // its overflow: the pinned Chrome lays out an `input` with
                // `overflow: auto`, `scroll` or `hidden` as with `visible`
                // (record docs/progress/2026-12-26-grid-form-control-minimum.md).
                scroll_container: if replaced {
                    clips_by_computed_value(style) && self.doc.node(node).form_control.is_none()
                } else {
                    crate::scroll_area::is_scroll_container(self.doc, node)
                },
            }
        } else {
            Minimum::Content
        };
        (floor, minimum)
    }

    /// The contribution in an axis along the item's block axis: its size when
    /// it is laid out in the area it has in the other axis.
    fn block_contribution(
        &self,
        item: &GridItem,
        columns: bool,
        other: Option<SizedAxis<'_>>,
        flow_start: LayoutUnit,
        measure: &mut Measure<'_>,
    ) -> Contribution {
        let node = item.node_id;
        let (start, span) = if columns {
            (item.column_start, item.column_span)
        } else {
            (item.row_start, item.row_span)
        };
        let area = other.map_or(INDEFINITE_SIZE, |sized| {
            let (start, span) = if columns {
                (item.row_start, item.row_span)
            } else {
                (item.column_start, item.column_span)
            };
            sized.positions.area(start, span).1
        });
        let area_inline = if columns { INDEFINITE_SIZE } else { area };
        let logical = self.margins(node, area_inline);
        let (before, after) = if columns {
            (logical.inline_start, logical.inline_end)
        } else {
            (logical.block_start, logical.block_end)
        };
        let margins = before + after;
        let (floor, minimum) = self.minimum(node, columns, false, area_inline, margins);
        let mut contribution = Contribution {
            start,
            end: start + span,
            floor,
            minimum,
            base_content: floor,
            min_content: floor,
            max_content: floor,
            baseline: None,
            nested: false,
        };
        if measure.space.is_none() && !columns {
            // The block size of a grid whose own size is still being measured.
            let intrinsic = measure.intrinsic(self.doc, node, self.text.of(node));
            let least = grid_item_min_contribution(self.doc, node, intrinsic, false);
            contribution.base_content = least;
            contribution.min_content = least;
            contribution.max_content = cyclic_ratio_contribution(self.doc, node, false)
                .unwrap_or(intrinsic.max_content_block_size)
                .max_of(least);
            return contribution;
        }
        // Fragmentation makes the size depend on where the row starts.
        let fragmentation = measure
            .space
            .is_some_and(ConstraintSpace::has_block_fragmentation);
        let known = measure
            .blocks
            .get(&node)
            .copied()
            .filter(|known| known.area == area && !fragmentation);
        let measured = known.unwrap_or_else(|| {
            let measured = self.measure_block(item, columns, other, area, flow_start, measure);
            measure.blocks.insert(node, measured);
            measured
        });
        let size = if measure.definite_block {
            measured.size + margins
        } else {
            measured.fragmented + margins
        };
        contribution.base_content = size;
        contribution.min_content = size;
        contribution.max_content = size;
        contribution.baseline =
            self.item_baseline(item, columns)
                .map(|baseline| BaselinePosition {
                    kind: baseline.group,
                    distance: measured.baselines.distance(baseline)
                        + match baseline.group {
                            BaselineKind::First => before,
                            BaselineKind::Last => after,
                        },
                });
        contribution
    }

    fn measure_block(
        &self,
        item: &GridItem,
        columns: bool,
        other: Option<SizedAxis<'_>>,
        area: LayoutUnit,
        flow_start: LayoutUnit,
        measure: &Measure<'_>,
    ) -> MeasuredBlock {
        let sized = if columns {
            (None, other)
        } else {
            (other, None)
        };
        let subgrid = self.subgrid_space(item, sized.0, sized.1, None);
        let mut child = self.layout_item(item, sized.0, sized.1, subgrid, measure);
        let horizontal = columns == self.direction.is_horizontal();
        let fragmentation = measure
            .space
            .filter(|space| space.has_block_fragmentation() && self.direction.is_horizontal());
        if let Some(space) = fragmentation {
            crate::block::apply_forced_descendant_offsets_at(
                &mut child,
                self.doc,
                space.fragmentainer_block_size,
                flow_start,
            );
        }
        let size = if horizontal {
            child.size.width
        } else {
            child.size.height
        };
        let automatic = style_axis_size(&self.doc.node(item.node_id).style, false).is_auto();
        let fragmented = fragmentation
            .filter(|_| automatic)
            .and_then(|space| {
                fragmented_inline_content_extent(&child, space.fragmentainer_block_size, flow_start)
            })
            .unwrap_or(size);
        let forward = runs_forward(self.direction, columns);
        MeasuredBlock {
            area,
            size,
            fragmented,
            baselines: item_baselines(self.doc, self.style, &child, horizontal, forward),
        }
    }

    /// The baseline groups of one axis once the items are laid out in their
    /// areas: a percentage size moves a baseline from where it was measured.
    pub(super) fn final_baselines(
        &self,
        measured: &TrackBaselines,
        columns: bool,
        items: &[(
            &GridItem,
            crate::fragment::Fragment,
            div_geometry::LogicalBoxStrut,
        )],
    ) -> TrackBaselines {
        measured.with_items(items.iter().filter_map(|(item, child, margins)| {
            let baseline = self.item_baseline(item, columns)?;
            let horizontal = columns == self.direction.is_horizontal();
            let forward = runs_forward(self.direction, columns);
            let baselines = item_baselines(self.doc, self.style, child, horizontal, forward);
            let (start, span, before, after) = if columns {
                (
                    item.column_start,
                    item.column_span,
                    margins.inline_start,
                    margins.inline_end,
                )
            } else {
                (
                    item.row_start,
                    item.row_span,
                    margins.block_start,
                    margins.block_end,
                )
            };
            let position = BaselinePosition {
                kind: baseline.group,
                distance: baselines.distance(baseline)
                    + match baseline.group {
                        BaselineKind::First => before,
                        BaselineKind::Last => after,
                    },
            };
            Some((start, start + span, position))
        }))
    }

    /// Which baseline the item shares in this axis, if it takes part in
    /// baseline alignment. Automatic margins win over alignment.
    pub(super) fn item_baseline(&self, item: &GridItem, columns: bool) -> Option<ItemBaseline> {
        let style = &self.doc.node(item.node_id).style;
        let own_columns = columns == self.is_parallel(item.node_id);
        let subgridded = subgridded_axes(self.doc, item.node_id);
        if if own_columns {
            subgridded.0
        } else {
            subgridded.1
        } {
            // A subgrid fills its area whatever its alignment.
            return None;
        }
        // The size of a replaced or perpendicular item that is a percentage of
        // an intrinsic track would move with the baseline it shares.
        let size = if columns == self.direction.is_horizontal() {
            &style.width
        } else {
            &style.height
        };
        if (size.is_percent() || size.length_type() == LengthType::Calculated)
            && (own_columns != columns || is_replaced_box(self.doc, item.node_id))
        {
            let (tracks, _) = self.axis(columns);
            let (start, span) = if columns {
                (item.column_start, item.column_span)
            } else {
                (item.row_start, item.row_span)
            };
            let spanned = &tracks.tracks[start..start + span];
            if spanned.iter().any(|track| !track.is_definite()) {
                return None;
            }
        }
        let position = item_alignment(style, self.style, self.direction, columns, false);
        let (line, opposite) = match position {
            ItemPosition::Baseline => (BaselineKind::First, BaselineKind::Last),
            ItemPosition::LastBaseline => (BaselineKind::Last, BaselineKind::First),
            _ => return None,
        };
        // Columns of vertical lines that stack against the axis share their
        // first baselines at its end, and their last ones at its start.
        let own = style.direction.writing_direction(style.writing_mode);
        let against = columns == self.direction.is_horizontal()
            && !own.is_horizontal()
            && own.is_flipped_blocks() == runs_forward(self.direction, columns);
        let group = if against { opposite } else { line };
        let automatic = if columns == self.direction.is_horizontal() {
            style.margin_left.is_auto() || style.margin_right.is_auto()
        } else {
            style.margin_top.is_auto() || style.margin_bottom.is_auto()
        };
        (!automatic).then_some(ItemBaseline { line, group })
    }
}

/// The edges of a subgrid in one of its own axes.
pub(super) fn subgrid_edges(
    style: &ComputedStyle,
    columns: bool,
    margin_base: LayoutUnit,
    scrollbars: div_geometry::LogicalBoxStrut,
    gap: Option<LayoutUnit>,
) -> SubgridEdges {
    let direction = style.direction.writing_direction(style.writing_mode);
    let base = if margin_base.is_indefinite() {
        LayoutUnit::zero()
    } else {
        margin_base
    };
    let margin = resolve_margins(style, base).to_logical(direction);
    let border = resolve_border(style).to_logical(direction);
    let padding = resolve_padding(style, base).to_logical(direction);
    let (start, end) = [margin, border, padding, scrollbars].iter().fold(
        (LayoutUnit::zero(), LayoutUnit::zero()),
        |(start, end), strut| {
            if columns {
                (start + strut.inline_start, end + strut.inline_end)
            } else {
                (start + strut.block_start, end + strut.block_end)
            }
        },
    );
    SubgridEdges { start, end, gap }
}
