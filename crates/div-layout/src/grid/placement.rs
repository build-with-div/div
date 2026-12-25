//! Grid items and the lines and areas that their placement properties name.

use std::collections::HashSet;

use div_dom::{ElementTag, NodeId, PseudoElementKind};
use div_geometry::LayoutUnit;
use div_style::{Display, GridLine, GridPlacement};

use super::alignment::TrackPositions;
use super::lines::{AxisLines, AxisPlacement};
use super::subgrid::{automatic_span, subgridded_axes};
use crate::layout_context::LayoutDocument;

#[derive(Clone)]
pub(super) struct GridItem {
    pub(super) node_id: NodeId,
    pub(super) source_index: usize,
    pub(super) column_start: usize,
    pub(super) column_span: usize,
    pub(super) row_start: usize,
    pub(super) row_span: usize,
}

#[derive(Clone, Copy)]
pub(super) struct AxisRange {
    pub(super) start: usize,
    pub(super) span: usize,
}

pub(super) fn collect_grid_children(
    doc: &dyn LayoutDocument,
    parent: NodeId,
    output: &mut Vec<NodeId>,
) {
    if doc.node(parent).pseudo_kind == Some(PseudoElementKind::ScrollMarkerGroup) {
        fn collect_markers(doc: &dyn LayoutDocument, origin: NodeId, output: &mut Vec<NodeId>) {
            for child_id in doc.children(origin) {
                match doc.node(child_id).pseudo_kind {
                    Some(PseudoElementKind::ScrollMarker)
                    | Some(PseudoElementKind::ColumnScrollMarker) => output.push(child_id),
                    Some(PseudoElementKind::ScrollMarkerGroup) => {}
                    _ => collect_markers(doc, child_id, output),
                }
            }
        }

        let origin = doc.node(parent).pseudo_origin;
        if !origin.is_none() {
            collect_markers(doc, origin, output);
        }
        return;
    }

    for child_id in doc.children(parent) {
        let child = doc.node(child_id);
        if child.style.display == Display::None {
            continue;
        }
        if child.style.display == Display::Contents {
            collect_grid_children(doc, child_id, output);
            continue;
        }
        if child.tag == ElementTag::Text
            && child
                .text
                .as_deref()
                .is_none_or(|text| text.chars().all(char::is_whitespace))
        {
            continue;
        }
        output.push(child_id);
    }
}

/// Where an item is before automatic placement, in tracks of the implicit
/// grid. `None` is an axis in which it is placed automatically.
pub(super) struct ItemPlacement {
    pub(super) node_id: NodeId,
    pub(super) column: Option<AxisRange>,
    pub(super) column_span: usize,
    pub(super) row: Option<AxisRange>,
    pub(super) row_span: usize,
}

/// The items' placements, and how many implicit tracks they need before the
/// explicit grid in each axis.
pub(super) fn item_placements(
    doc: &dyn LayoutDocument,
    children: &[NodeId],
    columns: &AxisLines,
    rows: &AxisLines,
    horizontal: bool,
) -> (Vec<ItemPlacement>, usize, usize) {
    let mut before = (0, 0);
    let resolved: Vec<_> = children
        .iter()
        .filter(|child| !doc.node(**child).style.position.is_absolutely_positioned())
        .map(|child| {
            let style = &doc.node(*child).style;
            let spans = automatic_spans(doc, *child, horizontal);
            let column = columns.resolve(&with_automatic_span(&style.grid_column, spans.0));
            let row = rows.resolve(&with_automatic_span(&style.grid_row, spans.1));
            let missing = |placement| match placement {
                AxisPlacement::Lines { start, .. } => (-start).max(0) as usize,
                AxisPlacement::Auto { .. } => 0,
            };
            before = (before.0.max(missing(column)), before.1.max(missing(row)));
            (*child, column, row)
        })
        .collect();
    let range = |placement, before: usize| match placement {
        AxisPlacement::Lines { start, end } => {
            let span = (end - start) as usize;
            let start = (start + before as i64) as usize;
            (Some(AxisRange { start, span }), span)
        }
        AxisPlacement::Auto { span } => (None, span),
    };
    let items = resolved
        .into_iter()
        .map(|(node_id, column, row)| {
            let (column, column_span) = range(column, before.0);
            let (row, row_span) = range(row, before.1);
            ItemPlacement {
                node_id,
                column,
                column_span,
                row,
                row_span,
            }
        })
        .collect();
    (items, before.0, before.1)
}

