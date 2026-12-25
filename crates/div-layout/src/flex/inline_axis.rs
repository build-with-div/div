//! What the items of a flex container make of its inline size when it follows
//! its contents, in any writing mode: CSS Flexible Box Layout 1, section 9.9.

use div_geometry::{LayoutUnit, MinMaxSizes};
use div_style::ComputedStyle;

/// Adds up the contributions of flex items along the container's inline axis.
pub(crate) struct InlineAxis {
    is_row: bool,
    wraps: bool,
    gap: LayoutUnit,
    items: i32,
    sizes: MinMaxSizes,
}

impl InlineAxis {
    /// `None` for a container that is no flexbox.
    pub(crate) fn of(style: &ComputedStyle) -> Option<Self> {
        let zero = LayoutUnit::zero();
        style.display.is_flex().then(|| Self {
            is_row: !style.flex_direction.is_column(),
            wraps: style.flex_wrap.is_wrap(),
            gap: style
                .column_gap
                .as_ref()
                .map_or(zero, |gap| crate::resolve_length(gap, zero, zero, zero)),
            items: 0,
            sizes: MinMaxSizes::zero(),
        })
    }

    /// Adds the outer contribution of the next item.
    pub(crate) fn add(&mut self, item: MinMaxSizes) {
        self.items += 1;
        self.sizes = if self.is_row {
            MinMaxSizes::new(
                if self.wraps {
                    self.sizes.min.max_of(item.min)
                } else {
                    self.sizes.min + item.min
                },
                self.sizes.max + item.max,
            )
        } else {
            MinMaxSizes::new(
                self.sizes.min.max_of(item.min),
                self.sizes.max.max_of(item.max),
            )
        };
    }

    /// The container's content sizes.
    pub(crate) fn total(&self) -> MinMaxSizes {
        if !self.is_row {
            return self.sizes;
        }
        let gaps = self.gap * (self.items - 1).max(0);
        let min_gaps = if self.wraps { LayoutUnit::zero() } else { gaps };
        MinMaxSizes::new(self.sizes.min + min_gaps, self.sizes.max + gaps)
    }
}
