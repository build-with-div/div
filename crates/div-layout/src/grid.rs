//! CSS Grid layout for the deterministic WPT surface.
//!
//! The implementation keeps the authored track grammar until layout, expands
//! repeats against the used grid-container size, places explicit and automatic
//! items into one occupancy map, and then runs intrinsic/flexible track sizing.
//! It deliberately shares child layout, positioned layout, writing-mode
//! projection, and paint fragments with the other formatting contexts.

use crate::layout_context::LayoutDocument;
use std::collections::HashMap;

use div_dom::{Document, NodeId};
use div_geometry::{
    BoxStrut, LayoutUnit, Length, LengthType, LogicalOffset, LogicalRect, LogicalSize,
    PhysicalOffset, PhysicalSize, WritingModeConverter, INDEFINITE_SIZE,
};
use div_style::{Display, GridAutoFlowDirection, ItemPosition};

use crate::block::{resolve_border, resolve_padding};
use crate::constraint_space::ConstraintSpace;
use crate::fragment::Fragment;
use crate::intrinsic_sizing::IntrinsicSizes;
use crate::out_of_flow::{layout_held_children, OutOfFlowCandidate, StaticPositionEdge};

mod alignment;
mod baseline;
mod container;
mod contribution;
mod fragmentation;
mod item_fragments;
mod item_layout;
mod lines;
mod placement;
mod ratio;
mod self_alignment;
mod sizing;
mod solver;
mod subgrid;
mod template;
mod text_run;
mod track_sizing;
mod vertical_sizes;

pub(crate) use self::self_alignment::item_alignment;
pub(crate) use self::subgrid::runs_forward;
pub use self::subgrid::SubgridSpace;
pub(crate) use self::vertical_sizes::vertical_inline_sizes;

use self::alignment::{
    align_tracks_in_container, item_alignment_offset, resolve_gap, tracks_used_size, TrackPositions,
};
use self::baseline::{container_baselines, item_baselines, BaselineKind, TrackBaselines};
use self::container::{
    block_size_from_ratio, definite_sizes, overflow_from_children, resolve_container_block_size,
    resolve_container_inline_size,
};
use self::fragmentation::{apply_row_fragmentation_breaks, fragment_inline_content};
use self::item_layout::{auto_margins, layout_grid_child, ItemSpace};
use self::placement::{
    cells_free, occupy, positioned_area, AxisRange, GridItem, ItemPlacement, Occupied,
};
use self::self_alignment::content_position;
use self::sizing::{Axis, SizingConstraint};
use self::solver::{subgrid_edges, AxisSpace, Grid, Measure, SizedAxis};
use self::subgrid::measured_subgrid;
use self::template::RepeatSpace;
use self::track_sizing::distribute_flexible_tracks;

fn place_items(
    doc: &dyn LayoutDocument,
    style: &div_style::ComputedStyle,
    explicit_columns: usize,
    explicit_rows: usize,
    placements: &[ItemPlacement],
) -> Vec<GridItem> {
    let mut occupied = Occupied::default();
    let mut result = Vec::new();
    // The step 4 auto-placement cursor. It starts at the first row and
    // column once steps 1 and 2 are done; items placed in those steps do not
    // move it. Measured on pinned Chrome 147
    // (tools/qualification/capture_grid_placement_oracle.py); the cases are in
    // tests/grid_auto_placement_cursor_tests.rs.
    let mut cursor_row = 0usize;
    let mut cursor_column = 0usize;
    // Step 2's sparse cursors: the end line of the last item locked to each
    // track of the auto-flow axis (Blink's `minor_cursors`).
    let mut locked_cursors: HashMap<usize, usize> = HashMap::new();
    let column_flow = style.grid_auto_flow.direction == GridAutoFlowDirection::Column;
    let dense = style.grid_auto_flow.dense;
    // The tracks an item can be placed in without adding any across the
    // auto-flow axis: the explicit grid, the implicit tracks that placed items
    // need, and as many as the widest item spans (step 3).
    let mut explicit_columns = explicit_columns;
    let mut explicit_rows = explicit_rows;
    for item in placements {
        let end = item.column.map_or(0, |range| range.start);
        explicit_columns = explicit_columns.max(end + item.column_span);
        let end = item.row.map_or(0, |range| range.start);
        explicit_rows = explicit_rows.max(end + item.row_span);
    }

    let mut ordered: Vec<(usize, &ItemPlacement)> = placements.iter().enumerate().collect();
    // Placement is phased along the auto-flow axis. Fully definite items
    // reserve their cells first. For row auto-flow, only items with a
    // definite row are placed in the second phase; a column-locked item with
    // an automatic row remains in the ordinary source-order scan. Column
    // auto-flow is the transpose of that rule (Grid Placement Algorithm,
    // steps 1, 2, and 4).
    ordered.sort_by_key(|(index, placement)| {
        let definite_columns = placement.column.is_some();
        let definite_rows = placement.row.is_some();
        let phase = if definite_columns && definite_rows {
            0
        } else if (column_flow && definite_columns) || (!column_flow && definite_rows) {
            1
        } else {
            2
        };
        (phase, doc.node(placement.node_id).style.order, *index)
    });

    for (source_index, placement) in ordered {
        let child_id = placement.node_id;
        let (column, column_span) = (placement.column, placement.column_span);
        let (row, row_span) = (placement.row, placement.row_span);

        // Step 1 (both axes definite) and step 2 (locked to a track of the
        // auto-flow axis) leave the step 4 cursor alone.
        let step_four = match (column, row) {
            (Some(_), Some(_)) => false,
            (Some(_), None) => !column_flow,
            (None, Some(_)) => column_flow,
            (None, None) => true,
        };
        let step_two = !step_four && (column.is_none() || row.is_none());
        let (column, row) = match (column, row) {
            (Some(column), Some(row)) => (column, row),
            (Some(column), None) if column_flow => {
                // Step 2 in column auto-flow: the item is locked to its
                // column and searches down from that column's sparse cursor.
                let mut candidate = if dense {
                    0
                } else {
                    locked_cursors.get(&column.start).copied().unwrap_or(0)
                };
                loop {
                    let row = AxisRange {
                        start: candidate,
                        span: row_span,
                    };
                    if cells_free(&occupied, column, row) {
                        break (column, row);
                    }
                    candidate += 1;
                }
            }
            (Some(column), None) => {
                // Step 4 in row auto-flow, a definite column: the cursor
                // moves to the item's column, and to the next row first if
                // that column is behind the cursor (Blink's
                // `AutoPlacementCursor::MoveToMinorLine`). The item then
                // moves down until it fits.
                if dense {
                    cursor_row = 0;
                    cursor_column = 0;
                }
                if column.start < cursor_column {
                    cursor_row += 1;
                }
                let mut candidate = cursor_row;
                loop {
                    let row = AxisRange {
                        start: candidate,
                        span: row_span,
                    };
                    if cells_free(&occupied, column, row) {
                        break (column, row);
                    }
                    candidate += 1;
                }
            }
            (None, Some(row)) if !column_flow => {
                // Step 2 in row auto-flow: the item is locked to its row and
                // searches across from that row's sparse cursor.
                let mut candidate = if dense {
                    0
                } else {
                    locked_cursors.get(&row.start).copied().unwrap_or(0)
                };
                loop {
                    let column = AxisRange {
                        start: candidate,
                        span: column_span,
                    };
                    if cells_free(&occupied, column, row) {
                        break (column, row);
                    }
                    candidate += 1;
                }
            }
            (None, Some(row)) => {
                // Transpose of the definite-column step 4 case above.
                if dense {
                    cursor_row = 0;
                    cursor_column = 0;
                }
                if row.start < cursor_row {
                    cursor_column += 1;
                }
                let mut candidate = cursor_column;
                loop {
                    let column = AxisRange {
                        start: candidate,
                        span: column_span,
                    };
                    if cells_free(&occupied, column, row) {
                        break (column, row);
                    }
                    candidate += 1;
                }
            }
            (None, None) => {
                if dense {
                    cursor_row = 0;
                    cursor_column = 0;
                }
                loop {
                    if column_flow {
                        if cursor_row + row_span > explicit_rows.max(1) {
                            cursor_row = 0;
                            cursor_column += 1;
                        }
                    } else if cursor_column + column_span > explicit_columns.max(1) {
                        cursor_column = 0;
                        cursor_row += 1;
                    }
                    let column = AxisRange {
                        start: cursor_column,
                        span: column_span,
                    };
                    let row = AxisRange {
                        start: cursor_row,
                        span: row_span,
                    };
                    if cells_free(&occupied, column, row) {
                        break (column, row);
                    }
                    if column_flow {
                        cursor_row += 1;
                        if cursor_row >= explicit_rows.max(1) {
                            cursor_row = 0;
                            cursor_column += 1;
                        }
                    } else {
                        cursor_column += 1;
                        if cursor_column + column_span > explicit_columns.max(1) {
                            cursor_column = 0;
                            cursor_row += 1;
                        }
                    }
                }
            }
        };
        occupy(&mut occupied, column, row);
        // An item locked to a track of the auto-flow axis can add tracks
        // across it, which later items use.
        explicit_columns = explicit_columns.max(column.start + column.span);
        explicit_rows = explicit_rows.max(row.start + row.span);
        if step_four {
            cursor_column = column.start;
            cursor_row = row.start;
            if column_flow {
                cursor_row += row.span;
            } else {
                cursor_column += column.span;
            }
        } else if step_two && !dense {
            if column_flow {
                locked_cursors.insert(column.start, row.start + row.span);
            } else {
                locked_cursors.insert(row.start, column.start + column.span);
            }
        }
        result.push(GridItem {
            node_id: child_id,
            source_index,
            column_start: column.start,
            column_span: column.span,
            row_start: row.start,
            row_span: row.span,
        });
    }
    result.sort_by_key(|item| (doc.node(item.node_id).style.order, item.source_index));
    result
}

