//! CSS table formatting model.
//!
//! Upstream source referenced by this file (ledger L0080): Chromium 147.0.7727.50
//! `third_party/blink/renderer/core/layout/table/table_borders.cc`.
//!
//! The table algorithm owns structural fixup, track measurement, spanning-cell
//! placement, row baselines, captions, and the layered column/section/row/cell
//! fragment tree.  It intentionally consumes typed DOM/style data only; HTML
//! parsing and CSS grammar remain porter responsibilities.

use crate::anonymous_cells::{forget_anonymous_cell, AnonymousCellsContext};
use crate::layout_context::LayoutDocument;
use div_dom::{Document, ElementTag, NodeId};
use div_geometry::{
    BoxStrut, LayoutUnit, LengthType, LogicalOffset, LogicalRect, LogicalSize, PhysicalOffset,
    PhysicalRect, PhysicalSize, WritingDirectionMode, WritingModeConverter, INDEFINITE_SIZE,
};
use div_style::{
    BorderCollapse, BoxSizing, CaptionSide, Display, TableLayout, VerticalAlign, Visibility,
};

use crate::block::{
    algorithm_box_from_logical_strut, block_layout_with_layout, normalize_multicol_child_outer_box,
    project_logical_fragment_tree_to_physical, resolve_border, resolve_margins, resolve_padding,
};
use crate::constraint_space::ConstraintSpace;
use crate::fragment::{
    Fragment, FragmentBoxOwnership, FragmentTablePart, TableColumnBackgroundPositioning,
};
use crate::fragment_changes::FragmentChanges;
use crate::intrinsic_sizing::{
    compute_intrinsic_block_sizes_with_layout, compute_intrinsic_block_sizes_with_used_border,
    compute_intrinsic_inline_sizes_with_layout, IntrinsicSizes,
};
use crate::length_resolver::resolve_length;
use crate::out_of_flow::OutOfFlowCandidate;
use crate::resolved_table_borders::{
    locate_cell, CollapsedBorders, CollapsedGrid, ColumnTrack, FragmentRows, GridArea,
    GridDimensions, RowTrack, TableBox, TableBoxKind,
};
use crate::table_columns::{
    distribute, distribute_fixed, fixed_min_width, include_cell, include_spanning_cell,
    limit_percentages, max_width, max_width_with_percentages, min_width, Column, FixedColumn,
};
use crate::table_rows::{grow_rows, Row};

#[derive(Clone)]
struct TableRow {
    node_id: NodeId,
    group_id: Option<NodeId>,
    // Identity of the structural section after anonymous table fixup. Direct
    // row runs use their first source node; an intervening structural box
    // ends that run even when both adjacent groups have group_id == None.
    section_id: NodeId,
    cells: Vec<NodeId>,
    anonymous: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct CellSlot {
    node_id: NodeId,
    row: usize,
    pub(crate) column: usize,
    row_span: usize,
    /// How many columns of the grid the cell is in.
    pub(crate) column_span: usize,
    /// How many it says it is in; the grid has no unused ones.
    colspan: usize,
}

#[derive(Clone, Copy)]
pub(crate) struct ColumnSource {
    node_id: NodeId,
    pub(crate) start: usize,
    pub(crate) span: usize,
}

#[derive(Default)]
pub(crate) struct TableModel {
    captions: Vec<NodeId>,
    pub(crate) columns: Vec<NodeId>,
    pub(crate) column_sources: Vec<ColumnSource>,
    pub(crate) column_group_sources: Vec<ColumnSource>,
    rows: Vec<TableRow>,
}

#[derive(Clone, Copy, Default)]
struct TrackContribution {
    min: LayoutUnit,
    max: LayoutUnit,
}

fn logical_inline_length<'a>(
    style: &'a div_style::ComputedStyle,
    writing_direction: WritingDirectionMode,
) -> &'a div_geometry::Length {
    if writing_direction.is_horizontal() {
        &style.width
    } else {
        &style.height
    }
}

fn logical_min_inline_length<'a>(
    style: &'a div_style::ComputedStyle,
    writing_direction: WritingDirectionMode,
) -> &'a div_geometry::Length {
    if writing_direction.is_horizontal() {
        &style.min_width
    } else {
        &style.min_height
    }
}

fn logical_max_inline_length<'a>(
    style: &'a div_style::ComputedStyle,
    writing_direction: WritingDirectionMode,
) -> &'a div_geometry::Length {
    if writing_direction.is_horizontal() {
        &style.max_width
    } else {
        &style.max_height
    }
}

fn logical_block_length<'a>(
    style: &'a div_style::ComputedStyle,
    writing_direction: WritingDirectionMode,
) -> &'a div_geometry::Length {
    if writing_direction.is_horizontal() {
        &style.height
    } else {
        &style.width
    }
}

fn logical_min_block_length<'a>(
    style: &'a div_style::ComputedStyle,
    writing_direction: WritingDirectionMode,
) -> &'a div_geometry::Length {
    if writing_direction.is_horizontal() {
        &style.min_height
    } else {
        &style.min_width
    }
}

fn logical_max_block_length<'a>(
    style: &'a div_style::ComputedStyle,
    writing_direction: WritingDirectionMode,
) -> &'a div_geometry::Length {
    if writing_direction.is_horizontal() {
        &style.max_height
    } else {
        &style.max_width
    }
}

fn logical_box_strut(strut: BoxStrut, writing_direction: WritingDirectionMode) -> BoxStrut {
    if writing_direction.is_horizontal() {
        strut
    } else {
        algorithm_box_from_logical_strut(strut.to_logical(writing_direction))
    }
}

// Horizontal table descendants already store physical cell geometry. The
// vertical algorithm is projected as a tree later, so reverse only horizontal
// RTL positions here, from the logical inline origin of the owning box.
fn table_part_inline_offset(
    logical_offset: LayoutUnit,
    part_inline_size: LayoutUnit,
    owner_inline_size: LayoutUnit,
    writing_direction: WritingDirectionMode,
) -> LayoutUnit {
    if writing_direction.is_horizontal() && writing_direction.is_rtl() {
        owner_inline_size - logical_offset - part_inline_size
    } else {
        logical_offset
    }
}

fn logical_border(
    style: &div_style::ComputedStyle,
    writing_direction: WritingDirectionMode,
) -> BoxStrut {
    logical_box_strut(resolve_border(style), writing_direction)
}

fn logical_padding(
    style: &div_style::ComputedStyle,
    base: LayoutUnit,
    writing_direction: WritingDirectionMode,
) -> BoxStrut {
    logical_box_strut(resolve_padding(style, base), writing_direction)
}

fn logical_margins(
    style: &div_style::ComputedStyle,
    base: LayoutUnit,
    writing_direction: WritingDirectionMode,
) -> BoxStrut {
    logical_box_strut(resolve_margins(style, base), writing_direction)
}

fn row_owns_authored_element_box(doc: &dyn LayoutDocument, row: &TableRow) -> bool {
    !row.anonymous
        && doc.node(row.node_id).tag != ElementTag::Text
        && doc.node(row.node_id).style.display == Display::TableRow
}

fn is_authored_row_group(doc: &dyn LayoutDocument, node_id: NodeId) -> bool {
    doc.node(node_id).tag != ElementTag::Text
        && matches!(
            doc.node(node_id).style.display,
            Display::TableRowGroup | Display::TableHeaderGroup | Display::TableFooterGroup
        )
}

/// White space CSS collapses; a no-break space is content.
pub(crate) fn is_css_space(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\n' | '\r' | '\x0c')
}

/// White space between table parts, which makes no anonymous cell
/// (CSS Tables 3, section 2.2 "Fixup", step 1).
pub(crate) fn is_space_between_parts(doc: &dyn LayoutDocument, node: NodeId) -> bool {
    let node = doc.node(node);
    node.tag == ElementTag::Text
        && node
            .text
            .as_deref()
            .is_some_and(|text| text.chars().all(is_css_space))
}

fn collect_row_cells(doc: &dyn LayoutDocument, row_id: NodeId, cells: &mut Vec<NodeId>) {
    if row_is_one_cell(doc, row_id) {
        cells.push(row_id);
        return;
    }
    collect_cells_of(doc, row_id, cells);
}

/// Whether a row carries the one cell in it.
///
/// Consecutive children of a row that are no cells share one anonymous cell
/// (CSS 2.2, section 17.2.1, rule 2.1). When that is all the row holds, the
/// row stands for the cell, as a row group does.
pub(crate) fn row_is_one_cell(doc: &dyn LayoutDocument, row_id: NodeId) -> bool {
    let mut boxes = 0;
    for child in doc.children(row_id) {
        let display = doc.node(child).style.display;
        if display == Display::None || is_space_between_parts(doc, child) {
            continue;
        }
        if display.is_table_part() || display == Display::Contents {
            return false;
        }
        boxes += 1;
    }
    boxes > 1
}

/// Whether a row group carries the one cell in it: a run of improper children
/// is wrapped together in one anonymous cell, not converted into one cell per
/// DOM node. In particular, `<br>` remains an inline forced break inside that
/// cell and therefore contributes another row of line boxes.
pub(crate) fn group_is_one_cell(doc: &dyn LayoutDocument, group_id: NodeId) -> bool {
    doc.children(group_id).nth(1).is_some()
        && doc.children(group_id).all(|child| {
            let display = doc.node(child).style.display;
            display == Display::None || !display.is_table_part()
        })
}

fn collect_cells_of(doc: &dyn LayoutDocument, row_id: NodeId, cells: &mut Vec<NodeId>) {
    for child in doc.children(row_id) {
        let display = doc.node(child).style.display;
        if display == Display::None || is_space_between_parts(doc, child) {
            continue;
        }
        if display == Display::Contents {
            collect_cells_of(doc, child, cells);
        } else if display == Display::TableCell || !display.is_table_part() {
            cells.push(child);
        }
    }
}

fn collect_group_rows(
    doc: &dyn LayoutDocument,
    group_id: NodeId,
    rows: &mut Vec<TableRow>,
    captions: &mut Vec<NodeId>,
) {
    if group_is_one_cell(doc, group_id) {
        rows.push(TableRow {
            node_id: group_id,
            group_id: Some(group_id),
            section_id: group_id,
            cells: vec![group_id],
            anonymous: true,
        });
        return;
    }

    fn flush_anonymous(
        group_id: NodeId,
        rows: &mut Vec<TableRow>,
        anonymous_cells: &mut Vec<NodeId>,
    ) {
        if anonymous_cells.is_empty() {
            return;
        }
        rows.push(TableRow {
            node_id: group_id,
            group_id: Some(group_id),
            section_id: group_id,
            cells: std::mem::take(anonymous_cells),
            anonymous: true,
        });
    }

    fn visit(
        doc: &dyn LayoutDocument,
        group_id: NodeId,
        child: NodeId,
        rows: &mut Vec<TableRow>,
        captions: &mut Vec<NodeId>,
        anonymous_cells: &mut Vec<NodeId>,
    ) {
        let display = doc.node(child).style.display;
        if display == Display::None || is_space_between_parts(doc, child) {
            return;
        }
        if display == Display::Contents {
            for descendant in doc.children(child) {
                visit(doc, group_id, descendant, rows, captions, anonymous_cells);
            }
        } else if display == Display::TableCaption {
            // HTML parser fixup may leave a trailing caption inside an
            // implicit row group. It still generates a table-caption box at
            // the wrapper level.
            flush_anonymous(group_id, rows, anonymous_cells);
            captions.push(child);
        } else if display == Display::TableRow {
            flush_anonymous(group_id, rows, anonymous_cells);
            let mut cells = Vec::new();
            collect_row_cells(doc, child, &mut cells);
            rows.push(TableRow {
                node_id: child,
                group_id: Some(group_id),
                section_id: group_id,
                cells,
                anonymous: false,
            });
        } else if display == Display::TableCell || !display.is_table_part() {
            anonymous_cells.push(child);
        }
    }

    let mut anonymous_cells = Vec::new();
    for child in doc.children(group_id) {
        visit(doc, group_id, child, rows, captions, &mut anonymous_cells);
    }
    flush_anonymous(group_id, rows, &mut anonymous_cells);
}

fn html_column_span(node: &div_dom::NodeData) -> usize {
    // HTML span belongs to col/colgroup. Either can generate a CSS column
    // or column-group box; otherwise the span defaults to one.
    if matches!(
        node.tag,
        ElementTag::TableColumn | ElementTag::TableColumnGroup
    ) {
        node.table_col_span.max(1) as usize
    } else {
        1
    }
}

fn collect_columns(doc: &dyn LayoutDocument, node_id: NodeId, model: &mut TableModel) {
    let node = doc.node(node_id);
    if node.style.display == Display::None {
        return;
    }
    let start = model.columns.len();
    if node.style.display == Display::TableColumn {
        let span = html_column_span(node);
        model.columns.extend(std::iter::repeat_n(node_id, span));
        model.column_sources.push(ColumnSource {
            node_id,
            start,
            span,
        });
        return;
    }
    for child in doc.children(node_id) {
        collect_columns(doc, child, model);
    }
    if node.style.display == Display::TableColumnGroup {
        if start == model.columns.len() {
            let span = html_column_span(node);
            model.columns.extend(std::iter::repeat_n(node_id, span));
        }
        model.column_group_sources.push(ColumnSource {
            node_id,
            start,
            span: model.columns.len() - start,
        });
    }
}

fn collect_table_model(doc: &dyn LayoutDocument, table_id: NodeId) -> TableModel {
    let mut model = TableModel::default();
    let mut headers = Vec::new();
    let mut bodies = Vec::new();
    let mut footers = Vec::new();
    let mut anonymous_cells = Vec::new();
    let mut anonymous_section = None;
    let mut saw_header = false;
    let mut saw_footer = false;

    fn flush_anonymous_cells(
        table_id: NodeId,
        bodies: &mut Vec<TableRow>,
        anonymous_cells: &mut Vec<NodeId>,
        section_id: Option<NodeId>,
    ) {
        if anonymous_cells.is_empty() {
            return;
        }
        bodies.push(TableRow {
            node_id: table_id,
            group_id: None,
            section_id: section_id.expect("anonymous cell run has a section identity"),
            cells: std::mem::take(anonymous_cells),
            anonymous: true,
        });
    }

    fn visit(
        doc: &dyn LayoutDocument,
        table_id: NodeId,
        node_id: NodeId,
        model: &mut TableModel,
        headers: &mut Vec<TableRow>,
        bodies: &mut Vec<TableRow>,
        footers: &mut Vec<TableRow>,
        anonymous_cells: &mut Vec<NodeId>,
        anonymous_section: &mut Option<NodeId>,
        saw_header: &mut bool,
        saw_footer: &mut bool,
    ) {
        let display = doc.node(node_id).style.display;
        if display == Display::None || is_space_between_parts(doc, node_id) {
            return;
        }
        match display {
            Display::Contents => {
                for child in doc.children(node_id) {
                    visit(
                        doc,
                        table_id,
                        child,
                        model,
                        headers,
                        bodies,
                        footers,
                        anonymous_cells,
                        anonymous_section,
                        saw_header,
                        saw_footer,
                    );
                }
            }
            Display::TableCaption => {
                flush_anonymous_cells(table_id, bodies, anonymous_cells, *anonymous_section);
                *anonymous_section = None;
                model.captions.push(node_id);
            }
            Display::TableColumn | Display::TableColumnGroup => {
                flush_anonymous_cells(table_id, bodies, anonymous_cells, *anonymous_section);
                *anonymous_section = None;
                collect_columns(doc, node_id, model);
                if display == Display::TableColumnGroup {
                    // Malformed source can make an HTML parser retain later
                    // rows/captions under a colgroup. Columns remain column
                    // metadata, while those later structural boxes still
                    // participate in the table grid/wrapper.
                    for child in doc.children(node_id) {
                        if !matches!(
                            doc.node(child).style.display,
                            Display::TableColumn | Display::TableColumnGroup
                        ) {
                            visit(
                                doc,
                                table_id,
                                child,
                                model,
                                headers,
                                bodies,
                                footers,
                                anonymous_cells,
                                anonymous_section,
                                saw_header,
                                saw_footer,
                            );
                        }
                    }
                }
            }
            Display::TableHeaderGroup => {
                flush_anonymous_cells(table_id, bodies, anonymous_cells, *anonymous_section);
                *anonymous_section = None;
                if *saw_header {
                    collect_group_rows(doc, node_id, bodies, &mut model.captions);
                } else {
                    *saw_header = true;
                    collect_group_rows(doc, node_id, headers, &mut model.captions);
                }
            }
            Display::TableFooterGroup => {
                flush_anonymous_cells(table_id, bodies, anonymous_cells, *anonymous_section);
                *anonymous_section = None;
                if *saw_footer {
                    collect_group_rows(doc, node_id, bodies, &mut model.captions);
                } else {
                    *saw_footer = true;
                    collect_group_rows(doc, node_id, footers, &mut model.captions);
                }
            }
            Display::TableRowGroup => {
                flush_anonymous_cells(table_id, bodies, anonymous_cells, *anonymous_section);
                *anonymous_section = None;
                collect_group_rows(doc, node_id, bodies, &mut model.captions)
            }
            Display::TableRow => {
                flush_anonymous_cells(table_id, bodies, anonymous_cells, *anonymous_section);
                let section_id = *anonymous_section.get_or_insert(node_id);
                let mut cells = Vec::new();
                collect_row_cells(doc, node_id, &mut cells);
                bodies.push(TableRow {
                    node_id,
                    group_id: None,
                    section_id,
                    cells,
                    anonymous: false,
                });
            }
            _ => {
                anonymous_section.get_or_insert(node_id);
                anonymous_cells.push(node_id);
            }
        }
    }

    for child in doc.children(table_id) {
        visit(
            doc,
            table_id,
            child,
            &mut model,
            &mut headers,
            &mut bodies,
            &mut footers,
            &mut anonymous_cells,
            &mut anonymous_section,
            &mut saw_header,
            &mut saw_footer,
        );
    }
    flush_anonymous_cells(
        table_id,
        &mut bodies,
        &mut anonymous_cells,
        anonymous_section,
    );
    model.rows.extend(headers);
    model.rows.extend(bodies);
    model.rows.extend(footers);
    model
}

fn group_end(rows: &[TableRow], row: usize) -> usize {
    let section = rows[row].section_id;
    let mut end = row + 1;
    while end < rows.len() && rows[end].section_id == section {
        end += 1;
    }
    end
}

