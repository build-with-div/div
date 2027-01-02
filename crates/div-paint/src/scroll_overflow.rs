//! Whether an element scroller has something the user can scroll to.
//!
//! CSS Overflow 3 §2.2 and §2.3: a scroll container's scrollable overflow
//! rectangle may be larger than its scrollport, the padding box less the
//! scrollbars (§4.1). §3.1: of the `overflow-x` and `overflow-y` values only
//! `scroll` and `auto` let the user scroll that axis; `hidden` scrolls only
//! programmatically, and `visible` and `clip` do not make a scroll container.
//! CSSOM View 1 §6 exposes both sizes as whole numbers: `scrollWidth` and
//! `scrollHeight` for the scrolling area (§3.1, never smaller than the
//! scrollport), `clientWidth` and `clientHeight` for the scrollport.

use div_geometry::{BoxStrut, LayoutUnit, PhysicalSize};
use div_style::Overflow;

/// The scroll size (`scrollWidth`, `scrollHeight`, unrounded) of an element
/// scroller when it overflows, as whole pixels, on an axis whose computed
/// `overflow` lets the user scroll; `None` when it does not.
///
/// The client size is the border box less the borders, the scrollbars that
/// are present and any other scrollbar gutter. Only the bars can make it
/// negative: when the bars take more room than the box has, the room left is
/// kept below zero, so any scroll size, even zero by zero, overflows it. The
/// baseline test `scroller_compositing_follows_blink_overflow_and_lcd_text_preference`
/// in `painter.rs` pins this with Chrome 147 layer traces. A gutter that is
/// not a bar reaches this function only through layout's client rect, which
/// is clamped at zero, so a gutter wider than the box leaves a client size of
/// zero, not a negative one. For example, a 20 x 50 box with
/// `scrollbar-gutter: stable both-edges` and a vertical bar has a client
/// width of zero and, with nothing to scroll, does not overflow.
pub(super) fn overflowing_scroll_size(
    border_box_size: PhysicalSize,
    border: BoxStrut,
    scrollport: div_layout::ViewportScrollport,
    overflow: (div_style::Overflow, div_style::Overflow),
) -> Option<(LayoutUnit, LayoutUnit)> {
    let bar = |present: bool| {
        if present && !scrollport.overlay_scrollbars {
            scrollport.scrollbar_thickness
        } else {
            LayoutUnit::zero()
        }
    };
    // CSS Overflow 3 §4.1: a vertical bar takes width, a horizontal one
    // height, between the inner border edge and the padding box.
    let without_gutters = (
        border_box_size.width - border.left - border.right - bar(scrollport.vertical_scrollbar),
        border_box_size.height - border.top - border.bottom - bar(scrollport.horizontal_scrollbar),
    );
    // CSS Overflow 3 §4.2: `scrollbar-gutter` also reserves space where no
    // bar shows (`stable` without a bar, the far side of `both-edges`), and
    // CSSOM View 1 §6 leaves it out of `clientWidth` and `clientHeight` too.
    // Layout's client rect has every gutter taken off but is clamped at zero.
    // The smaller of the two keeps the negative room the bars alone leave;
    // a gutter can only bring the client size down to zero.
    let client_width = without_gutters.0.min_of(scrollport.client_rect.width());
    let client_height = without_gutters.1.min_of(scrollport.client_rect.height());
    // CSSOM View 1 §3.1: the scrolling area covers the scrollable overflow
    // and the scrollport, and is never negative.
    let scroll_width = scrollport
        .content_rect
        .width()
        .max_of(client_width)
        .clamp_negative_to_zero();
    let scroll_height = scrollport
        .content_rect
        .height()
        .max_of(client_height)
        .clamp_negative_to_zero();
    let overflows = |value: Overflow, scroll: LayoutUnit, client: LayoutUnit| {
        user_scrollable(value) && scroll.round_i32() > client.round_i32()
    };
    (overflows(overflow.0, scroll_width, client_width)
        || overflows(overflow.1, scroll_height, client_height))
    .then_some((scroll_width, scroll_height))
}

/// CSS Overflow 3 §3.1: `scroll` and `auto` give the user a way to scroll;
/// `hidden`, `clip` and `visible` do not.
fn user_scrollable(value: Overflow) -> bool {
    matches!(value, Overflow::Scroll | Overflow::Auto)
}

#[cfg(test)]
mod tests {
    use super::overflowing_scroll_size;
    use div_geometry::{BoxStrut, LayoutUnit, PhysicalOffset, PhysicalRect, PhysicalSize};
    use div_layout::ViewportScrollport;
    use div_style::Overflow;

    fn lu(value: f64) -> LayoutUnit {
        LayoutUnit::from_f64(value)
    }

