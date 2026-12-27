//! The widths of a table's columns: CSS Tables 3, sections 3.8 "Computing
//! table measures", 3.9.3 "Distribution algorithm" and 3.6 "Fixed mode".
//!
//! Where the specification leaves a choice (the rounding of a share, a cell
//! over several columns, the fixed mode's leftovers), the captures of
//! `tests/fidelity/fixtures/table-columns-v1` decide.

use div_geometry::LayoutUnit;

/// What a column asks for in the automatic table layout.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(crate) struct Column {
    /// The narrowest width its contents allow.
    pub min: LayoutUnit,
    /// The width it would like to have.
    pub max: LayoutUnit,
    /// Its part of the grid, in percent.
    pub percent: Option<f32>,
    /// A length, not the contents, decides `max`.
    pub is_fixed: bool,
    /// A cell starts in it.
    pub has_cells: bool,
}

impl Column {
    pub(crate) fn is_auto(&self) -> bool {
        self.percent.is_none() && !self.is_fixed
    }

    /// Takes the wider of the column and a cell or `<col>` in it.
    fn include(&mut self, other: Column) {
        self.min = self.min.max_of(other.min);
        self.max = self.max.max_of(other.max).max_of(self.min);
        self.is_fixed |= other.is_fixed;
        self.has_cells |= other.has_cells;
        if let Some(percent) = other.percent {
            self.percent = Some(self.percent.unwrap_or(0.0).max(percent));
        }
    }
}

fn sum(widths: impl IntoIterator<Item = LayoutUnit>) -> LayoutUnit {
    widths
        .into_iter()
        .fold(LayoutUnit::zero(), |sum, width| sum + width)
}

fn percentage(percent: f32, of: LayoutUnit) -> LayoutUnit {
    LayoutUnit::from_f32(of.to_f32() * percent / 100.0)
}

/// Adds `amount` to the columns with a weight, in proportion to the weights.
/// The last of them takes what rounding leaves. `None` without any weight.
pub(crate) fn grow(
    widths: &[LayoutUnit],
    amount: LayoutUnit,
    weights: &[Option<f32>],
) -> Option<Vec<LayoutUnit>> {
    let total: f32 = weights.iter().flatten().sum();
    if total <= 0.0 {
        return None;
    }
    let mut widths = widths.to_vec();
    let mut rest = amount;
    let mut last = 0;
    for (index, weight) in weights.iter().enumerate() {
        if let Some(weight) = weight {
            let share = LayoutUnit::from_f32(amount.to_f32() * weight / total);
            widths[index] = widths[index] + share;
            rest = rest - share;
            last = index;
        }
    }
    widths[last] = widths[last] + rest;
    Some(widths)
}

/// Hands a grid's width, without its border spacing, to its columns.
///
/// The columns first get their minimum. Then the percentages are filled, then
/// the lengths, then the contents of the other columns, and what is left goes
/// to the first kind of column that can grow.
pub(crate) fn distribute(columns: &[Column], target: LayoutUnit) -> Vec<LayoutUnit> {
    let mut widths: Vec<_> = columns.iter().map(|column| column.min).collect();
    if target <= sum(widths.iter().copied()) {
        return widths;
    }
    let stages: [fn(&Column, LayoutUnit) -> Option<LayoutUnit>; 3] = [
        |column, target| {
            let percent = column.percent?;
            Some(percentage(percent, target).max_of(column.min))
        },
        |column, _| (column.is_fixed && column.percent.is_none()).then_some(column.max),
        |column, _| column.is_auto().then_some(column.max),
    ];
    for stage in stages {
        let goals: Vec<_> = columns.iter().map(|column| stage(column, target)).collect();
        let next: Vec<_> = goals
            .iter()
            .zip(&widths)
            .map(|(goal, width)| goal.unwrap_or(*width))
            .collect();
        let full = sum(next.iter().copied());
        if target < full {
            let growth: Vec<_> = goals
                .iter()
                .zip(&widths)
                .map(|(goal, width)| goal.map(|goal| (goal - *width).to_f32()))
                .collect();
            let amount = target - sum(widths.iter().copied());
            return grow(&widths, amount, &growth).unwrap_or(next);
        }
        widths = next;
    }
    let excess = target - sum(widths.iter().copied());
    if excess <= LayoutUnit::zero() {
        return widths;
    }
    let rules: [fn(&Column) -> Option<f32>; 5] = [
        |column| (column.is_auto() && column.has_cells).then_some(column.max.to_f32()),
        |column| (column.is_auto() && column.has_cells).then_some(1.0),
        |column| (column.is_fixed && column.percent.is_none()).then_some(column.max.to_f32()),
        |column| column.percent,
        |_| Some(1.0),
    ];
    rules
        .iter()
        .find_map(|rule| {
            let weights: Vec<_> = columns.iter().map(rule).collect();
            grow(&widths, excess, &weights)
        })
        .unwrap_or(widths)
}

/// Lets a cell widen the column that it is in, the first of `columns`.
pub(crate) fn include_cell(columns: &mut [Column], cell: Column) {
    if let Some(column) = columns.first_mut() {
        column.include(Column {
            has_cells: true,
            ..cell
        });
    }
}

/// Lets a cell with a `colspan` widen the columns that it covers; `spacing` is
/// the border spacing between two columns. Such cells come after the others,
/// in the order of their spans. A length on one doesn't make its columns fixed
/// ones, also when it covers a single column that is in use.
pub(crate) fn include_spanning_cell(columns: &mut [Column], cell: Column, spacing: LayoutUnit) {
    let Some(between) = columns.len().checked_sub(1) else {
        return;
    };
    columns[0].has_cells = true;
    if let Some(percent) = cell.percent {
        share_percentage(columns, percent);
    }
    let spacing = spacing * LayoutUnit::from_i32(between as i32);
    let contents = |size: LayoutUnit| (size - spacing).clamp_negative_to_zero();
    let widths = distribute(columns, contents(cell.min));
    for (column, width) in columns.iter_mut().zip(widths) {
        column.min = column.min.max_of(width);
        column.max = column.max.max_of(width);
    }
    let widths = distribute(columns, contents(cell.max));
    for (column, width) in columns.iter_mut().zip(widths) {
        column.max = column.max.max_of(width);
    }
}