fn place_cells(doc: &dyn LayoutDocument, rows: &[TableRow]) -> (Vec<CellSlot>, usize) {
    let mut occupied_until: Vec<usize> = Vec::new();
    let mut slots = Vec::new();
    let mut column_count = 0usize;
    for (row_index, row) in rows.iter().enumerate() {
        let mut column = 0usize;
        for &cell_id in &row.cells {
            while occupied_until
                .get(column)
                .is_some_and(|&end| end > row_index)
            {
                column += 1;
            }
            let cell = doc.node(cell_id);
            // HTML colspan and rowspan belong to td/th, not all table-cell boxes.
            let (column_span, row_span) = if matches!(
                cell.tag,
                ElementTag::TableCell | ElementTag::TableHeaderCell
            ) {
                let remaining_rows = group_end(rows, row_index) - row_index;
                let row_span = if cell.table_row_span == 0 {
                    remaining_rows
                } else {
                    (cell.table_row_span as usize).min(remaining_rows)
                };
                (cell.table_col_span.max(1) as usize, row_span)
            } else {
                (1, 1)
            };
            if occupied_until.len() < column + column_span {
                occupied_until.resize(column + column_span, 0);
            }
            for occupied in &mut occupied_until[column..column + column_span] {
                *occupied = (*occupied).max(row_index + row_span);
            }
            slots.push(CellSlot {
                node_id: cell_id,
                row: row_index,
                column,
                row_span,
                column_span,
                colspan: column_span,
            });
            column += column_span;
            column_count = column_count.max(column);
        }
        column_count = column_count.max(occupied_until.len());
    }
    (slots, column_count)
}

fn cell_area(slot: CellSlot) -> GridArea {
    GridArea {
        rows: slot.row..slot.row + slot.row_span,
        columns: slot.column..slot.column + slot.column_span,
    }
}

/// The columns of a `<col>` or a group that the grid has. It leaves out those
/// behind the last cell that ask for nothing, and the border of a group that
/// has some of both is around the ones left (the
/// `table-collapsed-columns-v1` oracle).
fn columns_in_grid(source: &ColumnSource, column_count: usize) -> std::ops::Range<usize> {
    source.start.min(column_count)..(source.start + source.span).min(column_count)
}

fn resolve_collapsed_grid(
    doc: &dyn LayoutDocument,
    table_id: NodeId,
    model: &TableModel,
    slots: &[CellSlot],
    column_count: usize,
    direction: WritingDirectionMode,
) -> Option<CollapsedBorders> {
    if doc.node(table_id).style.border_collapse != BorderCollapse::Collapse {
        return None;
    }
    let row_count = model.rows.len();
    let source = |node_id, area, kind, order| {
        TableBox::for_node(
            kind,
            area,
            order,
            node_id,
            &doc.node(node_id).style,
            direction,
        )
    };
    let mut boxes = Vec::new();
    let mut order = 0;
    for slot in slots {
        let area = cell_area(*slot);
        boxes.push(
            if doc.node(slot.node_id).tag != ElementTag::Text
                && doc.node(slot.node_id).style.display == Display::TableCell
            {
                source(slot.node_id, area, TableBoxKind::Cell, order)
            } else {
                // The wrapper is the cell border source, not its authored child.
                TableBox::anonymous_cell(area)
            },
        );
        order += 1;
    }
    for (row, data) in model.rows.iter().enumerate() {
        if row_owns_authored_element_box(doc, data) {
            boxes.push(source(
                data.node_id,
                GridArea {
                    rows: row..row + 1,
                    columns: 0..column_count,
                },
                TableBoxKind::Row,
                order,
            ));
        }
        order += 1;
    }
    let mut start = 0;
    while start < model.rows.len() {
        let end = group_end(&model.rows, start);
        if let Some(group) = model.rows[start]
            .group_id
            .filter(|id| is_authored_row_group(doc, *id))
        {
            boxes.push(source(
                group,
                GridArea {
                    rows: start..end,
                    columns: 0..column_count,
                },
                TableBoxKind::RowGroup,
                order,
            ));
        }
        order += 1;
        start = end;
    }
    order += 1;
    for column in &model.column_sources {
        // Pinned VisitCol merges each generated column of a spanned col.
        for index in columns_in_grid(column, column_count) {
            boxes.push(source(
                column.node_id,
                GridArea {
                    rows: 0..row_count,
                    columns: index..index + 1,
                },
                TableBoxKind::Column,
                order,
            ));
        }
    }
    order += 1;
    for group in &model.column_group_sources {
        let columns = columns_in_grid(group, column_count);
        if columns.is_empty() {
            continue;
        }
        boxes.push(source(
            group.node_id,
            GridArea {
                rows: 0..row_count,
                columns,
            },
            TableBoxKind::ColumnGroup,
            order,
        ));
    }
    // All column groups share one order, and the table takes the next one.
    // An order per group would change which of two equal borders wins at a
    // perpendicular joint.
    order += 1;
    boxes.push(source(
        table_id,
        GridArea {
            rows: 0..row_count,
            columns: 0..column_count,
        },
        TableBoxKind::Table,
        order,
    ));
    let dimensions = GridDimensions {
        rows: row_count,
        columns: column_count,
    };
    match CollapsedBorders::resolve(dimensions, &boxes) {
        Ok(borders) => Some(borders),
        Err(error) => {
            // Only a mistake in the boxes built above leads here. Release
            // builds then lay the table out with its own border.
            debug_assert!(false, "collapsed table boxes do not fit: {error:?}");
            None
        }
    }
}

fn cell_used_border(
    resolved: Option<&CollapsedBorders>,
    slot: CellSlot,
    direction: WritingDirectionMode,
) -> Option<BoxStrut> {
    resolved.map(|grid| {
        grid.cell_border_widths(&cell_area(slot))
            .to_physical(direction)
    })
}

fn measure_cell_intrinsic_sizes(
    doc: &dyn LayoutDocument,
    slot: CellSlot,
    used_border: Option<BoxStrut>,
) -> IntrinsicSizes {
    let style = &doc.node(slot.node_id).style;
    let authored_cell =
        doc.node(slot.node_id).tag != ElementTag::Text && style.display == Display::TableCell;
    // The measure takes the left and right borders for the inline ones.
    let measured_border = used_border.map(|border| {
        if style.writing_mode.is_horizontal() {
            return border;
        }
        BoxStrut {
            top: border.left,
            right: border.bottom,
            bottom: border.right,
            left: border.top,
        }
    });
    let mut sizes = if let Some(border) = measured_border.filter(|_| authored_cell) {
        compute_intrinsic_block_sizes_with_used_border(doc, slot.node_id, border)
    } else if used_border.is_some() && is_authored_row_group(doc, slot.node_id) {
        compute_intrinsic_block_sizes_with_used_border(doc, slot.node_id, BoxStrut::zero())
    } else {
        compute_intrinsic_block_sizes_with_layout(doc, slot.node_id)
    };
    if doc.node(slot.node_id).tag == ElementTag::Text {
        let inline = compute_intrinsic_inline_sizes_with_layout(doc, slot.node_id);
        sizes.min_content_inline_size = inline.min;
        sizes.max_content_inline_size = inline.max;
    }
    if let Some(border) = used_border.filter(|_| !authored_cell) {
        sizes.min_content_inline_size = sizes.min_content_inline_size + border.inline_sum();
        sizes.max_content_inline_size = sizes.max_content_inline_size + border.inline_sum();
        sizes.min_content_block_size = sizes.min_content_block_size + border.block_sum();
        sizes.max_content_block_size = sizes.max_content_block_size + border.block_sum();
    }
    sizes
}

fn measure_tracks(
    doc: &dyn LayoutDocument,
    table_id: NodeId,
    model: &TableModel,
    slots: &[CellSlot],
    column_count: usize,
    writing_direction: WritingDirectionMode,
    resolved: Option<&CollapsedBorders>,
) -> Vec<Column> {
    let mut tracks = vec![Column::default(); column_count];
    let inline_spacing = resolved_spacing(doc, table_id, LayoutUnit::zero()).0;
    for (index, &column_id) in model.columns.iter().take(column_count).enumerate() {
        let style = &doc.node(column_id).style;
        let (length, percent) =
            plain_length_or_percent(logical_inline_length(style, writing_direction));
        let min = plain_length_or_percent(logical_min_inline_length(style, writing_direction)).0;
        let min = min.unwrap_or_default();
        tracks[index] = Column {
            min,
            max: length.unwrap_or_default().max_of(min),
            percent,
            is_fixed: length.is_some(),
            has_cells: false,
        };
    }
    // Blink establishes originating single-column constraints before it
    // redistributes colspan cells over those columns. DOM-order interleaving
    // changes both the proportional shares and which final column receives
    // the fixed-point rounding remainder.
    let mut spanning: Vec<_> = slots.iter().filter(|slot| slot.colspan > 1).collect();
    spanning.sort_by_key(|slot| slot.colspan);
    for slot in slots
        .iter()
        .filter(|slot| slot.colspan == 1)
        .chain(spanning)
    {
        let used_border = cell_used_border(resolved, *slot, writing_direction);
        let sizes = measure_cell_intrinsic_sizes(doc, *slot, used_border);
        let cell_style = &doc.node(slot.node_id).style;
        let authored_cell = doc.node(slot.node_id).tag != ElementTag::Text
            && cell_style.display == Display::TableCell;
        let own_border = if authored_cell {
            used_border.map_or_else(
                || logical_border(cell_style, writing_direction),
                |border| logical_box_strut(border, writing_direction),
            )
        } else if used_border.is_some() && is_authored_row_group(doc, slot.node_id) {
            BoxStrut::zero()
        } else {
            logical_border(cell_style, writing_direction)
        };
        let wrapper_edges = used_border
            .filter(|_| !authored_cell)
            .map_or(LayoutUnit::zero(), |border| {
                logical_box_strut(border, writing_direction).inline_sum()
            });
        let own_edges = own_border.inline_sum()
            + logical_padding(cell_style, LayoutUnit::zero(), writing_direction).inline_sum();
        let outer_size = |length: &div_geometry::Length| {
            plain_length_or_percent(length).0.map(|width| {
                if cell_style.box_sizing == BoxSizing::BorderBox {
                    width.max_of(own_edges) + wrapper_edges
                } else {
                    width + own_edges + wrapper_edges
                }
            })
        };
        let inline_size = logical_inline_length(cell_style, writing_direction);
        let specified = outer_size(inline_size);
        // A non-internal child is wrapped in an anonymous table cell. Its
        // definite outer inline size is the anonymous cell's intrinsic
        // contribution; using the child's unconstrained flex/block max-
        // content measure here can incorrectly expand an auto-width table to
        // the whole containing block.
        let anonymous_definite = (cell_style.display != Display::TableCell)
            .then_some(specified)
            .flatten();
        let mut contribution = Column {
            min: anonymous_definite.unwrap_or(sizes.min_content_inline_size),
            max: anonymous_definite.unwrap_or(sizes.max_content_inline_size),
            ..Column::default()
        };
        if authored_cell {
            contribution.percent = plain_length_or_percent(inline_size).1;
            let upper = outer_size(logical_max_inline_length(cell_style, writing_direction))
                .unwrap_or(LayoutUnit::max());
            let lower = outer_size(logical_min_inline_length(cell_style, writing_direction))
                .unwrap_or_default();
            contribution.min = contribution.min.min_of(upper).max_of(lower);
            contribution.max = specified
                .unwrap_or(contribution.max)
                .min_of(upper)
                .max_of(contribution.min);
            contribution.is_fixed = specified.is_some();
        }
        let end = (slot.column + slot.column_span).min(column_count);
        if let Some(columns) = tracks.get_mut(slot.column..end) {
            if slot.colspan > 1 {
                include_spanning_cell(columns, contribution, inline_spacing);
            } else {
                include_cell(columns, contribution);
            }
        }
    }
    limit_percentages(&mut tracks);
    tracks
}

/// The two ways in which a column or cell can say its width: a length, which
/// a calculation without a percentage is too, or a plain percentage.
fn plain_length_or_percent(length: &div_geometry::Length) -> (Option<LayoutUnit>, Option<f32>) {
    match length.length_type() {
        LengthType::Percent => (None, Some(length.value().max(0.0))),
        LengthType::Calculated if length.calculated(0.0) != length.calculated(1024.0) => {
            (None, None)
        }
        LengthType::Fixed | LengthType::Calculated => {
            let zero = LayoutUnit::zero();
            let size = resolve_length(length, zero, zero, zero);
            (Some(size.clamp_negative_to_zero()), None)
        }
        _ => (None, None),
    }
}

/// How many columns the grid has: those with cells and the `<col>`s, but not
/// the `<col>`s behind the last cell that ask for nothing.
fn used_column_count(
    doc: &dyn LayoutDocument,
    table_id: NodeId,
    model: &TableModel,
    cell_columns: usize,
    writing_direction: WritingDirectionMode,
) -> usize {
    let all = model.columns.len();
    if uses_fixed_layout(&doc.node(table_id).style, writing_direction) {
        return cell_columns.max(all);
    }
    let last = model
        .columns
        .iter()
        .rposition(|&column| asks_for_a_width(doc, column, writing_direction));
    cell_columns.max(last.map_or(0, |last| last + 1))
}

/// Whether a `<col>` gives its columns a width. Neither zero nor a minimum
/// width is one.
pub(crate) fn asks_for_a_width(
    doc: &dyn LayoutDocument,
    column: NodeId,
    writing_direction: WritingDirectionMode,
) -> bool {
    let length = logical_inline_length(&doc.node(column).style, writing_direction);
    let (length, percent) = plain_length_or_percent(length);
    length.is_some_and(|length| length > LayoutUnit::zero())
        || percent.is_some_and(|percent| percent > 0.0)
}

/// Whether the first row and the `<col>`s decide the column widths.
pub(crate) fn uses_fixed_layout(
    style: &div_style::ComputedStyle,
    writing_direction: WritingDirectionMode,
) -> bool {
    style.table_layout == TableLayout::Fixed
        && !logical_inline_length(style, writing_direction).is_auto()
}

fn sum_tracks(tracks: &[TrackContribution], max_content: bool) -> LayoutUnit {
    tracks.iter().fold(LayoutUnit::zero(), |sum, track| {
        sum + if max_content { track.max } else { track.min }
    })
}

/// The border spacing of a table grid. Blink applies none in either axis to
/// a table without columns: a caption-only or empty table is as wide as its
/// caption or its border and padding, and its rows add no block spacing.
fn resolved_grid_spacing(
    doc: &dyn LayoutDocument,
    table_id: NodeId,
    base: LayoutUnit,
    column_count: usize,
) -> (LayoutUnit, LayoutUnit) {
    if column_count == 0 {
        return (LayoutUnit::zero(), LayoutUnit::zero());
    }
    resolved_spacing(doc, table_id, base)
}

fn resolved_spacing(
    doc: &dyn LayoutDocument,
    table_id: NodeId,
    base: LayoutUnit,
) -> (LayoutUnit, LayoutUnit) {
    let style = &doc.node(table_id).style;
    if style.border_collapse == BorderCollapse::Collapse {
        return (LayoutUnit::zero(), LayoutUnit::zero());
    }
    (
        resolve_length(
            &style.border_spacing.0,
            base,
            LayoutUnit::zero(),
            LayoutUnit::zero(),
        )
        .clamp_negative_to_zero(),
        resolve_length(
            &style.border_spacing.1,
            base,
            LayoutUnit::zero(),
            LayoutUnit::zero(),
        )
        .clamp_negative_to_zero(),
    )
}

/// The grid's max-content width as its containers see it: inside a flex or
/// grid container, at any depth, percentages don't widen a table.
fn preferred_grid_width(
    doc: &dyn LayoutDocument,
    table_id: NodeId,
    tracks: &[Column],
) -> LayoutUnit {
    if crate::containing_blocks::containing_blocks(doc, table_id).any(|block| {
        let display = doc.node(block).style.display;
        display.is_flex() || display.is_grid()
    }) {
        max_width(tracks)
    } else {
        max_width_with_percentages(tracks)
    }
}

/// What the columns add to the table's min-content and max-content widths.
fn intrinsic_grid_widths(
    doc: &dyn LayoutDocument,
    table_id: NodeId,
    tracks: &[Column],
    fixed: Option<&[FixedColumn]>,
    writing_direction: WritingDirectionMode,
    fits_itself: bool,
) -> (LayoutUnit, LayoutUnit) {
    let node = doc.node(table_id);
    let min = fixed.map_or_else(|| min_width(tracks), fixed_min_width);
    let max =
        if fixed.is_some() && logical_inline_length(&node.style, writing_direction).is_percent() {
            // The contents say nothing about such a table, so it takes the room.
            LayoutUnit::max()
        } else if fits_itself {
            max_width_with_percentages(tracks)
        } else {
            preferred_grid_width(doc, table_id, tracks)
        };
    (min, max.max_of(min))
}

/// The table's min-content and max-content border boxes, as for every other
/// box: the caller adds the margins.
pub(crate) fn compute_table_intrinsic_sizes_with_layout(
    doc: &dyn LayoutDocument,
    table_id: NodeId,
) -> IntrinsicSizes {
    table_intrinsic_sizes(doc, table_id, false)
}

/// The border-box widths between which a table with `width: auto` fits
/// itself into its place. They count percentages in flex and grid containers
/// too, whose own sizes leave them out.
pub(crate) fn fit_content_inline_sizes(
    doc: &dyn LayoutDocument,
    table_id: NodeId,
) -> div_geometry::MinMaxSizes {
    let sizes = table_intrinsic_sizes(doc, table_id, true);
    div_geometry::MinMaxSizes::new(sizes.min_content_inline_size, sizes.max_content_inline_size)
}

