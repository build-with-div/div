//! Distances in the block axis of a container, whatever its writing mode.

use div_geometry::{LayoutUnit, PhysicalSize};
use div_style::WritingMode;

use crate::fragment::Fragment;

/// How far `child` is from the block-start edge of a container of `size`:
/// from the top, or in a vertical writing mode from the left or right side
/// that lines are stacked from (CSS Writing Modes 4, section 6.4).
pub(crate) fn distance_from_block_start(
    mode: WritingMode,
    size: PhysicalSize,
    child: &Fragment,
) -> LayoutUnit {
    match mode {
        WritingMode::HorizontalTb => child.offset.top,
        WritingMode::VerticalRl | WritingMode::SidewaysRl => {
            size.width - child.offset.left - child.size.width
        }
        WritingMode::VerticalLr | WritingMode::SidewaysLr => child.offset.left,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_dom::NodeId;
    use div_geometry::PhysicalOffset;

    #[test]
    fn the_block_start_edge_follows_the_writing_mode() {
        let px = LayoutUnit::from_i32;
        let mut child = Fragment::new_box(NodeId::NONE, PhysicalSize::new(px(30), px(40)));
        child.offset = PhysicalOffset::new(px(5), px(7));
        let size = PhysicalSize::new(px(100), px(200));
        let distance = |mode| distance_from_block_start(mode, size, &child);
        assert_eq!(distance(WritingMode::HorizontalTb), px(7));
        assert_eq!(distance(WritingMode::VerticalRl), px(65));
        assert_eq!(distance(WritingMode::VerticalLr), px(5));
    }
}
