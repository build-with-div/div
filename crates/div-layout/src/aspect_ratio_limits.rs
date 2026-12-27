//! Minimum and maximum sizes that reach the other axis through a preferred
//! aspect ratio (CSS Sizing 4, section 5.2).

use div_geometry::LayoutUnit;
use div_style::{BoxSizing, ComputedStyle};

/// The border-box size that `limit`, a `min-*` or `max-*` size in one axis as
/// the style gives it, has in the other axis. `from_edges` and `to_edges` are
/// the borders and the padding of the two axes. A ratio without `auto` is that
/// of the box that `box-sizing` names; otherwise it is that of the content box.
pub(crate) fn transferred_limit(
    style: &ComputedStyle,
    limit: LayoutUnit,
    from_edges: LayoutUnit,
    to_edges: LayoutUnit,
    from_inline: bool,
) -> LayoutUnit {
    let Some(ratio) = &style.aspect_ratio else {
        return to_edges;
    };
    let factor = if from_inline {
        ratio.ratio.1 / ratio.ratio.0
    } else {
        ratio.ratio.0 / ratio.ratio.1
    };
    let border_box = style.box_sizing == BoxSizing::BorderBox;
    if border_box && !ratio.auto_flag {
        return LayoutUnit::from_f32(limit.max_of(from_edges).to_f32() * factor).max_of(to_edges);
    }
    let content = if border_box {
        (limit - from_edges).clamp_negative_to_zero()
    } else {
        limit
    };
    LayoutUnit::from_f32(content.to_f32() * factor) + to_edges
}

#[cfg(test)]
mod tests {
    use div_style::{AspectRatio, ComputedStyleBuilder};

    use super::*;

    #[test]
    fn the_box_of_the_ratio_follows_box_sizing() {
        let unit = LayoutUnit::from_i32;
        let limit = |auto_flag: bool, box_sizing: BoxSizing| {
            let mut style = ComputedStyleBuilder::from(&ComputedStyle::initial());
            style.aspect_ratio = Some(AspectRatio {
                ratio: (2.0, 1.0),
                auto_flag,
            });
            style.box_sizing = box_sizing;
            transferred_limit(&style.build(), unit(90), unit(18), unit(14), true)
        };
        // `min-width: 90px` with 18px of inline and 14px of block edges, as in
        // the `fixed-edges-start-9` case of `grid-ratio-v1`: 45px high.
        assert_eq!(limit(false, BoxSizing::BorderBox), unit(45));
        assert_eq!(limit(true, BoxSizing::BorderBox), unit(36 + 14));
        assert_eq!(limit(false, BoxSizing::ContentBox), unit(45 + 14));
    }
}