fn table_intrinsic_sizes(
    doc: &dyn LayoutDocument,
    table_id: NodeId,
    fits_itself: bool,
) -> IntrinsicSizes {
    if let Some(cells) = AnonymousCellsContext::new(doc, table_id) {
        return table_intrinsic_sizes(&cells, table_id, fits_itself);
    }
    let style = &doc.node(table_id).style;
    let writing_direction = style.writing_mode.to_writing_direction(style.direction);
    let mut model = collect_table_model(doc, table_id);
    let (mut slots, column_count) = place_cells(doc, &model.rows);
    let column_count = used_column_count(doc, table_id, &model, column_count, writing_direction);
    let column_count = crate::unused_columns::drop_unused_columns(
        doc,
        table_id,
        &mut model,
        &mut slots,
        column_count,
        writing_direction,
    );
    let resolved = resolve_collapsed_grid(
        doc,
        table_id,
        &model,
        &slots,
        column_count,
        writing_direction,
    );
    let tracks = measure_tracks(
        doc,
        table_id,
        &model,
        &slots,
        column_count,
        writing_direction,
        resolved.as_ref(),
    );
    let (inline_spacing, block_spacing) =
        resolved_grid_spacing(doc, table_id, LayoutUnit::zero(), column_count);
    let border = resolved.as_ref().map_or_else(
        || logical_border(style, writing_direction),
        |grid| {
            logical_box_strut(
                grid.table_border_widths().to_physical(writing_direction),
                writing_direction,
            )
        },
    );
    let padding = logical_padding(style, LayoutUnit::zero(), writing_direction);
    let horizontal_edges = border.inline_sum() + padding.inline_sum();
    let vertical_edges = border.block_sum() + padding.block_sum();
    let gaps_inline = inline_spacing * LayoutUnit::from_i32((column_count + 1) as i32);
    let (min_grid, max_grid) = intrinsic_grid_widths(
        doc,
        table_id,
        &tracks,
        uses_fixed_layout(style, writing_direction)
            .then(|| {
                fixed_columns(
                    doc,
                    &model,
                    &slots,
                    column_count,
                    inline_spacing,
                    writing_direction,
                    resolved.as_ref(),
                )
            })
            .as_deref(),
        writing_direction,
        fits_itself,
    );
    let mut min_inline = min_grid + gaps_inline + horizontal_edges;
    let mut max_inline = max_grid + gaps_inline + horizontal_edges;
    let mut caption_min = LayoutUnit::zero();
    let mut caption_max = LayoutUnit::zero();
    let mut caption_block = LayoutUnit::zero();
    for caption in model.captions {
        let caption_style = &doc.node(caption).style;
        let sizes = compute_intrinsic_block_sizes_with_layout(doc, caption);
        let specified_outer =
            authored_inline_size(doc, caption, LayoutUnit::zero(), writing_direction).map(
                |width| {
                    let border_padding = logical_border(caption_style, writing_direction)
                        .inline_sum()
                        + logical_padding(caption_style, LayoutUnit::zero(), writing_direction)
                            .inline_sum();
                    let border_box = if caption_style.box_sizing == BoxSizing::BorderBox {
                        width
                    } else {
                        width + border_padding
                    };
                    border_box
                        + logical_margins(caption_style, LayoutUnit::zero(), writing_direction)
                            .inline_sum()
                },
            );
        caption_min = caption_min.max_of(
            specified_outer.map_or(sizes.min_content_inline_size, |width| {
                sizes.min_content_inline_size.max_of(width)
            }),
        );
        caption_max = caption_max.max_of(
            specified_outer.map_or(sizes.max_content_inline_size, |width| {
                sizes.max_content_inline_size.max_of(width)
            }),
        );
        caption_block = caption_block + sizes.max_content_block_size;
    }
    min_inline = min_inline.max_of(caption_min);
    max_inline = max_inline.max_of(caption_max);

    let mut row_min = vec![LayoutUnit::zero(); model.rows.len()];
    let mut row_max = vec![LayoutUnit::zero(); model.rows.len()];
    for slot in slots {
        let sizes = measure_cell_intrinsic_sizes(
            doc,
            slot,
            cell_used_border(resolved.as_ref(), slot, writing_direction),
        );
        let share_min =
            LayoutUnit::from_f32(sizes.min_content_block_size.to_f32() / slot.row_span as f32);
        let share_max =
            LayoutUnit::from_f32(sizes.max_content_block_size.to_f32() / slot.row_span as f32);
        for row in slot.row..slot.row + slot.row_span {
            row_min[row] = row_min[row].max_of(share_min);
            row_max[row] = row_max[row].max_of(share_max);
        }
    }
    let block_gap_count = if model.rows.is_empty() {
        0
    } else {
        model.rows.len() + 1
    };
    let block_gaps = block_spacing * LayoutUnit::from_i32(block_gap_count as i32);
    let min_block = row_min.into_iter().fold(LayoutUnit::zero(), |a, b| a + b)
        + block_gaps
        + vertical_edges
        + caption_block;
    let max_block = row_max.into_iter().fold(LayoutUnit::zero(), |a, b| a + b)
        + block_gaps
        + vertical_edges
        + caption_block;
    IntrinsicSizes {
        min_content_inline_size: min_inline,
        max_content_inline_size: max_inline,
        min_content_block_size: min_block,
        max_content_block_size: max_block,
    }
}

pub(crate) fn compute_table_caption_block_size(
    doc: &dyn LayoutDocument,
    table_id: NodeId,
    inline_size: LayoutUnit,
    parent_space: &ConstraintSpace,
) -> LayoutUnit {
    if inline_size.is_indefinite() {
        return LayoutUnit::zero();
    }
    collect_table_model(doc, table_id)
        .captions
        .into_iter()
        .map(|caption_id| {
            let caption_style = &doc.node(caption_id).style;
            let direction = caption_style
                .writing_mode
                .to_writing_direction(caption_style.direction);
            let mut caption_space = ConstraintSpace::for_block_child_from_parent(
                parent_space,
                inline_size,
                INDEFINITE_SIZE,
                inline_size,
                parent_space.percentage_resolution_block_size,
                true,
                direction,
            );
            caption_space.is_fixed_inline_size =
                authored_inline_size(doc, caption_id, inline_size, parent_space.writing_direction)
                    .is_none();
            let mut caption = block_layout_with_layout(doc, caption_id, &caption_space);
            normalize_multicol_child_outer_box(doc, &mut caption, parent_space.writing_direction);
            let margin =
                logical_margins(caption_style, inline_size, parent_space.writing_direction);
            margin.top + caption.size.height + margin.bottom
        })
        .fold(LayoutUnit::zero(), |sum, size| sum + size)
}

fn distribute_columns(columns: &[Column], target: LayoutUnit) -> Vec<LayoutUnit> {
    if columns
        .iter()
        .any(|column| !column.is_auto() || !column.has_cells)
    {
        return distribute(columns, target);
    }
    let tracks: Vec<_> = columns
        .iter()
        .map(|column| TrackContribution {
            min: column.min,
            max: column.max,
        })
        .collect();
    distribute_auto_tracks(&tracks, target)
}

fn distribute_auto_tracks(tracks: &[TrackContribution], target: LayoutUnit) -> Vec<LayoutUnit> {
    if tracks.is_empty() {
        return Vec::new();
    }
    let min_sum = tracks
        .iter()
        .fold(LayoutUnit::zero(), |sum, track| sum + track.min);
    if target <= min_sum {
        return tracks.iter().map(|track| track.min).collect();
    }
    let max_sum = sum_tracks(tracks, true);
    if target == max_sum {
        return tracks.iter().map(|track| track.max).collect();
    }
    let (bases, distributable, total_increase): (Vec<_>, _, _) = if target < max_sum {
        (
            tracks.iter().map(|track| track.min).collect(),
            target - min_sum,
            max_sum - min_sum,
        )
    } else {
        (
            tracks.iter().map(|track| track.max).collect(),
            target - max_sum,
            max_sum,
        )
    };
    let mut rounding_error = distributable;
    let mut widths = Vec::with_capacity(tracks.len());
    for (track, base) in tracks.iter().zip(bases) {
        let increase = if target < max_sum {
            track.max - track.min
        } else {
            track.max
        };
        let delta = if total_increase > LayoutUnit::zero() {
            LayoutUnit::from_f32((distributable * increase.to_f32()) / total_increase.to_f32())
        } else {
            distributable / tracks.len() as i32
        };
        rounding_error = rounding_error - delta;
        widths.push(base + delta);
    }
    // Blink assigns the accumulated LayoutUnit conversion error to the last
    // computed auto column for both the max-content interpolation and the
    // above-max growth stage.
    if let Some(last) = widths.last_mut() {
        *last = *last + rounding_error;
    }
    widths
}

fn authored_inline_size(
    doc: &dyn LayoutDocument,
    node_id: NodeId,
    base: LayoutUnit,
    writing_direction: WritingDirectionMode,
) -> Option<LayoutUnit> {
    let style = &doc.node(node_id).style;
    let inline_size = logical_inline_length(style, writing_direction);
    (!inline_size.is_auto() && !inline_size.is_content_or_intrinsic() && !inline_size.is_stretch())
        .then(|| resolve_length(inline_size, base, LayoutUnit::zero(), LayoutUnit::zero()))
}

/// What the `<col>`s and the first row of a fixed table layout ask for.
fn fixed_columns(
    doc: &dyn LayoutDocument,
    model: &TableModel,
    slots: &[CellSlot],
    column_count: usize,
    inline_spacing: LayoutUnit,
    writing_direction: WritingDirectionMode,
    resolved: Option<&CollapsedBorders>,
) -> Vec<FixedColumn> {
    let mut columns = vec![FixedColumn::Auto; column_count];
    for (column, &column_id) in columns.iter_mut().zip(&model.columns) {
        let style = &doc.node(column_id).style;
        let edges = LayoutUnit::zero();
        *column = match plain_length_or_percent(logical_inline_length(style, writing_direction)) {
            (Some(width), _) => FixedColumn::Length(width),
            (None, Some(percent)) => FixedColumn::Percent { percent, edges },
            (None, None) => FixedColumn::Auto,
        };
    }
    let first_row = model.rows.first();
    for slot in slots.iter().filter(|slot| slot.row == 0) {
        let style = &doc.node(slot.node_id).style;
        if style.display != Display::TableCell
            || !first_row.is_some_and(|row| row.cells.contains(&slot.node_id))
        {
            continue;
        }
        let border = cell_used_border(resolved, *slot, writing_direction).map_or_else(
            || logical_border(style, writing_direction),
            |border| logical_box_strut(border, writing_direction),
        );
        let all_edges = border.inline_sum()
            + logical_padding(style, LayoutUnit::zero(), writing_direction).inline_sum();
        let edges = if style.box_sizing == BoxSizing::ContentBox {
            all_edges
        } else {
            LayoutUnit::zero()
        };
        let end = (slot.column + slot.column_span).min(column_count);
        let span = slot.column_span as i32;
        let spacing = inline_spacing * LayoutUnit::from_i32(span - 1);
        let max = logical_max_inline_length(style, writing_direction);
        let wanted = match plain_length_or_percent(logical_inline_length(style, writing_direction))
        {
            (Some(width), _) => {
                let upper = plain_length_or_percent(max).0.unwrap_or(LayoutUnit::max());
                let width = (width.min_of(upper) + edges).max_of(all_edges);
                FixedColumn::Length((width - spacing).clamp_negative_to_zero() / span)
            }
            (None, Some(percent)) => FixedColumn::Percent {
                percent: percent / span as f32,
                edges,
            },
            (None, None) => continue,
        };
        for column in columns.iter_mut().take(end).skip(slot.column) {
            if *column == FixedColumn::Auto {
                *column = wanted;
            }
        }
    }
    columns
}

fn resolve_table_grid_width(
    doc: &dyn LayoutDocument,
    table_id: NodeId,
    space: &ConstraintSpace,
    tracks: &[Column],
    fixed: Option<&[FixedColumn]>,
    column_count: usize,
    inline_spacing: LayoutUnit,
    writing_direction: WritingDirectionMode,
    used_table_border: Option<BoxStrut>,
) -> LayoutUnit {
    let style = &doc.node(table_id).style;
    let border = used_table_border.unwrap_or_else(|| logical_border(style, writing_direction));
    let padding = logical_padding(
        style,
        space.percentage_resolution_inline_size,
        writing_direction,
    );
    let edges = border.inline_sum() + padding.inline_sum();
    let gaps = inline_spacing * LayoutUnit::from_i32((column_count + 1) as i32);
    let min_grid = fixed.map_or_else(|| min_width(tracks), fixed_min_width);
    let max_grid = max_width_with_percentages(tracks).max_of(min_grid);
    let inline_size = logical_inline_length(style, writing_direction);
    let min_inline_size = logical_min_inline_length(style, writing_direction);
    let max_inline_size = logical_max_inline_length(style, writing_direction);

    let mut grid = if inline_size.length_type() == LengthType::MinContent {
        min_grid
    } else if inline_size.length_type() == LengthType::MaxContent {
        max_width(tracks).max_of(min_grid)
    } else if inline_size.length_type() == LengthType::FitContent {
        if space.available_inline_size.is_indefinite() {
            max_grid
        } else {
            let available = (space.available_inline_size - edges - gaps).clamp_negative_to_zero();
            max_grid.min_of(available).max_of(min_grid)
        }
    } else if space.is_fixed_inline_size
        || space.stretch_inline_size
        || (inline_size.is_stretch() && !space.available_inline_size.is_indefinite())
    {
        (space.available_inline_size - edges - gaps).clamp_negative_to_zero()
    } else if let Some(width) = authored_inline_size(
        doc,
        table_id,
        space.percentage_resolution_inline_size,
        writing_direction,
    ) {
        let content = if style.box_sizing == BoxSizing::BorderBox {
            (width - edges).clamp_negative_to_zero()
        } else {
            width
        };
        (content - gaps).clamp_negative_to_zero()
    } else if space.available_inline_size.is_indefinite() {
        preferred_grid_width(doc, table_id, tracks).max_of(min_grid)
    } else {
        let available = (space.available_inline_size - edges - gaps).clamp_negative_to_zero();
        max_grid.min_of(available).max_of(min_grid)
    };

    // The edges that `min-width` and `max-width` include.
    let sized_edges = if style.box_sizing == BoxSizing::BorderBox {
        edges
    } else {
        LayoutUnit::zero()
    };
    if !min_inline_size.is_auto() {
        let min_width = resolve_length(
            min_inline_size,
            space.percentage_resolution_inline_size,
            LayoutUnit::zero(),
            LayoutUnit::zero(),
        );
        grid = grid.max_of((min_width - sized_edges - gaps).clamp_negative_to_zero());
    }
    if !max_inline_size.is_none() && !max_inline_size.is_auto() {
        let max_width = resolve_length(
            max_inline_size,
            space.percentage_resolution_inline_size,
            LayoutUnit::max(),
            LayoutUnit::max(),
        );
        grid = grid.min_of((max_width - sized_edges - gaps).clamp_negative_to_zero());
    }
    grid.max_of(min_grid)
}

struct LaidCell {
    slot: CellSlot,
    fragment: Fragment,
    natural_height: LayoutUnit,
    alignment_height: LayoutUnit,
    baseline: LayoutUnit,
}

fn table_cell_alignment_height(fragment: &Fragment) -> LayoutUnit {
    let content_bottom = fragment
        .children
        .iter()
        .map(|child| child.offset.top + child.size.height)
        .max()
        .unwrap_or(fragment.border.top + fragment.padding.top);
    content_bottom + fragment.padding.bottom + fragment.border.bottom
}

/// Whether a child that stands for an anonymous cell is a block with a width
/// of its own, which the cell around it doesn't change.
fn keeps_own_inline_size(
    style: &div_style::ComputedStyle,
    writing_direction: WritingDirectionMode,
) -> bool {
    matches!(style.display, Display::Block | Display::FlowRoot)
        && matches!(
            logical_inline_length(style, writing_direction).length_type(),
            LengthType::Fixed | LengthType::Percent | LengthType::Calculated
        )
}

fn layout_cell(
    doc: &dyn LayoutDocument,
    slot: CellSlot,
    width: LayoutUnit,
    table_space: &ConstraintSpace,
    percentage_block_size: LayoutUnit,
    used_border: Option<BoxStrut>,
) -> LaidCell {
    let style = &doc.node(slot.node_id).style;
    let direction = style.writing_mode.to_writing_direction(style.direction);
    let authored_cell =
        doc.node(slot.node_id).tag != ElementTag::Text && style.display == Display::TableCell;
    let wrapper_border = used_border
        .filter(|_| !authored_cell)
        .map(|border| logical_box_strut(border, table_space.writing_direction))
        .unwrap_or_else(BoxStrut::zero);
    let content_width = (width - wrapper_border.inline_sum()).clamp_negative_to_zero();
    let mut cell_space = ConstraintSpace::for_block_child_from_parent(
        table_space,
        content_width,
        INDEFINITE_SIZE,
        content_width,
        percentage_block_size,
        true,
        direction,
    );
    if direction.is_horizontal() != table_space.writing_direction.is_horizontal() {
        cell_space.is_fixed_block_size = true;
    } else {
        cell_space.is_fixed_inline_size = !keeps_own_inline_size(style, direction);
    }
    if let Some(border) = used_border.filter(|_| authored_cell) {
        cell_space.element_used_border = Some((slot.node_id, border));
    } else if used_border.is_some() && is_authored_row_group(doc, slot.node_id) {
        // Anonymous row-group content carriers must not repeat the group's
        // authored outer border, which belongs to the structural source.
        cell_space.element_used_border = Some((slot.node_id, BoxStrut::zero()));
    }
    if authored_cell && !percentage_block_size.is_indefinite() {
        // The table's second cell pass owns the final spanned row size. Make
        // that a definite cell block constraint so percentage-sized
        // descendants resolve through the table cell even though CSS treats
        // the cell's authored `height` as a minimum during its natural pass.
        if direction.is_horizontal() == table_space.writing_direction.is_horizontal() {
            cell_space.available_block_size = percentage_block_size;
            cell_space.is_fixed_block_size = true;
        } else {
            cell_space.available_inline_size = percentage_block_size;
            cell_space.is_fixed_inline_size = true;
        }
    }
    cell_space.needs_first_baseline = true;
    cell_space.needs_last_baseline = true;
    cell_space.table_cell = Some(slot.node_id);
    let mut fragment = if doc.node(slot.node_id).tag == ElementTag::Text {
        // Text directly inside a CSS table is wrapped by an anonymous cell.
        // Format that one-node inline sequence through a detached anonymous
        // block, then remap its text fragment back to the source node so paint
        // and hit testing retain DOM identity.
        let mut anonymous_doc = doc.source_document().detached();
        let wrapper = anonymous_doc.create_node(ElementTag::Div);
        let mut wrapper_style = div_style::ComputedStyleBuilder::from(style);
        wrapper_style.display = Display::Block;
        anonymous_doc.install_resolved_style(wrapper, wrapper_style.build());
        anonymous_doc.append_child(anonymous_doc.root(), wrapper);
        let text = anonymous_doc.create_node(ElementTag::Text);
        anonymous_doc.install_resolved_style(text, style.clone());
        anonymous_doc.node_mut(text).text = doc.node(slot.node_id).text.clone();
        anonymous_doc.append_child(wrapper, text);
        if used_border.is_some() {
            cell_space.element_used_border = Some((wrapper, BoxStrut::zero()));
        }
        let mut fragment = block_layout_with_layout(&anonymous_doc, wrapper, &cell_space);
        fn remap(fragment: &mut Fragment, wrapper: NodeId, text: NodeId, source: NodeId) {
            if fragment.node_id == wrapper {
                fragment.node_id = NodeId::NONE;
                fragment.box_ownership = FragmentBoxOwnership::LayoutHelper;
            } else if fragment.node_id == text {
                fragment.node_id = source;
            }
            for child in &mut fragment.children {
                remap(child, wrapper, text, source);
            }
        }
        remap(&mut fragment, wrapper, text, slot.node_id);
        fragment
    } else {
        block_layout_with_layout(doc, slot.node_id, &cell_space)
    };
    forget_anonymous_cell(doc, slot.node_id, &mut fragment);
    // Improper row-group contents are laid out once inside an anonymous
    // cell. This content carrier reuses the group's style identity; the
    // enclosing authored group owns its element box and effects.
    if matches!(
        style.display,
        Display::TableRow
            | Display::TableRowGroup
            | Display::TableHeaderGroup
            | Display::TableFooterGroup
    ) {
        fragment.box_ownership = FragmentBoxOwnership::LayoutHelper;
    }
    normalize_multicol_child_outer_box(doc, &mut fragment, table_space.writing_direction);
    let mut natural_height = fragment.size.height;
    if direction.is_horizontal() != table_space.writing_direction.is_horizontal() {
        // An orthogonal cell is measured in its own logical axes and then
        // projected into the table's axes.  Its auto block-size can therefore
        // be zero even though in-flow contents have a non-zero physical
        // extent in the table row's block axis.  That extent is still a
        // minimum contribution to the row (CSS Tables 3, row height).
        natural_height = natural_height.max_of(table_cell_alignment_height(&fragment));
    }
    // A cell's authored block-size is a minimum for row sizing, but it does
    // not become part of the contents that `vertical-align` positions. Keep
    // the full border-box minimum in `natural_height` while measuring the
    // actual in-flow contents separately for middle/bottom alignment.
    let authored_cell_block_size = logical_block_length(style, table_space.writing_direction);
    let mut alignment_height = if style.display == Display::TableCell
        && !authored_cell_block_size.is_auto()
        && !authored_cell_block_size.is_content_or_intrinsic()
        && !authored_cell_block_size.is_stretch()
    {
        table_cell_alignment_height(&fragment).min_of(natural_height)
    } else {
        natural_height
    };
    let mut baseline = fragment
        .first_baseline
        .unwrap_or(natural_height - fragment.border.bottom - fragment.padding.bottom);
    if style.display != Display::TableCell {
        // Improper table children live inside an anonymous cell. Preserve the
        // source box at its margin-box position rather than stretching its
        // own background/overflow box to the row dimensions.
        let margins = logical_margins(style, width, table_space.writing_direction);
        fragment.offset = PhysicalOffset::new(
            wrapper_border.left + margins.left,
            wrapper_border.top + margins.top,
        );
        baseline = baseline + wrapper_border.top + margins.top;
        natural_height = wrapper_border.top
            + margins.top
            + natural_height
            + margins.bottom
            + wrapper_border.bottom;
        alignment_height = natural_height;
        let mut anonymous =
            Fragment::new_box(NodeId::NONE, PhysicalSize::new(width, natural_height));
        anonymous.box_ownership = FragmentBoxOwnership::LayoutHelper;
        anonymous.border = wrapper_border;
        anonymous.first_baseline = Some(baseline);
        anonymous.last_baseline = fragment.last_baseline.map(|value| value + margins.top);
        anonymous.children.push(fragment);
        anonymous.oof_candidates = adopt_child_oof_candidates(&mut anonymous.children);
        fragment = anonymous;
    }
    LaidCell {
        slot,
        fragment,
        natural_height,
        alignment_height,
        baseline,
    }
}

