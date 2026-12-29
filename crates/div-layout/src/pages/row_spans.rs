//! Table cells over several rows, in a table that goes on over a page.
//!
//! Such a cell is in the first of its rows, but its height is none of that
//! row's. It is broken for itself and is as long as it was before, and the row
//! moves with it to the next page if it can't start on this one (the `span-`
//! cases of `tests/fidelity/fixtures/print-v1`).

use div_geometry::LayoutUnit;

use super::{flow_top, lengthen, Area, Fit, Paginator, Unit};
use crate::{Fragment, FragmentTablePart};

/// Whether `cell` goes on below the row that it is in.
pub(super) fn spans_rows(row: &Fragment, cell: &Fragment) -> bool {
    row.table_part == Some(FragmentTablePart::Row)
        && matches!(cell.table_part, Some(FragmentTablePart::Cell { .. }))
        && flow_top(cell) + cell.size.height > row.size.height
}

/// A row that is under cells of rows above it.
#[derive(Clone, Copy)]
pub(super) struct Under {
    /// The last of the rows that those cells are in.
    pub(super) row: usize,
    /// How far down a page starts for it. In Chrome 147 the row of a cell that
    /// goes on is on the next page too, with no height, but with the table's
    /// spacing after it.
    pub(super) spacing: LayoutUnit,
}

/// For each unit of a table's section, whether it is under cells of rows above
/// it; nothing for what has none.
pub(super) fn rows_under_cells(section: &Fragment, units: &[Unit]) -> Vec<Option<Under>> {
    if section.table_part != Some(FragmentTablePart::Section) {
        return Vec::new();
    }
    // The rows with a cell that is not at its end: the end and the spacing.
    let mut open: Vec<(LayoutUnit, LayoutUnit, usize)> = Vec::new();
    let mut under = Vec::with_capacity(units.len());
    for (index, unit) in units.iter().enumerate() {
        open.retain(|&(end, ..)| end > unit.top);
        let spacing = open
            .iter()
            .fold(LayoutUnit::zero(), |sum, &(_, spacing, _)| sum + spacing);
        under.push(open.last().map(|&(.., row)| Under { row, spacing }));
        let rows = unit.items.iter().map(|&item| &section.children[item]);
        let ends = rows.flat_map(|row| {
            let cells = row.children.iter().filter(|cell| spans_rows(row, cell));
            cells.map(|cell| flow_top(row) + flow_top(cell) + cell.size.height)
        });
        if let (Some(end), Some(next)) = (ends.max(), units.get(index + 1)) {
            open.push((end, next.top - unit.bottom, index));
        }
    }
    under
}

impl Paginator<'_> {
    /// Break the cells of a table's row that go over several rows. The row
    /// starts at `top`, on `page`.
    pub(super) fn fit_spanning_cells(
        &mut self,
        row: &mut Fragment,
        originals: &[Fragment],
        top: LayoutUnit,
        page: usize,
        area: &Area<'_>,
        must: bool,
    ) -> Fit {
        for (index, original) in originals.iter().enumerate() {
            if !spans_rows(row, original) {
                continue;
            }
            let start = top + flow_top(original);
            let mut cell = original.clone();
            if start + cell.size.height > self.end(page, area) {
                self.align_to_top(&mut cell);
            }
            self.path.push(index);
            let fit = self.fit(&mut cell, start, page, area, must);
            self.path.pop();
            if fit == Fit::Later {
                return fit;
            }
            let end = self.end_of(start, original.size.height, page, area);
            let missing = end - start - cell.size.height;
            if missing > LayoutUnit::zero() {
                self.stretch(&mut cell, missing, start, page, area);
            } else {
                // What the pages' ends make its content longer sticks out.
                lengthen(&mut cell, missing);
            }
            row.children[index] = cell;
        }
        Fit::Done
    }
}
