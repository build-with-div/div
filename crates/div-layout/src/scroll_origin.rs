//! A scroll container's scroll origin and the range of its scroll offsets.
//!
//! CSS Overflow 3 §2.3 "Scrolling Overflow" anchors the scrollable overflow
//! rectangle at its scroll origin, the block-start inline-start corner, and
//! makes the area beyond that corner unreachable. CSS Writing Modes 4 puts
//! that corner on the right in right-to-left horizontal text and in
//! `vertical-rl`, and at the bottom for right-to-left vertical text. CSSOM
//! View §6.1 "Element Scrolling Members" reports `scrollLeft`/`scrollTop`
//! relative to that origin, so in those boxes the offsets run from a negative
//! least value up to about zero, and clamps every requested position into the
//! range that keeps the scrollport inside the scrollable overflow rectangle.
//!
//! Both functions here work in the scroll container's own physical
//! coordinates: the origin is the top left corner of its border box, x grows
//! rightwards and y downwards. The rounding of fractional distances is
//! Chrome 147's, recorded in `tests/fidelity/fixtures/scroll-origin-v1`; the
//! specifications leave it open.

use div_geometry::{BoxStrut, LayoutUnit, PhysicalOffset, PhysicalRect};
use div_style::Overflow;

/// Raw `LayoutUnit` steps in one CSS pixel.
const UNITS_PER_PIXEL: i64 = 64;

/// The greatest whole number of pixels not above `raw` (in 1/64 px), in a
/// wide integer so that no difference of two `LayoutUnit`s can overflow.
fn floor_pixels(raw: i64) -> i64 {
    raw.div_euclid(UNITS_PER_PIXEL)
}

/// A whole number of pixels as a `LayoutUnit`, saturating at its range.
fn layout_pixels(pixels: i64) -> LayoutUnit {
    LayoutUnit::from_raw_i64(pixels.saturating_mul(UNITS_PER_PIXEL))
}

/// The least and greatest scroll offset on one axis of a scroll container,
/// as `(minimum, maximum)` whole pixels, 0 being the scroll origin.
///
/// - Only `hidden`, `scroll` and `auto` make an axis scrollable (CSS Overflow 3
///   §3.1); a `hidden` axis still scrolls programmatically, and the
///   `scroll-origin-v1` recordings give it the same range as `auto`. On a
///   `visible` or `clip` axis both limits are 0.
/// - The minimum is minus the distance from the start of the scrollable
///   overflow rectangle (`content_start`) to the start of the scrollport
///   (`client_start`), rounded down to a whole pixel: that is how far the
///   scrollport can move towards the start of the overflow, past the scroll
///   origin (CSSOM View §6.1, CSS Overflow 3 §2.3). Chrome 147 floors it: an
///   overflow 100.7px past the start of a right-to-left or `vertical-rl`
///   scroller gives `scrollLeft` -100 at the least (`scroll-origin-v1`).
/// - The maximum adds how far the already snapped overflow size
///   (`snapped_content_size`) exceeds the scrollport size rounded to the
///   nearest pixel, halves upwards. When the overflow fits, the range is the
///   single offset of the minimum; the maximum is never below it. In the
///   recordings this makes the maximum 1 for a right-to-left scroller whose
///   300.7px overflow snaps to 301px in a 200px scrollport.
pub(crate) fn scroll_limits_on_axis(
    overflow: Overflow,
    content_start: LayoutUnit,
    client_start: LayoutUnit,
    client_size: LayoutUnit,
    snapped_content_size: i32,
) -> (f64, f64) {
    if !matches!(
        overflow,
        Overflow::Hidden | Overflow::Scroll | Overflow::Auto
    ) {
        return (0.0, 0.0);
    }
    let before_start = i64::from(client_start.raw()) - i64::from(content_start.raw());
    let minimum = -floor_pixels(before_start);
    let excess = i64::from(snapped_content_size) - i64::from(client_size.round_i32());
    let maximum = minimum + excess.max(0);
    (minimum as f64, maximum as f64)
}

