//! Block fragmentation of grid rows and of the inline content in grid items.

use div_geometry::LayoutUnit;

use crate::column_breaks::ColumnBreak;
use crate::fragment::Fragment;
use crate::intrinsic_sizing::compute_child_intrinsic_contribution_with_layout;
use crate::layout_context::LayoutDocument;

use super::alignment::{gutters_size, visible_track_count};
use super::placement::GridItem;
use super::template::Track;

/// Return the block extent produced when an inline formatting context resumes
/// whole line boxes in successive fragmentainers. Grid row sizing consumes
/// this post-fragmentation extent for auto-sized grids; otherwise a 50px line
/// followed by a 100px monolithic line is incorrectly treated as 150px of
/// divisible geometry instead of two complete 100px fragmentainers.
pub(super) fn fragmented_inline_content_extent(
    fragment: &Fragment,
    fragmentainer: LayoutUnit,
    flow_start: LayoutUnit,
) -> Option<LayoutUnit> {
    if fragmentainer <= LayoutUnit::zero() || fragmentainer.is_indefinite() {
        return None;
    }
    let mut lines: Vec<&Fragment> = fragment
        .children
        .iter()
        .filter(|child| child.node_id.is_none() && child.kind == crate::FragmentKind::Box)
        .collect();
    if !lines.is_empty() && lines.len() == fragment.children.len() {
        lines.sort_by_key(|line| line.offset.top.raw());
        let mut cursor = LayoutUnit::zero();
        for line in lines {
            cursor = cursor.max_of(line.offset.top);
            let global = flow_start + cursor;
            let remainder = LayoutUnit::from_raw(global.raw().rem_euclid(fragmentainer.raw()));
            let available = if remainder == LayoutUnit::zero() {
                fragmentainer
            } else {
                fragmentainer - remainder
            };
            if line.size.height <= fragmentainer
                && line.size.height > available
                && remainder > LayoutUnit::zero()
            {
                cursor = cursor + available;
            }
            cursor = cursor + line.size.height;
        }
        return Some(cursor);
    }

    let in_flow: Vec<&Fragment> = fragment
        .children
        .iter()
        .filter(|child| child.positioned_fragmentation.is_none())
        .collect();
    if in_flow.len() == 1 {
        let child = in_flow[0];
        return fragmented_inline_content_extent(
            child,
            fragmentainer,
            flow_start + child.offset.top,
        )
        .map(|extent| child.offset.top + extent);
    }
    None
}

/// Apply the same line-box resumption decisions used for intrinsic row
/// sizing to the final grid-item fragment. Alignment is computed from this
/// fragmented extent: a 120px auto-sized item whose second 60px line resumes
/// at the next 100px fragmentainer occupies 160px, rather than being aligned
/// as an unfragmented 120px box inside a 160px row.
pub(super) fn fragment_inline_content(
    fragment: &mut Fragment,
    fragmentainer: LayoutUnit,
    flow_start: LayoutUnit,
) -> Option<LayoutUnit> {
    if fragmentainer <= LayoutUnit::zero() || fragmentainer.is_indefinite() {
        return None;
    }
    let mut line_indices: Vec<usize> = fragment
        .children
        .iter()
        .enumerate()
        .filter_map(|(index, child)| {
            (child.node_id.is_none() && child.kind == crate::FragmentKind::Box).then_some(index)
        })
        .collect();
    if !line_indices.is_empty() && line_indices.len() == fragment.children.len() {
        line_indices.sort_by_key(|index| fragment.children[*index].offset.top.raw());
        let mut cursor = LayoutUnit::zero();
        for index in line_indices {
            let line = &mut fragment.children[index];
            cursor = cursor.max_of(line.offset.top);
            let global = flow_start + cursor;
            let remainder = LayoutUnit::from_raw(global.raw().rem_euclid(fragmentainer.raw()));
            let available = if remainder == LayoutUnit::zero() {
                fragmentainer
            } else {
                fragmentainer - remainder
            };
            if line.size.height <= fragmentainer
                && line.size.height > available
                && remainder > LayoutUnit::zero()
            {
                cursor = cursor + available;
            }
            line.offset.top = cursor;
            cursor = cursor + line.size.height;
        }
        return Some(cursor);
    }

    let in_flow: Vec<usize> = fragment
        .children
        .iter()
        .enumerate()
        .filter_map(|(index, child)| child.positioned_fragmentation.is_none().then_some(index))
        .collect();
    if in_flow.len() == 1 {
        let index = in_flow[0];
        let child_offset = fragment.children[index].offset.top;
        return fragment_inline_content(
            &mut fragment.children[index],
            fragmentainer,
            flow_start + child_offset,
        )
        .map(|extent| child_offset + extent);
    }
    None
}

