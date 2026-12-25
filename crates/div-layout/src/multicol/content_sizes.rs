//! The content sizes of a multi-column container in its inline axis
//! (CSS Multi-column Layout 1, section 3).

use div_geometry::{LayoutUnit, MinMaxSizes};

use super::ColumnLayoutAlgorithm;

impl ColumnLayoutAlgorithm {
    /// The min-content and max-content size of the content box. `columnar` is
    /// what the content of one column needs, or `None` without any, and
    /// `spanning` what the boxes across all columns need.
    pub(crate) fn content_sizes(
        &self,
        columnar: Option<MinMaxSizes>,
        spanning: MinMaxSizes,
    ) -> MinMaxSizes {
        let width = self.column_width.unwrap_or(LayoutUnit::zero());
        let count = self.column_count.max(1) as i32;
        let gaps = match columnar {
            Some(_) => self.column_gap * LayoutUnit::from_i32(count - 1),
            None => LayoutUnit::zero(),
        };
        let row = |column: LayoutUnit, gaps| column * LayoutUnit::from_i32(count) + gaps;
        let min = match (columnar, self.column_width) {
            (None, _) => LayoutUnit::zero(),
            // Columns of no width have no gaps between them either.
            (Some(_), Some(width)) if width == LayoutUnit::zero() => LayoutUnit::zero(),
            (Some(_), Some(width)) => row(width, gaps),
            (Some(content), None) => row(content.min, gaps),
        };
        let widest = columnar.map_or(width, |content| content.max.max_of(width));
        MinMaxSizes::new(
            min.max_of(spanning.min),
            row(widest, gaps).max_of(spanning.max),
        )
    }
}