/// Lay out one Grid container.
pub(crate) fn grid_layout_with_layout(
    doc: &dyn LayoutDocument,
    node_id: NodeId,
    space: &ConstraintSpace,
) -> Fragment {
    crate::scrollbars::layout(doc, node_id, space)
}

pub(crate) fn grid_layout_contents(
    doc: &dyn LayoutDocument,
    node_id: NodeId,
    space: &ConstraintSpace,
) -> Fragment {
    let style = &doc.node(node_id).style;
    let logical_box = crate::ResolvedLogicalBox::from_style(style);
    let writing_direction = logical_box.writing_direction;
    let border = resolve_border(style);
    let padding = resolve_padding(style, space.percentage_resolution_inline_size);
    let logical_border = border.to_logical(writing_direction);
    let logical_padding = padding.to_logical(writing_direction);
    let border_padding_inline = logical_border.inline_sum() + logical_padding.inline_sum();
    let border_padding_block = logical_border.block_sum() + logical_padding.block_sum();
    let element_scrollbars = crate::scrollbars::for_node(space, node_id);
    let scrollbar_insets = element_scrollbars.map_or(BoxStrut::zero(), |bars| bars.insets);
    let logical_scrollbars = scrollbar_insets.to_logical(writing_direction);
    let border_scrollbar_padding_inline = border_padding_inline + logical_scrollbars.inline_sum();
    let border_scrollbar_padding_block = border_padding_block + logical_scrollbars.block_sum();
    let subgrid = space
        .subgrid
        .as_ref()
        .filter(|(owner, _)| *owner == node_id)
        .map(|(_, subgrid)| subgrid.as_ref());
    let inherited_columns = subgrid.and_then(|subgrid| subgrid.columns.as_ref());
    let inherited_rows = subgrid.and_then(|subgrid| subgrid.rows.as_ref());
    // A subgrid ignores its own size in the axes it takes from its parent.
    let container_inline = if inherited_columns.is_some() && space.is_fixed_inline_size {
        space.available_inline_size.max_of(border_padding_inline)
    } else {
        resolve_container_inline_size(doc, node_id, style, space, border_padding_inline)
    };
    let mut content_inline =
        (container_inline - border_scrollbar_padding_inline).clamp_negative_to_zero();
    let block_sizes = definite_sizes(
        [
            logical_box.sizes.block_size,
            logical_box.sizes.min_block_size,
            logical_box.sizes.max_block_size,
        ],
        space.percentage_resolution_block_size,
        border_scrollbar_padding_block,
        logical_scrollbars.block_sum(),
        style.box_sizing,
    );
    let mut container_inline = container_inline;
    if !space.is_fixed_inline_size && !space.stretch_inline_size && style.aspect_ratio.is_some() {
        let limits = self::ratio::repeat_space(
            style,
            definite_sizes(
                [
                    &Length::auto(),
                    logical_box.sizes.min_inline_size,
                    logical_box.sizes.max_inline_size,
                ],
                space.percentage_resolution_inline_size,
                border_scrollbar_padding_inline,
                logical_scrollbars.inline_sum(),
                style.box_sizing,
            ),
            block_sizes,
            border_scrollbar_padding_inline,
            border_scrollbar_padding_block,
        );
        let limited = content_inline
            .min_of(limits.maximum.unwrap_or(LayoutUnit::max()))
            .max_of(limits.minimum.unwrap_or(LayoutUnit::zero()));
        container_inline += limited - content_inline;
        content_inline = limited;
    }
    let column_gap = resolve_gap(&style.column_gap, content_inline);
    let preliminary_block = if space.is_fixed_block_size || space.stretch_block_size {
        (space.available_block_size - border_scrollbar_padding_block).clamp_negative_to_zero()
    } else {
        let automatic = logical_box.sizes.block_size.is_auto();
        let preferred = if automatic || logical_box.sizes.block_size.is_content_or_intrinsic() {
            // Size containment substitutes the contain-intrinsic block size for
            // the contents before track sizing. Treat that substituted content
            // box as definite so fr and auto-repeat rows resolve against it.
            crate::containment::logical_block_fallback(style)
                .or_else(|| {
                    if !automatic {
                        return None;
                    }
                    block_size_from_ratio(
                        style,
                        container_inline,
                        border_scrollbar_padding_inline,
                        border_scrollbar_padding_block,
                    )
                })
                .unwrap_or(INDEFINITE_SIZE)
        } else {
            block_sizes.available
        };
        if preferred.is_indefinite() {
            INDEFINITE_SIZE
        } else {
            preferred
                .min_of(block_sizes.maximum.unwrap_or(LayoutUnit::max()))
                .max_of(block_sizes.minimum.unwrap_or(LayoutUnit::zero()))
        }
    };
    let row_gap = resolve_gap(
        &style.row_gap,
        if preliminary_block.is_indefinite() {
            LayoutUnit::zero()
        } else {
            preliminary_block
        },
    );
    let edges = |columns: bool| {
        subgrid_edges(
            style,
            columns,
            space.percentage_resolution_inline_size,
            logical_scrollbars,
            if columns {
                style.column_gap.is_some().then_some(column_gap)
            } else {
                style.row_gap.is_some().then_some(row_gap)
            },
        )
    };
    let own_gap = |columns: bool| {
        if columns {
            style.column_gap
        } else {
            style.row_gap
        }
    };
    let column_gap = inherited_columns.map_or(column_gap, |axis| {
        axis.gap(own_gap(true).is_some().then_some(column_gap))
    });
    let mut row_gap = inherited_rows.map_or(row_gap, |axis| {
        axis.gap(own_gap(false).is_some().then_some(row_gap))
    });
    let mut grid = Grid::new(
        doc,
        node_id,
        style,
        AxisSpace {
            repeat: RepeatSpace {
                available: content_inline,
                minimum: None,
                maximum: None,
            },
            axis: Axis {
                gap: column_gap,
                percentage_base: content_inline,
            },
        },
        AxisSpace {
            repeat: RepeatSpace {
                available: preliminary_block,
                ..block_sizes
            },
            axis: Axis {
                gap: row_gap,
                percentage_base: preliminary_block,
            },
        },
        subgrid,
    );
    let mut measure = Measure::new(Some(space));
    let size_columns = |grid: &mut Grid<'_>,
                        rows: Option<SizedAxis<'_>>,
                        measure: &mut Measure<'_>| {
        if let Some(axis) = inherited_columns.filter(|axis| axis.is_sized()) {
            let positions = axis.positions(&mut grid.columns.tracks, edges(true));
            return (positions, axis.baselines(edges(true)));
        }
        let (baselines, _) = grid.size_axis(
            true,
            rows,
            SizingConstraint::Definite(content_inline),
            measure,
        );
        // Column-axis content alignment is part of the inline track result
        // seen by row sizing. In particular, `justify-content: normal`
        // stretches an auto column before a wrapping item's block contribution
        // is measured.
        let (initial, between) = align_tracks_in_container(
            content_position(style.justify_content, writing_direction, true),
            content_inline,
            &mut grid.columns.tracks,
            column_gap,
        );
        let positions = TrackPositions::new(&grid.columns.tracks, initial, column_gap + between);
        (positions, baselines)
    };
    // Rows that no item changes are known before the columns are sized.
    let columns_need_rows = grid.columns_need_rows() && inherited_columns.is_none();
    let known_rows = columns_need_rows
        .then(|| TrackPositions::before_sizing(&grid.rows.tracks, row_gap))
        .flatten();
    let all_known = grid.rows.tracks.iter().all(|track| track.is_definite());
    let no_baselines = TrackBaselines::default();
    let (mut column_positions, mut column_baselines) = size_columns(
        &mut grid,
        known_rows.as_ref().map(|positions| SizedAxis {
            positions,
            baselines: &no_baselines,
        }),
        &mut measure,
    );
    if let Some((axis, report)) =
        subgrid.and_then(|subgrid| Some((subgrid.rows.as_ref()?, subgrid.report.as_ref()?)))
    {
        // The parent grid sizes these rows, and asks what the items need.
        let sized = SizedAxis {
            positions: &column_positions,
            baselines: &column_baselines,
        };
        let contributions = grid.contributions(false, Some(sized), &mut measure);
        *report
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) =
            axis.to_parent(contributions, edges(false));
        return Fragment::new_box(node_id, PhysicalSize::zero());
    }

    // Row contributions depend on the sized grid-area inline measure. The
    // intrinsic block contribution remains the stable first pass; child
    // layout below supplies the final used block size inside each area.
    let size_rows = |grid: &mut Grid<'_>,
                     columns: SizedAxis<'_>,
                     block_size: LayoutUnit,
                     measure: &mut Measure<'_>| {
        if let Some(axis) = inherited_rows.filter(|axis| axis.is_sized()) {
            axis.positions(&mut grid.rows.tracks, edges(false));
            let sizes = grid.rows.tracks.iter().map(|track| track.base).collect();
            return (axis.baselines(edges(false)), sizes);
        }
        // The height that the rows gave the grid is no basis for percentages.
        measure.set_definite_block(!preliminary_block.is_indefinite());
        let constraint = if block_size.is_indefinite() {
            SizingConstraint::Indefinite
        } else {
            SizingConstraint::Definite(block_size)
        };
        let (baselines, inflexible_sizes) =
            grid.size_axis(false, Some(columns), constraint, measure);
        if space.has_block_fragmentation() && writing_direction.is_horizontal() {
            apply_row_fragmentation_breaks(
                doc,
                &grid.items,
                &mut grid.rows.tracks,
                grid.row_axis.gap,
                space.fragmentainer_block_size,
            );
        }
        (baselines, inflexible_sizes)
    };
    let sized = SizedAxis {
        positions: &column_positions,
        baselines: &column_baselines,
    };
    let (mut row_baselines, mut inflexible_sizes) =
        size_rows(&mut grid, sized, preliminary_block, &mut measure);
    // The columns may have been sized for items that depend on the rows before
    // these had a size. Size both once more (CSS Grid 2, section 12.1). A grid
    // of automatic block size keeps the one that the first rows gave it.
    let mut settled_block = None;
    if columns_need_rows && !all_known {
        if preliminary_block.is_indefinite() && inherited_rows.is_none() {
            settled_block = Some(tracks_used_size(&grid.rows.tracks, row_gap));
        }
        let (initial, between) = if preliminary_block.is_indefinite() || inherited_rows.is_some() {
            (LayoutUnit::zero(), LayoutUnit::zero())
        } else {
            align_tracks_in_container(
                content_position(style.align_content, writing_direction, false),
                preliminary_block,
                &mut grid.rows.tracks,
                row_gap,
            )
        };
        let positions = TrackPositions::new(&grid.rows.tracks, initial, row_gap + between);
        for track in &mut grid.columns.tracks {
            track.reset(content_inline);
        }
        let sized = SizedAxis {
            positions: &positions,
            baselines: &row_baselines,
        };
        (column_positions, column_baselines) = size_columns(&mut grid, Some(sized), &mut measure);
        if inherited_rows.is_none() {
            for track in &mut grid.rows.tracks {
                track.reset(settled_block.unwrap_or(preliminary_block));
            }
        }
        let sized = SizedAxis {
            positions: &column_positions,
            baselines: &column_baselines,
        };
        (row_baselines, inflexible_sizes) = size_rows(
            &mut grid,
            sized,
            settled_block.unwrap_or(preliminary_block),
            &mut measure,
        );
    }
    let sized_columns = SizedAxis {
        positions: &column_positions,
        baselines: &column_baselines,
    };

    let intrinsic_content_block =
        settled_block.unwrap_or_else(|| tracks_used_size(&grid.rows.tracks, row_gap));
    let intrinsic_container_block = crate::containment::logical_block_fallback(style)
        .unwrap_or(intrinsic_content_block)
        + border_scrollbar_padding_block;
    let container_block = if inherited_rows.is_some() && space.is_fixed_block_size {
        space.available_block_size.max_of(border_padding_block)
    } else {
        resolve_container_block_size(
            style,
            space,
            intrinsic_container_block,
            border_padding_block,
            container_inline,
            border_padding_inline,
        )
    };
    let content_block = (container_block - border_scrollbar_padding_block).clamp_negative_to_zero();
    // Percentages that depend on the block size of a grid sized by its rows
    // behave as `auto` for that size, then resolve against it (CSS Grid 2,
    // sections 7.2.1 and 8.1).
    let gap_has_percentage = style
        .row_gap
        .is_some_and(|gap| gap.is_percent() || gap.length_type() == LengthType::Calculated);
    if inherited_rows.is_some() {
        // The rows are the parent grid's.
    } else if preliminary_block.is_indefinite()
        && (gap_has_percentage || grid.rows.tracks.iter().any(|track| track.has_percentage()))
    {
        row_gap = resolve_gap(&style.row_gap, content_block);
        grid.row_axis.gap = row_gap;
        grid.row_axis.percentage_base = content_block;
        for track in &mut grid.rows.tracks {
            track.reset(content_block);
        }
        (row_baselines, _) = size_rows(&mut grid, sized_columns, content_block, &mut measure);
    } else if content_block != preliminary_block {
        // The flexible rows share the final size of the grid, which its
        // minimum or maximum size may have settled (CSS Grid 2, section 12.7).
        // Factors that add up to less than 1 leave a part of it over even when
        // the rows gave the grid its size.
        let factors: f32 = grid.rows.tracks.iter().map(|track| track.flexible).sum();
        let share_again = content_block != intrinsic_content_block || factors < 1.0;
        if share_again && !space.has_block_fragmentation() {
            for (track, size) in grid.rows.tracks.iter_mut().zip(inflexible_sizes) {
                track.base = size;
            }
        }
        if share_again || space.has_block_fragmentation() {
            distribute_flexible_tracks(&mut grid.rows.tracks, content_block, row_gap);
        }
    }

    let row_positions = if let Some(axis) = inherited_rows.filter(|axis| axis.is_sized()) {
        axis.positions(&mut grid.rows.tracks, edges(false))
    } else {
        let (initial, between) = align_tracks_in_container(
            content_position(style.align_content, writing_direction, false),
            content_block,
            &mut grid.rows.tracks,
            row_gap,
        );
        TrackPositions::new(&grid.rows.tracks, initial, row_gap + between)
    };
    let areas = |item: &GridItem| {
        (
            column_positions.area(item.column_start, item.column_span),
            row_positions.area(item.row_start, item.row_span),
        )
    };
    let layout_child = |item: &GridItem, subgrid| {
        let ((_, inline), (_, block)) = areas(item);
        let text = grid.text.of(item.node_id);
        layout_grid_child(
            doc,
            item.node_id,
            text,
            space,
            style,
            (inline, block),
            subgrid,
        )
    };
    // The items that are no subgrids come first, for the baselines that they
    // share with the items of subgrids.
    let mut laid_out = item_fragments::ItemFragments::new(grid.items.len());
    for (index, item) in grid.items.iter().enumerate() {
        if self::subgrid::subgridded_axes(doc, item.node_id) == (false, false) {
            let ((_, area_inline), _) = areas(item);
            let margins = grid.margins(item.node_id, area_inline);
            laid_out.push(index, layout_child(item, None), margins);
        }
    }
    if inherited_columns.is_none() {
        column_baselines = grid.final_baselines(&column_baselines, true, &laid_out);
    }
    if inherited_rows.is_none() {
        row_baselines = grid.final_baselines(&row_baselines, false, &laid_out);
    }
    let sized_columns = SizedAxis {
        positions: &column_positions,
        baselines: &column_baselines,
    };
    let sized_rows = SizedAxis {
        positions: &row_positions,
        baselines: &row_baselines,
    };
    let mut item_fragments = laid_out.finish(&grid.items, |item| {
        layout_child(
            item,
            grid.subgrid_space(item, Some(sized_columns), Some(sized_rows), None),
        )
    });

    let physical_size =
        logical_box.physical_size(LogicalSize::new(container_inline, container_block));
    let converter = WritingModeConverter::new(writing_direction, physical_size);
    let content_origin = LogicalOffset::new(
        logical_border.inline_start
            + logical_padding.inline_start
            + logical_scrollbars.inline_start,
        logical_border.block_start + logical_padding.block_start + logical_scrollbars.block_start,
    );
    let mut fragment = Fragment::new_box(node_id, physical_size);
    fragment.element_scrollbars = element_scrollbars;
    fragment.border = border;
    fragment.padding = padding;
    if let (Some(inline), Some(block)) = (column_positions.extent(), row_positions.extent()) {
        fragment.grid_tracks = Some(converter.to_physical_rect(LogicalRect::new(
            LogicalOffset::new(
                content_origin.inline_offset + inline.0,
                content_origin.block_offset + block.0,
            ),
            LogicalSize::new(inline.1, block.1),
        )));
    }

    for (item, child) in grid.items.iter().zip(&mut item_fragments) {
        let child_style = &doc.node(item.node_id).style;
        let (column_start, area_inline) =
            column_positions.area(item.column_start, item.column_span);
        let (row_start, area_block) = row_positions.area(item.row_start, item.row_span);
        let child_logical_box = crate::ResolvedLogicalBox::from_style(child_style);
        let ItemSpace {
            margins: logical_margins,
            available_inline,
            available_block,
            justify,
            align,
            stretch_block,
            ..
        } = ItemSpace::new(
            doc,
            item.node_id,
            writing_direction,
            style,
            (area_inline, area_block),
        );
        let [auto_inline_start, auto_inline_end, auto_block_start, auto_block_end] =
            auto_margins(child_style, writing_direction);
        let stretched_block_extent = stretch_block.then_some(child.size.height);
        if space.has_block_fragmentation() && writing_direction.is_horizontal() {
            crate::block::apply_forced_descendant_offsets_at(
                child,
                doc,
                space.fragmentainer_block_size,
                content_origin.block_offset + row_start,
            );
            // Forced descendants extend the item's scrollable/ink overflow,
            // not the border box that `align-self: stretch` resolved from its
            // grid area. Keeping the inflated fragment size here causes the
            // item's background to be cloned into later fragmentainers and
            // overlap the next row's background at fractional device scales.
            if let Some(extent) = stretched_block_extent {
                child.size.height = extent;
            }
        }
        if space.has_block_fragmentation()
            && writing_direction.is_horizontal()
            && child_logical_box.sizes.block_size.is_auto()
        {
            if let Some(fragmented_extent) = fragment_inline_content(
                child,
                space.fragmentainer_block_size,
                content_origin.block_offset + row_start,
            ) {
                if !stretch_block {
                    child.size.height = child.size.height.max_of(fragmented_extent);
                }
            }
        }
        let child_logical = converter.to_logical_size(child.size);
        if space.has_block_fragmentation() && writing_direction.is_horizontal() {
            child.decoration_paint_block_size = Some(child.size.height);
        }
        let inline_free = available_inline - child_logical.inline_size;
        let block_free = available_block - child_logical.block_size;
        let inline_auto_count = usize::from(auto_inline_start) + usize::from(auto_inline_end);
        let block_auto_count = usize::from(auto_block_start) + usize::from(auto_block_end);
        let inline_auto_share = if inline_auto_count > 0 {
            inline_free.clamp_negative_to_zero() / inline_auto_count as i32
        } else {
            LayoutUnit::zero()
        };
        let block_auto_share = if block_auto_count > 0 {
            block_free.clamp_negative_to_zero() / block_auto_count as i32
        } else {
            LayoutUnit::zero()
        };
        // Where a baseline-aligned item goes in its area, without its margin.
        let baseline_shift = |item: &GridItem, child: &Fragment, columns: bool| {
            let baseline = grid.item_baseline(item, columns)?;
            let (groups, start, span, area, size, before, after) = if columns {
                (
                    &column_baselines,
                    item.column_start,
                    item.column_span,
                    area_inline,
                    child_logical.inline_size,
                    logical_margins.inline_start,
                    logical_margins.inline_end,
                )
            } else {
                (
                    &row_baselines,
                    item.row_start,
                    item.row_span,
                    area_block,
                    child_logical.block_size,
                    logical_margins.block_start,
                    logical_margins.block_end,
                )
            };
            let group = groups.group(baseline.group, start, start + span)?;
            let distance = item_baselines(
                doc,
                style,
                child,
                columns == writing_direction.is_horizontal(),
                self::subgrid::runs_forward(writing_direction, columns),
            )
            .distance(baseline);
            Some(match baseline.group {
                BaselineKind::First => group - before - distance,
                BaselineKind::Last => area - size - before - after - (group - after - distance),
            })
        };
        let inline_offset = column_start
            + logical_margins.inline_start
            + if auto_inline_start {
                inline_auto_share
            } else if let Some(shift) = baseline_shift(item, child, true) {
                shift
            } else if inline_auto_count == 0 {
                item_alignment_offset(justify, inline_free, child_style.justify_self.overflow)
            } else {
                LayoutUnit::zero()
            };
        let block_offset = row_start
            + logical_margins.block_start
            + if auto_block_start {
                block_auto_share
            } else if let Some(shift) = baseline_shift(item, child, false) {
                shift
            } else if block_auto_count == 0 {
                item_alignment_offset(align, block_free, child_style.align_self.overflow)
            } else {
                LayoutUnit::zero()
            };
        child.offset = converter.to_physical_offset(
            LogicalOffset::new(
                content_origin.inline_offset + inline_offset,
                content_origin.block_offset + block_offset,
            ),
            child.size,
        );
        child.margin = crate::block::resolve_margins(child_style, area_inline);
        crate::relative::apply_relative_offset(child, child_style, area_inline, area_block);
    }
    let mut descendant_oof_candidates = Vec::new();
    (fragment.first_baseline, fragment.last_baseline) =
        container_baselines(doc, &grid, &item_fragments, node_id, physical_size);
    for child in &mut item_fragments {
        for mut candidate in std::mem::take(&mut child.oof_candidates) {
            // A right-to-left block reports the static position of its own
            // child from its inline-start side; this grid needs the left one.
            let item_style = &doc.node(child.node_id).style;
            if doc.node(candidate.node_id).parent == child.node_id
                && item_style.display == Display::Block
                && item_style.writing_mode.is_horizontal()
                && item_style.direction == div_style::Direction::Rtl
            {
                let border = resolve_border(item_style);
                candidate.static_position.left =
                    child.size.width - border.right + border.left - candidate.static_position.left;
            }
            candidate.static_position.left = candidate.static_position.left + child.offset.left;
            candidate.static_position.top = candidate.static_position.top + child.offset.top;
            descendant_oof_candidates.push(candidate);
        }
    }
    fragment.children = item_fragments.into();

    let is_root = node_id == doc.root();
    let establishes_cb = style.position.is_positioned()
        || is_root
        || style.has_transform_containing_block()
        || style.has_layout_containment()
        || doc.anonymous_absolute_container(node_id);
    let captures_fixed = is_root
        || style.has_transform_containing_block()
        || style.has_layout_containment()
        || doc.anonymous_fixed_container(node_id);
    // The padding box in the coordinates of the track offsets.
    let inline_padding_box = (
        logical_border.inline_start + logical_scrollbars.inline_start
            - content_origin.inline_offset,
        container_inline
            - logical_border.inline_end
            - logical_scrollbars.inline_end
            - content_origin.inline_offset,
    );
    let block_padding_box = (
        logical_border.block_start + logical_scrollbars.block_start - content_origin.block_offset,
        container_block
            - logical_border.block_end
            - logical_scrollbars.block_end
            - content_origin.block_offset,
    );
    // The containing block of a box this container holds: its grid area, or
    // the padding box on every side where its placement is `auto`.
    let positioned_grid_area = |child_id: NodeId| {
        let child_style = &doc.node(child_id).style;
        let lines = |axis: &template::AxisTracks, placement| {
            let before = axis.before as i64;
            let last = axis.tracks.len() as i64 - before;
            let (start, end) = axis.lines.positioned(placement, -before, last);
            let index = |line: Option<i64>| line.map(|line| (line + before) as usize);
            (index(start), index(end))
        };
        let columns = lines(&grid.columns, &child_style.grid_column);
        let rows = lines(&grid.rows, &child_style.grid_row);
        // Chromium 147 leaves the scrollbars out of the padding box only for
        // a box without any line of its own.
        let placed = [columns.0, columns.1, rows.0, rows.1]
            .iter()
            .any(Option::is_some);
        let padding_box = |edges: (LayoutUnit, LayoutUnit), start, end| {
            if placed {
                (edges.0 - start, edges.1 + end)
            } else {
                edges
            }
        };
        let (inline_start, inline_size) = positioned_area(
            columns,
            &column_positions,
            padding_box(
                inline_padding_box,
                logical_scrollbars.inline_start,
                logical_scrollbars.inline_end,
            ),
        );
        let (block_start, block_size) = positioned_area(
            rows,
            &row_positions,
            padding_box(
                block_padding_box,
                logical_scrollbars.block_start,
                logical_scrollbars.block_end,
            ),
        );
        (
            LogicalOffset::new(inline_start, block_start),
            LogicalSize::new(inline_size, block_size),
        )
    };
    // Where a child of the container would be if it were not positioned. In a
    // container that is an absolute containing block, Chromium 147 aligns the
    // child in the area above; in any other one, in the content box.
    let static_geometry = |child_id: NodeId| {
        let child_style = &doc.node(child_id).style;
        let (area_offset, area_size) = if establishes_cb || captures_fixed {
            positioned_grid_area(child_id)
        } else {
            (
                LogicalOffset::zero(),
                LogicalSize::new(content_inline, content_block),
            )
        };
        let justify = item_alignment(child_style, style, writing_direction, true, false);
        let align = item_alignment(child_style, style, writing_direction, false, false);
        let edge = |position| match position {
            ItemPosition::Center => StaticPositionEdge::Center,
            ItemPosition::End | ItemPosition::LastBaseline => StaticPositionEdge::End,
            _ => StaticPositionEdge::Start,
        };
        let justify_edge = edge(justify);
        let align_edge = edge(align);
        let edge_offset = |edge, size| match edge {
            StaticPositionEdge::Start => LayoutUnit::zero(),
            StaticPositionEdge::Center => size / 2,
            StaticPositionEdge::End => size,
        };
        // The static-position carrier names the margin-box edge represented
        // by its coordinate, so place the anchor at the selected edge.
        let static_position = converter.to_physical_offset(
            LogicalOffset::new(
                content_origin.inline_offset
                    + area_offset.inline_offset
                    + edge_offset(justify_edge, area_size.inline_size),
                content_origin.block_offset
                    + area_offset.block_offset
                    + edge_offset(align_edge, area_size.block_size),
            ),
            PhysicalSize::zero(),
        );
        if writing_direction.is_horizontal() {
            (static_position, justify_edge, align_edge)
        } else {
            (static_position, align_edge, justify_edge)
        }
    };

    // The container also holds positioned descendants that bubbled out of its
    // items and positioned children. Their placement properties choose their
    // grid area as a child's do; their static position is their own parent's.
    let capture = |candidate: &mut OutOfFlowCandidate| {
        let captures = if candidate.style.position == div_style::Position::Fixed {
            captures_fixed
        } else {
            establishes_cb
        };
        if !captures || !crate::out_of_flow::held_by(doc, node_id, candidate.node_id) {
            return false;
        }
        let (area_offset, area_size) = positioned_grid_area(candidate.node_id);
        let physical_area = logical_box.physical_size(area_size);
        candidate.containing_block_offset = converter.to_physical_offset(
            LogicalOffset::new(
                content_origin.inline_offset + area_offset.inline_offset,
                content_origin.block_offset + area_offset.block_offset,
            ),
            physical_area,
        );
        candidate.containing_block_node = node_id;
        candidate.containing_block_size = physical_area;
        candidate.containing_block_border = BoxStrut::zero();
        candidate.containing_block_direction = style.direction;
        true
    };

    let mut candidates = descendant_oof_candidates;
    for child_id in grid
        .children
        .iter()
        .copied()
        .filter(|child| doc.node(*child).style.position.is_absolutely_positioned())
    {
        let (static_position, horizontal_edge, vertical_edge) = static_geometry(child_id);
        candidates.push(OutOfFlowCandidate {
            node_id: child_id,
            style: doc.node(child_id).style.clone(),
            static_position,
            static_position_horizontal_edge: horizontal_edge,
            static_position_vertical_edge: vertical_edge,
            containing_block_offset: PhysicalOffset::zero(),
            containing_block_node: NodeId::NONE,
            containing_block_size: PhysicalSize::zero(),
            containing_block_border: BoxStrut::zero(),
            containing_block_direction: style.direction,
            static_position_direction: style.direction,
            has_inline_containing_block: false,
            inline_containing_block_node: None,
        });
    }
    let mut held = Vec::new();
    for mut candidate in candidates {
        if capture(&mut candidate) {
            held.push(candidate);
        } else {
            fragment.oof_candidates.push(candidate);
        }
    }
    let positioned = layout_held_children(doc, held, &mut fragment.oof_candidates, capture);
    fragment.children.extend(positioned);

    overflow_from_children(doc, &mut fragment);
    fragment
}

