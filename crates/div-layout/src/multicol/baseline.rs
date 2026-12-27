//! The baselines of a multi-column container (CSS Box Alignment 3, section
//! 9.1): the highest first baseline and the lowest last baseline of its
//! columns and spanners.

use div_geometry::LayoutUnit;
use div_style::WritingMode;

use crate::fragment::{Fragment, FragmentKind};
use crate::layout_context::LayoutDocument;

type Baselines = (LayoutUnit, LayoutUnit);

/// The distances of the first and the last baseline from the block-start edge
/// of `container`, whose children are still placed in its logical axes.
pub(crate) fn container_baselines(
    doc: &dyn LayoutDocument,
    container: &Fragment,
    mode: WritingMode,
) -> Option<Baselines> {
    container
        .children
        .iter()
        .filter_map(|part| {
            let (first, last) = part_baselines(doc, part, mode)?;
            Some((part.offset.top + first, part.offset.top + last))
        })
        .reduce(|a, b| (a.0.min_of(b.0), a.1.max_of(b.1)))
}

/// The baselines of a spanner, or of a column from the boxes and lines in it.
fn part_baselines(
    doc: &dyn LayoutDocument,
    part: &Fragment,
    mode: WritingMode,
) -> Option<Baselines> {
    if part.kind == FragmentKind::ColumnRule {
        return None;
    }
    if part.kind != FragmentKind::ColumnBox {
        return in_flow_baselines(doc, part, mode);
    }
    let mut found = None;
    for child in &part.children {
        if let Some((first, last)) = in_flow_baselines(doc, child, mode) {
            let start = child.offset.top;
            let first = found.map_or(start + first, |(first, _)| first);
            found = Some((first, start + last));
        }
    }
    found
}

fn in_flow_baselines(
    doc: &dyn LayoutDocument,
    fragment: &Fragment,
    mode: WritingMode,
) -> Option<Baselines> {
    if !fragment.node_id.is_none() {
        let style = &doc.node(fragment.node_id).style;
        if style.writing_mode != mode
            || style.float != div_style::Float::None
            || style.position.is_absolutely_positioned()
        {
            return None;
        }
    }
    if let Some(first) = fragment.first_baseline {
        return Some((first, fragment.last_baseline.unwrap_or(first)));
    }
    if fragment.baseline_offset > 0.0 {
        let baseline = LayoutUnit::from_f32(fragment.baseline_offset);
        return Some((baseline, baseline));
    }
    None
}
