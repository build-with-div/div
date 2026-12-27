//! Inline-axis conditions for single-line overflow markers (CSS Overflow 3).

use div_geometry::LayoutUnit;
use div_style::{ComputedStyle, Overflow, TextOverflow};

use super::items::InlineItemType;
use super::line_info::LineInfo;

pub(super) fn clips_inline_overflow(style: &ComputedStyle) -> bool {
    let overflow = if style.writing_mode.is_horizontal() {
        style.overflow_x
    } else {
        style.overflow_y
    };
    // Every value but `visible` clips, a scrolling one too (CSS Overflow 4,
    // section 5.1). The line keeps its whole width to scroll over.
    style.text_overflow == TextOverflow::Ellipsis && overflow != Overflow::Visible
}

/// The first atomic inline at the start of a line must be clipped, rather
/// than replaced by the ellipsis, when it already fills the whole line.
pub(super) fn starts_with_clipped_atomic(line: &LineInfo, width: LayoutUnit, rtl: bool) -> bool {
    let mut paintable = line.items.iter().filter(|item| {
        matches!(
            item.item_type,
            InlineItemType::Text | InlineItemType::AtomicInline
        ) && item.inline_size > LayoutUnit::zero()
    });
    let first = if rtl {
        paintable.next_back()
    } else {
        paintable.next()
    };
    first.is_some_and(|item| {
        item.item_type == InlineItemType::AtomicInline && item.inline_size >= width
    })
}
