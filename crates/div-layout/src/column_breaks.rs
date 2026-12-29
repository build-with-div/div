//! What the break properties mean for columns.
//!
//! In Chrome 147 only `column` ends a column, and `avoid-page` avoids no end
//! of one: the values for pages have no effect in a multi-column box
//! (`tests/fidelity/fixtures/page-break-columns-v1`). [`crate::pages`] asks
//! for pages.

use div_style::{BreakInside, BreakValue};

pub(crate) trait ColumnBreak {
    /// Whether the value ends a column.
    fn forces_column(self) -> bool;
    /// Whether the value asks to avoid the end of a column.
    fn avoids_column(self) -> bool;
}

impl ColumnBreak for BreakValue {
    fn forces_column(self) -> bool {
        self == Self::Column
    }

    fn avoids_column(self) -> bool {
        matches!(self, Self::Avoid | Self::AvoidColumn)
    }
}

impl ColumnBreak for BreakInside {
    fn forces_column(self) -> bool {
        false
    }

    fn avoids_column(self) -> bool {
        matches!(self, Self::Avoid | Self::AvoidColumn)
    }
}
