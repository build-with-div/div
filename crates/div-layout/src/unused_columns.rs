//! The columns of a table that nothing is in.

use crate::layout_context::LayoutDocument;
use crate::table::{asks_for_a_width, uses_fixed_layout, CellSlot, TableModel};
use div_dom::NodeId;
use div_geometry::WritingDirectionMode;
use div_style::BorderCollapse;

/// Takes the columns out of an automatic table that no cell starts in and
/// whose `<col>`, if there is one, has no width, and returns how many are
/// left. A cell that spans them spans the others.
///
/// A `colspan` larger than the table makes such columns. They are empty tracks
/// (CSS Tables 3, "Track merging"): no width and no border spacing goes to
/// them (`tests/fidelity/fixtures/table-empty-columns-v1`). A fixed layout
/// keeps every column. With collapsed borders, those before the last used
/// column stay: the border of their `<col>` still shows
/// (`tests/fidelity/fixtures/table-collapsed-columns-v1`).
pub(crate) fn drop_unused_columns(
    doc: &dyn LayoutDocument,
    table: NodeId,
    model: &mut TableModel,
    slots: &mut [CellSlot],
    column_count: usize,
    writing_direction: WritingDirectionMode,
) -> usize {
    let style = &doc.node(table).style;
    if uses_fixed_layout(style, writing_direction) {
        return column_count;
    }
    let mut used: Vec<bool> = (0..column_count)
        .map(|column| {
            let asked = model.columns.get(column);
            asked.is_some_and(|&node| asks_for_a_width(doc, node, writing_direction))
        })
        .collect();
    for slot in slots.iter() {
        used[slot.column] = true;
    }
    if style.border_collapse == BorderCollapse::Collapse {
        if let Some(last) = used.iter().rposition(|&used| used) {
            used[..last].fill(true);
        }
    }
    if used.iter().all(|&used| used) {
        return column_count;
    }

    // The number of columns left before each of the old ones.
    let mut before = Vec::with_capacity(column_count + 1);
    let mut left = 0;
    before.push(left);
    for &used in &used {
        left += usize::from(used);
        before.push(left);
    }
    let new_range = |start: usize, span: usize| {
        let at = |column: usize| before[column.min(column_count)];
        (at(start), at(start.saturating_add(span)) - at(start))
    };
    for slot in slots {
        (slot.column, slot.column_span) = new_range(slot.column, slot.column_span);
    }
    for source in model
        .column_sources
        .iter_mut()
        .chain(&mut model.column_group_sources)
    {
        (source.start, source.span) = new_range(source.start, source.span);
    }
    let mut index = 0;
    model.columns.retain(|_| {
        index += 1;
        used.get(index - 1).copied().unwrap_or(false)
    });
    left
}