/// Insert the fragmentainer clearance required by class-A break constraints
/// between Grid rows. Linked `avoid` rows move as one unit when that unit fits
/// a fresh fragmentainer; a forced break advances to the next fragmentainer.
/// The clearance becomes part of the preceding row's fragmented used extent,
/// which keeps subsequent row offsets and the Grid container's continuation
/// size in the same linear source coordinate space.
pub(super) fn apply_row_fragmentation_breaks(
    doc: &dyn LayoutDocument,
    items: &[GridItem],
    rows: &mut [Track],
    row_gap: LayoutUnit,
    fragmentainer: LayoutUnit,
) {
    if rows.is_empty() || fragmentainer <= LayoutUnit::zero() || fragmentainer.is_indefinite() {
        return;
    }
    let mut forced_before = vec![false; rows.len() + 1];
    let mut avoid_boundary = vec![false; rows.len() + 1];
    let mut avoid_row = vec![false; rows.len()];
    let mut unfragmented_row_size: Vec<LayoutUnit> = rows
        .iter()
        .map(|track| {
            if track.is_definite() {
                track.base
            } else {
                LayoutUnit::zero()
            }
        })
        .collect();
    for item in items {
        let start = item.row_start.min(rows.len());
        let end = (item.row_start + item.row_span).min(rows.len());
        let style = &doc.node(item.node_id).style;
        let propagated_before = crate::block::propagated_break_before(doc, item.node_id);
        let propagated_after = crate::block::propagated_break_after(doc, item.node_id);
        let break_before = if propagated_before.forces_column() {
            propagated_before
        } else {
            style.break_before
        };
        let break_after = if propagated_after.forces_column() {
            propagated_after
        } else {
            style.break_after
        };
        if break_before.forces_column() {
            forced_before[start] = true;
        } else if break_before.avoids_column() {
            avoid_boundary[start] = true;
        }
        if break_after.forces_column() {
            forced_before[end] = true;
        } else if break_after.avoids_column() {
            avoid_boundary[end] = true;
        }
        if style.break_inside.avoids_column() {
            for row in avoid_row.iter_mut().take(end).skip(start) {
                *row = true;
            }
            for boundary in avoid_boundary.iter_mut().take(end).skip(start + 1) {
                *boundary = true;
            }
        }
        if end == start + 1 {
            let intrinsic = compute_child_intrinsic_contribution_with_layout(doc, item.node_id);
            unfragmented_row_size[start] =
                unfragmented_row_size[start].max_of(intrinsic.max_content_block_size);
        }
    }

    let mut cursor = LayoutUnit::zero();
    let mut row = 0usize;
    while row < rows.len() {
        let group_start = row;
        let mut group_end = row + 1;
        while group_end < rows.len() && avoid_boundary[group_end] && !forced_before[group_end] {
            group_end += 1;
        }
        let avoid_group = group_end > group_start + 1
            || avoid_row[group_start..group_end].iter().any(|value| *value);
        let natural_group_size = unfragmented_row_size[group_start..group_end]
            .iter()
            .copied()
            .fold(LayoutUnit::zero(), |sum, value| sum + value)
            + gutters_size(&rows[group_start..group_end], row_gap);
        if avoid_group && natural_group_size <= fragmentainer {
            for index in group_start..group_end {
                if !rows[index].is_definite() && unfragmented_row_size[index] > LayoutUnit::zero() {
                    rows[index].base = rows[index].base.min_of(unfragmented_row_size[index]);
                }
            }
        }
        let group_size = rows[group_start..group_end]
            .iter()
            .map(|track| track.base)
            .fold(LayoutUnit::zero(), |sum, value| sum + value)
            + gutters_size(&rows[group_start..group_end], row_gap);
        let remainder = LayoutUnit::from_raw(cursor.raw().rem_euclid(fragmentainer.raw()));
        let available = if remainder == LayoutUnit::zero() {
            fragmentainer
        } else {
            fragmentainer - remainder
        };
        let needs_clearance = remainder > LayoutUnit::zero()
            && (forced_before[group_start]
                || (avoid_group && group_size <= fragmentainer && group_size > available));
        if needs_clearance {
            let clearance = available;
            if group_start > 0 {
                rows[group_start - 1].base = rows[group_start - 1].base + clearance;
                rows[group_start - 1].fragmentation_clearance =
                    rows[group_start - 1].fragmentation_clearance + clearance;
            }
            cursor = cursor + clearance;
        }
        cursor = cursor + group_size;
        if visible_track_count(&rows[group_start..group_end]) > 0 && group_end < rows.len() {
            cursor = cursor + row_gap;
        }
        row = group_end;
    }
}
