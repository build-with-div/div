//! The content box a resize observation reports.
//!
//! Resize Observer §3.4.8 (calculate box size) reports an element's content
//! area for the `content-box` and `device-pixel-content-box` boxes, and
//! §3.3.1 (content rect) gives `contentRect` the content width and height.
//! CSS Box 3 §2.1 (boxes and edges) nests the content box inside the padding
//! and border edges, and CSS Overflow 3 §4.1 (scrollbar contributions to
//! sizing) and §4.2 (`scrollbar-gutter`) put the space reserved for classic
//! scrollbars between the inner border edge and the outer padding edge. The
//! content box is therefore what is left of the border box once both borders,
//! both scrollbar gutters and both paddings of an axis are taken away.

use div_geometry::{BoxStrut, LayoutUnit, PhysicalSize};

/// The content-box size of an observed element, in the same physical layout
/// units as its inputs.
///
/// - `border_box`: the element's border-box width and height.
/// - `border`, `padding`: the used border widths and paddings of each side.
/// - `gutters`: the space reserved for scrollbars on each side, zero where
///   there is none.
///
/// Each axis is independent (CSS Box 3 §2.1): the width loses the left and
/// right edges, the height the top and bottom ones. Every edge is subtracted
/// as given; layout never produces a negative one.
///
/// The result never goes below zero. When borders, paddings and gutters
/// together exceed the border box (a `box-sizing: border-box` size smaller
/// than its edges, or a scrollbar wider than what is left), Chrome 147 reports
/// a zero content size in that axis and keeps the other axis's remainder; see
/// `tests/fidelity/fixtures/resize-observer-content-box-v1`, cases
/// `*-border-box-clamped-one-axis`, `*-scroll-clamped` and
/// `*-gutter-both-hidden`.
pub(super) fn content_box_size(
    border_box: PhysicalSize,
    border: BoxStrut,
    padding: BoxStrut,
    gutters: BoxStrut,
) -> PhysicalSize {
    PhysicalSize::new(
        inner_length(
            border_box.width,
            [
                border.left,
                border.right,
                gutters.left,
                gutters.right,
                padding.left,
                padding.right,
            ],
        ),
        inner_length(
            border_box.height,
            [
                border.top,
                border.bottom,
                gutters.top,
                gutters.bottom,
                padding.top,
                padding.bottom,
            ],
        ),
    )
}

