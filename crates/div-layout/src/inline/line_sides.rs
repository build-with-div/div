//! Which physical side of a vertical line is "over" the text.
//!
//! In `vertical-rl` and `vertical-lr` that is the right side: the letters of a
//! line stand the same way in both (CSS Writing Modes 4, section 6.3). Lines
//! are laid out from their over side, and blocks from their start side. In
//! `vertical-lr` the start side is the left one, so the finished line is
//! mirrored.

use crate::fragment::Fragment;
use div_geometry::{LayoutUnit, WritingDirectionMode};
use div_style::{ComputedStyle, WritingMode};

/// Whether the lines of `mode` have their over side on the right.
pub(super) fn over_is_right(mode: WritingMode) -> bool {
    matches!(
        mode,
        WritingMode::VerticalRl | WritingMode::VerticalLr | WritingMode::SidewaysRl
    )
}

/// Whether a line's over side is the end side of its block.
pub(super) fn is_mirrored(mode: WritingMode) -> bool {
    mode == WritingMode::VerticalLr
}

/// A baseline that `result` gives from its block start, from its over side.
pub(super) fn from_over(
    baseline: LayoutUnit,
    result: &Fragment,
    style: &ComputedStyle,
    line: WritingDirectionMode,
) -> LayoutUnit {
    let own = style.direction.writing_direction(style.writing_mode);
    if is_mirrored(style.writing_mode) && own.is_horizontal() == line.is_horizontal() {
        result.size.height - baseline
    } else {
        baseline
    }
}

/// Turn a line that was laid out from its over side around, with the boxes
/// inside it.
pub(super) fn mirror(line: &mut Fragment) {
    fn mirror_children(parent: &mut Fragment) {
        let extent = parent.size.height;
        for child in &mut parent.children {
            child.offset.top = extent - child.offset.top - child.size.height;
            if child.is_inline_box_fragment {
                mirror_children(child);
            }
        }
    }
    mirror_children(line);
    line.baseline_offset = line.size.height.to_f32() - line.baseline_offset;
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_dom::NodeId;
    use div_geometry::{PhysicalOffset, PhysicalSize};

    #[test]
    fn a_mirrored_line_keeps_what_is_above_the_text_on_its_far_side() {
        // Ahem at 10px on a 15px line beside an inline block 7px wide: Chromium
        // puts the text 3px and the block 4.5px from the left.
        let px = LayoutUnit::from_f32;
        let part = |top: f32, height: f32| {
            let size = PhysicalSize::new(px(10.0), px(height));
            let mut part = Fragment::new_box(NodeId::NONE, size);
            part.offset = PhysicalOffset::new(px(0.0), px(top));
            part
        };
        let mut line = part(0.0, 15.0);
        line.baseline_offset = 7.0;
        line.children = vec![part(2.0, 10.0), part(3.5, 7.0)];
        mirror(&mut line);
        assert_eq!(line.children[0].offset.top, px(3.0));
        assert_eq!(line.children[1].offset.top, px(4.5));
        assert_eq!(line.baseline_offset, 8.0);
    }
}