    fn port(
        client: (f64, f64),
        content: (f64, f64),
        thickness: f64,
        bars: (bool, bool),
    ) -> ViewportScrollport {
        let client = PhysicalRect::new(
            PhysicalOffset::zero(),
            PhysicalSize::new(lu(client.0), lu(client.1)),
        );
        ViewportScrollport {
            layout_box_rect: client,
            client_rect: client,
            content_rect: PhysicalRect::new(
                PhysicalOffset::zero(),
                PhysicalSize::new(lu(content.0), lu(content.1)),
            ),
            horizontal_scrollbar: bars.0,
            vertical_scrollbar: bars.1,
            scrollbar_thickness: lu(thickness),
            overlay_scrollbars: false,
            overflow_x: Overflow::Auto,
            overflow_y: Overflow::Auto,
            negative_x: false,
            negative_y: false,
        }
    }

    fn size(width: f64, height: f64) -> PhysicalSize {
        PhysicalSize::new(lu(width), lu(height))
    }

    const AUTO: (Overflow, Overflow) = (Overflow::Auto, Overflow::Auto);

    #[test]
    fn content_that_fits_does_not_overflow() {
        let fits = port((100.0, 50.0), (100.0, 50.0), 15.0, (false, false));
        assert_eq!(
            overflowing_scroll_size(size(100.0, 50.0), BoxStrut::zero(), fits, AUTO),
            None
        );
        // Less than half a pixel more is the same whole number.
        let close = port((100.0, 50.0), (100.25, 50.0), 15.0, (false, false));
        assert_eq!(
            overflowing_scroll_size(size(100.0, 50.0), BoxStrut::zero(), close, AUTO),
            None
        );
        // Half a pixel more rounds to one more pixel.
        let over = port((100.0, 50.0), (100.5, 50.0), 15.0, (false, false));
        assert_eq!(
            overflowing_scroll_size(size(100.0, 50.0), BoxStrut::zero(), over, AUTO),
            Some((lu(100.5), lu(50.0)))
        );
    }

    #[test]
    fn only_scroll_and_auto_axes_count() {
        let wide = port((100.0, 50.0), (300.0, 50.0), 15.0, (false, false));
        for value in [
            Overflow::Visible,
            Overflow::Hidden,
            Overflow::Clip,
            Overflow::Scroll,
            Overflow::Auto,
        ] {
            let found = overflowing_scroll_size(
                size(100.0, 50.0),
                BoxStrut::zero(),
                wide,
                (value, Overflow::Auto),
            );
            let scrolls = matches!(value, Overflow::Scroll | Overflow::Auto);
            assert_eq!(found.is_some(), scrolls, "{value:?}");
            // The overflowing axis decides; the other axis fits.
            let crossed = overflowing_scroll_size(
                size(100.0, 50.0),
                BoxStrut::zero(),
                wide,
                (Overflow::Auto, value),
            );
            assert!(crossed.is_some(), "{value:?}");
        }
    }

    #[test]
    fn borders_and_present_bars_shrink_the_client_size() {
        // 120 x 70 with 5 px borders is a 110 x 60 padding box; a vertical
        // bar of 15 leaves 95 wide. Content 100 wide overflows only then.
        let border = BoxStrut::all(lu(5.0));
        let without = port((110.0, 60.0), (100.0, 60.0), 15.0, (false, false));
        assert_eq!(
            overflowing_scroll_size(size(120.0, 70.0), border, without, AUTO),
            None
        );
        let with = port((95.0, 60.0), (100.0, 60.0), 15.0, (false, true));
        assert_eq!(
            overflowing_scroll_size(size(120.0, 70.0), border, with, AUTO),
            Some((lu(100.0), lu(60.0)))
        );
    }

    #[test]
    fn gutters_without_bars_shrink_the_client_size() {
        // `scrollbar-gutter: stable` on a 100 x 50 box with only a
        // horizontal bar: layout keeps an empty 15 px gutter on the right,
        // so the client is 85 x 35 and content 90 wide overflows it.
        let stable = port((85.0, 35.0), (90.0, 35.0), 15.0, (true, false));
        assert_eq!(
            overflowing_scroll_size(size(100.0, 50.0), BoxStrut::zero(), stable, AUTO),
            Some((lu(90.0), lu(35.0)))
        );
        // `stable both-edges` with a vertical bar: a gutter on each side
        // leaves 70 wide. Content narrower than that scrolls 70 wide, not
        // the 85 the bar alone would leave; content wider overflows it.
        let both_edges = port((70.0, 50.0), (60.0, 80.0), 15.0, (false, true));
        assert_eq!(
            overflowing_scroll_size(size(100.0, 50.0), BoxStrut::zero(), both_edges, AUTO),
            Some((lu(70.0), lu(80.0)))
        );
        let wide = port((70.0, 50.0), (80.0, 50.0), 15.0, (false, true));
        assert_eq!(
            overflowing_scroll_size(size(100.0, 50.0), BoxStrut::zero(), wide, AUTO),
            Some((lu(80.0), lu(50.0)))
        );
    }