/// `outer` less the six `edges` of one axis, floored at zero.
///
/// The difference is taken exactly on the raw fixed-point values in 64 bits,
/// so no intermediate sum saturates and the order of the edges cannot change
/// the answer; only the final length is clamped, to zero below and to the
/// largest layout unit above.
fn inner_length(outer: LayoutUnit, edges: [LayoutUnit; 6]) -> LayoutUnit {
    let taken: i64 = edges.iter().map(|edge| i64::from(edge.raw())).sum();
    let remaining = i64::from(outer.raw()) - taken;
    LayoutUnit::from_raw_i64(remaining.max(0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::path::PathBuf;

    fn px(value: f64) -> LayoutUnit {
        LayoutUnit::from_f64(value)
    }

    fn strut(top: f64, right: f64, bottom: f64, left: f64) -> BoxStrut {
        BoxStrut::new(px(top), px(right), px(bottom), px(left))
    }

    fn physical(width: f64, height: f64) -> PhysicalSize {
        PhysicalSize::new(px(width), px(height))
    }

    #[test]
    fn each_axis_loses_its_own_borders_gutters_and_paddings() {
        // CSS Box 3 §2.1 and CSS Overflow 3 §4.1: every edge of the width's
        // sides comes off the width, every edge of the height's sides off the
        // height. Distinct powers of two show each edge is counted once, and
        // the quarter on the left border that fractions are kept.
        let content = content_box_size(
            physical(5000.0, 5000.0),
            strut(1.0, 2.0, 4.0, 8.25),
            strut(16.0, 32.0, 64.0, 128.0),
            strut(256.0, 512.0, 1024.0, 2048.0),
        );
        assert_eq!(content, physical(2269.75, 3635.0));
    }

    #[test]
    fn edges_on_the_other_axis_leave_a_length_alone() {
        let wide = 40.0;
        let content = content_box_size(
            physical(100.0, 60.0),
            strut(wide, 0.0, wide, 0.0),
            strut(0.0, 0.0, 0.0, 0.0),
            strut(0.0, 0.0, 0.0, 0.0),
        );
        assert_eq!(content, physical(100.0, 0.0));
        let content = content_box_size(
            physical(100.0, 60.0),
            strut(0.0, 0.0, 0.0, 0.0),
            strut(0.0, wide, 0.0, wide),
            strut(0.0, 0.0, 0.0, 0.0),
        );
        assert_eq!(content, physical(20.0, 60.0));
    }

    #[test]
    fn an_axis_clamps_at_zero_on_its_own() {
        // `ltr-border-box-clamped-one-axis` at 1x: a 60x36 border box with
        // 8px borders and 10px 6px padding reports 32 inline and 0 block.
        let content = content_box_size(
            physical(60.0, 36.0),
            strut(8.0, 8.0, 8.0, 8.0),
            strut(10.0, 6.0, 10.0, 6.0),
            BoxStrut::zero(),
        );
        assert_eq!(content, physical(32.0, 0.0));
        // `ltr-gutter-both-hidden` at 1x: a 30px box whose borders and
        // paddings leave 10px, with a gutter on each side. The recording's
        // gutters are 10 + 15 (`clientLeft` 15: the left one is narrowed to
        // the 10px left over); this test gives both their full 15px. Either
        // way the width clamps to zero, and the height keeps its 10px.
        let content = content_box_size(
            physical(30.0, 30.0),
            strut(5.0, 5.0, 5.0, 5.0),
            strut(5.0, 5.0, 5.0, 5.0),
            strut(0.0, 15.0, 0.0, 15.0),
        );
        assert_eq!(content, physical(0.0, 10.0));
    }

    #[test]
    fn a_remainder_of_exactly_zero_and_of_one_unit_survive() {
        let content = content_box_size(
            PhysicalSize::new(LayoutUnit::from_raw(65), LayoutUnit::from_raw(64)),
            BoxStrut::new(
                LayoutUnit::from_raw(32),
                LayoutUnit::from_raw(32),
                LayoutUnit::from_raw(32),
                LayoutUnit::from_raw(32),
            ),
            BoxStrut::zero(),
            BoxStrut::zero(),
        );
        assert_eq!(
            content,
            PhysicalSize::new(LayoutUnit::from_raw(1), LayoutUnit::zero())
        );
    }

    #[test]
    fn extreme_inputs_neither_wrap_nor_panic() {
        let max = LayoutUnit::from_raw(i32::MAX);
        let min = LayoutUnit::from_raw(i32::MIN);
        // Six saturated edges would wrap a 32-bit sum; the exact difference
        // is far below zero, so the content box is empty.
        let content = content_box_size(
            PhysicalSize::new(min, max),
            BoxStrut::all(max),
            BoxStrut::all(max),
            BoxStrut::all(max),
        );
        assert_eq!(content, PhysicalSize::zero());
        // Negative edges (never produced by layout) add to the length; the
        // result stops at the largest layout unit.
        let content = content_box_size(
            PhysicalSize::new(max, LayoutUnit::zero()),
            BoxStrut::all(min),
            BoxStrut::all(min),
            BoxStrut::all(min),
        );
        assert_eq!(content, PhysicalSize::new(max, max));
        // A full-range border box with no edges is reported whole.
        let content = content_box_size(
            PhysicalSize::new(max, max),
            BoxStrut::zero(),
            BoxStrut::zero(),
            BoxStrut::zero(),
        );
        assert_eq!(content, PhysicalSize::new(max, max));
    }

    // ── Chrome 147 recordings ───────────────────────────────────────────
    //
    // `resize-observer-content-box-v1` records 19 boxes in 4 writing modes at
    // device scales 1 and 1.25. Each case's inputs are rebuilt from its
    // inline style, in layout units at the device scale (CSS px before page
    // zoom is undone), by the rules below, which the recordings bear out
    // except where noted:
    //
    // - paddings and specified sizes are their CSS px times the scale;
    // - border widths are whole device pixels, rounded down: `7.25px` at 1x
    //   leaves a 0.5px content box (35.5 - 21 - 14), and `5px` at 1.25x leaves
    //   13 device px of a 37.5 border box (37.5 - 12.5 - 12), reported as
    //   10.390625 CSS px;
    // - a classic scrollbar is 15 units at 1x and 19 at 1.25x:
    //   `*-scroll-fits` leaves 80 - 10 - 10 - 15 = 45 at 1x and
    //   100 - 12 - 12.5 - 19 = 56.5 at 1.25x (45.1875 CSS px);
    // - CSS Overflow 3 §4.2: `scrollbar-gutter: stable` reserves a gutter at
    //   the inline-end edge of a scroll container (`both-edges` at both
    //   inline edges), which a scrollbar of that axis then occupies; it does
    //   nothing with `overflow: visible`, which is not a scroll container;
    // - every gutter here has the full scrollbar thickness. The recordings
    //   differ in one way: a gutter on the physical left is narrowed to what
    //   borders and paddings leave of the border box (`clientLeft` 15, a 10px
    //   gutter, in `rtl-scroll-clamped`, `rtl-auto-overflowing-clamped`,
    //   `rtl-gutter-stable-*`, `rtl-scroll-content-box` and
    //   `*-gutter-both-hidden`; a 0px gutter in
    //   `*-gutter-both-content-box-zero`), while top and right gutters keep
    //   their full size. Every such case clamps its width to zero, so the
    //   full-thickness gutters give the same content size.
    //
    // A size in layout units becomes the recorded CSS px by dividing by the
    // scale and truncating to a layout unit. The rebuilt border box must match
    // the recorded one before the content box is compared, so a mismatch in
    // the model above cannot pass as a mismatch of `content_box_size`.

    const CASES_PER_SCALE: usize = 19 * 4;

    fn fixture(platform: &str) -> Value {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fidelity/fixtures/resize-observer-content-box-v1")
            .join(format!("chromium-{platform}.json"));
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    }

    /// The declarations of the case's `#t` inline style, in order.
    fn declarations(html: &str) -> Vec<(&str, &str)> {
        let start = html.find("style=\"").expect("the case styles #t") + "style=\"".len();
        let length = html[start..].find('"').expect("the style attribute ends");
        html[start..start + length]
            .split(';')
            .filter(|declaration| !declaration.trim().is_empty())
            .map(|declaration| {
                let (name, value) = declaration.split_once(':').expect("name: value");
                (name.trim(), value.trim())
            })
            .collect()
    }

    fn css_px(value: &str) -> f64 {
        value
            .strip_suffix("px")
            .unwrap_or(value)
            .parse()
            .unwrap_or_else(|error| panic!("{value:?}: {error}"))
    }

    /// A layout-unit length back in CSS px, as the recordings report it.
    fn reported(length: LayoutUnit, scale: f64) -> f64 {
        LayoutUnit::from_f64(length.to_f64() / scale).to_f64()
    }

    struct Case {
        border_box: PhysicalSize,
        border: BoxStrut,
        padding: BoxStrut,
        gutters: BoxStrut,
        vertical: bool,
    }

    fn rebuild(html: &str, scale: f64) -> Case {
        let mut border_box_sizing = false;
        let mut width = 0.0;
        let mut height = 0.0;
        let mut border_width = 0.0;
        let mut padding_block = 0.0;
        let mut padding_inline = 0.0;
        let mut overflow = "visible";
        let mut gutter = "auto";
        let mut rtl = false;
        let mut vertical = false;
        for (name, value) in declarations(html) {
            match name {
                "box-sizing" => border_box_sizing = value == "border-box",
                "width" => width = css_px(value),
                "height" => height = css_px(value),
                "border-width" => border_width = css_px(value),
                "padding" => {
                    let values: Vec<f64> = value.split_whitespace().map(css_px).collect();
                    padding_block = values[0];
                    padding_inline = *values.get(1).unwrap_or(&values[0]);
                }
                "overflow" => overflow = value,
                "scrollbar-gutter" => gutter = value,
                "direction" => rtl = value == "rtl",
                "writing-mode" => vertical = value.starts_with("vertical"),
                other => panic!("unexpected property {other}"),
            }
        }
        let device_border = border_width * scale;
        assert!(device_border >= 1.0, "every recorded border is visible");
        let border = BoxStrut::all(LayoutUnit::from_i32(device_border.floor() as i32));
        let padding_y = LayoutUnit::from_f64(padding_block * scale);
        let padding_x = LayoutUnit::from_f64(padding_inline * scale);
        let padding = BoxStrut::new(padding_y, padding_x, padding_y, padding_x);
        let edges_x = border.inline_sum() + padding.inline_sum();
        let edges_y = border.block_sum() + padding.block_sum();
        let specified_x = LayoutUnit::from_f64(width * scale);
        let specified_y = LayoutUnit::from_f64(height * scale);
        let border_box = if border_box_sizing {
            PhysicalSize::new(specified_x.max_of(edges_x), specified_y.max_of(edges_y))
        } else {
            PhysicalSize::new(specified_x + edges_x, specified_y + edges_y)
        };

        // The only child any case has is 300px square, larger than every box.
        let overflowing = html.contains("id=c");
        let scroll_container = overflow != "visible";
        let bars = overflow == "scroll" || (overflow == "auto" && overflowing);
        let stable = scroll_container && gutter.starts_with("stable");
        let both_edges = stable && gutter.ends_with("both-edges");
        // Inline-edge gutters hold the scrollbar that scrolls the block axis:
        // a vertical one in horizontal writing, a horizontal one in vertical.
        let inline_edges = if both_edges {
            2
        } else {
            usize::from(stable || bars)
        };
        let block_edges = usize::from(bars);
        let (across_x, across_y) = if vertical {
            (block_edges, inline_edges)
        } else {
            (inline_edges, block_edges)
        };
        let thickness = LayoutUnit::from_i32(if scale == 1.0 { 15 } else { 19 });
        let zero = LayoutUnit::zero();
        let pick = |count: usize, start_side: bool| match count {
            0 => (zero, zero),
            1 if start_side => (thickness, zero),
            1 => (zero, thickness),
            _ => (thickness, thickness),
        };
        let (left, right) = pick(across_x, rtl && !vertical);
        let (top, bottom) = pick(across_y, false);
        Case {
            border_box,
            border,
            padding,
            gutters: BoxStrut::new(top, right, bottom, left),
            vertical,
        }
    }

    fn logical(value: &Value) -> (f64, f64) {
        (value[0].as_f64().unwrap(), value[1].as_f64().unwrap())
    }

    #[test]
    fn chrome_147_content_boxes_at_1x_and_1_25x() {
        for platform in ["windows", "linux"] {
            let oracle = fixture(platform);
            assert_eq!(oracle["chromium"], "147.0.7727.50", "{platform}");
            let scales = oracle["scales"].as_object().unwrap();
            assert_eq!(scales.len(), 2, "{platform}");
            let mut compared = 0;
            let mut clamped = 0;
            for (scale_key, cases) in scales {
                let scale: f64 = scale_key.parse().unwrap();
                let cases = cases.as_array().unwrap();
                assert_eq!(cases.len(), CASES_PER_SCALE, "{platform} {scale_key}");
                for case in cases {
                    let name = case["case"].as_str().unwrap();
                    let at = format!("{platform} {name} at {scale_key}x");
                    let input = rebuild(case["html"].as_str().unwrap(), scale);
                    let in_css = |size: PhysicalSize| {
                        let width = reported(size.width, scale);
                        let height = reported(size.height, scale);
                        if input.vertical {
                            (height, width)
                        } else {
                            (width, height)
                        }
                    };
                    assert_eq!(
                        in_css(input.border_box),
                        logical(&case["border_box"]),
                        "{at}: the rebuilt border box"
                    );
                    let content = content_box_size(
                        input.border_box,
                        input.border,
                        input.padding,
                        input.gutters,
                    );
                    assert_eq!(
                        in_css(content),
                        logical(&case["content_box"]),
                        "{at}: contentBoxSize"
                    );
                    let rect = &case["content_rect"];
                    assert_eq!(
                        (
                            reported(content.width, scale),
                            reported(content.height, scale)
                        ),
                        (rect[2].as_f64().unwrap(), rect[3].as_f64().unwrap()),
                        "{at}: contentRect size"
                    );
                    let unclamped_x = input.border_box.width.raw()
                        - (input.border.inline_sum()
                            + input.padding.inline_sum()
                            + input.gutters.inline_sum())
                        .raw();
                    let unclamped_y = input.border_box.height.raw()
                        - (input.border.block_sum()
                            + input.padding.block_sum()
                            + input.gutters.block_sum())
                        .raw();
                    if unclamped_x < 0 || unclamped_y < 0 {
                        clamped += 1;
                    }
                    compared += 1;
                }
            }
            assert_eq!(compared, 2 * CASES_PER_SCALE, "{platform}");
            // Seven boxes clamp in every writing mode at both scales.
            assert_eq!(clamped, 7 * 4 * 2, "{platform}: cases whose edges overrun");
        }
    }
}