/// Grid min/max-content contributions used by sizing, flex, abspos, and
/// atomic-inline layout. This path never invokes layout on the container
/// itself, which prevents cyclic Grid/block intrinsic probing.
pub(crate) fn compute_grid_intrinsic_sizes_with_layout(
    doc: &dyn LayoutDocument,
    node_id: NodeId,
) -> IntrinsicSizes {
    let style = &doc.node(node_id).style;
    let border = resolve_border(style);
    let padding = resolve_padding(style, LayoutUnit::zero());
    let writing_direction = style.direction.writing_direction(style.writing_mode);
    let logical_border = border.to_logical(writing_direction);
    let logical_padding = padding.to_logical(writing_direction);
    let logical_scrollbars =
        crate::scrollbars::intrinsic_insets(doc, node_id).to_logical(writing_direction);
    let bp_inline = logical_border.inline_sum()
        + logical_padding.inline_sum()
        + logical_scrollbars.inline_sum();
    let bp_block =
        logical_border.block_sum() + logical_padding.block_sum() + logical_scrollbars.block_sum();
    let sizes = crate::ResolvedLogicalBox::from_style(style).sizes;
    let subgrid = measured_subgrid(node_id);
    let gap = |own: &Option<Length>, inherited: Option<&self::subgrid::InheritedAxis>| {
        let size = resolve_gap(own, LayoutUnit::zero());
        inherited.map_or(size, |axis| axis.gap(own.is_some().then_some(size)))
    };
    let column_gap = gap(
        &style.column_gap,
        subgrid
            .as_ref()
            .and_then(|subgrid| subgrid.columns.as_ref()),
    );
    let row_gap = gap(
        &style.row_gap,
        subgrid.as_ref().and_then(|subgrid| subgrid.rows.as_ref()),
    );
    let block_space = definite_sizes(
        [sizes.block_size, sizes.min_block_size, sizes.max_block_size],
        INDEFINITE_SIZE,
        bp_block,
        logical_scrollbars.block_sum(),
        style.box_sizing,
    );
    let mut grid = Grid::new(
        doc,
        node_id,
        style,
        AxisSpace {
            repeat: self::ratio::repeat_space(
                style,
                // The intrinsic size replaces the preferred size.
                definite_sizes(
                    [
                        &Length::auto(),
                        sizes.min_inline_size,
                        sizes.max_inline_size,
                    ],
                    INDEFINITE_SIZE,
                    bp_inline,
                    logical_scrollbars.inline_sum(),
                    style.box_sizing,
                ),
                block_space,
                bp_inline,
                bp_block,
            ),
            axis: Axis {
                gap: column_gap,
                percentage_base: INDEFINITE_SIZE,
            },
        },
        AxisSpace {
            repeat: block_space,
            axis: Axis {
                gap: row_gap,
                percentage_base: INDEFINITE_SIZE,
            },
        },
        subgrid.as_deref(),
    );
    let mut measure = Measure::new(None);
    let known_rows = TrackPositions::before_sizing(&grid.rows.tracks, row_gap);
    let all_known = grid.rows.tracks.iter().all(|track| track.is_definite());
    let no_baselines = TrackBaselines::default();
    let mut size = |columns: bool, constraint: SizingConstraint| {
        let rows = known_rows.as_ref().filter(|_| columns);
        let other = rows.map(|positions| SizedAxis {
            positions,
            baselines: &no_baselines,
        });
        let kept = (grid.columns.tracks.clone(), grid.rows.tracks.clone());
        grid.size_axis(columns, other, constraint, &mut measure);
        if columns && !all_known && grid.columns_need_rows() {
            // The rows get sizes in these columns, and the columns are sized
            // once more with them (CSS Grid 2, section 12.1).
            let positions =
                TrackPositions::new(&grid.columns.tracks, LayoutUnit::zero(), column_gap);
            let sized = SizedAxis {
                positions: &positions,
                baselines: &no_baselines,
            };
            let block_size = if block_space.available.is_indefinite() {
                SizingConstraint::Indefinite
            } else {
                SizingConstraint::Definite(block_space.available)
            };
            grid.size_axis(false, Some(sized), block_size, &mut measure);
            let (initial, between) = if block_space.available.is_indefinite() {
                (LayoutUnit::zero(), LayoutUnit::zero())
            } else {
                align_tracks_in_container(
                    content_position(style.align_content, writing_direction, false),
                    block_space.available,
                    &mut grid.rows.tracks,
                    row_gap,
                )
            };
            let positions = TrackPositions::new(&grid.rows.tracks, initial, row_gap + between);
            grid.columns.tracks.clone_from(&kept.0);
            let sized = SizedAxis {
                positions: &positions,
                baselines: &no_baselines,
            };
            grid.size_axis(true, Some(sized), constraint, &mut measure);
        }
        let (tracks, gap) = if columns {
            (&grid.columns.tracks, column_gap)
        } else {
            (&grid.rows.tracks, row_gap)
        };
        let used = tracks_used_size(tracks, gap);
        (grid.columns.tracks, grid.rows.tracks) = kept;
        used
    };
    IntrinsicSizes {
        min_content_inline_size: size(true, SizingConstraint::MinContent) + bp_inline,
        max_content_inline_size: size(true, SizingConstraint::MaxContent) + bp_inline,
        min_content_block_size: size(false, SizingConstraint::MinContent) + bp_block,
        max_content_block_size: size(false, SizingConstraint::MaxContent) + bp_block,
    }
}