/// The spans that the line names of a subgrid give it in the columns and the
/// rows of its parent grid.
fn automatic_spans(
    doc: &dyn LayoutDocument,
    child: NodeId,
    horizontal: bool,
) -> (Option<usize>, Option<usize>) {
    if subgridded_axes(doc, child) == (false, false) {
        return (None, None);
    }
    let style = &doc.node(child).style;
    let columns = automatic_span(&style.grid_template_columns);
    let rows = automatic_span(&style.grid_template_rows);
    if style.writing_mode.is_horizontal() == horizontal {
        (columns, rows)
    } else {
        (rows, columns)
    }
}

fn with_automatic_span(placement: &GridPlacement, span: Option<usize>) -> GridPlacement {
    let mut placement = placement.clone();
    let has_span = [&placement.start, &placement.end]
        .iter()
        .any(|line| matches!(line, GridLine::Span { .. }));
    if let Some(span) = span.filter(|_| !has_span) {
        let span = GridLine::Span {
            count: span as u32,
            name: None,
        };
        if placement.end == GridLine::Auto {
            placement.end = span;
        } else if placement.start == GridLine::Auto {
            placement.start = span;
        }
    }
    placement
}

/// The start and the size of the area between two lines, in the coordinates
/// of `positions`. `padding_box` is the padding box's start and end edge there.
pub(super) fn positioned_area(
    lines: (Option<usize>, Option<usize>),
    positions: &TrackPositions,
    padding_box: (LayoutUnit, LayoutUnit),
) -> (LayoutUnit, LayoutUnit) {
    let start = lines
        .0
        .map_or(padding_box.0, |line| positions.area_start(line));
    let end = lines
        .1
        .map_or(padding_box.1, |line| positions.area_end(line));
    (start, (end - start).clamp_negative_to_zero())
}

/// The cells that items occupy. An item over many cells is kept as one
/// rectangle.
#[derive(Default)]
pub(super) struct Occupied {
    cells: HashSet<(usize, usize)>,
    areas: Vec<(AxisRange, AxisRange)>,
}

const MANY_CELLS: usize = 4096;

impl AxisRange {
    fn meets(self, other: Self) -> bool {
        self.start < other.start + other.span && other.start < self.start + self.span
    }

    fn holds(self, track: usize) -> bool {
        (self.start..self.start + self.span).contains(&track)
    }
}

pub(super) fn cells_free(occupied: &Occupied, column: AxisRange, row: AxisRange) -> bool {
    if occupied
        .areas
        .iter()
        .any(|(columns, rows)| columns.meets(column) && rows.meets(row))
    {
        return false;
    }
    if column.span.saturating_mul(row.span) > occupied.cells.len() {
        return !occupied
            .cells
            .iter()
            .any(|(r, c)| row.holds(*r) && column.holds(*c));
    }
    (row.start..row.start + row.span).all(|r| {
        (column.start..column.start + column.span).all(|c| !occupied.cells.contains(&(r, c)))
    })
}

pub(super) fn occupy(occupied: &mut Occupied, column: AxisRange, row: AxisRange) {
    if column.span.saturating_mul(row.span) > MANY_CELLS {
        occupied.areas.push((column, row));
        return;
    }
    for r in row.start..row.start + row.span {
        for c in column.start..column.start + column.span {
            occupied.cells.insert((r, c));
        }
    }
}
