//! What the rows of a table make of a table height beyond their contents:
//! CSS Tables 3, section 3.10 "Row layout". The captures of
//! `tests/fidelity/fixtures/table-columns-v1` (`rows-*`) decide its choices.

use div_geometry::LayoutUnit;

use crate::table_columns::grow;

/// A row before the table hands out its height.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(crate) struct Row {
    /// The height that its contents and lengths need.
    pub height: LayoutUnit,
    /// The largest percentage of the row and its cells.
    pub percent: Option<f32>,
    /// The row or a cell has a length as its height.
    pub is_fixed: bool,
}

/// Makes the rows of a section `surplus` taller; `between` is the border
/// spacing between them.
///
/// Percentages of the section's height come first. The rest goes to the rows
/// that only follow their contents, else to empty rows, else to all.
pub(crate) fn grow_rows(rows: &[Row], surplus: LayoutUnit, between: LayoutUnit) -> Vec<LayoutUnit> {
    let mut heights: Vec<_> = rows.iter().map(|row| row.height).collect();
    let section = heights
        .iter()
        .fold(surplus + between, |sum, height| sum + *height);
    let mut rest = surplus;
    let mut left = 100.0f32;
    let missing: Vec<_> = rows
        .iter()
        .map(|row| {
            let percent = row.percent?.min(left);
            left -= percent;
            let wanted = LayoutUnit::from_f32(section.to_f32() * percent / 100.0);
            Some((wanted - row.height).clamp_negative_to_zero())
        })
        .collect();
    let all_missing = missing
        .iter()
        .flatten()
        .fold(LayoutUnit::zero(), |sum, height| sum + *height);
    if all_missing > rest {
        let weights: Vec<_> = missing
            .iter()
            .map(|height| height.map(LayoutUnit::to_f32))
            .collect();
        return grow(&heights, rest, &weights).unwrap_or(heights);
    }
    for (height, missing) in heights.iter_mut().zip(missing) {
        *height = *height + missing.unwrap_or_default();
    }
    rest = rest - all_missing;
    if rest <= LayoutUnit::zero() {
        return heights;
    }
    let is_auto = |row: &Row| row.percent.is_none() && !row.is_fixed;
    let tall = |height: LayoutUnit| height > LayoutUnit::zero();
    let rules: [&dyn Fn(&Row, LayoutUnit) -> Option<f32>; 3] = [
        &|row, height| (is_auto(row) && tall(height)).then(|| height.to_f32()),
        &|row, height| (is_auto(row) && !tall(height)).then_some(1.0),
        &|_, height| Some(height.to_f32()),
    ];
    for rule in rules {
        let weights: Vec<_> = rows
            .iter()
            .zip(&heights)
            .map(|(row, height)| rule(row, *height))
            .collect();
        if let Some(grown) = grow(&heights, rest, &weights) {
            return grown;
        }
    }
    let equal = vec![Some(1.0); rows.len()];
    grow(&heights, rest, &equal).unwrap_or(heights)
}