fn minimum_row_height(
    doc: &dyn LayoutDocument,
    row: &TableRow,
    base: LayoutUnit,
    writing_direction: WritingDirectionMode,
) -> LayoutUnit {
    if row.anonymous {
        return LayoutUnit::zero();
    }
    let style = &doc.node(row.node_id).style;
    let block_size = logical_block_length(style, writing_direction);
    if block_size.is_auto()
        || block_size.is_content_or_intrinsic()
        || block_size.is_stretch()
        || block_size.length_type() == LengthType::Percent
    {
        // A row percentage resolves against the table grid's eventual
        // definite block size, not the table's containing block. Its natural
        // minimum is therefore zero; surplus distribution supplies the final
        // row size once the table height is known.
        LayoutUnit::zero()
    } else {
        resolve_length(block_size, base, LayoutUnit::zero(), LayoutUnit::zero())
    }
}

fn definite_table_internal_block_base(
    doc: &dyn LayoutDocument,
    node_id: NodeId,
    percentage_base: LayoutUnit,
    writing_direction: WritingDirectionMode,
) -> LayoutUnit {
    let block_size = logical_block_length(&doc.node(node_id).style, writing_direction);
    if block_size.is_auto() || block_size.is_content_or_intrinsic() || block_size.is_stretch() {
        LayoutUnit::zero()
    } else {
        resolve_length(
            block_size,
            percentage_base,
            LayoutUnit::zero(),
            LayoutUnit::zero(),
        )
    }
}

fn subtree_uses_percentage_block_size(
    doc: &dyn LayoutDocument,
    node_id: NodeId,
    writing_direction: WritingDirectionMode,
) -> bool {
    matches!(
        logical_block_length(&doc.node(node_id).style, writing_direction).length_type(),
        LengthType::Percent | LengthType::Calculated
    ) || doc
        .children(node_id)
        .any(|child_id| subtree_uses_percentage_block_size(doc, child_id, writing_direction))
}

fn shift_children(fragment: &mut Fragment, amount: LayoutUnit) {
    if amount == LayoutUnit::zero() {
        return;
    }
    for child in &mut fragment.children {
        child.offset.top = child.offset.top + amount;
    }
    for candidate in &mut fragment.oof_candidates {
        candidate.static_position.top = candidate.static_position.top + amount;
    }
}

fn adopt_child_oof_candidates(children: &mut [Fragment]) -> Vec<OutOfFlowCandidate> {
    let mut candidates = Vec::new();
    for child in children {
        let child_offset = child.offset;
        for mut candidate in std::mem::take(&mut child.oof_candidates) {
            candidate.static_position.left = candidate.static_position.left + child_offset.left;
            candidate.static_position.top = candidate.static_position.top + child_offset.top;
            candidates.push(candidate);
        }
    }
    candidates
}

fn resolve_table_box_oof(doc: &dyn LayoutDocument, fragment: &mut Fragment) {
    if fragment.node_id.is_none() || fragment.oof_candidates.is_empty() {
        return;
    }
    let node_id = fragment.node_id;
    let style = &doc.node(node_id).style;
    let captures_abs = style.position.is_positioned()
        || style.establishes_transform_containing_block
        || crate::opacity_groups::hold_in_columns(doc, node_id);
    let captures_fixed = style.establishes_transform_containing_block;
    let direction = style.direction.writing_direction(style.writing_mode);
    let gutters = logical_box_strut(
        fragment
            .element_scrollbars
            .map_or(BoxStrut::zero(), |bars| bars.insets),
        direction,
    );
    let cb_size = PhysicalSize::new(
        (fragment.size.width - fragment.border.inline_sum() - gutters.inline_sum())
            .clamp_negative_to_zero(),
        (fragment.size.height - fragment.border.block_sum() - gutters.block_sum())
            .clamp_negative_to_zero(),
    );
    let border = fragment.border;
    let hold = |candidate: &mut crate::out_of_flow::OutOfFlowCandidate| {
        if !crate::out_of_flow::held_by(doc, node_id, candidate.node_id) {
            return false;
        }
        if candidate.has_inline_containing_block {
            return true;
        }
        let captures = if candidate.style.position == div_style::Position::Fixed {
            captures_fixed
        } else {
            captures_abs
        };
        if captures {
            candidate.containing_block_size = cb_size;
            candidate.containing_block_border = border;
            candidate.containing_block_offset = PhysicalOffset::new(gutters.left, gutters.top);
            candidate.containing_block_direction = style.direction;
            candidate.containing_block_node = node_id;
        }
        captures
    };
    let mut pending = Vec::new();
    let mut deferred = Vec::new();
    for mut candidate in std::mem::take(&mut fragment.oof_candidates) {
        if hold(&mut candidate) {
            pending.push(candidate);
        } else {
            deferred.push(candidate);
        }
    }
    let positioned = crate::out_of_flow::layout_held_children(doc, pending, &mut deferred, hold);
    fragment.children.extend(positioned);
    fragment.oof_candidates = deferred;
    crate::opacity_groups::regroup(doc, fragment);
}

/// The least width a table's captions need: their widest unbreakable content
/// or their own `width`, with borders, padding and margins.
fn caption_min_width(
    doc: &dyn LayoutDocument,
    model: &TableModel,
    space: &ConstraintSpace,
    writing_direction: WritingDirectionMode,
) -> LayoutUnit {
    let percentage_base = space.percentage_resolution_inline_size;
    let mut widest = LayoutUnit::zero();
    for caption in model.captions.iter().copied() {
        let style = &doc.node(caption).style;
        let mut width =
            compute_intrinsic_block_sizes_with_layout(doc, caption).min_content_inline_size;
        if let Some(own) = authored_inline_size(doc, caption, percentage_base, writing_direction) {
            width = width.max_of(if style.box_sizing == BoxSizing::BorderBox {
                own
            } else {
                own + logical_border(style, writing_direction).inline_sum()
                    + logical_padding(style, percentage_base, writing_direction).inline_sum()
            });
        }
        let margin = logical_margins(style, percentage_base, writing_direction);
        widest = widest.max_of(width + margin.inline_sum());
    }
    widest
}

/// Lay out a table wrapper and its caption/table-grid contents.
pub(crate) fn table_layout_with_layout(
    doc: &dyn LayoutDocument,
    table_id: NodeId,
    space: &ConstraintSpace,
) -> Fragment {
    crate::scrollbars::layout(doc, table_id, space)
}