/// The scroll origin that sticky positioning measures a scroller's scroll
/// position from, as the distance from the start corner (top left) of its
/// scrollable overflow rectangle (`content_rect`).
///
/// On each axis it is the distance from the start of the scrollable overflow
/// rectangle to the inner border edge on the left or top, rounded down to a
/// whole pixel, plus the whole-pixel part of a scrollbar gutter on that side
/// (CSS Overflow 3 §4.2 and CSS Scrollbars 1: a right-to-left box puts its
/// vertical scrollbar on the left). It is where the scrollport starts, within
/// the overflow, when `scrollLeft`/`scrollTop` read 0, so adding the scroll
/// offset gives the scroll position CSS Positioned Layout 3 §3.4.1 moves a
/// sticky box's scrollport rectangle by. For whole-pixel gutters it is minus
/// the minimum of [`scroll_limits_on_axis`], and with no overflow past the
/// start edges it is zero, a whole-pixel left or top gutter included.
pub(crate) fn scroller_scroll_origin(
    border: BoxStrut,
    content_rect: PhysicalRect,
    scrollbar_gutters: BoxStrut,
) -> PhysicalOffset {
    let axis = |border: LayoutUnit, content_start: LayoutUnit, gutter: LayoutUnit| {
        let to_border = i64::from(border.raw()) - i64::from(content_start.raw());
        layout_pixels(floor_pixels(to_border) + floor_pixels(i64::from(gutter.raw())))
    };
    PhysicalOffset::new(
        axis(border.left, content_rect.x(), scrollbar_gutters.left),
        axis(border.top, content_rect.y(), scrollbar_gutters.top),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn px(value: f64) -> LayoutUnit {
        LayoutUnit::from_f64(value)
    }

    fn strut(top: f64, right: f64, bottom: f64, left: f64) -> BoxStrut {
        BoxStrut {
            top: px(top),
            right: px(right),
            bottom: px(bottom),
            left: px(left),
        }
    }

    /// Read a fixture, given relative to this crate, at run time.
    fn fixture(relative: &str) -> Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
        let json = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
        serde_json::from_str(&json).expect("the fixture is JSON")
    }

    const SCROLL_ORIGIN: &str =
        "../../tests/fidelity/fixtures/scroll-origin-v1/chromium-linux.json";

    fn number(value: &Value) -> f64 {
        value.as_f64().expect("a number")
    }

    fn pair(value: &Value) -> [f64; 2] {
        [number(&value[0]), number(&value[1])]
    }

    /// CSS Writing Modes 4: whether the start of each physical axis is at its
    /// right or bottom end, so that overflow can reach past the scrollport's
    /// left or top edge.
    fn reversed_axes(mode: &str) -> [bool; 2] {
        match mode {
            "ltr" | "vertical-lr" => [false, false],
            "rtl" | "vertical-rl" => [true, false],
            "vertical-rl-rtl" => [true, true],
            "vertical-lr-rtl" => [false, true],
            other => panic!("unknown mode {other}"),
        }
    }

    #[test]
    fn axes_that_are_not_scrollable_have_no_range() {
        for overflow in [Overflow::Visible, Overflow::Clip] {
            assert_eq!(
                scroll_limits_on_axis(overflow, px(-80.5), px(3.0), px(100.0), 300),
                (0.0, 0.0)
            );
        }
        for overflow in [Overflow::Hidden, Overflow::Scroll, Overflow::Auto] {
            assert_eq!(
                scroll_limits_on_axis(overflow, px(-80.5), px(3.0), px(100.0), 300),
                (-83.0, 117.0)
            );
        }
    }

    #[test]
    fn overflow_that_fits_gives_a_single_offset() {
        assert_eq!(
            scroll_limits_on_axis(Overflow::Auto, px(3.0), px(3.0), px(185.0), 185),
            (0.0, 0.0)
        );
        // A scrollport of 100.5px rounds to 101px; content snapped to 100px
        // still leaves one offset, never an inverted range.
        assert_eq!(
            scroll_limits_on_axis(Overflow::Scroll, px(0.5), px(0.5), px(100.5), 100),
            (0.0, 0.0)
        );
        assert_eq!(
            scroll_limits_on_axis(Overflow::Hidden, px(-20.25), px(0.0), px(100.0), 90),
            (-20.0, -20.0)
        );
    }

    #[test]
    fn the_start_distance_is_floored_and_the_scrollport_size_rounded() {
        // Overflow 79.5px and 80.5px past a right-to-left start edge.
        assert_eq!(
            scroll_limits_on_axis(Overflow::Auto, px(-79.5), px(0.0), px(100.75), 180),
            (-79.0, 0.0)
        );
        assert_eq!(
            scroll_limits_on_axis(Overflow::Auto, px(-80.5), px(0.0), px(100.25), 181),
            (-80.0, 1.0)
        );
        // A fraction just below the next pixel still floors.
        assert_eq!(
            scroll_limits_on_axis(Overflow::Auto, px(-97.984375), px(3.0), px(200.0), 401),
            (-100.0, 101.0)
        );
        // The scrollport size rounds halves upwards.
        assert_eq!(
            scroll_limits_on_axis(Overflow::Auto, px(0.0), px(0.0), px(100.5), 200),
            (0.0, 99.0)
        );
        assert_eq!(
            scroll_limits_on_axis(Overflow::Auto, px(0.0), px(0.0), px(100.484375), 200),
            (0.0, 100.0)
        );
    }

    #[test]
    fn extreme_inputs_give_an_ordered_whole_range() {
        let extremes = [LayoutUnit::min(), LayoutUnit::zero(), LayoutUnit::max()];
        for content_start in extremes {
            for client_start in extremes {
                for client_size in extremes {
                    for snapped in [i32::MIN, -1, 0, 1, i32::MAX] {
                        let (minimum, maximum) = scroll_limits_on_axis(
                            Overflow::Auto,
                            content_start,
                            client_start,
                            client_size,
                            snapped,
                        );
                        assert!(minimum.is_finite() && maximum.is_finite());
                        assert!(minimum <= maximum);
                        assert_eq!((minimum.fract(), maximum.fract()), (0.0, 0.0));
                    }
                }
            }
        }
    }

    #[test]
    fn the_origin_is_zero_without_overflow_past_the_start_edges() {
        let border = strut(3.0, 3.0, 3.0, 3.0);
        let content = PhysicalRect::from_xywh(px(3.0), px(3.0), px(400.5), px(300.25));
        assert_eq!(
            scroller_scroll_origin(border, content, BoxStrut::zero()),
            PhysicalOffset::zero()
        );
        // A left scrollbar moves the scrollport, and the overflow with it.
        let content = PhysicalRect::from_xywh(px(18.0), px(3.0), px(400.5), px(300.25));
        assert_eq!(
            scroller_scroll_origin(border, content, strut(0.0, 0.0, 15.0, 15.0)),
            PhysicalOffset::zero()
        );
    }

    #[test]
    fn the_origin_floors_the_distance_and_adds_the_whole_start_gutter() {
        let border = strut(2.0, 2.0, 2.0, 2.0);
        let content = PhysicalRect::from_xywh(px(-97.6875), px(-50.25), px(500.0), px(400.0));
        assert_eq!(
            scroller_scroll_origin(border, content, BoxStrut::zero()),
            PhysicalOffset::new(px(99.0), px(52.0))
        );
        assert_eq!(
            scroller_scroll_origin(border, content, strut(15.0, 0.0, 0.0, 15.0)),
            PhysicalOffset::new(px(114.0), px(67.0))
        );
        // Only the whole pixels of a gutter count, and only on the left and
        // top: right and bottom gutters leave the origin alone.
        assert_eq!(
            scroller_scroll_origin(border, content, strut(10.75, 15.0, 15.0, 10.5)),
            PhysicalOffset::new(px(109.0), px(62.0))
        );
    }

    #[test]
    fn the_origin_saturates_instead_of_overflowing() {
        let content = PhysicalRect::from_xywh(
            LayoutUnit::min(),
            LayoutUnit::max(),
            LayoutUnit::zero(),
            LayoutUnit::zero(),
        );
        let border = BoxStrut {
            top: LayoutUnit::min(),
            right: LayoutUnit::zero(),
            bottom: LayoutUnit::zero(),
            left: LayoutUnit::max(),
        };
        let gutters = BoxStrut {
            top: LayoutUnit::min(),
            right: LayoutUnit::zero(),
            bottom: LayoutUnit::zero(),
            left: LayoutUnit::max(),
        };
        let origin = scroller_scroll_origin(border, content, gutters);
        assert_eq!(origin.left, LayoutUnit::max());
        assert_eq!(origin.top, LayoutUnit::min());
    }

    #[test]
    fn the_origin_agrees_with_the_least_offset() {
        let border = strut(3.0, 3.0, 3.0, 3.0);
        for gutter in [0.0, 15.0] {
            for raw in 0..=200 {
                let before = f64::from(raw) / 64.0 * 3.0;
                let client_start = 3.0 + gutter;
                let content_start = px(client_start - before);
                let content = PhysicalRect::from_xywh(content_start, px(3.0), px(500.0), px(150.0));
                let origin = scroller_scroll_origin(border, content, strut(0.0, 0.0, 0.0, gutter));
                let (minimum, _) = scroll_limits_on_axis(
                    Overflow::Auto,
                    content_start,
                    px(client_start),
                    px(185.0),
                    500,
                );
                assert_eq!(
                    origin.left.to_f64(),
                    -minimum,
                    "{before} past, gutter {gutter}"
                );
            }
        }
    }

    /// `scroll-origin-v1` `origin`: 252 scrollers whose content reaches past
    /// one or two edges by 100.3, 100.5 or 100.7px. The scrollable overflow
    /// rectangle is the scrollport united with the part of the child that is
    /// reachable (CSS Overflow 3 §2.2): past the left edge only on a reversed
    /// axis, and its size is the recorded `scrollWidth`/`scrollHeight`. Each
    /// recorded read-back is the assigned offset clamped into the range and
    /// rounded to a whole pixel.
    #[test]
    fn chrome_scroll_ranges_of_overflow_past_the_start() {
        let data = fixture(SCROLL_ORIGIN);
        let cases = data["origin"].as_array().expect("origin cases");
        assert_eq!(cases.len(), 252);
        let mut reversed_cases = 0;
        for case in cases {
            let mode = case["mode"].as_str().expect("mode");
            let overflow = match case["overflow"].as_str().expect("overflow") {
                "auto" => Overflow::Auto,
                "hidden" => Overflow::Hidden,
                "scroll" => Overflow::Scroll,
                other => panic!("unknown overflow {other}"),
            };
            let steps = case["steps"].as_array().expect("steps");
            let initial = &steps[0];
            assert_eq!(initial["step"], "initial");
            let client = &initial["client"];
            let scroll = pair(&initial["scroll"]);
            let size = pair(&initial["scroll_size"]);
            let child = &initial["child"];
            let reversed = reversed_axes(mode);
            let label = format!(
                "{mode} {} {} {}",
                case["overflow"], case["placement"], case["distance"]
            );
            let limits: Vec<(f64, f64)> = (0..2)
                .map(|axis| {
                    let client_start = number(&client[axis]);
                    let client_size = number(&client[axis + 2]);
                    // The child's place with the scroll offset taken back out.
                    let child_start = number(&child[axis]) + scroll[axis];
                    let content_start = if reversed[axis] {
                        client_start.min(child_start)
                    } else {
                        client_start
                    };
                    if content_start < client_start {
                        reversed_cases += 1;
                    }
                    scroll_limits_on_axis(
                        overflow,
                        px(content_start),
                        px(client_start),
                        px(client_size),
                        size[axis] as i32,
                    )
                })
                .collect();
            for step in &steps[1..] {
                let set = pair(&step["set"]);
                let read = pair(&step["scroll"]);
                for (axis, &(minimum, maximum)) in limits.iter().enumerate() {
                    let expected = set[axis].clamp(minimum, maximum).round();
                    assert_eq!(read[axis], expected, "{label} {} axis {axis}", step["step"]);
                }
            }
        }
        // 3 overflows x 7 placements x 3 distances in each reversed mode.
        assert_eq!(reversed_cases, 2 * 63);
    }

    /// `scroll-origin-v1` `sticky`: 300x200px `overflow: scroll` scrollers
    /// with a 2px border and 15px scrollbars in six writing modes, whose
    /// content (`scrollWidth`/`scrollHeight`) is larger than the scrollport.
    /// On a reversed axis the overflow ends at the scrollport's far edge, so
    /// it starts `scrollWidth` before it; the origin is then minus the most
    /// negative offset Chrome accepts, and zero on other axes, also with the
    /// left scrollbar of right-to-left text.
    #[test]
    fn chrome_scroll_origins_of_sticky_scrollers() {
        let data = fixture(SCROLL_ORIGIN);
        let cases = data["sticky"].as_array().expect("sticky cases");
        assert_eq!(cases.len(), 72);
        let (width, height, thickness) = (304.0, 204.0, 2.0);
        for case in cases {
            let mode = case["mode"].as_str().expect("mode");
            let client = &case["client"];
            let [left, top] = [number(&client[0]), number(&client[1])];
            let [client_width, client_height] = [number(&client[2]), number(&client[3])];
            let size = pair(&case["scroll_size"]);
            let extremes = pair(&case["extremes"]);
            let border = strut(thickness, thickness, thickness, thickness);
            let gutters = strut(
                top - thickness,
                width - left - client_width - thickness,
                height - top - client_height - thickness,
                left - thickness,
            );
            let reversed = reversed_axes(mode);
            let start = |axis: usize, client_start: f64, client_size: f64| {
                if reversed[axis] {
                    client_start + client_size - size[axis]
                } else {
                    client_start
                }
            };
            let starts = [start(0, left, client_width), start(1, top, client_height)];
            let content =
                PhysicalRect::from_xywh(px(starts[0]), px(starts[1]), px(size[0]), px(size[1]));
            let origin = scroller_scroll_origin(border, content, gutters);
            let origin = [origin.left.to_f64(), origin.top.to_f64()];
            for axis in 0..2 {
                let expected = if extremes[axis] < 0.0 {
                    -extremes[axis]
                } else {
                    0.0
                };
                assert_eq!(
                    origin[axis], expected,
                    "{mode} {} axis {axis}",
                    case["inset"]
                );
                let (client_start, client_size) = if axis == 0 {
                    (left, client_width)
                } else {
                    (top, client_height)
                };
                let (minimum, maximum) = scroll_limits_on_axis(
                    Overflow::Scroll,
                    px(starts[axis]),
                    px(client_start),
                    px(client_size),
                    size[axis] as i32,
                );
                assert_eq!(minimum, -origin[axis]);
                let reached = if extremes[axis] < 0.0 {
                    minimum
                } else {
                    maximum
                };
                assert_eq!(
                    reached, extremes[axis],
                    "{mode} {} axis {axis}",
                    case["inset"]
                );
            }
        }
    }
}