    #[test]
    fn bars_larger_than_the_box_leave_an_empty_scroll_area_that_overflows() {
        let empty = port((0.0, 0.0), (0.0, 0.0), 15.0, (true, true));
        assert_eq!(
            overflowing_scroll_size(size(10.0, 14.0), BoxStrut::zero(), empty, AUTO),
            Some((LayoutUnit::zero(), LayoutUnit::zero()))
        );
        // An exact fit leaves nothing to scroll.
        assert_eq!(
            overflowing_scroll_size(size(15.0, 15.0), BoxStrut::zero(), empty, AUTO),
            None
        );
    }

    #[test]
    fn extreme_operands_do_not_panic() {
        let mut extreme = port((0.0, 0.0), (0.0, 0.0), 0.0, (true, true));
        extreme.scrollbar_thickness = LayoutUnit::max();
        extreme.content_rect.size = PhysicalSize::new(LayoutUnit::min(), LayoutUnit::max());
        let border = BoxStrut::new(
            LayoutUnit::max(),
            LayoutUnit::min(),
            LayoutUnit::max(),
            LayoutUnit::min(),
        );
        let box_size = PhysicalSize::new(LayoutUnit::min(), LayoutUnit::max());
        if let Some((width, height)) = overflowing_scroll_size(box_size, border, extreme, AUTO) {
            assert!(width >= LayoutUnit::zero() && height >= LayoutUnit::zero());
        }
    }

    fn overflow_value(name: &str) -> Overflow {
        match name {
            "visible" => Overflow::Visible,
            "hidden" => Overflow::Hidden,
            "scroll" => Overflow::Scroll,
            "auto" => Overflow::Auto,
            "clip" => Overflow::Clip,
            other => panic!("unknown overflow value {other}"),
        }
    }

    /// Pulls the numbers out of a JSON array of numbers such as `[85, 35]`.
    fn numbers(text: &str) -> Vec<f64> {
        text.trim_matches(|c| c == '[' || c == ']')
            .split(',')
            .map(|part| part.trim().parse().unwrap())
            .collect()
    }

    /// The JSON array that follows `"key":` in `object`, brackets included.
    fn array<'a>(object: &'a str, key: &str) -> &'a str {
        let marker = format!("\"{key}\":");
        let start = object.find(&marker).unwrap() + marker.len();
        let rest = &object[start..];
        rest[..rest.find(']').unwrap() + 1].trim()
    }

    /// Chrome 147's `clientWidth`, `clientHeight`, `scrollWidth` and
    /// `scrollHeight` of a 100 x 50 box with each `overflow` pair
    /// (`tests/fidelity/fixtures/table-overflow-v1/chromium-linux.json`).
    /// For the block boxes and table cells, the boxes that become scroll
    /// containers, the bars Chrome gave each box are the client size it
    /// lost, and its content is its scroll size. Every box's content
    /// overflows, so the box overflows exactly when a computed axis lets the
    /// user scroll, and the scroll size it reports is Chrome's.
    #[test]
    fn scroll_containers_match_chrome_client_and_scroll_sizes() {
        let path = format!(
            "{}/../../tests/fidelity/fixtures/table-overflow-v1/chromium-linux.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let mut checked = 0;
        for object in text.split("\"display\":").skip(1) {
            let display = object.trim_start().split('"').nth(1).unwrap();
            if display != "block" && display != "table-cell" {
                continue;
            }
            let computed: Vec<Overflow> = array(object, "computed")
                .trim_matches(|c| c == '[' || c == ']')
                .split(',')
                .map(|name| overflow_value(name.trim().trim_matches('"')))
                .collect();
            let rect = numbers(array(object, "rect"));
            let client = numbers(array(object, "client"));
            let scroll = numbers(array(object, "scroll"));
            let (width, height) = (rect[2], rect[3]);
            let vertical = client[0] < width;
            let horizontal = client[1] < height;
            let thickness = if vertical {
                width - client[0]
            } else {
                height - client[1]
            };
            let scrollport = port(
                (client[0], client[1]),
                (scroll[0], scroll[1]),
                thickness,
                (horizontal, vertical),
            );
            let found = overflowing_scroll_size(
                size(width, height),
                BoxStrut::zero(),
                scrollport,
                (computed[0], computed[1]),
            );
            let scrolls = computed
                .iter()
                .any(|value| matches!(value, Overflow::Scroll | Overflow::Auto));
            let label = format!("{display} {computed:?}");
            assert!(scroll[0] > client[0] && scroll[1] > client[1], "{label}");
            if scrolls {
                assert_eq!(found, Some((lu(scroll[0]), lu(scroll[1]))), "{label}");
            } else {
                assert_eq!(found, None, "{label}");
            }
            checked += 1;
        }
        assert_eq!(checked, 24);
    }
}