/// The contributions of the items of `node_id`, a subgrid, to the columns of
/// its parent grid that it spans.
fn subgrid_column_contributions(
    doc: &dyn LayoutDocument,
    node_id: NodeId,
    subgrid: &SubgridSpace,
) -> Vec<self::contribution::Contribution> {
    let Some(inherited) = &subgrid.columns else {
        return Vec::new();
    };
    let style = &doc.node(node_id).style;
    let own_gap =
        |gap: &Option<Length>| gap.is_some().then(|| resolve_gap(gap, LayoutUnit::zero()));
    let unlimited = |gap| AxisSpace {
        repeat: RepeatSpace {
            available: INDEFINITE_SIZE,
            minimum: None,
            maximum: None,
        },
        axis: Axis {
            gap,
            percentage_base: INDEFINITE_SIZE,
        },
    };
    let row_gap = own_gap(&style.row_gap).unwrap_or(LayoutUnit::zero());
    let grid = Grid::new(
        doc,
        node_id,
        style,
        unlimited(inherited.gap(own_gap(&style.column_gap))),
        unlimited(
            subgrid
                .rows
                .as_ref()
                .map_or(row_gap, |axis| axis.gap(own_gap(&style.row_gap))),
        ),
        Some(subgrid),
    );
    let contributions = grid.contributions(true, None, &mut Measure::new(None));
    let scrollbars = crate::scrollbars::intrinsic_insets(doc, node_id)
        .to_logical(style.direction.writing_direction(style.writing_mode));
    inherited.to_parent(
        contributions,
        subgrid_edges(
            style,
            true,
            LayoutUnit::zero(),
            scrollbars,
            own_gap(&style.column_gap),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::template::Track;
    use super::track_sizing::grow_base_sizes_to_limits;
    use super::*;
    use div_dom::ElementTag;
    use div_style::{
        BreakValue, ContentAlignment, Display, GridTrackBreadth, GridTrackComponent, GridTrackList,
        GridTrackSize,
    };

    fn fixed_track(px: f32) -> Track {
        Track::new(
            GridTrackSize::Breadth(GridTrackBreadth::Length(Length::px(px))),
            INDEFINITE_SIZE,
            false,
        )
    }

    fn auto_track(base: i32) -> Track {
        let mut track = Track::new(
            GridTrackSize::Breadth(GridTrackBreadth::Auto),
            LayoutUnit::from_i32(500),
            false,
        );
        track.base = LayoutUnit::from_i32(base);
        track
    }

    #[test]
    fn maximize_fills_the_smallest_growth_potential_first_then_auto_tracks_stretch() {
        // Two `auto` columns at their min-content bases of 50px, with
        // max-content growth limits of 100px and 300px, in 500px. Blink's
        // MaximizeTracks gives the first track 50px and the second 250px;
        // StretchAutoTracks then splits the last 100px equally.
        let mut tracks = vec![auto_track(50), auto_track(50)];
        let limits = [LayoutUnit::from_i32(100), LayoutUnit::from_i32(300)];
        grow_base_sizes_to_limits(
            &mut tracks,
            &limits,
            LayoutUnit::from_i32(500),
            LayoutUnit::zero(),
        );
        assert_eq!(tracks[0].base, LayoutUnit::from_i32(100));
        assert_eq!(tracks[1].base, LayoutUnit::from_i32(300));
        align_tracks_in_container(
            ContentAlignment::default(),
            LayoutUnit::from_i32(500),
            &mut tracks,
            LayoutUnit::zero(),
        );
        assert_eq!(tracks[0].base, LayoutUnit::from_i32(150));
        assert_eq!(tracks[1].base, LayoutUnit::from_i32(350));
    }

    #[test]
    fn stretched_auto_tracks_keep_the_remainder_of_the_free_space() {
        // 3/64px free over two `auto` tracks: Blink's
        // DistributeExtraSpaceToSetsEqually gives the first 1/64px and the
        // last the remaining 2/64px, so the tracks fill the container.
        let mut tracks = vec![auto_track(50), auto_track(50)];
        let available = LayoutUnit::from_i32(100) + LayoutUnit::from_raw(3);
        align_tracks_in_container(
            ContentAlignment::default(),
            available,
            &mut tracks,
            LayoutUnit::zero(),
        );
        assert_eq!(
            tracks[0].base,
            LayoutUnit::from_i32(50) + LayoutUnit::from_raw(1)
        );
        assert_eq!(
            tracks[1].base,
            LayoutUnit::from_i32(50) + LayoutUnit::from_raw(2)
        );
    }

    #[test]
    fn maximize_stops_at_the_free_space() {
        let mut tracks = vec![auto_track(50), auto_track(50)];
        let limits = [LayoutUnit::from_i32(100), LayoutUnit::from_i32(300)];
        grow_base_sizes_to_limits(
            &mut tracks,
            &limits,
            LayoutUnit::from_i32(180),
            LayoutUnit::zero(),
        );
        // 80px free: 40px each, under both limits.
        assert_eq!(tracks[0].base, LayoutUnit::from_i32(90));
        assert_eq!(tracks[1].base, LayoutUnit::from_i32(90));
    }

    #[test]
    fn forced_break_clearance_does_not_expand_an_ending_grid_area() {
        let mut doc = Document::new();
        let first = doc.create_node(ElementTag::Div);
        let second = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(second, |style| style.break_before = BreakValue::Column);
        let items = vec![
            GridItem {
                node_id: first,
                source_index: 0,
                column_start: 0,
                column_span: 1,
                row_start: 0,
                row_span: 1,
            },
            GridItem {
                node_id: second,
                source_index: 1,
                column_start: 0,
                column_span: 1,
                row_start: 1,
                row_span: 1,
            },
        ];
        let mut rows = vec![fixed_track(50.0), fixed_track(100.0)];

        apply_row_fragmentation_breaks(
            &doc,
            &items,
            &mut rows,
            LayoutUnit::zero(),
            LayoutUnit::from_i32(100),
        );

        assert_eq!(rows[0].base, LayoutUnit::from_i32(100));
        assert_eq!(rows[0].fragmentation_clearance, LayoutUnit::from_i32(50));
        let positions = TrackPositions::new(&rows, LayoutUnit::zero(), LayoutUnit::zero());
        assert_eq!(
            positions.area(0, 1),
            (LayoutUnit::zero(), LayoutUnit::from_i32(50),)
        );
        assert_eq!(
            positions.area(1, 1),
            (LayoutUnit::from_i32(100), LayoutUnit::from_i32(100),)
        );
        assert_eq!(
            positions.area(0, 2),
            (LayoutUnit::zero(), LayoutUnit::from_i32(200),)
        );
    }

    #[test]
    fn forced_descendant_overflow_does_not_expand_a_stretched_grid_item() {
        let mut doc = Document::new();
        let grid = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(grid, |style| {
            style.display = Display::Grid;
            style.width = Length::px(50.0);
            style.grid_template_rows = GridTrackList::Tracks(vec![GridTrackComponent::Track(
                GridTrackSize::Breadth(GridTrackBreadth::Length(Length::px(50.0))),
            )]);
        });
        doc.append_child(doc.root(), grid);

        let item = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(item, |style| style.display = Display::Block);
        doc.append_child(grid, item);
        let first = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(first, |style| {
            style.display = Display::Block;
            style.height = Length::px(25.0);
            style.break_after = BreakValue::Column;
        });
        doc.append_child(item, first);
        let second = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(second, |style| {
            style.display = Display::Block;
            style.height = Length::px(25.0);
        });
        doc.append_child(item, second);

        let mut space = ConstraintSpace::for_block_child(
            LayoutUnit::from_i32(50),
            LayoutUnit::from_i32(600),
            LayoutUnit::from_i32(50),
            LayoutUnit::from_i32(600),
            false,
        );
        space.fragmentainer_block_size = LayoutUnit::from_i32(100);
        let fragment = crate::block::block_layout_with_layout(&doc, grid, &space);
        let item_fragment = fragment
            .children
            .iter()
            .find(|child| child.node_id == item)
            .expect("stretched grid item");

        assert_eq!(item_fragment.size.height, LayoutUnit::from_i32(50));
        assert_eq!(
            item_fragment.children[1].offset.top,
            LayoutUnit::from_i32(100)
        );
    }
}

// Public entry points retain the original native Document signatures.
pub fn grid_layout(doc: &Document, node_id: NodeId, space: &ConstraintSpace) -> Fragment {
    grid_layout_with_layout(doc, node_id, space)
}

pub fn compute_grid_intrinsic_sizes(doc: &Document, node_id: NodeId) -> IntrinsicSizes {
    compute_grid_intrinsic_sizes_with_layout(doc, node_id)
}