/// Gives the part of `percent` that the columns don't have yet to those
/// without a percentage, in proportion to their contents.
fn share_percentage(columns: &mut [Column], percent: f32) {
    let rest = percent
        - columns
            .iter()
            .filter_map(|column| column.percent)
            .sum::<f32>();
    let free = || |column: &&mut Column| column.percent.is_none();
    let count = columns.iter_mut().filter(free()).count();
    if rest <= 0.0 || count == 0 {
        return;
    }
    let total: f32 = columns
        .iter_mut()
        .filter(free())
        .map(|column| column.max.to_f32())
        .sum();
    for column in columns.iter_mut().filter(free()) {
        column.percent = Some(if total > 0.0 {
            rest * column.max.to_f32() / total
        } else {
            rest / count as f32
        });
    }
}

/// Cuts off the percentages beyond 100, from the first column to the last.
pub(crate) fn limit_percentages(columns: &mut [Column]) {
    let mut left = 100.0f32;
    for percent in columns
        .iter_mut()
        .filter_map(|column| column.percent.as_mut())
    {
        *percent = percent.min(left);
        left = (left - *percent).max(0.0);
    }
}

/// The grid's narrowest width, without border spacing.
pub(crate) fn min_width(columns: &[Column]) -> LayoutUnit {
    sum(columns.iter().map(|column| column.min))
}

/// The grid's preferred width without a look at its percentages.
pub(crate) fn max_width(columns: &[Column]) -> LayoutUnit {
    sum(columns.iter().map(|column| column.max))
}

/// The width at which every column with a percentage, and the rest beside
/// them, has the room it would like.
pub(crate) fn max_width_with_percentages(columns: &[Column]) -> LayoutUnit {
    let mut width = max_width(columns);
    let mut others = LayoutUnit::zero();
    let mut left = 100.0f32;
    for column in columns {
        match column.percent {
            Some(percent) => {
                left -= percent;
                if percent > 0.0 {
                    let whole = column.max.to_f32() * 100.0 / percent;
                    width = width.max_of(LayoutUnit::from_f32(whole));
                }
            }
            None => others = others + column.max,
        }
    }
    if left < 100.0 && others > LayoutUnit::zero() {
        // Nothing is wide enough for contents beside 100%.
        width = width.max_of(if left > 1e-4 {
            LayoutUnit::from_f32(others.to_f32() * 100.0 / left)
        } else {
            LayoutUnit::max()
        });
    }
    width
}

/// What a column asks for in the fixed table layout: the `<col>` or the cell
/// of the first row says it, never the contents.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(crate) enum FixedColumn {
    #[default]
    Auto,
    Length(LayoutUnit),
    Percent {
        percent: f32,
        /// The padding and borders that come on top.
        edges: LayoutUnit,
    },
}

/// The narrowest grid of a fixed layout, without border spacing.
pub(crate) fn fixed_min_width(columns: &[FixedColumn]) -> LayoutUnit {
    sum(columns.iter().map(|column| match column {
        FixedColumn::Length(width) => *width,
        FixedColumn::Auto | FixedColumn::Percent { .. } => LayoutUnit::zero(),
    }))
}

/// Hands the grid's width to the columns of a fixed layout.
pub(crate) fn distribute_fixed(columns: &[FixedColumn], target: LayoutUnit) -> Vec<LayoutUnit> {
    let left = (target - fixed_min_width(columns)).clamp_negative_to_zero();
    let mut widths: Vec<_> = columns
        .iter()
        .map(|column| match *column {
            FixedColumn::Auto => LayoutUnit::zero(),
            FixedColumn::Length(width) => width,
            FixedColumn::Percent { percent, edges } => percentage(percent, target) + edges,
        })
        .collect();
    let percent_width = |index: usize, widths: &[LayoutUnit]| {
        matches!(columns[index], FixedColumn::Percent { .. }).then(|| widths[index])
    };
    let percents: Vec<_> = (0..columns.len())
        .map(|index| percent_width(index, &widths))
        .collect();
    let wanted = sum(percents.iter().flatten().copied());
    if wanted > left {
        let mut rest = left;
        for (width, percent) in widths.iter_mut().zip(&percents) {
            if let Some(percent) = percent {
                *width = LayoutUnit::from_f32(left.to_f32() * percent.to_f32() / wanted.to_f32());
                rest = rest - *width;
            }
        }
        if let Some(last) = widths.last_mut() {
            *last = *last + rest;
        }
        return widths;
    }
    let excess = left - wanted;
    if excess <= LayoutUnit::zero() {
        return widths;
    }
    let rules: [fn(&FixedColumn, LayoutUnit) -> Option<f32>; 4] = [
        |column, _| matches!(column, FixedColumn::Auto).then_some(1.0),
        |column, width| matches!(column, FixedColumn::Length(_)).then_some(width.to_f32()),
        |column, width| matches!(column, FixedColumn::Percent { .. }).then_some(width.to_f32()),
        |_, _| Some(1.0),
    ];
    rules
        .iter()
        .find_map(|rule| {
            let weights: Vec<_> = columns
                .iter()
                .zip(&widths)
                .map(|(column, width)| rule(column, *width))
                .collect();
            grow(&widths, excess, &weights)
        })
        .unwrap_or(widths)
}