pub(crate) fn table_layout_contents(
    doc: &dyn LayoutDocument,
    table_id: NodeId,
    space: &ConstraintSpace,
) -> Fragment {
    if let Some(cells) = AnonymousCellsContext::new(doc, table_id) {
        return table_layout_contents(&cells, table_id, space);
    }
    let style = &doc.node(table_id).style;
    let writing_direction = space.writing_direction;
    let mut model = collect_table_model(doc, table_id);
    let (mut slots, column_count) = place_cells(doc, &model.rows);
    let column_count = used_column_count(doc, table_id, &model, column_count, writing_direction);
    let column_count = crate::unused_columns::drop_unused_columns(
        doc,
        table_id,
        &mut model,
        &mut slots,
        column_count,
        writing_direction,
    );
    let resolved = resolve_collapsed_grid(
        doc,
        table_id,
        &model,
        &slots,
        column_count,
        writing_direction,
    );
    let used_table_border = resolved.as_ref().map(|grid| {
        logical_box_strut(
            grid.table_border_widths().to_physical(writing_direction),
            writing_direction,
        )
    });
    // Geometry is now measured with resolved borders. No finished track or
    // cell result is corrected by subtracting authored shared-border widths.
    let structural_perimeter: Option<BoxStrut> = None;
    let collapsed_structural_outer_excess = BoxStrut::zero();
    let collapsed_structural_inline_track_reduction = LayoutUnit::zero();
    let tracks = measure_tracks(
        doc,
        table_id,
        &model,
        &slots,
        column_count,
        writing_direction,
        resolved.as_ref(),
    );
    let (inline_spacing, block_spacing) = resolved_grid_spacing(
        doc,
        table_id,
        space.percentage_resolution_inline_size,
        column_count,
    );
    let fixed = uses_fixed_layout(style, writing_direction).then(|| {
        fixed_columns(
            doc,
            &model,
            &slots,
            column_count,
            inline_spacing,
            writing_direction,
            resolved.as_ref(),
        )
    });
    let grid_width = resolve_table_grid_width(
        doc,
        table_id,
        space,
        &tracks,
        fixed.as_deref(),
        column_count,
        inline_spacing,
        writing_direction,
        used_table_border,
    );
    // A caption that needs more room than the columns widens them (CSS Tables
    // 3, "Computing the table width": CAPMIN).
    let caption_min_outer_width = caption_min_width(doc, &model, space, writing_direction);
    let grid_width = if space.is_fixed_inline_size || space.stretch_inline_size {
        grid_width
    } else {
        let border = used_table_border.unwrap_or_else(|| logical_border(style, writing_direction));
        let padding = logical_padding(
            style,
            space.percentage_resolution_inline_size,
            writing_direction,
        );
        let spacing = inline_spacing * LayoutUnit::from_i32((column_count + 1) as i32);
        grid_width
            .max_of(caption_min_outer_width - border.inline_sum() - padding.inline_sum() - spacing)
    };
    let track_grid_width =
        (grid_width - collapsed_structural_inline_track_reduction).clamp_negative_to_zero();
    let track_widths = fixed.map_or_else(
        || distribute_columns(&tracks, track_grid_width),
        |fixed| distribute_fixed(&fixed, track_grid_width),
    );
    let mut track_widths = track_widths;
    let collapsed_columns: Vec<_> = (0..column_count)
        .map(|index| {
            model
                .column_sources
                .iter()
                .chain(&model.column_group_sources)
                .any(|source| {
                    index >= source.start
                        && index < source.start + source.span
                        && doc.node(source.node_id).style.visibility == Visibility::Collapse
                })
        })
        .collect();
    for (width, collapsed) in track_widths.iter_mut().zip(&collapsed_columns) {
        if *collapsed {
            *width = LayoutUnit::zero();
        }
    }
    let actual_grid_width = if track_widths.is_empty() {
        grid_width
    } else {
        track_widths
            .iter()
            .copied()
            .fold(LayoutUnit::zero(), |a, b| a + b)
    };
    let mut laid_cells = Vec::with_capacity(slots.len());
    for slot in slots.iter().copied() {
        let width = track_widths[slot.column..slot.column + slot.column_span]
            .iter()
            .copied()
            .fold(LayoutUnit::zero(), |a, b| a + b)
            + inline_spacing * LayoutUnit::from_i32(slot.column_span.saturating_sub(1) as i32);
        laid_cells.push(layout_cell(
            doc,
            slot,
            width,
            space,
            INDEFINITE_SIZE,
            cell_used_border(resolved.as_ref(), slot, writing_direction),
        ));
    }

    let mut row_heights: Vec<LayoutUnit> = model
        .rows
        .iter()
        .map(|row| {
            minimum_row_height(
                doc,
                row,
                space.percentage_resolution_block_size,
                writing_direction,
            )
        })
        .collect();
    let mut row_baselines = vec![LayoutUnit::zero(); model.rows.len()];
    let mut row_below_baseline = vec![LayoutUnit::zero(); model.rows.len()];
    for cell in &laid_cells {
        if cell.slot.row_span != 1 {
            continue;
        }
        let row = cell.slot.row;
        if matches!(
            doc.node(cell.slot.node_id).style.vertical_align,
            VerticalAlign::Baseline
        ) {
            row_baselines[row] = row_baselines[row].max_of(cell.baseline);
            row_below_baseline[row] =
                row_below_baseline[row].max_of(cell.natural_height - cell.baseline);
        } else {
            row_heights[row] = row_heights[row].max_of(cell.natural_height);
        }
    }
    for row in 0..row_heights.len() {
        row_heights[row] = row_heights[row].max_of(row_baselines[row] + row_below_baseline[row]);
    }
    for cell in &laid_cells {
        let end = cell.slot.row + cell.slot.row_span;
        let used = row_heights[cell.slot.row..end]
            .iter()
            .copied()
            .fold(LayoutUnit::zero(), |a, b| a + b)
            + block_spacing * LayoutUnit::from_i32(cell.slot.row_span.saturating_sub(1) as i32);
        if cell.natural_height > used {
            let extra = LayoutUnit::from_f32(
                (cell.natural_height - used).to_f32() / cell.slot.row_span as f32,
            );
            for height in &mut row_heights[cell.slot.row..end] {
                *height = *height + extra;
            }
        }
    }
    // A definite row-group block size is a minimum for the rows it contains,
    // including rows synthesized by table fixup for improper group content.
    // Distribute any group surplus here rather than reading the table's style
    // through an anonymous row node, which would either lose the group height
    // or leak an unrelated table height into the row.
    let mut group_start = 0;
    while group_start < model.rows.len() {
        let Some(group_id) = model.rows[group_start].group_id else {
            group_start += 1;
            continue;
        };
        let group_end = group_end(&model.rows, group_start);
        let requested = definite_table_internal_block_base(
            doc,
            group_id,
            space.percentage_resolution_block_size,
            writing_direction,
        );
        let spacing =
            block_spacing * LayoutUnit::from_i32(group_end.saturating_sub(group_start + 1) as i32);
        let used = row_heights[group_start..group_end]
            .iter()
            .copied()
            .fold(LayoutUnit::zero(), |sum, height| sum + height)
            + spacing;
        if requested > used {
            let surplus = requested - used;
            let count = (group_end - group_start) as i32;
            let share = LayoutUnit::from_raw(surplus.raw() / count);
            let remainder = surplus.raw() % count;
            for (offset, height) in row_heights[group_start..group_end].iter_mut().enumerate() {
                *height =
                    *height + share + LayoutUnit::from_raw(i32::from((offset as i32) < remainder));
            }
        }
        group_start = group_end;
    }

    let border = used_table_border.unwrap_or_else(|| logical_border(style, writing_direction));
    let geometry_border = border;
    let element_scrollbars = crate::scrollbars::for_node(space, table_id);
    let physical_gutters = element_scrollbars.map_or(BoxStrut::zero(), |bars| bars.insets);
    let gutters = logical_box_strut(physical_gutters, writing_direction);
    let padding = logical_padding(
        style,
        space.percentage_resolution_inline_size,
        writing_direction,
    );
    let margin = logical_margins(
        style,
        space.percentage_resolution_inline_size,
        writing_direction,
    );
    let grid_outer_width = actual_grid_width
        + inline_spacing * LayoutUnit::from_i32((column_count + 1) as i32)
        + collapsed_structural_inline_track_reduction;
    let grid_border_box_width =
        geometry_border.inline_sum() + padding.inline_sum() + grid_outer_width;
    let border_box_width = if space.is_fixed_inline_size || space.stretch_inline_size {
        grid_border_box_width
    } else {
        // An auto table keeps its grid preferred width, with CAPMIN acting
        // only as a floor; the caption's max-content width does not stretch
        // the table to the available column measure. A caption-only table's
        // grid is its border and padding alone.
        grid_border_box_width.max_of(caption_min_outer_width)
    };

    let mut top_captions = Vec::new();
    let mut bottom_captions = Vec::new();
    for caption_id in model.captions.iter().copied() {
        let caption_style = &doc.node(caption_id).style;
        let direction = caption_style
            .writing_mode
            .to_writing_direction(caption_style.direction);
        let mut caption_space = ConstraintSpace::for_block_child_from_parent(
            space,
            border_box_width,
            INDEFINITE_SIZE,
            border_box_width,
            space.percentage_resolution_block_size,
            true,
            direction,
        );
        caption_space.is_fixed_inline_size =
            authored_inline_size(doc, caption_id, border_box_width, writing_direction).is_none();
        let mut caption = block_layout_with_layout(doc, caption_id, &caption_space);
        normalize_multicol_child_outer_box(doc, &mut caption, writing_direction);
        if caption_style.caption_side == CaptionSide::Bottom {
            bottom_captions.push(caption);
        } else {
            top_captions.push(caption);
        }
    }
    let mut block_cursor = LayoutUnit::zero();
    let mut children = Vec::new();
    for mut caption in top_captions {
        let caption_margin = logical_margins(
            &doc.node(caption.node_id).style,
            border_box_width,
            writing_direction,
        );
        block_cursor = block_cursor + caption_margin.top;
        caption.offset = PhysicalOffset::new(LayoutUnit::zero(), block_cursor);
        let caption_height = caption.size.height;
        let caption_style = &doc.node(caption.node_id).style;
        crate::relative::apply_relative_offset(
            &mut caption,
            caption_style,
            border_box_width,
            caption_height,
        );
        block_cursor = block_cursor + caption.size.height + caption_margin.bottom;
        children.push(caption);
    }

    // CSS table height applies to the table grid, with captions outside that
    // used size. External fixed/stretch constraints (notably flex sizing)
    // replace the authored size; otherwise height is a minimum and surplus is
    // distributed across rows.
    let grid_edges = geometry_border.block_sum() + padding.block_sum();
    let spacing_count = if row_heights.is_empty() {
        0
    } else {
        row_heights.len() + 1
    };
    let mut natural_grid_height = row_heights
        .iter()
        .copied()
        .fold(LayoutUnit::zero(), |a, b| a + b)
        + block_spacing * LayoutUnit::from_i32(spacing_count as i32)
        + grid_edges
        + collapsed_structural_outer_excess.block_sum();
    let caption_block_size = block_cursor
        + bottom_captions
            .iter()
            .fold(LayoutUnit::zero(), |sum, caption| {
                let margin = logical_margins(
                    &doc.node(caption.node_id).style,
                    border_box_width,
                    writing_direction,
                );
                sum + margin.top + caption.size.height + margin.bottom
            });
    let block_size = logical_block_length(style, writing_direction);
    let min_block_size = logical_min_block_length(style, writing_direction);
    let max_block_size = logical_max_block_length(style, writing_direction);
    let has_definite_min_height = !min_block_size.is_auto()
        && !min_block_size.is_none()
        && !min_block_size.is_content_or_intrinsic();
    let mut requested_grid_height = if (space.is_fixed_block_size || space.stretch_block_size)
        && !space.available_block_size.is_indefinite()
    {
        if style.flex_grow > 0.0 || style.flex_basis.is_auto() {
            Some((space.available_block_size - caption_block_size).clamp_negative_to_zero())
        } else {
            Some(space.available_block_size)
        }
    } else if !block_size.is_auto()
        && !block_size.is_content_or_intrinsic()
        && !block_size.is_stretch()
    {
        let height = resolve_length(
            block_size,
            space.percentage_resolution_block_size,
            LayoutUnit::zero(),
            LayoutUnit::zero(),
        );
        Some(if style.box_sizing == BoxSizing::ContentBox {
            height + grid_edges
        } else {
            height
        })
    } else {
        style.aspect_ratio.as_ref().and_then(|aspect_ratio| {
            let (inline, block) = if writing_direction.is_horizontal() {
                aspect_ratio.ratio
            } else {
                (aspect_ratio.ratio.1, aspect_ratio.ratio.0)
            };
            (inline > 0.0 && block > 0.0)
                .then(|| LayoutUnit::from_f32(border_box_width.to_f32() * block / inline))
        })
    };
    if has_definite_min_height {
        let minimum = resolve_length(
            min_block_size,
            space.percentage_resolution_block_size,
            LayoutUnit::zero(),
            LayoutUnit::zero(),
        );
        let minimum = if style.box_sizing == BoxSizing::ContentBox {
            minimum + grid_edges
        } else {
            minimum
        };
        requested_grid_height = Some(requested_grid_height.unwrap_or(minimum).max_of(minimum));
    }
    if !max_block_size.is_none()
        && !max_block_size.is_auto()
        && !max_block_size.is_content_or_intrinsic()
    {
        let maximum = resolve_length(
            max_block_size,
            space.percentage_resolution_block_size,
            LayoutUnit::max(),
            LayoutUnit::max(),
        );
        let maximum = if style.box_sizing == BoxSizing::ContentBox {
            maximum + grid_edges
        } else {
            maximum
        };
        requested_grid_height = requested_grid_height.map(|height| height.min_of(maximum));
    }
    let table_grid_block_is_definite = requested_grid_height.is_some();
    let requested_grid_height = requested_grid_height.unwrap_or(natural_grid_height);
    if !row_heights.is_empty() && requested_grid_height > natural_grid_height {
        let surplus = requested_grid_height - natural_grid_height;
        // Header and footer groups keep their intrinsic track sizes when a
        // definite table height leaves extra space.  The expandable body row
        // group receives that surplus; this is also what keeps repeated
        // sections stable across page fragments.  Tables without a body
        // group fall back to distributing across every row.
        let mut expandable_rows: Vec<usize> = model
            .rows
            .iter()
            .enumerate()
            .filter_map(|(index, row)| {
                let is_body = row.group_id.map_or(true, |group_id| {
                    doc.node(group_id).style.display == Display::TableRowGroup
                });
                is_body.then_some(index)
            })
            .collect();
        if expandable_rows.is_empty() {
            expandable_rows.extend(0..row_heights.len());
        }
        let rows: Vec<_> = expandable_rows
            .iter()
            .map(|&index| {
                let mut row = Row {
                    height: row_heights[index],
                    ..Row::default()
                };
                let source = &model.rows[index];
                let own = (!source.anonymous).then_some(source.node_id);
                let cells = slots
                    .iter()
                    .filter(|slot| slot.row == index && slot.row_span == 1)
                    .map(|slot| slot.node_id)
                    .filter(|&cell| doc.node(cell).style.display == Display::TableCell);
                for node_id in own.into_iter().chain(cells) {
                    let style = &doc.node(node_id).style;
                    let (length, percent) =
                        plain_length_or_percent(logical_block_length(style, writing_direction));
                    row.is_fixed |= length.is_some();
                    if let Some(percent) = percent {
                        row.percent = Some(row.percent.unwrap_or(0.0).max(percent));
                    }
                }
                row
            })
            .collect();
        let between = block_spacing * LayoutUnit::from_i32(rows.len() as i32 - 1);
        for (index, height) in expandable_rows
            .into_iter()
            .zip(grow_rows(&rows, surplus, between))
        {
            row_heights[index] = height;
        }
        natural_grid_height = requested_grid_height;
    }
    let collapsed_rows: Vec<_> = model
        .rows
        .iter()
        .map(|row| {
            (row_owns_authored_element_box(doc, row)
                && doc.node(row.node_id).style.visibility == Visibility::Collapse)
                || row
                    .group_id
                    .is_some_and(|id| doc.node(id).style.visibility == Visibility::Collapse)
        })
        .collect();
    let mut collapsed_height = LayoutUnit::zero();
    for (height, collapsed) in row_heights.iter_mut().zip(&collapsed_rows) {
        if *collapsed {
            collapsed_height = collapsed_height + *height;
            *height = LayoutUnit::zero();
        }
    }
    let grid_border_box_height = (natural_grid_height.max_of(requested_grid_height)
        - collapsed_height)
        .clamp_negative_to_zero();

    let grid_top =
        block_cursor + geometry_border.top + padding.top + collapsed_structural_outer_excess.top;
    let mut row_starts = Vec::with_capacity(row_heights.len());
    let mut row_cursor = grid_top
        + if row_heights.is_empty() {
            LayoutUnit::zero()
        } else {
            block_spacing
        };
    for &height in &row_heights {
        row_starts.push(row_cursor);
        row_cursor = row_cursor + height + block_spacing;
    }

    // Table column backgrounds sit below section/row/cell backgrounds.
    let cells_top = grid_top + block_spacing;
    let cells_height = row_heights
        .iter()
        .copied()
        .fold(LayoutUnit::zero(), |a, b| a + b)
        + block_spacing * LayoutUnit::from_i32(model.rows.len().saturating_sub(1) as i32);
    let grid_border_box_offset = block_cursor;
    if !model.captions.is_empty() {
        // Captions belong to the table wrapper but sit outside the table-grid
        // border/background box. Keep the wrapper as the fragmentation and
        // containing-block owner while painting grid decoration on this
        // structural child at the grid's actual block position.
        let mut grid_decoration = Fragment::new_box(
            table_id,
            PhysicalSize::new(border_box_width, grid_border_box_height),
        );
        grid_decoration.box_ownership = FragmentBoxOwnership::LayoutHelper;
        grid_decoration.table_part = Some(FragmentTablePart::GridDecoration);
        grid_decoration.collapsed_table_border_participant = resolved.is_some();
        grid_decoration.offset = PhysicalOffset::new(LayoutUnit::zero(), block_cursor);
        grid_decoration.border = if resolved.is_some() {
            BoxStrut::zero()
        } else {
            border
        };
        grid_decoration.padding = padding;
        grid_decoration.element_scrollbars = element_scrollbars;
        children.push(grid_decoration);
    }
    // Horizontal border/padding fields remain physical; vertical fields are
    // already algorithm logical struts. Select the real logical inline start
    // before converting each section/column box to its stored coordinates.
    let table_inline_start = if writing_direction.is_horizontal() && writing_direction.is_rtl() {
        geometry_border.right + padding.right + gutters.right
    } else {
        geometry_border.left + padding.left + gutters.left
    };
    // Blink's ColumnGeometriesBuilder retains one full-span positioning box
    // per authored column/group, with the group preceding its child columns.
    // The cells, rather than these boxes, determine the painted area below.
    let mut column_offsets = Vec::with_capacity(column_count);
    let mut column_cursor = table_inline_start + inline_spacing;
    for &width in &track_widths {
        column_offsets.push(column_cursor);
        column_cursor = column_cursor + width + inline_spacing;
    }
    let mut column_sources: Vec<_> = model
        .column_group_sources
        .iter()
        .map(|source| (source, true))
        .chain(model.column_sources.iter().map(|source| (source, false)))
        .filter(|(source, _)| source.start < column_count)
        .collect();
    // Groups are disjoint in the repaired table model. For the same starting
    // track a group precedes its first child; other sources follow grid order.
    column_sources.sort_by_key(|(source, is_group)| (source.start, !is_group));
    for (source, is_group) in column_sources {
        let end = source.start.saturating_add(source.span).min(column_count);
        let span = end - source.start;
        if span == 0 {
            // Nothing is in these columns: an empty box, without border
            // spacing, at the end of the column before.
            if let Some(before) = source.start.checked_sub(1) {
                let end = column_offsets[before] + track_widths[before];
                let zero = LayoutUnit::zero();
                let mut column = Fragment::new_box(source.node_id, PhysicalSize::zero());
                column.offset.left =
                    table_part_inline_offset(end, zero, border_box_width, writing_direction);
                children.push(column);
            }
            continue;
        }
        let last = end - 1;
        let width = column_offsets[last] + track_widths[last] - column_offsets[source.start];
        let mut column = Fragment::new_box(source.node_id, PhysicalSize::new(width, cells_height));
        column.table_part = Some(if is_group {
            FragmentTablePart::ColumnGroup {
                start_column: source.start,
                span,
            }
        } else {
            FragmentTablePart::Column {
                start_column: source.start,
                span,
            }
        });
        column.table_column_background_inline_offset =
            Some(column_offsets[source.start] - column_offsets[0]);
        column.border = BoxStrut::zero();
        column.collapsed_table_border_participant = resolved.is_some();
        column.padding = logical_padding(
            &doc.node(source.node_id).style,
            grid_outer_width,
            writing_direction,
        );
        column.offset = PhysicalOffset::new(
            table_part_inline_offset(
                column_offsets[source.start],
                width,
                border_box_width,
                writing_direction,
            ),
            cells_top,
        );
        children.push(column);
    }

    // Sections exclude the two exterior spacing strips. The first cell's
    // canonical offset already excludes one spacing; both authored row bounds
    // and background positioning must use this same inner track extent.
    // Blink TableLayoutAlgorithm uses BorderPadding for column constraints,
    // ComputeRows and intrinsic sizing, then BorderScrollbarPadding for section
    // available size and placement. Preserve the assigned cell/column tracks;
    // the section/row box alone consumes the reserved inline gutter.
    let section_inline_size = (actual_grid_width
        + inline_spacing * LayoutUnit::from_i32(column_count.saturating_sub(1) as i32)
        - gutters.inline_sum())
    .clamp_negative_to_zero();
    let table_content_left = table_part_inline_offset(
        table_inline_start + inline_spacing,
        section_inline_size,
        border_box_width,
        writing_direction,
    );
    let mut column_cursor = inline_spacing;
    let canonical_columns: Vec<_> = track_widths
        .iter()
        .enumerate()
        .map(|(index, &size)| {
            let column = ColumnTrack {
                start: column_cursor,
                inline_size: size,
                collapsed: collapsed_columns[index],
            };
            column_cursor = column_cursor + size + inline_spacing;
            column
        })
        .collect();
    let canonical_rows: Vec<_> = row_heights
        .iter()
        .enumerate()
        .map(|(index, &size)| RowTrack {
            block_size: size,
            collapsed: collapsed_rows[index],
        })
        .collect();
    let mut row_cells: Vec<Vec<Fragment>> = vec![Vec::new(); model.rows.len()];
    for mut cell in laid_cells {
        let span_end = cell.slot.row + cell.slot.row_span;
        let span_height = row_heights[cell.slot.row..span_end]
            .iter()
            .copied()
            .fold(LayoutUnit::zero(), |a, b| a + b)
            + block_spacing * LayoutUnit::from_i32(cell.slot.row_span.saturating_sub(1) as i32);
        if table_grid_block_is_definite
            && subtree_uses_percentage_block_size(doc, cell.slot.node_id, writing_direction)
        {
            // Percentage block sizes inside a cell are indefinite during the
            // table's intrinsic pass. Once a definite table height has been
            // distributed to rows, lay out that cell again using its final
            // spanned row height as the percentage basis.
            let mut percentage_space = space.clone();
            percentage_space.percentage_resolution_block_size = span_height;
            percentage_space.available_block_size = span_height;
            cell = layout_cell(
                doc,
                cell.slot,
                cell.fragment.size.width,
                &percentage_space,
                span_height,
                cell_used_border(resolved.as_ref(), cell.slot, writing_direction),
            );
        }
        let spare = (span_height - cell.alignment_height).clamp_negative_to_zero();
        let align_offset = match doc.node(cell.slot.node_id).style.vertical_align {
            VerticalAlign::Middle => spare / 2,
            VerticalAlign::Bottom => spare,
            VerticalAlign::Baseline if cell.slot.row_span == 1 => {
                (row_baselines[cell.slot.row] - cell.baseline).clamp_negative_to_zero()
            }
            _ => LayoutUnit::zero(),
        };
        shift_children(&mut cell.fragment, align_offset);
        cell.fragment.table_row_span = cell.slot.row_span;
        cell.fragment.table_part = Some(FragmentTablePart::Cell {
            column_index: cell.slot.column,
        });
        let geometry = locate_cell(
            &cell_area(cell.slot),
            &canonical_columns,
            &canonical_rows,
            LogicalSize::new(inline_spacing, block_spacing),
        )
        .expect("placed cell has canonical grid tracks");
        cell.fragment.size = PhysicalSize::new(
            geometry.rect.size.inline_size,
            geometry.rect.size.block_size,
        );
        let logical_left = geometry.rect.offset.inline_offset;
        let left = table_part_inline_offset(
            logical_left,
            cell.fragment.size.width,
            section_inline_size,
            writing_direction,
        );
        cell.fragment.offset = PhysicalOffset::new(left, LayoutUnit::zero());
        cell.fragment.collapsed_table_border_participant = resolved.is_some();
        cell.fragment.is_hidden_for_paint |= geometry.hidden || collapsed_rows[cell.slot.row];
        if cell.fragment.principal_box_rect.is_some() {
            // The originating cell adopts the assigned border box. Real
            // continuation ownership remains unchanged; fragmentation must
            // subsequently slice this box with its actual continuation.
            cell.fragment.principal_box_rect = Some(PhysicalRect::new(
                PhysicalOffset::zero(),
                cell.fragment.size,
            ));
        }
        let internal_relative_block_base = model.rows[cell.slot.row]
            .group_id
            .map(|group_id| {
                definite_table_internal_block_base(
                    doc,
                    group_id,
                    space.percentage_resolution_block_size,
                    writing_direction,
                )
            })
            .filter(|size| *size > LayoutUnit::zero())
            .or_else(|| {
                let size = definite_table_internal_block_base(
                    doc,
                    model.rows[cell.slot.row].node_id,
                    space.percentage_resolution_block_size,
                    writing_direction,
                );
                (size > LayoutUnit::zero()).then_some(size)
            })
            .unwrap_or_else(|| {
                definite_table_internal_block_base(
                    doc,
                    table_id,
                    space.percentage_resolution_block_size,
                    writing_direction,
                )
            });
        crate::relative::apply_relative_offset(
            &mut cell.fragment,
            &doc.node(cell.slot.node_id).style,
            grid_outer_width,
            // An auto-height table does not establish a definite block-size
            // percentage base for relative insets on internal table boxes.
            // Fixed-length insets still resolve normally against this zero
            // fallback, while percentages compute to the auto/zero offset.
            internal_relative_block_base,
        );
        row_cells[cell.slot.row].push(cell.fragment);
    }

    let mut row_index = 0usize;
    while row_index < model.rows.len() {
        let group_id = model.rows[row_index].group_id;
        let group_start = row_index;
        let group_end_index = group_end(&model.rows, row_index);
        let group_top = structural_perimeter.map_or(
            row_starts[group_start]
                - if group_start == 0 {
                    collapsed_structural_outer_excess.top
                } else {
                    LayoutUnit::zero()
                },
            |_| block_cursor,
        );
        let group_bottom = structural_perimeter.map_or(
            row_starts[group_end_index - 1]
                + row_heights[group_end_index - 1]
                + if group_end_index == model.rows.len() {
                    collapsed_structural_outer_excess.bottom
                } else {
                    LayoutUnit::zero()
                },
            |_| block_cursor + grid_border_box_height,
        );
        let section_data = resolved.as_ref().map(|_| FragmentRows {
            first_row: group_start,
            boundaries: row_starts[group_start..group_end_index]
                .iter()
                .map(|&offset| offset - group_top)
                .chain(std::iter::once(group_bottom - group_top))
                .collect(),
            first_row_is_cut: false,
            last_row_is_cut: false,
        });
        let mut row_fragments = Vec::new();
        for index in group_start..group_end_index {
            let row_id = model.rows[index].node_id;
            let mut row = Fragment::new_box(
                row_id,
                PhysicalSize::new(
                    section_inline_size,
                    if structural_perimeter.is_some() {
                        grid_border_box_height
                    } else {
                        row_heights[index]
                            + if index == 0 {
                                collapsed_structural_outer_excess.top
                            } else {
                                LayoutUnit::zero()
                            }
                            + if index + 1 == model.rows.len() {
                                collapsed_structural_outer_excess.bottom
                            } else {
                                LayoutUnit::zero()
                            }
                    },
                ),
            );
            if !row_owns_authored_element_box(doc, &model.rows[index]) {
                row.box_ownership = FragmentBoxOwnership::LayoutHelper;
            }
            row.table_part = Some(FragmentTablePart::Row);
            row.border = BoxStrut::zero();
            row.collapsed_table_border_participant = resolved.is_some();
            row.paint_border_after_children = false;
            row.padding = if model.rows[index].anonymous {
                BoxStrut::zero()
            } else {
                logical_padding(&doc.node(row_id).style, grid_outer_width, writing_direction)
            };
            row.offset = PhysicalOffset::new(
                LayoutUnit::zero(),
                if structural_perimeter.is_some() {
                    LayoutUnit::zero()
                } else {
                    row_starts[index]
                        - if index == 0 {
                            collapsed_structural_outer_excess.top
                        } else {
                            LayoutUnit::zero()
                        }
                        - group_top
                },
            );
            row.children = std::mem::take(&mut row_cells[index]).into();
            row.oof_candidates = adopt_child_oof_candidates(&mut row.children);
            row.first_baseline =
                (row_baselines[index] > LayoutUnit::zero()).then_some(row_baselines[index]);
            row.last_baseline = row.first_baseline;
            if !model.rows[index].anonymous {
                crate::relative::apply_relative_offset(
                    &mut row,
                    &doc.node(row_id).style,
                    grid_outer_width,
                    group_id
                        .map(|group_id| {
                            definite_table_internal_block_base(
                                doc,
                                group_id,
                                space.percentage_resolution_block_size,
                                writing_direction,
                            )
                        })
                        .filter(|size| *size > LayoutUnit::zero())
                        .unwrap_or_else(|| {
                            definite_table_internal_block_base(
                                doc,
                                table_id,
                                space.percentage_resolution_block_size,
                                writing_direction,
                            )
                        }),
                );
            }
            resolve_table_box_oof(doc, &mut row);
            row_fragments.push(row);
        }
        if let Some(group_id) = group_id {
            let mut group = Fragment::new_box(
                group_id,
                PhysicalSize::new(section_inline_size, group_bottom - group_top),
            );
            if !is_authored_row_group(doc, group_id) {
                group.box_ownership = FragmentBoxOwnership::LayoutHelper;
            }
            group.table_part = Some(FragmentTablePart::Section);
            group.border = BoxStrut::zero();
            group.collapsed_table_border_participant = resolved.is_some();
            group.collapsed_table_section = section_data;
            group.padding = logical_padding(
                &doc.node(group_id).style,
                grid_outer_width,
                writing_direction,
            );
            group.offset = PhysicalOffset::new(table_content_left, group_top);
            group.children = row_fragments.into();
            group.oof_candidates = adopt_child_oof_candidates(&mut group.children);
            crate::relative::apply_relative_offset(
                &mut group,
                &doc.node(group_id).style,
                grid_outer_width,
                {
                    let own = definite_table_internal_block_base(
                        doc,
                        group_id,
                        space.percentage_resolution_block_size,
                        writing_direction,
                    );
                    if own > LayoutUnit::zero() {
                        own
                    } else {
                        definite_table_internal_block_base(
                            doc,
                            table_id,
                            space.percentage_resolution_block_size,
                            writing_direction,
                        )
                    }
                },
            );
            resolve_table_box_oof(doc, &mut group);
            children.push(group);
        } else if let Some(section_data) = section_data {
            // A repaired anonymous section owns no authored box or style.
            // It still carries the same section projection as an authored
            // group, so border painting and fragmentation consume real rows.
            let mut section = Fragment::new_box(
                NodeId::NONE,
                PhysicalSize::new(section_inline_size, group_bottom - group_top),
            );
            section.box_ownership = FragmentBoxOwnership::LayoutHelper;
            section.table_part = Some(FragmentTablePart::Section);
            section.skip_box_decoration = true;
            section.collapsed_table_border_participant = true;
            section.collapsed_table_section = Some(section_data);
            section.offset = PhysicalOffset::new(table_content_left, group_top);
            section.children = row_fragments.into();
            section.oof_candidates = adopt_child_oof_candidates(&mut section.children);
            children.push(section);
        } else {
            for mut row in row_fragments {
                row.offset.left = row.offset.left + table_content_left;
                row.offset.top = row.offset.top + group_top;
                children.push(row);
            }
        }
        row_index = group_end_index;
    }

    block_cursor = block_cursor + grid_border_box_height;
    for mut caption in bottom_captions {
        let caption_margin = logical_margins(
            &doc.node(caption.node_id).style,
            border_box_width,
            writing_direction,
        );
        block_cursor = block_cursor + caption_margin.top;
        caption.offset = PhysicalOffset::new(LayoutUnit::zero(), block_cursor);
        let caption_height = caption.size.height;
        let caption_style = &doc.node(caption.node_id).style;
        crate::relative::apply_relative_offset(
            &mut caption,
            caption_style,
            border_box_width,
            caption_height,
        );
        block_cursor = block_cursor + caption.size.height + caption_margin.bottom;
        children.push(caption);
    }

    let mut table = Fragment::new_box(table_id, PhysicalSize::new(border_box_width, block_cursor));
    // A table with captions has a wrapper box around a separately decorated
    // table grid.  Fragmentation must not reserve the grid's border/padding at
    // the wrapper start, before the top captions; those edges are already
    // represented by `grid_decoration` at the grid's true source position.
    table.border = if model.captions.is_empty() {
        border
    } else {
        BoxStrut::zero()
    };
    table.padding = if model.captions.is_empty() {
        padding
    } else {
        BoxStrut::zero()
    };
    table.margin = margin;
    table.element_scrollbars = element_scrollbars;
    table.table_part = Some(FragmentTablePart::Table);
    table.children = children.into();
    table.skip_box_decoration = !model.captions.is_empty();
    table.collapsed_table_border_participant = resolved.is_some();
    if let Some(borders) = resolved {
        table.collapsed_table_border_data = Some(std::sync::Arc::new(CollapsedGrid {
            resolved_borders: borders,
            column_tracks: canonical_columns,
            row_tracks: canonical_rows,
            origin: LogicalOffset::new(table_inline_start, grid_top),
            extent: LogicalSize::new(actual_grid_width, cells_height),
            flow: writing_direction,
        }));
    }
    table.oof_candidates = adopt_child_oof_candidates(&mut table.children);
    resolve_table_box_oof(doc, &mut table);
    table.first_baseline = row_baselines
        .first()
        .copied()
        .filter(|baseline| *baseline > LayoutUnit::zero())
        .map(|baseline| grid_top + block_spacing + baseline);
    table.last_baseline = row_baselines
        .last()
        .copied()
        .filter(|baseline| *baseline > LayoutUnit::zero())
        .map(|baseline| row_starts.last().copied().unwrap_or(grid_top) + baseline);
    table.has_overflow_clip = crate::scroll_area::has_overflow_clip(doc, table_id);
    if style.border_collapse == BorderCollapse::Collapse {
        fn suppress_collapsed_table_radii(doc: &dyn LayoutDocument, fragment: &mut Fragment) {
            if fragment.node_id != NodeId::NONE
                && matches!(
                    doc.node(fragment.node_id).style.display,
                    Display::TableCell
                        | Display::TableRow
                        | Display::TableRowGroup
                        | Display::TableHeaderGroup
                        | Display::TableFooterGroup
                        | Display::TableColumn
                        | Display::TableColumnGroup
                )
            {
                fragment.ignore_border_radius = true;
            }
            for child in &mut fragment.children {
                suppress_collapsed_table_radii(doc, child);
            }
        }
        suppress_collapsed_table_radii(doc, &mut table);
    }
    project_logical_fragment_tree_to_physical(doc, &mut table, writing_direction);
    table
}

