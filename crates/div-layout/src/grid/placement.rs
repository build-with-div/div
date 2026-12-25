//! Grid items and the lines and areas that their placement properties name.

use std::collections::HashSet;

use div_dom::{ElementTag, NodeId, PseudoElementKind};
use div_style::{Display, GridLine, GridPlacement};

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

pub(super) fn named_line_index(
    names: &[Vec<String>],
    name: &str,
    occurrence: i32,
) -> Option<usize> {
    let matching: Vec<usize> = names
        .iter()
        .enumerate()
        .filter_map(|(index, line)| line.iter().any(|value| value == name).then_some(index))
        .collect();
    if occurrence < 0 {
        matching
            .len()
            .checked_sub((-occurrence) as usize)
            .and_then(|index| matching.get(index).copied())
    } else {
        matching.get(occurrence.max(1) as usize - 1).copied()
    }
}

pub(super) fn line_index(
    line: &GridLine,
    names: &[Vec<String>],
    explicit_tracks: usize,
) -> Option<usize> {
    match line {
        GridLine::Line { index, name } => {
            if let Some(name) = name {
                if let Some(value) = named_line_index(names, name, *index) {
                    return Some(value);
                }
            }
            if *index > 0 {
                Some((*index as usize).saturating_sub(1))
            } else if *index < 0 {
                Some((explicit_tracks as i32 + 1 + *index).max(0) as usize)
            } else {
                None
            }
        }
        _ => None,
    }
}

pub(super) fn span_count(line: &GridLine) -> Option<usize> {
    match line {
        GridLine::Span { count, .. } => Some((*count as usize).max(1)),
        _ => None,
    }
}

pub(super) fn area_axis_range(
    areas: &div_style::GridTemplateAreas,
    name: &str,
    columns: bool,
) -> Option<AxisRange> {
    let mut first = usize::MAX;
    let mut last = 0usize;
    for (row, values) in areas.rows.iter().enumerate() {
        for (column, value) in values.iter().enumerate() {
            if value.as_deref() == Some(name) {
                let index = if columns { column } else { row };
                first = first.min(index);
                last = last.max(index + 1);
            }
        }
    }
    // Lazy: with no cell named `name`, `last - first` would underflow.
    (first != usize::MAX).then(|| AxisRange {
        start: first,
        span: last - first,
    })
}

pub(super) fn placement_name(placement: &GridPlacement) -> Option<&str> {
    match (&placement.start, &placement.end) {
        (
            GridLine::Line {
                name: Some(name), ..
            },
            _,
        ) => Some(name),
        (
            _,
            GridLine::Line {
                name: Some(name), ..
            },
        ) => Some(name),
        _ => None,
    }
}

pub(super) fn resolve_axis_range(
    placement: &GridPlacement,
    names: &[Vec<String>],
    explicit_tracks: usize,
    area: Option<AxisRange>,
) -> Option<AxisRange> {
    if let Some(area) = area {
        return Some(area);
    }
    let start = line_index(&placement.start, names, explicit_tracks);
    let end = line_index(&placement.end, names, explicit_tracks);
    let start_span = span_count(&placement.start);
    let end_span = span_count(&placement.end);
    match (start, end, start_span, end_span) {
        (Some(start), Some(end), _, _) if end > start => Some(AxisRange {
            start,
            span: end - start,
        }),
        // An end line before the start line: the two swap (CSS Grid 2, 8.3.1).
        (Some(start), Some(end), _, _) if end < start => Some(AxisRange {
            start: end,
            span: start - end,
        }),
        (Some(start), _, _, Some(span)) => Some(AxisRange { start, span }),
        (_, Some(end), Some(span), _) => Some(AxisRange {
            start: end.saturating_sub(span),
            span,
        }),
        (Some(start), _, _, _) => Some(AxisRange { start, span: 1 }),
        (_, Some(end), _, _) => Some(AxisRange {
            start: end.saturating_sub(1),
            span: 1,
        }),
        _ => None,
    }
}

pub(super) fn placement_area(
    doc: &dyn LayoutDocument,
    child_id: NodeId,
    style: &div_style::ComputedStyle,
    columns: bool,
) -> Option<AxisRange> {
    let placement = if columns {
        &doc.node(child_id).style.grid_column
    } else {
        &doc.node(child_id).style.grid_row
    };
    placement_name(placement)
        .and_then(|name| area_axis_range(&style.grid_template_areas, name, columns))
}

pub(super) fn cells_free(
    occupied: &HashSet<(usize, usize)>,
    column: AxisRange,
    row: AxisRange,
) -> bool {
    (row.start..row.start + row.span)
        .all(|r| (column.start..column.start + column.span).all(|c| !occupied.contains(&(r, c))))
}

pub(super) fn occupy(occupied: &mut HashSet<(usize, usize)>, column: AxisRange, row: AxisRange) {
    for r in row.start..row.start + row.span {
        for c in column.start..column.start + column.span {
            occupied.insert((r, c));
        }
    }
}
