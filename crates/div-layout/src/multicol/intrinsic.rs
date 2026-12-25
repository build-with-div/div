//! The min-content and max-content inline sizes of a multi-column container
//! (CSS Multi-column Layout 1, section 3; CSS Sizing 3, section 5).
//!
//! The formulas are those Chromium 147 shows in `multicol-sizes-v1`; they are
//! the same in every writing mode.

use div_geometry::{LayoutUnit, MinMaxSizes};
use div_style::{ColumnSpan, ComputedStyle};

use super::ColumnLayoutAlgorithm;

impl ColumnLayoutAlgorithm {
    /// The content-box sizes of a container whose columns hold content of the
    /// sizes `column`, between spanners of the sizes `spanner`.
    pub(crate) fn intrinsic_sizes(&self, column: MinMaxSizes, spanner: MinMaxSizes) -> MinMaxSizes {
        let count = self.column_count.max(1) as i32;
        let gaps = self.column_gap * LayoutUnit::from_i32(count - 1);
        let all = |width: LayoutUnit| width * LayoutUnit::from_i32(count) + gaps;
        let (min, max) = match self.column_width {
            // A container with a column width can fall back to one column,
            // which isn't wider than its content.
            Some(width) => (width.min_of(column.min), all(width.max_of(column.max))),
            None => (all(column.min), all(column.max)),
        };
        MinMaxSizes::new(min.max_of(spanner.min), max.max_of(spanner.max))
    }
}

/// Adds up the contents of a container that may have columns.
pub(crate) struct ColumnContents {
    columns: Option<ColumnLayoutAlgorithm>,
    spanner: MinMaxSizes,
}

impl ColumnContents {
    pub(crate) fn of(style: &ComputedStyle) -> Self {
        Self {
            columns: ColumnLayoutAlgorithm::from_style(style),
            spanner: MinMaxSizes::zero(),
        }
    }

    /// Whether `child` spans all columns; its sizes are then kept apart.
    pub(crate) fn take_spanner(&mut self, child: &ComputedStyle, sizes: MinMaxSizes) -> bool {
        let spans = self.columns.is_some() && child.column_span == ColumnSpan::All;
        if spans {
            self.spanner = MinMaxSizes::new(
                self.spanner.min.max_of(sizes.min),
                self.spanner.max.max_of(sizes.max),
            );
        }
        spans
    }

    /// The content-box sizes when the other children have the sizes `content`.
    pub(crate) fn sizes(&self, content: MinMaxSizes) -> MinMaxSizes {
        self.columns.as_ref().map_or(content, |columns| {
            columns.intrinsic_sizes(content, self.spanner)
        })
    }
}