/// Resolve full column/group background positioning after the document's
/// physical continuations are complete. This follows pinned .50
/// TablePainter::ComputeColumnsRect: stitch table block sizes, unite every
/// actual section rectangle (including empty ones and repeated sections),
/// then express that one union relative to each table continuation.
///
/// The retained native tree can keep an anonymous separate-border section as
/// direct rows. Their source-owned row rectangles are exactly that section's
/// extent; they enter the same union without treating captions/cells as sections.
/// Complete monolithic replays retain first+last ownership and begin independent
/// source sequences. Real authored continuations remain in the open sequence;
/// no rectangle/NodeId dedupe collapses a continuation into another box.
pub(crate) fn populate_column_background_positioning(
    doc: &dyn LayoutDocument,
    root: &mut Fragment,
) {
    #[derive(Default)]
    struct Sequence {
        stitched_block_size: LayoutUnit,
        columns_rect: Option<LogicalRect>,
    }
    struct Occurrence {
        sequence: usize,
        stitched_block_offset: LayoutUnit,
        writing_direction: WritingDirectionMode,
    }
    fn union(a: LogicalRect, b: LogicalRect) -> LogicalRect {
        let inline_start = a.inline_offset().min_of(b.inline_offset());
        let block_start = a.block_offset().min_of(b.block_offset());
        let inline_end = a.inline_end().max_of(b.inline_end());
        let block_end = a.block_end().max_of(b.block_end());
        LogicalRect::from_position_and_size(
            inline_start,
            block_start,
            inline_end - inline_start,
            block_end - block_start,
        )
    }
    fn collect(
        doc: &dyn LayoutDocument,
        fragment: &Fragment,
        sequences: &mut Vec<Sequence>,
        open: &mut std::collections::HashMap<NodeId, usize>,
        occurrences: &mut Vec<Occurrence>,
    ) {
        if fragment.table_part == Some(FragmentTablePart::Table) && fragment.owns_element_box() {
            let writing_direction = fragment
                .collapsed_table_border_data
                .as_ref()
                .map(|data| data.flow)
                .or(fragment.fragmentation_writing_direction)
                .unwrap_or_else(|| {
                    let style = &doc.node(fragment.node_id).style;
                    style.direction.writing_direction(style.writing_mode)
                });
            let converter = WritingModeConverter::new(writing_direction, fragment.size);
            let sequence = if fragment.is_first_for_node || !open.contains_key(&fragment.node_id) {
                let index = sequences.len();
                sequences.push(Sequence::default());
                open.insert(fragment.node_id, index);
                index
            } else {
                open[&fragment.node_id]
            };
            let block_offset = sequences[sequence].stitched_block_size;
            for section in &fragment.children {
                if !matches!(
                    section.table_part,
                    Some(FragmentTablePart::Section | FragmentTablePart::Row)
                ) {
                    continue;
                }
                let mut rect =
                    converter.to_logical_rect(PhysicalRect::new(section.offset, section.size));
                rect.offset.block_offset = rect.offset.block_offset + block_offset;
                let previous = sequences[sequence].columns_rect;
                sequences[sequence].columns_rect =
                    Some(previous.map_or(rect, |previous| union(previous, rect)));
            }
            occurrences.push(Occurrence {
                sequence,
                stitched_block_offset: block_offset,
                writing_direction,
            });
            sequences[sequence].stitched_block_size =
                block_offset + converter.to_logical_size(fragment.size).block_size;
            if fragment.is_last_for_node {
                open.remove(&fragment.node_id);
            }
        }
        for child in &fragment.children {
            collect(doc, child, sequences, open, occurrences);
        }
    }
    if !crate::fragment_facts::has_tables(root) {
        return;
    }
    let mut sequences = Vec::new();
    let mut occurrences = Vec::new();
    collect(
        doc,
        root,
        &mut sequences,
        &mut std::collections::HashMap::new(),
        &mut occurrences,
    );
    if occurrences.is_empty() {
        return;
    }
    let mut occurrences = occurrences.iter();
    let assigned = FragmentChanges::find(root, |fragment| {
        if fragment.table_part != Some(FragmentTablePart::Table) || !fragment.owns_element_box() {
            return None;
        }
        let occurrence = occurrences.next().expect("collected in the same order");
        let positioning = sequences[occurrence.sequence].columns_rect.map(|mut rect| {
            rect.offset.block_offset = rect.offset.block_offset - occurrence.stitched_block_offset;
            let converter = WritingModeConverter::new(occurrence.writing_direction, fragment.size);
            TableColumnBackgroundPositioning {
                rect: converter.to_physical_rect(rect),
                writing_direction: occurrence.writing_direction,
            }
        });
        (fragment.table_column_background_positioning != positioning).then_some(positioning)
    });
    assigned.apply(root, |fragment, positioning| {
        fragment.table_column_background_positioning = positioning;
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_dom::ElementTag;
    use div_geometry::Length;
    use div_style::BorderStyle;

    fn count_owned_boxes(fragment: &Fragment, node: NodeId) -> usize {
        usize::from(fragment.node_id == node && fragment.owns_element_box())
            + fragment
                .children
                .iter()
                .map(|child| count_owned_boxes(child, node))
                .sum::<usize>()
    }

    fn count_style_helpers(fragment: &Fragment, node: NodeId) -> usize {
        usize::from(
            fragment.node_id == node
                && fragment.box_ownership == FragmentBoxOwnership::LayoutHelper,
        ) + fragment
            .children
            .iter()
            .map(|child| count_style_helpers(child, node))
            .sum::<usize>()
    }

    #[test]
    fn collapsed_anonymous_sections_carry_source_rows_without_authored_box_ownership() {
        let mut doc = Document::new();
        let table = doc.create_node(ElementTag::Table);
        doc.append_child(doc.root(), table);
        doc.update_resolved_style(table, |style| {
            style.display = Display::Table;
            style.border_collapse = BorderCollapse::Collapse;
        });
        let mut rows = Vec::new();
        let mut cells = Vec::new();
        for _ in 0..2 {
            let row = doc.create_node(ElementTag::TableRow);
            let cell = doc.create_node(ElementTag::TableCell);
            doc.append_child(table, row);
            doc.append_child(row, cell);
            doc.update_resolved_style(row, |style| style.display = Display::TableRow);
            doc.update_resolved_style(cell, |style| {
                style.display = Display::TableCell;
                style.width = Length::px(20.0);
                style.height = Length::px(10.0);
            });
            rows.push(row);
            cells.push(cell);
        }
        let space = ConstraintSpace::for_root(LayoutUnit::from_i32(200), LayoutUnit::from_i32(100));
        let fragment = table_layout_with_layout(&doc, table, &space);
        let sections: Vec<_> = fragment
            .children
            .iter()
            .filter(|child| child.collapsed_table_section.is_some())
            .collect();
        assert_eq!(sections.len(), 1);
        let section = sections[0];
        assert_eq!(section.box_ownership, FragmentBoxOwnership::LayoutHelper);
        assert!(section.node_id.is_none());
        assert!(section.skip_box_decoration);
        assert!(!section.owns_element_box());
        let metadata = section.collapsed_table_section.as_ref().unwrap();
        assert_eq!(metadata.first_row, 0);
        assert_eq!(metadata.boundaries, [0, 10, 20].map(LayoutUnit::from_i32));
        assert_eq!(
            section
                .children
                .iter()
                .map(|row| row.node_id)
                .collect::<Vec<_>>(),
            rows
        );
        for cell in cells {
            assert_eq!(count_owned_boxes(&fragment, cell), 1);
        }
        assert!(fragment.collapsed_table_border_data.is_some());
        assert!(section.collapsed_table_border_data.is_none());
    }

    #[test]
    fn collapsed_section_and_column_boxes_share_physical_rtl_cell_origins() {
        use div_style::Direction;

        for rtl in [false, true] {
            for authored_group in [false, true] {
                for wider_caption in [false, true] {
                    let direction = if rtl { Direction::Rtl } else { Direction::Ltr };
                    let writing_direction = WritingDirectionMode::new(true, false, false, rtl);
                    let mut doc = Document::new();
                    let table = doc.create_node(ElementTag::Table);
                    doc.append_child(doc.root(), table);
                    doc.update_resolved_style(table, |style| {
                        style.display = Display::Table;
                        style.direction = direction;
                        style.border_collapse = BorderCollapse::Collapse;
                        style.border_left_style = BorderStyle::Solid;
                        style.border_left_width = 2;
                        style.border_right_style = BorderStyle::Solid;
                        style.border_right_width = 6;
                    });
                    if wider_caption {
                        let caption = doc.create_node(ElementTag::Div);
                        doc.append_child(table, caption);
                        doc.update_resolved_style(caption, |style| {
                            style.display = Display::TableCaption;
                            style.width = Length::px(200.0);
                            style.height = Length::px(5.0);
                        });
                    }
                    let mut columns = Vec::new();
                    for width in [20.0, 30.0] {
                        let column = doc.create_node(ElementTag::TableColumn);
                        doc.append_child(table, column);
                        doc.update_resolved_style(column, |style| {
                            style.display = Display::TableColumn;
                            style.width = Length::px(width);
                        });
                        columns.push(column);
                    }
                    let parent = if authored_group {
                        let group = doc.create_node(ElementTag::TableBody);
                        doc.append_child(table, group);
                        doc.update_resolved_style(group, |style| {
                            style.display = Display::TableRowGroup;
                            style.direction = direction;
                        });
                        group
                    } else {
                        table
                    };
                    let row = doc.create_node(ElementTag::TableRow);
                    doc.append_child(parent, row);
                    doc.update_resolved_style(row, |style| {
                        style.display = Display::TableRow;
                        style.direction = direction;
                    });
                    let mut cells = Vec::new();
                    for width in [20.0, 30.0] {
                        let cell = doc.create_node(ElementTag::TableCell);
                        doc.append_child(row, cell);
                        doc.update_resolved_style(cell, |style| {
                            style.display = Display::TableCell;
                            style.direction = direction;
                            style.width = Length::px(width);
                            style.height = Length::px(10.0);
                        });
                        cells.push(cell);
                    }
                    let space = ConstraintSpace::for_root_with_writing_direction(
                        LayoutUnit::from_i32(400),
                        LayoutUnit::from_i32(100),
                        writing_direction,
                    );
                    let fragment = table_layout_with_layout(&doc, table, &space);
                    let graph = fragment.collapsed_table_border_data.as_ref().unwrap();
                    let section = fragment
                        .children
                        .iter()
                        .find(|child| child.collapsed_table_section.is_some())
                        .unwrap();
                    let expected_inline_start = LayoutUnit::from_i32(if rtl { 3 } else { 1 });
                    assert_eq!(graph.origin.inline_offset, expected_inline_start);
                    if rtl {
                        assert_eq!(
                            section.offset.left + section.size.width,
                            fragment.size.width - expected_inline_start,
                        );
                    } else {
                        assert_eq!(section.offset.left, expected_inline_start);
                    }
                    let row_fragment = section
                        .children
                        .iter()
                        .find(|child| child.node_id == row)
                        .unwrap();
                    let mut physical_positions = Vec::new();
                    for (column, cell) in columns.iter().zip(cells.iter()) {
                        let column_fragment = fragment
                            .children
                            .iter()
                            .find(|child| child.node_id == *column)
                            .unwrap();
                        let cell_fragment = row_fragment
                            .children
                            .iter()
                            .find(|child| child.node_id == *cell)
                            .unwrap();
                        assert_eq!(
                            column_fragment.offset.left,
                            section.offset.left
                                + row_fragment.offset.left
                                + cell_fragment.offset.left,
                        );
                        assert_eq!(column_fragment.size.width, cell_fragment.size.width);
                        physical_positions.push(column_fragment.offset.left);
                    }
                    assert_eq!(physical_positions[0] > physical_positions[1], rtl);
                    assert_eq!(section.node_id.is_none(), !authored_group);
                }
            }
        }
    }

    #[test]
    fn collapsed_cells_use_winning_half_widths_before_track_and_content_sizing() {
        let mut doc = Document::new();
        let table = doc.create_node(ElementTag::Table);
        let row = doc.create_node(ElementTag::TableRow);
        let first = doc.create_node(ElementTag::TableCell);
        let second = doc.create_node(ElementTag::TableCell);
        doc.append_child(doc.root(), table);
        doc.append_child(table, row);
        doc.append_child(row, first);
        doc.append_child(row, second);
        doc.update_resolved_style(table, |style| {
            style.display = Display::Table;
            style.border_collapse = BorderCollapse::Collapse;
        });
        doc.update_resolved_style(row, |style| style.display = Display::TableRow);
        for cell in [first, second] {
            doc.update_resolved_style(cell, |style| {
                style.display = Display::TableCell;
                style.width = Length::px(20.0);
                style.border_left_style = BorderStyle::Solid;
                style.border_right_style = BorderStyle::Solid;
                style.border_left_width = 1;
                style.border_right_width = 1;
            });
        }
        doc.update_resolved_style(second, |style| style.border_left_width = 7);
        let model = collect_table_model(&doc, table);
        let (slots, columns) = place_cells(&doc, &model.rows);
        let direction = WritingDirectionMode::horizontal_ltr();
        let grid = resolve_collapsed_grid(&doc, table, &model, &slots, columns, direction)
            .expect("collapsed borders");
        let first_used = cell_used_border(Some(&grid), slots[0], direction).unwrap();
        assert_eq!(first_used.left, LayoutUnit::from_f32(0.5));
        assert_eq!(first_used.right, LayoutUnit::from_f32(3.5));
        let tracks = measure_tracks(&doc, table, &model, &slots, columns, direction, Some(&grid));
        for track in &tracks[..2] {
            assert_eq!(track.min, LayoutUnit::from_i32(4));
            assert_eq!(track.max, LayoutUnit::from_i32(24));
        }
        let space = ConstraintSpace::for_root(LayoutUnit::from_i32(200), LayoutUnit::from_i32(100));
        let cell = layout_cell(
            &doc,
            slots[0],
            LayoutUnit::from_i32(24),
            &space,
            INDEFINITE_SIZE,
            Some(first_used),
        );
        assert_eq!(cell.fragment.border, first_used);
        assert_eq!(cell.fragment.size.width, LayoutUnit::from_i32(24));
        assert!(cell.fragment.owns_element_box());
    }

    #[test]
    fn positive_and_zero_rowspans_stop_at_their_repaired_section() {
        for authored_span in [0, 9] {
            let mut doc = Document::new();
            let table = doc.create_node(ElementTag::Table);
            doc.update_resolved_style(table, |style| style.display = Display::Table);
            doc.append_child(doc.root(), table);
            let mut cells = Vec::new();
            for row_count in [2, 1] {
                let group = doc.create_node(ElementTag::TableBody);
                doc.update_resolved_style(group, |style| style.display = Display::TableRowGroup);
                doc.append_child(table, group);
                for _ in 0..row_count {
                    let row = doc.create_node(ElementTag::TableRow);
                    let cell = doc.create_node(ElementTag::TableCell);
                    doc.update_resolved_style(row, |style| style.display = Display::TableRow);
                    doc.update_resolved_style(cell, |style| style.display = Display::TableCell);
                    doc.append_child(group, row);
                    doc.append_child(row, cell);
                    cells.push(cell);
                }
            }
            doc.node_mut(cells[0]).table_row_span = authored_span;
            let model = collect_table_model(&doc, table);
            let (slots, _) = place_cells(&doc, &model.rows);
            assert_eq!(slots[0].row_span, 2);
            assert_eq!((slots[2].row, slots[2].column), (2, 0));
            assert_ne!(model.rows[1].section_id, model.rows[2].section_id);
        }
    }

    #[test]
    fn columns_keep_distinct_column_and_group_border_sources() {
        let mut doc = Document::new();
        let table = doc.create_node(ElementTag::Table);
        let group = doc.create_node(ElementTag::TableColumnGroup);
        let column = doc.create_node(ElementTag::TableColumn);
        doc.append_child(table, group);
        doc.append_child(group, column);
        doc.update_resolved_style(table, |style| style.display = Display::Table);
        doc.update_resolved_style(group, |style| style.display = Display::TableColumnGroup);
        doc.update_resolved_style(column, |style| style.display = Display::TableColumn);
        doc.node_mut(column).table_col_span = 3;
        let model = collect_table_model(&doc, table);
        assert_eq!(model.columns, [column, column, column]);
        assert_eq!(model.column_sources.len(), 1);
        assert_eq!(model.column_sources[0].span, 3);
        assert_eq!(model.column_group_sources.len(), 1);
        assert_eq!(model.column_group_sources[0].node_id, group);
        assert_eq!(model.column_group_sources[0].span, 3);
    }

    #[test]
    fn colgroup_displayed_as_cell_does_not_span() {
        let mut doc = Document::new();
        let table = doc.create_node(ElementTag::Table);
        let group = doc.create_node(ElementTag::TableColumnGroup);
        doc.append_child(doc.root(), table);
        doc.append_child(table, group);
        doc.update_resolved_style(table, |style| style.display = Display::Table);
        doc.update_resolved_style(group, |style| style.display = Display::TableCell);
        // The element supplies span="2"; colspan="2" cannot make it a td/th.
        doc.node_mut(group).table_col_span = 2;

        let model = collect_table_model(&doc, table);
        let (slots, column_count) = place_cells(&doc, &model.rows);
        assert_eq!(slots.len(), 1);
        assert_eq!(slots[0].node_id, group);
        assert_eq!(slots[0].column_span, 1);
        assert_eq!(column_count, 1);
    }

    #[test]
    fn column_span_is_specific_to_the_html_column_element() {
        for display in [Display::TableColumn, Display::TableColumnGroup] {
            for (tag, span) in [
                (ElementTag::TableColumn, 2),
                (ElementTag::TableColumnGroup, 2),
                (ElementTag::TableCell, 1),
            ] {
                let mut doc = Document::new();
                let node = doc.create_node(tag);
                doc.update_resolved_style(node, |style| style.display = display);
                doc.node_mut(node).table_col_span = 2;
                let mut model = TableModel::default();
                collect_columns(&doc, node, &mut model);
                assert_eq!(model.columns, vec![node; span], "{tag:?} as {display:?}");
            }
        }
    }

    #[test]
    fn table_without_columns_has_no_border_spacing() {
        // Chromium 147 lays out these tables with `border-spacing: 10px 7px`
        // at 0x0, 0x10 (an empty 10px row) and the caption's 30px width.
        let mut doc = Document::new();
        let table = |doc: &mut Document| {
            let table = doc.create_node(ElementTag::Table);
            doc.append_child(doc.root(), table);
            doc.update_resolved_style(table, |style| {
                style.display = Display::Table;
                style.border_collapse = BorderCollapse::Separate;
                style.border_spacing = (Length::px(10.0), Length::px(7.0));
            });
            table
        };
        let empty = table(&mut doc);
        let with_row = table(&mut doc);
        let group = doc.create_node(ElementTag::TableBody);
        let row = doc.create_node(ElementTag::TableRow);
        doc.append_child(with_row, group);
        doc.append_child(group, row);
        doc.update_resolved_style(group, |style| style.display = Display::TableRowGroup);
        doc.update_resolved_style(row, |style| {
            style.display = Display::TableRow;
            style.height = Length::px(10.0);
        });
        let with_caption = table(&mut doc);
        let caption = doc.create_node(ElementTag::Div);
        doc.append_child(with_caption, caption);
        doc.update_resolved_style(caption, |style| {
            style.display = Display::TableCaption;
            style.width = Length::px(30.0);
            style.height = Length::px(16.0);
        });
        let space = ConstraintSpace::for_root(LayoutUnit::from_i32(200), LayoutUnit::from_i32(200));
        for (table, width, height) in [(empty, 0, 0), (with_row, 0, 10), (with_caption, 30, 16)] {
            let fragment = table_layout_with_layout(&doc, table, &space);
            assert_eq!(
                fragment.size,
                PhysicalSize::new(LayoutUnit::from_i32(width), LayoutUnit::from_i32(height)),
            );
            let sizes = compute_table_intrinsic_sizes_with_layout(&doc, table);
            assert_eq!(sizes.min_content_inline_size, LayoutUnit::from_i32(width));
        }
        assert_eq!(
            compute_table_intrinsic_sizes_with_layout(&doc, empty).min_content_block_size,
            LayoutUnit::zero(),
        );
    }

    #[test]
    fn collapsed_table_without_cells_has_no_border() {
        let mut doc = Document::new();
        let table = |doc: &mut Document| {
            let table = doc.create_node(ElementTag::Table);
            doc.append_child(doc.root(), table);
            doc.update_resolved_style(table, |style| {
                style.display = Display::Table;
                style.border_collapse = BorderCollapse::Collapse;
                style.border_top_style = BorderStyle::Solid;
                style.border_right_style = BorderStyle::Solid;
                style.border_bottom_style = BorderStyle::Solid;
                style.border_left_style = BorderStyle::Solid;
                style.border_top_width = 10;
                style.border_right_width = 10;
                style.border_bottom_width = 10;
                style.border_left_width = 10;
            });
            table
        };
        let empty = table(&mut doc);
        let with_row = table(&mut doc);
        let group = doc.create_node(ElementTag::TableBody);
        let row = doc.create_node(ElementTag::TableRow);
        doc.append_child(with_row, group);
        doc.append_child(group, row);
        doc.update_resolved_style(group, |style| style.display = Display::TableRowGroup);
        doc.update_resolved_style(row, |style| {
            style.display = Display::TableRow;
            style.height = Length::px(10.0);
        });
        let space = ConstraintSpace::for_root(LayoutUnit::from_i32(200), LayoutUnit::from_i32(200));
        for (table, height) in [(empty, 0), (with_row, 10)] {
            let fragment = table_layout_with_layout(&doc, table, &space);
            assert_eq!(
                fragment.size,
                PhysicalSize::new(LayoutUnit::zero(), LayoutUnit::from_i32(height)),
            );
            assert_eq!(fragment.border, BoxStrut::zero());
            assert!(fragment.collapsed_table_border_participant);
            let grid = fragment.collapsed_table_border_data.as_ref().unwrap();
            assert!(!grid.resolved_borders.has_cells());
            let sizes = compute_table_intrinsic_sizes_with_layout(&doc, table);
            assert_eq!(sizes.min_content_inline_size, LayoutUnit::zero());
        }
    }

    #[test]
    fn separate_spacing_is_outside_section_boxes_in_every_writing_direction() {
        for writing_mode in [
            div_style::WritingMode::HorizontalTb,
            div_style::WritingMode::VerticalRl,
            div_style::WritingMode::VerticalLr,
            div_style::WritingMode::SidewaysRl,
            div_style::WritingMode::SidewaysLr,
        ] {
            for direction in [div_style::Direction::Ltr, div_style::Direction::Rtl] {
                let writing_direction = direction.writing_direction(writing_mode);
                let mut doc = Document::new();
                let table = doc.create_node(ElementTag::Table);
                let group = doc.create_node(ElementTag::TableBody);
                let row = doc.create_node(ElementTag::TableRow);
                doc.append_child(doc.root(), table);
                doc.append_child(table, group);
                doc.append_child(group, row);
                for (node, display) in [
                    (table, Display::Table),
                    (group, Display::TableRowGroup),
                    (row, Display::TableRow),
                ] {
                    doc.update_resolved_style(node, |style| {
                        style.display = display;
                        style.direction = direction;
                        style.writing_mode = writing_mode;
                    });
                }
                doc.update_resolved_style(table, |style| {
                    style.border_collapse = BorderCollapse::Separate;
                    style.border_spacing = (Length::px(3.0), Length::zero());
                });
                let mut ids = Vec::new();
                for width in [20.0, 30.0] {
                    let cell = doc.create_node(ElementTag::TableCell);
                    doc.append_child(row, cell);
                    doc.update_resolved_style(cell, |style| {
                        style.display = Display::TableCell;
                        style.direction = direction;
                        style.writing_mode = writing_mode;
                        if writing_direction.is_horizontal() {
                            style.width = Length::px(width);
                            style.height = Length::px(10.0);
                        } else {
                            style.height = Length::px(width);
                            style.width = Length::px(10.0);
                        }
                    });
                    ids.push(cell);
                }
                let space = ConstraintSpace::for_root_with_writing_direction(
                    LayoutUnit::from_i32(200),
                    LayoutUnit::from_i32(200),
                    writing_direction,
                );
                let fragment = table_layout_with_layout(&doc, table, &space);
                let group_fragment = fragment
                    .children
                    .iter()
                    .find(|child| child.node_id == group)
                    .unwrap();
                let converter = WritingModeConverter::new(writing_direction, fragment.size);
                let group_rect = converter.to_logical_rect(PhysicalRect::new(
                    group_fragment.offset,
                    group_fragment.size,
                ));
                assert_eq!(group_rect.inline_offset(), LayoutUnit::from_i32(3));
                assert_eq!(group_rect.inline_size(), LayoutUnit::from_i32(53));
                let row_fragment = group_fragment
                    .children
                    .iter()
                    .find(|child| child.node_id == row)
                    .unwrap();
                let row_converter = WritingModeConverter::new(writing_direction, row_fragment.size);
                assert_eq!(
                    row_converter.to_logical_size(row_fragment.size).inline_size,
                    LayoutUnit::from_i32(53)
                );
                for (id, expected) in ids.into_iter().zip([0, 23]) {
                    let cell = row_fragment
                        .children
                        .iter()
                        .find(|child| child.node_id == id)
                        .unwrap();
                    assert_eq!(
                        row_converter
                            .to_logical_offset(cell.offset, cell.size)
                            .inline_offset,
                        LayoutUnit::from_i32(expected)
                    );
                }
            }
        }
    }

    #[test]
    fn column_positioning_stitches_actual_sections_and_empty_continuations() {
        let mut doc = Document::new();
        let table = doc.create_node(ElementTag::Table);
        let section = doc.create_node(ElementTag::TableBody);
        doc.update_resolved_style(table, |style| style.display = Display::Table);
        doc.update_resolved_style(section, |style| style.display = Display::TableRowGroup);
        let mut root = Fragment::new_box(
            doc.root(),
            PhysicalSize::new(LayoutUnit::from_i32(90), LayoutUnit::from_i32(30)),
        );
        for (index, (table_height, section_y, section_height)) in
            [(10, 0, 8), (12, 1, 10), (6, 5, 0)].into_iter().enumerate()
        {
            let mut continuation = Fragment::new_box(
                table,
                PhysicalSize::new(LayoutUnit::from_i32(30), LayoutUnit::from_i32(table_height)),
            );
            continuation.table_part = Some(FragmentTablePart::Table);
            continuation.is_first_for_node = index == 0;
            continuation.is_last_for_node = index == 2;
            let mut child = Fragment::new_box(
                section,
                PhysicalSize::new(
                    LayoutUnit::from_i32(20),
                    LayoutUnit::from_i32(section_height),
                ),
            );
            child.table_part = Some(FragmentTablePart::Section);
            child.offset =
                PhysicalOffset::new(LayoutUnit::from_i32(2), LayoutUnit::from_i32(section_y));
            continuation.children.push(child);
            root.children.push(continuation);
        }
        populate_column_background_positioning(&doc, &mut root);
        for (continuation, y) in root.children.iter().zip([0, -10, -22]) {
            assert_eq!(
                continuation
                    .table_column_background_positioning
                    .unwrap()
                    .rect,
                PhysicalRect::from_xywh(
                    LayoutUnit::from_i32(2),
                    LayoutUnit::from_i32(y),
                    LayoutUnit::from_i32(20),
                    LayoutUnit::from_i32(27)
                )
            );
        }
        // A complete replay of one authored box is an independent sequence;
        // sharing its source node never makes its positioning area twice as tall.
        let mut replay = root.children[0].clone();
        replay.is_first_for_node = true;
        replay.is_last_for_node = true;
        root.children = vec![replay.clone(), replay].into();
        populate_column_background_positioning(&doc, &mut root);
        for replay in &root.children {
            assert_eq!(
                replay
                    .table_column_background_positioning
                    .unwrap()
                    .rect
                    .size
                    .height,
                LayoutUnit::from_i32(8)
            );
        }
    }

    #[test]
    fn real_multicol_tables_receive_full_column_positioning_after_root_layout() {
        for collapse in [BorderCollapse::Collapse, BorderCollapse::Separate] {
            for fill in [div_style::ColumnFill::Balance, div_style::ColumnFill::Auto] {
                for explicit_section in [false, true] {
                    let mut doc = Document::new();
                    let columns = doc.create_node(ElementTag::Div);
                    let table = doc.create_node(ElementTag::Table);
                    let column = doc.create_node(ElementTag::TableColumn);
                    doc.append_child(doc.root(), columns);
                    doc.append_child(columns, table);
                    doc.append_child(table, column);
                    doc.update_resolved_style(columns, |style| {
                        style.display = Display::Block;
                        style.width = Length::px(80.0);
                        style.height = Length::px(25.0);
                        style.column_fill = fill;
                        style.column_count = Some(2);
                        style.column_gap = Some(Length::zero());
                    });
                    doc.update_resolved_style(table, |style| {
                        style.display = Display::Table;
                        style.border_collapse = collapse;
                    });
                    doc.update_resolved_style(column, |style| style.display = Display::TableColumn);
                    let row_parent = if explicit_section {
                        let group = doc.create_node(ElementTag::TableBody);
                        doc.append_child(table, group);
                        doc.update_resolved_style(group, |style| {
                            style.display = Display::TableRowGroup
                        });
                        group
                    } else {
                        table
                    };
                    for _ in 0..6 {
                        let row = doc.create_node(ElementTag::TableRow);
                        let cell = doc.create_node(ElementTag::TableCell);
                        doc.append_child(row_parent, row);
                        doc.append_child(row, cell);
                        doc.update_resolved_style(row, |style| style.display = Display::TableRow);
                        doc.update_resolved_style(cell, |style| {
                            style.display = Display::TableCell;
                            style.width = Length::px(20.0);
                            style.height = Length::px(10.0);
                        });
                    }
                    let root = block_layout_with_layout(
                        &doc,
                        doc.root(),
                        &ConstraintSpace::for_root(
                            LayoutUnit::from_i32(200),
                            LayoutUnit::from_i32(100),
                        ),
                    );
                    fn collect<'a>(
                        fragment: &'a Fragment,
                        node: NodeId,
                        results: &mut Vec<&'a Fragment>,
                    ) {
                        if fragment.node_id == node
                            && fragment.table_part == Some(FragmentTablePart::Table)
                        {
                            results.push(fragment);
                        }
                        for child in &fragment.children {
                            collect(child, node, results);
                        }
                    }
                    let mut continuations = Vec::new();
                    collect(&root, table, &mut continuations);
                    // Pinned Chromium .50 fragments both table border models into
                    // 25/25/10px pieces, including anonymous and explicit row groups
                    // with either balanced or automatic column filling.
                    assert_eq!(
                        continuations
                            .iter()
                            .map(|piece| piece.size.height)
                            .collect::<Vec<_>>(),
                        [
                            LayoutUnit::from_i32(25),
                            LayoutUnit::from_i32(25),
                            LayoutUnit::from_i32(10)
                        ]
                    );
                    let full_size = continuations[0]
                        .table_column_background_positioning
                        .unwrap()
                        .rect
                        .size;
                    assert_eq!(
                        full_size,
                        PhysicalSize::new(LayoutUnit::from_i32(20), LayoutUnit::from_i32(60))
                    );
                    for (index, continuation) in continuations.into_iter().enumerate() {
                        let positioning = continuation.table_column_background_positioning.unwrap();
                        assert_eq!(positioning.rect.size, full_size);
                        assert_eq!(
                            positioning.rect.y(),
                            LayoutUnit::from_i32(-25 * index as i32)
                        );
                        assert!(positioning.rect.size.height > continuation.size.height);
                    }
                }
            }
        }
    }

    #[test]
    fn column_background_sources_keep_full_spans_and_originating_cell_indices() {
        for collapse in [BorderCollapse::Separate, BorderCollapse::Collapse] {
            let mut doc = Document::new();
            let table = doc.create_node(ElementTag::Table);
            let group = doc.create_node(ElementTag::TableColumnGroup);
            let column = doc.create_node(ElementTag::TableColumn);
            let row = doc.create_node(ElementTag::TableRow);
            let cell = doc.create_node(ElementTag::TableCell);
            doc.append_child(doc.root(), table);
            doc.append_child(table, group);
            doc.append_child(group, column);
            doc.append_child(table, row);
            doc.append_child(row, cell);
            doc.update_resolved_style(table, |style| {
                style.display = Display::Table;
                style.border_collapse = collapse;
            });
            doc.update_resolved_style(group, |style| style.display = Display::TableColumnGroup);
            // With a width, each of the columns is in use, whatever the cells
            // say.
            doc.update_resolved_style(column, |style| {
                style.display = Display::TableColumn;
                style.width = Length::px(20.0);
            });
            doc.update_resolved_style(row, |style| style.display = Display::TableRow);
            doc.update_resolved_style(cell, |style| {
                style.display = Display::TableCell;
                style.width = Length::px(60.0);
                style.height = Length::px(10.0);
            });
            doc.node_mut(column).table_col_span = 3;
            doc.node_mut(cell).table_col_span = 3;
            let fragment = table_layout_with_layout(
                &doc,
                table,
                &ConstraintSpace::for_root(LayoutUnit::from_i32(200), LayoutUnit::from_i32(100)),
            );
            let sources: Vec<_> = fragment
                .children
                .iter()
                .filter(|child| {
                    child
                        .table_part
                        .is_some_and(|part| part.column_range().is_some())
                })
                .collect();
            assert_eq!(
                sources.len(),
                2,
                "one geometry per authored group/column, regardless of span"
            );
            assert_eq!(sources[0].node_id, group);
            assert_eq!(sources[1].node_id, column);
            for source in sources {
                assert_eq!(source.table_part.unwrap().column_range(), Some(0..3));
                assert_eq!(source.size.width, LayoutUnit::from_i32(60));
                assert!(source.owns_element_box());
            }
            fn find_cell(fragment: &Fragment, id: NodeId) -> Option<&Fragment> {
                if fragment.node_id == id
                    && matches!(fragment.table_part, Some(FragmentTablePart::Cell { .. }))
                {
                    return Some(fragment);
                }
                fragment
                    .children
                    .iter()
                    .find_map(|child| find_cell(child, id))
            }
            assert_eq!(
                find_cell(&fragment, cell).unwrap().table_part,
                Some(FragmentTablePart::Cell { column_index: 0 })
            );
        }
    }

    #[test]
    fn collapsed_column_groups_share_marker_order_before_the_table() {
        use crate::resolved_table_borders::GridSegment;

        let mut doc = Document::new();
        let table = doc.create_node(ElementTag::Table);
        doc.append_child(doc.root(), table);
        doc.update_resolved_style(table, |style| {
            style.display = Display::Table;
            style.border_collapse = BorderCollapse::Collapse;
            style.border_bottom_style = BorderStyle::Solid;
            style.border_bottom_width = 4;
        });
        let mut groups = Vec::new();
        let mut columns = Vec::new();
        for _ in 0..2 {
            let group = doc.create_node(ElementTag::TableColumnGroup);
            let column = doc.create_node(ElementTag::TableColumn);
            doc.append_child(table, group);
            doc.append_child(group, column);
            doc.update_resolved_style(group, |style| {
                style.display = Display::TableColumnGroup;
                style.border_top_style = BorderStyle::Solid;
                style.border_right_style = BorderStyle::Solid;
                style.border_bottom_style = BorderStyle::Solid;
                style.border_left_style = BorderStyle::Solid;
                style.border_top_width = 2;
                style.border_right_width = 2;
                style.border_bottom_width = 2;
                style.border_left_width = 2;
            });
            doc.update_resolved_style(column, |style| {
                style.display = Display::TableColumn;
                style.border_left_style = BorderStyle::Solid;
                style.border_left_width = 3;
            });
            groups.push(group);
            columns.push(column);
        }
        let row = doc.create_node(ElementTag::TableRow);
        doc.append_child(table, row);
        doc.update_resolved_style(row, |style| style.display = Display::TableRow);
        for _ in 0..2 {
            let cell = doc.create_node(ElementTag::TableCell);
            doc.append_child(row, cell);
            doc.update_resolved_style(cell, |style| style.display = Display::TableCell);
        }
        let model = collect_table_model(&doc, table);
        let (slots, column_count) = place_cells(&doc, &model.rows);
        let grid = resolve_collapsed_grid(
            &doc,
            table,
            &model,
            &slots,
            column_count,
            WritingDirectionMode::horizontal_ltr(),
        )
        .expect("collapsed borders");
        let winner = |segment| {
            grid.border_at(segment)
                .expect("expected authored structural border winner")
        };
        let first_group = winner(GridSegment::BetweenRows { line: 0, column: 0 });
        let second_group = winner(GridSegment::BetweenRows { line: 0, column: 1 });
        assert_eq!(first_group.owner, groups[0]);
        assert_eq!(second_group.owner, groups[1]);
        assert_eq!(first_group.owner_kind, TableBoxKind::ColumnGroup);
        assert_eq!(second_group.owner_kind, TableBoxKind::ColumnGroup);
        assert_eq!(first_group.width, second_group.width);
        assert_eq!(first_group.style, second_group.style);
        assert_eq!(first_group.tree_position, second_group.tree_position);

        let first_column = winner(GridSegment::BetweenColumns { line: 0, row: 0 });
        let second_column = winner(GridSegment::BetweenColumns { line: 1, row: 0 });
        assert_eq!(first_column.owner, columns[0]);
        assert_eq!(second_column.owner, columns[1]);
        assert_eq!(first_column.owner_kind, TableBoxKind::Column);
        assert_eq!(second_column.owner_kind, TableBoxKind::Column);
        assert_eq!(first_column.tree_position, second_column.tree_position);
        assert_eq!(first_column.tree_position + 1, first_group.tree_position);

        let table_edge = winner(GridSegment::BetweenRows { line: 1, column: 0 });
        assert_eq!(table_edge.owner, table);
        assert_eq!(table_edge.owner_kind, TableBoxKind::Table);
        assert_eq!(table_edge.tree_position, first_group.tree_position + 1);
    }

    #[test]
    fn table_grid_and_anonymous_row_helpers_do_not_own_the_table_box() {
        let mut doc = Document::new();
        let table = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(table, |style| style.display = Display::Table);
        doc.append_child(doc.root(), table);
        let caption = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(caption, |style| {
            style.display = Display::TableCaption;
            style.height = Length::px(2.0);
        });
        doc.append_child(table, caption);
        let cell = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(cell, |style| {
            style.display = Display::TableCell;
            style.width = Length::px(8.0);
            style.height = Length::px(6.0);
        });
        doc.append_child(table, cell);

        let space = ConstraintSpace::for_root(LayoutUnit::from_i32(200), LayoutUnit::from_i32(100));
        let fragment = table_layout_with_layout(&doc, table, &space);
        assert_eq!(count_owned_boxes(&fragment, table), 1);
        assert_eq!(count_style_helpers(&fragment, table), 2);
        assert_eq!(
            fragment
                .children
                .iter()
                .filter(|child| child.table_part == Some(FragmentTablePart::GridDecoration))
                .count(),
            1
        );
        assert_eq!(count_owned_boxes(&fragment, caption), 1);
        assert_eq!(count_owned_boxes(&fragment, cell), 1);
    }

    #[test]
    fn anonymous_row_group_content_retains_one_authored_group_box() {
        for display in [
            Display::TableRowGroup,
            Display::TableHeaderGroup,
            Display::TableFooterGroup,
        ] {
            let mut doc = Document::new();
            let table = doc.create_node(ElementTag::Div);
            doc.update_resolved_style(table, |style| style.display = Display::Table);
            doc.append_child(doc.root(), table);
            let group = doc.create_node(ElementTag::Div);
            doc.update_resolved_style(group, |style| style.display = display);
            doc.append_child(table, group);
            let mut authored_children = Vec::new();
            for _ in 0..2 {
                let child = doc.create_node(ElementTag::Div);
                doc.update_resolved_style(child, |style| {
                    style.display = Display::Block;
                    style.width = Length::px(12.0);
                    style.height = Length::px(7.0);
                });
                doc.append_child(group, child);
                authored_children.push(child);
            }

            let space =
                ConstraintSpace::for_root(LayoutUnit::from_i32(200), LayoutUnit::from_i32(100));
            let fragment = table_layout_with_layout(&doc, table, &space);
            assert_eq!(count_owned_boxes(&fragment, group), 1, "{display:?}");
            assert_eq!(count_style_helpers(&fragment, group), 2, "{display:?}");
            for child in authored_children {
                assert_eq!(count_owned_boxes(&fragment, child), 1, "{display:?}");
            }
        }
    }

    #[test]
    fn authored_table_rows_keep_ownership_when_their_tag_is_generic() {
        let mut doc = Document::new();
        let row_id = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(row_id, |style| style.display = Display::TableRow);
        let row = TableRow {
            node_id: row_id,
            group_id: None,
            section_id: row_id,
            cells: Vec::new(),
            anonymous: false,
        };
        assert!(row_owns_authored_element_box(&doc, &row));
        let mut anonymous = row.clone();
        anonymous.anonymous = true;
        assert!(!row_owns_authored_element_box(&doc, &anonymous));

        doc.update_resolved_style(row_id, |style| style.display = Display::TableRowGroup);
        assert!(!row_owns_authored_element_box(&doc, &row));
        assert!(is_authored_row_group(&doc, row_id));
    }

    #[test]
    fn places_colspan_and_rowspan_without_overlap() {
        let mut doc = Document::new();
        let table = doc.create_node(ElementTag::Table);
        doc.update_resolved_style(table, |style| style.display = Display::Table);
        doc.append_child(doc.root(), table);
        let body = doc.create_node(ElementTag::TableBody);
        doc.update_resolved_style(body, |style| style.display = Display::TableRowGroup);
        doc.append_child(table, body);
        for row_index in 0..2 {
            let row = doc.create_node(ElementTag::TableRow);
            doc.update_resolved_style(row, |style| style.display = Display::TableRow);
            doc.append_child(body, row);
            let cell = doc.create_node(ElementTag::TableCell);
            doc.update_resolved_style(cell, |style| style.display = Display::TableCell);
            if row_index == 0 {
                doc.node_mut(cell).table_row_span = 2;
            }
            doc.append_child(row, cell);
        }
        let model = collect_table_model(&doc, table);
        let (slots, columns) = place_cells(&doc, &model.rows);
        assert_eq!(columns, 2);
        assert_eq!(
            (slots[0].row, slots[0].column, slots[0].row_span),
            (0, 0, 2)
        );
        assert_eq!((slots[1].row, slots[1].column), (1, 1));
    }

    #[test]
    fn table_fixup_preserves_cell_runs_and_reorders_only_first_header_and_footer() {
        let mut doc = Document::new();
        let table = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(table, |style| style.display = Display::Table);
        doc.append_child(doc.root(), table);

        let cell_a = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(cell_a, |style| style.display = Display::TableCell);
        doc.append_child(table, cell_a);

        let footer_a = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(footer_a, |style| style.display = Display::TableFooterGroup);
        doc.append_child(table, footer_a);
        let footer_a_text = doc.create_node(ElementTag::Text);
        doc.append_child(footer_a, footer_a_text);

        let cell_b = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(cell_b, |style| style.display = Display::TableCell);
        doc.append_child(table, cell_b);

        let footer_b = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(footer_b, |style| style.display = Display::TableFooterGroup);
        doc.append_child(table, footer_b);
        let footer_b_text = doc.create_node(ElementTag::Text);
        doc.append_child(footer_b, footer_b_text);

        let cell_c = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(cell_c, |style| style.display = Display::TableCell);
        doc.append_child(table, cell_c);

        let header = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(header, |style| style.display = Display::TableHeaderGroup);
        doc.append_child(table, header);
        let header_text = doc.create_node(ElementTag::Text);
        doc.append_child(header, header_text);

        let model = collect_table_model(&doc, table);
        assert_eq!(model.rows.len(), 6);
        assert_eq!(model.rows[0].group_id, Some(header));
        assert_eq!(model.rows[1].cells, vec![cell_a]);
        assert_eq!(model.rows[2].cells, vec![cell_b]);
        assert_eq!(model.rows[3].group_id, Some(footer_b));
        assert_eq!(model.rows[4].cells, vec![cell_c]);
        assert_eq!(model.rows[5].group_id, Some(footer_a));
    }

    #[test]
    fn fixed_layout_distributes_remaining_track_space() {
        let mut doc = Document::new();
        let table = doc.create_node(ElementTag::Table);
        doc.update_resolved_style(table, |style| style.display = Display::Table);
        doc.append_child(doc.root(), table);
        let col = doc.create_node(ElementTag::TableColumn);
        doc.update_resolved_style(col, |style| style.display = Display::TableColumn);
        doc.update_resolved_style(col, |style| style.width = Length::px(40.0));
        doc.append_child(table, col);
        let model = collect_table_model(&doc, table);
        let direction = WritingDirectionMode::horizontal_ltr();
        let columns = fixed_columns(&doc, &model, &[], 2, LayoutUnit::zero(), direction, None);
        let widths = distribute_fixed(&columns, LayoutUnit::from_i32(100));
        assert_eq!(widths[0].to_i32(), 40);
        assert_eq!(widths[1].to_i32(), 60);
    }

    #[test]
    fn auto_track_distribution_preserves_subpixel_remainder() {
        let tracks = vec![
            TrackContribution {
                min: LayoutUnit::from_raw(2049),
                max: LayoutUnit::from_raw(4100),
            },
            TrackContribution {
                min: LayoutUnit::from_raw(2177),
                max: LayoutUnit::from_raw(3203),
            },
        ];
        let target = LayoutUnit::from_raw(7271);
        let widths = distribute_auto_tracks(&tracks, target);

        assert_eq!(
            widths
                .iter()
                .copied()
                .fold(LayoutUnit::zero(), |sum, width| sum + width),
            target
        );
        assert_eq!(
            widths,
            vec![LayoutUnit::from_raw(4078), LayoutUnit::from_raw(3193)]
        );
    }

    #[test]
    fn auto_track_distribution_matches_chromium_max_guess_rounding() {
        let max = [7060, 7060, 7060, 7060, 7060, 7068, 13312];
        let cases = [
            (
                [3072, 3072, 3072, 3072, 3072, 3072, 6144],
                [6026, 6026, 6026, 6026, 6026, 6032, 11454],
            ),
            (
                [3072, 3072, 3072, 3072, 3072, 3072, 7168],
                [5990, 5990, 5990, 5990, 5990, 5996, 11670],
            ),
        ];

        for (min, expected) in cases {
            let tracks = min
                .into_iter()
                .zip(max)
                .map(|(min, max)| TrackContribution {
                    min: LayoutUnit::from_raw(min),
                    max: LayoutUnit::from_raw(max),
                })
                .collect::<Vec<_>>();
            assert_eq!(
                distribute_auto_tracks(&tracks, LayoutUnit::from_raw(47616)),
                expected.map(LayoutUnit::from_raw)
            );
        }
    }

    #[test]
    fn auto_table_width_honors_unbreakable_cell_min_content() {
        use div_style::{FontFamily, FontFamilyList};

        // The assertion depends on Ahem's fixed advances; use the bundled
        // document-owned face instead of the host's font fallback.
        let mut doc =
            Document::new_with_font_collection(div_text::FontCollection::deterministic_test());
        let table = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(table, |style| style.display = Display::Table);
        doc.update_resolved_style(table, |style| style.width = Length::px(40.0));
        doc.append_child(doc.root(), table);
        let row = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(row, |style| style.display = Display::TableRow);
        doc.append_child(table, row);
        let cell = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(cell, |style| style.display = Display::TableCell);
        doc.append_child(row, cell);
        let text = doc.create_node(ElementTag::Text);
        doc.update_resolved_style(text, |style| style.font_size = 10.0);
        doc.update_resolved_style(text, |style| {
            style.font_family = FontFamilyList {
                families: vec![FontFamily::Named("Ahem".to_string())],
            }
        });
        doc.node_mut(text).text = Some("stretch".to_string());
        doc.append_child(cell, text);

        let intrinsic = compute_table_intrinsic_sizes_with_layout(&doc, table);
        assert!(intrinsic.min_content_inline_size > LayoutUnit::from_i32(40));
    }
}

// Public entry points retain the original native Document signatures.
pub fn compute_table_intrinsic_sizes(doc: &Document, table_id: NodeId) -> IntrinsicSizes {
    compute_table_intrinsic_sizes_with_layout(doc, table_id)
}

pub fn table_layout(doc: &Document, table_id: NodeId, space: &ConstraintSpace) -> Fragment {
    table_layout_with_layout(doc, table_id, space)
}
