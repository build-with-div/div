//! How the preferred size and the limits of a flex item change what it adds to
//! a container that is as large as its contents: CSS Flexible Box Layout 1,
//! section 9.9, and CSS Sizing 3, section 5.2.

use div_dom::NodeId;
use div_geometry::{LayoutUnit, Length, LengthType, MinMaxSizes};
use div_style::BoxSizing;

use crate::block::resolve_margins;
use crate::intrinsic_sizing::{
    compute_intrinsic_inline_sizes_with_layout, shrink_to_fit_inline_size,
};
use crate::layout_context::LayoutDocument;

/// The main axis of one flex item. All sizes are those of its margin box.
pub(crate) struct ItemAxis {
    pub(crate) box_sizing: BoxSizing,
    /// Border and padding.
    pub(crate) edges: LayoutUnit,
    pub(crate) margin: LayoutUnit,
    /// The sizes its content gives it, or `None` where the main axis is its
    /// block axis, in which content keywords behave as `auto`.
    pub(crate) content: Option<MinMaxSizes>,
}

impl ItemAxis {
    fn outer(&self, length: &Length) -> Option<LayoutUnit> {
        length.is_fixed().then(|| {
            let size = LayoutUnit::from_f32(length.value());
            let border_box = if self.box_sizing == BoxSizing::BorderBox {
                size.max_of(self.edges)
            } else {
                size + self.edges
            };
            border_box + self.margin
        })
    }

    /// The size a content keyword gives the item, for each contribution.
    pub(crate) fn keyword(&self, length: &Length) -> Option<MinMaxSizes> {
        let content = self.content?;
        match length.length_type() {
            LengthType::MinContent => Some(MinMaxSizes::new(content.min, content.min)),
            LengthType::MaxContent => Some(MinMaxSizes::new(content.max, content.max)),
            LengthType::FitContent => Some(content),
            _ => None,
        }
    }

    fn limit(&self, length: &Length) -> Option<MinMaxSizes> {
        let fixed = self.outer(length).map(|size| MinMaxSizes::new(size, size));
        fixed.or_else(|| self.keyword(length))
    }

    /// `sizes` within `min` and `max`, where the minimum wins. Percentages
    /// don't limit a contribution (CSS Sizing 3, section 5.2.1).
    pub(crate) fn clamp(
        &self,
        sizes: MinMaxSizes,
        automatic_minimum: Option<LayoutUnit>,
        min: &Length,
        max: &Length,
    ) -> MinMaxSizes {
        let mut sizes = sizes;
        if let Some(max) = self.limit(max) {
            sizes = MinMaxSizes::new(sizes.min.min_of(max.min), sizes.max.min_of(max.max));
        }
        let floor = self.edges + self.margin;
        let automatic = automatic_minimum.unwrap_or(floor);
        let min = self
            .limit(min)
            .unwrap_or(MinMaxSizes::new(automatic, automatic));
        MinMaxSizes::new(
            sizes.min.max_of(min.min).max_of(floor),
            sizes.max.max_of(min.max).max_of(floor),
        )
    }
}

/// The main-axis limits of a row item whose `min-width` or `max-width` is
/// `fit-content`: the container's width without the item's margins, but
/// between the sizes of the item's content (CSS Sizing 3, section 5.1).
/// `limits` and the result are content-box sizes.
pub(crate) fn with_fit_content_limits(
    doc: &dyn LayoutDocument,
    item: NodeId,
    container_width: LayoutUnit,
    edges: LayoutUnit,
    limits: MinMaxSizes,
) -> MinMaxSizes {
    let style = &doc.node(item).style;
    let fits = |length: &Length| length.length_type() == LengthType::FitContent;
    if container_width.is_indefinite() || !fits(&style.min_width) && !fits(&style.max_width) {
        return limits;
    }
    let content = compute_intrinsic_inline_sizes_with_layout(doc, item);
    let available = container_width - resolve_margins(style, container_width).inline_sum();
    let border_box = shrink_to_fit_inline_size(content.min, content.max, available);
    let size = (border_box - edges).clamp_negative_to_zero();
    MinMaxSizes::new(
        if fits(&style.min_width) {
            size
        } else {
            limits.min
        },
        if fits(&style.max_width) {
            size
        } else {
            limits.max
        },
    )
}
