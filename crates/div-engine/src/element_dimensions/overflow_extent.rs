//! Scroll extents and whole-number dimensions of an element.
//!
//! The four functions here sit behind `clientWidth`, `clientHeight`,
//! `scrollWidth` and `scrollHeight` (CSSOM View 1, §6 "Element Scrolling
//! Members" and §2 "scrolling area") and behind accessibility scrolling:
//!
//! - [`stitched_overflow`] puts the scrollable overflow of a box that was split
//!   across fragmentainers back together, as one rectangle in the frame of the
//!   unsplit box: the origin of the first box's border box, extended by the
//!   stitched size (CSS Fragmentation 3, §2 and §5.3: a split box is still one
//!   box; CSS Overflow 3, §2.2 "scrollable overflow").
//! - [`non_container_scroll_size`] gives the scrolling area of a box that is not
//!   a scroll container (CSSOM View 1, §2).
//! - [`authored_scroll_area`] picks the scroll area that accessibility scrolls
//!   (CSS Overflow 3, §2.3 "scroll container"; CSS Fragmentation 3, §4.1: a
//!   scrollable element is monolithic).
//! - [`integer_dimension`] turns a length in CSS px into the integer that the
//!   CSSOM attributes report (recorded Chrome 147 values).

use div_geometry::{BoxStrut, LayoutUnit, PhysicalOffset, PhysicalRect, PhysicalSize};
use div_layout::{Fragment, ScrollArea};
use div_style::{ComputedStyle, Direction, Overflow, WritingMode};

/// Where the physical x axis is the block axis and blocks progress right to
/// left (`vertical-rl`, `sideways-rl`; CSS Writing Modes 4, §3.2 and §6.4).
fn blocks_progress_leftward(mode: WritingMode) -> bool {
    matches!(mode, WritingMode::VerticalRl | WritingMode::SidewaysRl)
}

/// Whether the physical x axis of a box runs against its overflow direction:
/// a right-to-left inline base direction in a horizontal writing mode, or
/// blocks that progress right to left in a vertical one (CSS Writing Modes 4,
/// §2.1 `direction`, §3.2 `writing-mode` and §6.4 "Abstract-to-Physical
/// Mappings").
fn x_axis_reversed(style: &ComputedStyle) -> bool {
    match style.writing_mode {
        WritingMode::HorizontalTb => style.direction == Direction::Rtl,
        mode => blocks_progress_leftward(mode),
    }
}

/// The smallest rectangle holding both `a` and `b`. Empty rectangles still
/// count with their position: a zero-sized padding box is the origin of the
/// scrolling area (CSSOM View 1, §2).
fn unite(a: PhysicalRect, b: PhysicalRect) -> PhysicalRect {
    let left = a.x().min_of(b.x());
    let top = a.y().min_of(b.y());
    let right = a.right().max_of(b.right());
    let bottom = a.bottom().max_of(b.bottom());
    PhysicalRect::from_xywh(left, top, right - left, bottom - top)
}

/// `rect` moved by `dx` and `dy`.
fn moved(rect: PhysicalRect, dx: LayoutUnit, dy: LayoutUnit) -> PhysicalRect {
    PhysicalRect::new(PhysicalOffset::new(rect.x() + dx, rect.y() + dy), rect.size)
}

/// The scrollable overflow of an element whose box may be split across
/// fragmentainers, as one rectangle in the frame of the unsplit box, as if the
/// box were not fragmented.
///
/// That frame starts at the origin of the first box's border box and extends
/// from there by the stitched size, rightwards and downwards; `fallback`, the
/// element's padding box, is given in it. CSS Fragmentation 3 (§2, §5.3) keeps
/// a split box one box whose pieces follow each other in the block axis; CSS
/// Overflow 3 (§2.2) gives each piece its scrollable overflow. `parts` are the
/// element's own boxes in fragment order, each with the block offset at which
/// it starts in the unsplit box. Each part's [`ScrollArea::content_rect`] is
/// placed in the frame along the block axis and united with `fallback`. Parts
/// without a scroll area add nothing.
///
/// The block axis is the physical y axis in `horizontal-tb` and the x axis
/// otherwise (CSS Writing Modes 4, §3.2 and §6.4).
///
/// - Where blocks progress downwards or to the right (`horizontal-tb`,
///   `vertical-lr`, `sideways-lr`), the block-start edge of the unsplit box is
///   the first box's own; the first part stays where it is, and a part that
///   starts `offset` after the first one moves `offset` along the block axis.
/// - Where blocks progress right to left (`vertical-rl`, `sideways-rl`), the
///   block-start edge of the unsplit box is the right edge of the frame, the
///   stitched width to the right of the left edge of the first box's border
///   box. Parts are placed from there: the right edge of the first box's
///   border box moves onto it, so the first part moves right by the stitched
///   width less the first box's own width, and a part that starts `offset`
///   after the first one has its right edge `offset` to the left of that.
///   Overflow of the first part beyond its own block-end (left) edge therefore
///   counts only where it passes the left edge of the unsplit box.
///
/// When every part is just its border box, the right-to-left placement
/// measures each offset against the sum of the parts' physical widths; a part
/// whose layout extent also carries visible overflow of its content keeps that
/// overflow beside its own box. Recorded in
/// `tests/fidelity/fixtures/scroll-extent-v1`
/// (`vertical-rl-split-*`: a box split across three columns reports the
/// overflow of content that continues past it in the block-end direction).
pub(super) fn stitched_overflow(
    parts: &[(&Fragment, LayoutUnit)],
    mode: WritingMode,
    fallback: PhysicalRect,
) -> PhysicalRect {
    let Some(&(first, first_offset)) = parts.first() else {
        return fallback;
    };
    let zero = LayoutUnit::zero();
    // Right-to-left blocks: local x of part `i` maps to
    // `x + end - offset_i - width_i`. `end` puts the right edge of the first
    // box's border box (its block-start edge) on the stitched box's right edge,
    // which lies the stitched width to the right of the left edge of the first
    // box's border box. For parts that are just their border boxes and a first
    // part at offset zero, `end` is the sum of their widths.
    let leftward_end = if blocks_progress_leftward(mode) {
        let owned = first.border_box_rect();
        let stitched = super::stitched_size(parts, mode).width;
        owned.x() + stitched - owned.right() + first_offset + first.size.width
    } else {
        zero
    };
    let mut overflow = fallback;
    for &(fragment, offset) in parts {
        let Some(area) = fragment.scroll_area else {
            continue;
        };
        let (dx, dy) = match mode {
            WritingMode::HorizontalTb => (zero, offset - first_offset),
            WritingMode::VerticalLr | WritingMode::SidewaysLr => (offset - first_offset, zero),
            WritingMode::VerticalRl | WritingMode::SidewaysRl => {
                (leftward_end - offset - fragment.size.width, zero)
            }
        };
        overflow = unite(overflow, moved(area.content_rect, dx, dy));
    }
    overflow
}

/// The scroll size of a box that is not a scroll container: the size of its
/// scrolling area (CSSOM View 1, §2 "scrolling area" and §6 `scrollWidth`,
/// `scrollHeight`).
///
/// `content` is the box's stitched scrollable overflow ([`stitched_overflow`]),
/// `client` its client size, `origin` its first box's border-box offset,
/// `border` its used borders and `gutters` the scrollbar gutters layout
/// reserved inside them (zero when none). The padding box, less those gutters,
/// starts at `origin` plus the left and top borders and gutters and has the
/// client size (CSSOM View 1, §6 `clientWidth`; CSS Overflow 3, §4.2
/// `scrollbar-gutter`): a reserved gutter, even on the start side, is never
/// overflow. That is how a replaced box with a stable gutter, which clips
/// without becoming a scroll container (CSS Overflow 3, §3.1), reports its
/// client size (`tests/fidelity/fixtures/c-example-geometry-v1`,
/// `gutters_image`).
///
/// The scrolling area is that box extended by the part of `content` beyond
/// its edges: towards the physical left where the x axis is reversed
/// (right-to-left text in a horizontal writing mode, right-to-left blocks in
/// a vertical one) and towards the right otherwise, and towards the physical
/// bottom. Overflow on the other sides is ignored. CSSOM View 1 (§2) names
/// the block-end and inline-end directions; the Chrome 147 recordings extend
/// the height downwards even where the inline direction runs upwards
/// (`scroll-extent-v1`, `both-sides`, `vertical-lr-rtl-visible`). This
/// function only measures the overflow it is given; it cannot add overflow
/// that `content` leaves out.
///
/// The computed `overflow` value does not change the area: a box that is not
/// a scroll container has no scroll position, whatever its computed value
/// (for example a body whose `overflow` moves to the viewport).
pub(super) fn non_container_scroll_size(
    style: &ComputedStyle,
    _computed_block_overflow: Overflow,
    content: PhysicalRect,
    client: PhysicalSize,
    origin: PhysicalOffset,
    border: BoxStrut,
    gutters: BoxStrut,
) -> PhysicalSize {
    let left = origin.left + border.left + gutters.left;
    let top = origin.top + border.top + gutters.top;
    let right = left + client.width;
    let bottom = top + client.height;
    let horizontal_overflow = if x_axis_reversed(style) {
        left - content.x()
    } else {
        content.right() - right
    };
    let vertical_overflow = content.bottom() - bottom;
    PhysicalSize::new(
        client.width + horizontal_overflow.clamp_negative_to_zero(),
        client.height + vertical_overflow.clamp_negative_to_zero(),
    )
}

/// The scroll area that accessibility scrolls for an element whose own boxes
/// are `boxes`, in fragment order.
///
/// Only a scroll container scrolls (CSS Overflow 3, §2.3), and only the box
/// that owns the element's scroll box: a box that hands its scrolling to an
/// anonymous box (a fieldset to its content) has none of its own. A scroll
/// container is monolithic and never split (CSS Fragmentation 3, §4.1), so
/// only the first box can hold it; a visible box split across fragments has
/// no scroll area, whatever its later pieces carry.
pub(super) fn authored_scroll_area(boxes: &[&Fragment]) -> Option<ScrollArea> {
    let first = boxes.first()?;
    if !first.owns_scroll_box() {
        return None;
    }
    first.scroll_area.filter(|area| area.is_scroll_container())
}

/// The integer a CSSOM dimension attribute reports for `css_px`, a length in
/// CSS px at `LayoutUnit` precision: the nearest integer, halves rounded up.
///
/// CSSOM View 1 (§6) types the attributes as `long` and does not say how to
/// round. The Chrome 147 recordings round to nearest with halves up and do not
/// depend on the box's position: 100.296875 px reports 100 and 100.5 px
/// reports 101 at left offsets 10.296875 and 10.5 alike
/// (`tests/fidelity/fixtures/scroll-extent-v1`, `fractional`), 200.5 px reports
/// 201 (`tests/fidelity/fixtures/scroll-metrics-v1`, `integer_api`), and
/// 69.33 px reports 69 (`c-example-geometry-v1`, `gutters_image` at 1.5).
pub(super) fn integer_dimension(css_px: LayoutUnit) -> i32 {
    css_px.round_i32()
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_dom::{Document, ElementTag, NodeId};
    use div_layout::FragmentBoxOwnership;
    use div_style::ScrollbarGutter;
    use serde_json::Value;

    fn lu(value: f64) -> LayoutUnit {
        LayoutUnit::from_f64(value)
    }

    fn rect(x: f64, y: f64, width: f64, height: f64) -> PhysicalRect {
        PhysicalRect::from_xywh(lu(x), lu(y), lu(width), lu(height))
    }

    fn size(width: f64, height: f64) -> PhysicalSize {
        PhysicalSize::new(lu(width), lu(height))
    }

    /// A recorded Chrome 147 oracle, read at run time.
    fn oracle(relative: &str) -> Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fidelity/fixtures")
            .join(relative);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("{relative}: {error}"))
    }

    fn int(value: &Value) -> i32 {
        i32::try_from(value.as_i64().expect("integer")).expect("in range")
    }

    fn element() -> NodeId {
        Document::new().create_node(ElementTag::Div)
    }

    fn style(mode: WritingMode, direction: Direction, gutter: ScrollbarGutter) -> ComputedStyle {
        ComputedStyle::initial().derive(|style| {
            style.writing_mode = mode;
            style.direction = direction;
            style.scrollbar_gutter = gutter;
        })
    }

    fn area(client: PhysicalRect, content: PhysicalRect, overflow: Overflow) -> ScrollArea {
        ScrollArea {
            client_rect: client,
            content_rect: content,
            contents_snap_origin: PhysicalOffset::zero(),
            overflow_x: overflow,
            overflow_y: overflow,
            negative_x: false,
            negative_y: false,
            table_gutters: PhysicalSize::zero(),
            integer_offsets: true,
        }
    }

    /// One piece of a split box: its layout extent, its own border box within
    /// that extent, and the scrollable overflow of what it holds.
    fn piece(
        node: NodeId,
        extent: PhysicalSize,
        owned: PhysicalRect,
        content: PhysicalRect,
        first: bool,
        last: bool,
    ) -> Fragment {
        let mut fragment = Fragment::new_box(node, extent);
        fragment.principal_box_rect = Some(owned);
        fragment.scroll_area = Some(area(owned, content, Overflow::Visible));
        fragment.is_first_for_node = first;
        fragment.is_last_for_node = last;
        fragment
    }

    fn whole(node: NodeId, extent: PhysicalSize, overflow: Overflow) -> Fragment {
        let own = PhysicalRect::new(PhysicalOffset::zero(), extent);
        let mut fragment = Fragment::new_box(node, extent);
        fragment.scroll_area = Some(area(own, own, overflow));
        fragment
    }

    /// Pieces in 120 px columns, starting 0, 120 and 240 px into the box.
    fn columns_of(pieces: &[Fragment]) -> Vec<(&Fragment, LayoutUnit)> {
        pieces.iter().zip([lu(0.0), lu(120.0), lu(240.0)]).collect()
    }

    fn scroll_extent_case<'a>(
        oracle: &'a Value,
        scale: &str,
        group: &str,
        name: &str,
    ) -> &'a Value {
        oracle["scales"][scale][group]
            .as_array()
            .expect("cases")
            .iter()
            .find(|case| case["case"] == name)
            .unwrap_or_else(|| panic!("case {name} at {scale}"))
    }

    /// Chrome reports the nearest integer of every fractional size, halves up,
    /// wherever the box sits (`scroll-extent-v1`, `fractional`, at 1x where
    /// the recorded bounding sizes are exact `LayoutUnit` values).
    #[test]
    fn integer_dimension_rounds_recorded_fractional_sizes() {
        let oracle = oracle("scroll-extent-v1/chromium-linux.json");
        let mut checked = 0;
        for case in oracle["scales"]["1"]["fractional"].as_array().unwrap() {
            for (id, record) in case["elements"].as_object().unwrap() {
                let client = record["client"].as_array().unwrap();
                let scroll = record["scroll"].as_array().unwrap();
                // Only boxes without a border, scrollbar or overflow: their
                // client and scroll sizes are their border-box sizes.
                if int(&client[0]) != 0 || int(&client[1]) != 0 || scroll[..] != client[2..] {
                    continue;
                }
                for axis in 0..2 {
                    let measured = record["bounding"][2 + axis].as_f64().unwrap();
                    let css_px = lu(measured);
                    assert_eq!(css_px.to_f64(), measured, "{id} in {}", case["case"]);
                    assert_eq!(
                        integer_dimension(css_px),
                        int(&client[2 + axis]),
                        "{id} axis {axis} in {}",
                        case["case"]
                    );
                    checked += 1;
                }
            }
        }
        assert_eq!(checked, 36);
    }

    /// `integer_api` in `scroll-metrics-v1`: a 100.5 by 80.5 px box with
    /// 200.5 by 160.5 px content and `overflow: hidden`, and a 40.5 by 20.5 px
    /// inline block (sizes from `capture_scroll_metrics_oracle.py`), at every
    /// recorded device scale.
    #[test]
    fn integer_dimension_rounds_halves_up_at_every_scale() {
        let oracle = oracle("scroll-metrics-v1/chromium-windows.json");
        let scales = oracle["scales"].as_object().unwrap();
        assert!(scales.len() >= 3);
        for (scale, record) in scales {
            let api = &record["integer_api"];
            for (step, key, authored) in [
                ("hidden", "client", [100.5, 80.5]),
                ("hidden", "scroll", [200.5, 160.5]),
                ("inline_block", "client", [40.5, 20.5]),
                ("inline_block", "scroll", [40.5, 20.5]),
            ] {
                for axis in 0..2 {
                    assert_eq!(
                        integer_dimension(lu(authored[axis])),
                        int(&api[step][key][axis]),
                        "{step} {key} {axis} at {scale}"
                    );
                }
            }
        }
        assert_eq!(integer_dimension(lu(-0.75)), -1);
        assert_eq!(
            integer_dimension(LayoutUnit::max()),
            LayoutUnit::max().round_i32()
        );
        assert_eq!(
            integer_dimension(LayoutUnit::min()),
            LayoutUnit::min().round_i32()
        );
    }

    /// `both-sides` in `scroll-extent-v1`: a 100 by 80 px box that is not a
    /// scroll container, whose children overflow on both sides of both axes.
    /// The scroll size grows to the right, or to the left where the x axis is
    /// reversed, and always downwards.
    ///
    /// This feeds the recorded rectangles (the children's offset boxes) as
    /// `content`, not the overflow layout computes.
    #[test]
    fn non_container_scroll_size_follows_recorded_overflow_directions() {
        let oracle = oracle("scroll-extent-v1/chromium-linux.json");
        let modes = [
            ("ltr", WritingMode::HorizontalTb, Direction::Ltr),
            ("rtl", WritingMode::HorizontalTb, Direction::Rtl),
            ("vertical-rl", WritingMode::VerticalRl, Direction::Ltr),
            ("vertical-lr", WritingMode::VerticalLr, Direction::Ltr),
            ("vertical-rl-rtl", WritingMode::VerticalRl, Direction::Rtl),
            ("vertical-lr-rtl", WritingMode::VerticalLr, Direction::Rtl),
        ];
        for scale in ["1", "1.25"] {
            for (name, mode, direction) in modes {
                let case =
                    scroll_extent_case(&oracle, scale, "both-sides", &format!("{name}-visible"));
                let elements = case["elements"].as_object().unwrap();
                let target = &elements["b"];
                let client = size(
                    target["client"][2].as_f64().unwrap(),
                    target["client"][3].as_f64().unwrap(),
                );
                // The children's border boxes, relative to the target's
                // padding box (the target is their offset parent).
                let mut content = PhysicalRect::new(PhysicalOffset::zero(), client);
                for (id, child) in elements {
                    if id != "b" {
                        let at = |index: usize| child["offset"][index].as_f64().unwrap();
                        content = unite(content, rect(at(0), at(1), at(2), at(3)));
                    }
                }
                let scroll = non_container_scroll_size(
                    &style(mode, direction, ScrollbarGutter::Auto),
                    Overflow::Visible,
                    content,
                    client,
                    PhysicalOffset::zero(),
                    BoxStrut::zero(),
                    BoxStrut::zero(),
                );
                assert_eq!(
                    [
                        integer_dimension(scroll.width),
                        integer_dimension(scroll.height)
                    ],
                    [int(&target["scroll"][0]), int(&target["scroll"][1])],
                    "{name} at {scale}"
                );
            }
        }
    }

    /// Overflow is measured from the padding edge, after the borders and any
    /// reserved gutters.
    #[test]
    fn non_container_scroll_size_starts_at_the_padding_edge() {
        let ltr = style(
            WritingMode::HorizontalTb,
            Direction::Ltr,
            ScrollbarGutter::Auto,
        );
        let rtl = style(
            WritingMode::HorizontalTb,
            Direction::Rtl,
            ScrollbarGutter::Auto,
        );
        let origin = PhysicalOffset::new(lu(4.0), lu(6.0));
        let border = BoxStrut::new(lu(1.0), lu(2.0), lu(3.0), lu(5.0));
        let none = BoxStrut::zero();
        let client = size(50.0, 40.0);
        // Padding box: x 9..59, y 7..47.
        let content = rect(-11.0, 0.0, 90.0, 60.0);
        let measure = |style: &ComputedStyle| {
            non_container_scroll_size(
                style,
                Overflow::Visible,
                content,
                client,
                origin,
                border,
                none,
            )
        };
        assert_eq!(measure(&ltr), size(70.0, 53.0));
        assert_eq!(measure(&rtl), size(70.0, 53.0));
        let inside = rect(9.0, 7.0, 50.0, 40.0);
        assert_eq!(
            non_container_scroll_size(&rtl, Overflow::Clip, inside, client, origin, border, none),
            client
        );
        for mode in [WritingMode::SidewaysRl, WritingMode::VerticalRl] {
            let reversed = style(mode, Direction::Ltr, ScrollbarGutter::Auto);
            let leftward = rect(-1.0, 7.0, 60.0, 40.0);
            assert_eq!(
                non_container_scroll_size(
                    &reversed,
                    Overflow::Visible,
                    leftward,
                    client,
                    origin,
                    border,
                    none
                ),
                size(60.0, 40.0)
            );
        }
        let forward = style(
            WritingMode::SidewaysLr,
            Direction::Rtl,
            ScrollbarGutter::Auto,
        );
        let rightward = rect(9.0, 7.0, 60.0, 40.0);
        assert_eq!(
            non_container_scroll_size(
                &forward,
                Overflow::Visible,
                rightward,
                client,
                origin,
                border,
                none
            ),
            size(60.0, 40.0)
        );
        // Gutters of 3 px left and 4 px top: the client box is x 12..62 and
        // y 11..51, so content reaching x 64 and y 53 overflows by 2 each.
        let gutters = BoxStrut::new(lu(4.0), lu(0.0), lu(0.0), lu(3.0));
        let reaching = rect(12.0, 11.0, 52.0, 42.0);
        assert_eq!(
            non_container_scroll_size(
                &ltr,
                Overflow::Hidden,
                reaching,
                client,
                origin,
                border,
                gutters
            ),
            size(52.0, 42.0)
        );
    }

    /// The image of `gutters_image` in `c-example-geometry-v1`: 100 by 80 px,
    /// `overflow: hidden`, with a stable gutter that layout reserves although
    /// the box is not a scroll container. At each recorded scale `s` the 15 px
    /// gutter is modelled as a whole number of device pixels, round(15 s) / s
    /// CSS px in layout units, which gives the recorded client sizes (69 and 49
    /// at 1.5x). Measured from inside the gutters, the scroll size is the
    /// client size in every step, wherever the gutter lies.
    #[test]
    fn reserved_gutters_are_not_overflow_of_a_replaced_box() {
        let oracle = oracle("c-example-geometry-v1/chromium-windows.json");
        let horizontal = WritingMode::HorizontalTb;
        let vertical = WritingMode::VerticalRl;
        for (scale, factor) in [
            ("1", 1.0),
            ("1.25", 1.25),
            ("1.5", 1.5),
            ("1.75", 1.75),
            ("2", 2.0),
            ("3", 3.0),
        ] {
            let g = lu((15.0_f64 * factor).round() / factor);
            let z = LayoutUnit::zero();
            let cases = [
                (
                    1,
                    horizontal,
                    Direction::Ltr,
                    ScrollbarGutter::Stable,
                    BoxStrut::new(z, g, z, z),
                ),
                (
                    2,
                    horizontal,
                    Direction::Rtl,
                    ScrollbarGutter::Stable,
                    BoxStrut::new(z, z, z, g),
                ),
                (
                    3,
                    horizontal,
                    Direction::Rtl,
                    ScrollbarGutter::StableBothEdges,
                    BoxStrut::new(z, g, z, g),
                ),
                (
                    4,
                    vertical,
                    Direction::Ltr,
                    ScrollbarGutter::Stable,
                    BoxStrut::new(z, z, g, z),
                ),
                (
                    5,
                    vertical,
                    Direction::Ltr,
                    ScrollbarGutter::StableBothEdges,
                    BoxStrut::new(g, z, g, z),
                ),
                (
                    6,
                    vertical,
                    Direction::Ltr,
                    ScrollbarGutter::StableBothEdges,
                    BoxStrut::zero(),
                ),
            ];
            for (step, mode, direction, gutter, gutters) in cases {
                let record = &oracle["cases"]["gutters_image"][scale][step][0];
                let client = PhysicalSize::new(
                    lu(100.0) - gutters.inline_sum(),
                    lu(80.0) - gutters.block_sum(),
                );
                // A replaced box has nothing inside: its overflow is the
                // client box, inside the gutters.
                let content =
                    PhysicalRect::new(PhysicalOffset::new(gutters.left, gutters.top), client);
                assert_eq!(
                    [
                        integer_dimension(client.width),
                        integer_dimension(client.height)
                    ],
                    [int(&record[4]), int(&record[5])],
                    "client size of step {step} at {scale}"
                );
                let scroll = non_container_scroll_size(
                    &style(mode, direction, gutter),
                    Overflow::Hidden,
                    content,
                    client,
                    PhysicalOffset::zero(),
                    BoxStrut::zero(),
                    gutters,
                );
                assert_eq!(
                    [
                        integer_dimension(scroll.width),
                        integer_dimension(scroll.height)
                    ],
                    [int(&record[6]), int(&record[7])],
                    "step {step} at {scale}"
                );
            }
        }
    }

    /// A replaced box with `scrollbar-gutter: stable both-edges` and
    /// `overflow: auto` or `scroll` keeps both gutters without scrolling: its
    /// scroll size is its client size, 70 px wide, or 50 px tall in a vertical
    /// writing mode, never the client size plus the leading gutter.
    #[test]
    fn leading_gutters_do_not_count_whatever_the_overflow_value() {
        let g = lu(15.0);
        let z = LayoutUnit::zero();
        for overflow in [Overflow::Auto, Overflow::Scroll, Overflow::Hidden] {
            let sides = BoxStrut::new(z, g, z, g);
            let client = size(70.0, 80.0);
            let content = rect(15.0, 0.0, 70.0, 80.0);
            for direction in [Direction::Ltr, Direction::Rtl] {
                let both = style(
                    WritingMode::HorizontalTb,
                    direction,
                    ScrollbarGutter::StableBothEdges,
                );
                assert_eq!(
                    non_container_scroll_size(
                        &both,
                        overflow,
                        content,
                        client,
                        PhysicalOffset::zero(),
                        BoxStrut::zero(),
                        sides
                    ),
                    client,
                    "{overflow:?} {direction:?}"
                );
            }
            let ends = BoxStrut::new(g, z, g, z);
            let client = size(100.0, 50.0);
            let content = rect(0.0, 15.0, 100.0, 50.0);
            for mode in [WritingMode::VerticalRl, WritingMode::VerticalLr] {
                let both = style(mode, Direction::Ltr, ScrollbarGutter::StableBothEdges);
                assert_eq!(
                    non_container_scroll_size(
                        &both,
                        overflow,
                        content,
                        client,
                        PhysicalOffset::zero(),
                        BoxStrut::zero(),
                        ends
                    ),
                    client,
                    "{overflow:?} {mode:?}"
                );
            }
        }
    }

    /// A box with computed `overflow: hidden` that is not a scroll container
    /// and has no reserved gutter, such as a body whose overflow moves to the
    /// viewport, follows the general rule: overflow upwards is ignored, as in
    /// `scroll-extent-v1` `both-sides` `vertical-lr-rtl-visible`.
    #[test]
    fn hidden_overflow_without_a_gutter_follows_the_general_rule() {
        let body = style(
            WritingMode::VerticalLr,
            Direction::Rtl,
            ScrollbarGutter::Stable,
        );
        let client = size(100.0, 80.0);
        // An absolutely positioned child at `top: -30px`, 10 px tall.
        let content = rect(0.0, -30.0, 100.0, 110.0);
        for overflow in [Overflow::Hidden, Overflow::Scroll, Overflow::Visible] {
            assert_eq!(
                non_container_scroll_size(
                    &body,
                    overflow,
                    content,
                    client,
                    PhysicalOffset::zero(),
                    BoxStrut::zero(),
                    BoxStrut::zero()
                ),
                client,
                "{overflow:?}"
            );
        }
    }

    /// A box split across three 120 px columns, 150 px in the block axis,
    /// holding a 300 px child that continues past its end. Each piece's
    /// layout extent carries the child; its own border box is the part of the
    /// 150 px box in that column. Chrome reports a 150 px client size and a
    /// 300 px scroll size in every writing mode (`fragmented-box-size-v1`
    /// case 5; `scroll-extent-v1`, `vertical-*-split-overflowing`).
    #[test]
    fn stitched_overflow_joins_split_pieces_along_the_block_axis() {
        let node = element();
        let columns = oracle("scroll-extent-v1/chromium-linux.json");
        let horizontal = [
            piece(
                node,
                size(100.0, 120.0),
                rect(0.0, 0.0, 100.0, 120.0),
                rect(0.0, 0.0, 100.0, 120.0),
                true,
                false,
            ),
            piece(
                node,
                size(100.0, 120.0),
                rect(0.0, 0.0, 100.0, 30.0),
                rect(0.0, 0.0, 100.0, 120.0),
                false,
                false,
            ),
            piece(
                node,
                size(100.0, 60.0),
                rect(0.0, 0.0, 100.0, 0.0),
                rect(0.0, 0.0, 100.0, 60.0),
                false,
                true,
            ),
        ];
        let rightward = [
            piece(
                node,
                size(120.0, 100.0),
                rect(0.0, 0.0, 120.0, 100.0),
                rect(0.0, 0.0, 120.0, 100.0),
                true,
                false,
            ),
            piece(
                node,
                size(120.0, 100.0),
                rect(0.0, 0.0, 30.0, 100.0),
                rect(0.0, 0.0, 120.0, 100.0),
                false,
                false,
            ),
            piece(
                node,
                size(60.0, 100.0),
                rect(0.0, 0.0, 0.0, 100.0),
                rect(0.0, 0.0, 60.0, 100.0),
                false,
                true,
            ),
        ];
        let leftward = [
            piece(
                node,
                size(120.0, 100.0),
                rect(0.0, 0.0, 120.0, 100.0),
                rect(0.0, 0.0, 120.0, 100.0),
                true,
                false,
            ),
            piece(
                node,
                size(120.0, 100.0),
                rect(90.0, 0.0, 30.0, 100.0),
                rect(0.0, 0.0, 120.0, 100.0),
                false,
                false,
            ),
            piece(
                node,
                size(60.0, 100.0),
                rect(60.0, 0.0, 0.0, 100.0),
                rect(0.0, 0.0, 60.0, 100.0),
                false,
                true,
            ),
        ];

        let tall = rect(0.0, 0.0, 100.0, 150.0);
        let overflow = stitched_overflow(&columns_of(&horizontal), WritingMode::HorizontalTb, tall);
        assert_eq!(overflow, rect(0.0, 0.0, 100.0, 300.0));
        let ltr = style(
            WritingMode::HorizontalTb,
            Direction::Ltr,
            ScrollbarGutter::Auto,
        );
        let scroll = non_container_scroll_size(
            &ltr,
            Overflow::Visible,
            overflow,
            tall.size,
            PhysicalOffset::zero(),
            BoxStrut::zero(),
            BoxStrut::zero(),
        );
        assert_eq!(scroll, size(100.0, 300.0));

        let wide = rect(0.0, 0.0, 150.0, 100.0);
        for (mode, pieces, expected) in [
            (
                WritingMode::VerticalLr,
                &rightward,
                rect(0.0, 0.0, 300.0, 100.0),
            ),
            (
                WritingMode::SidewaysLr,
                &rightward,
                rect(0.0, 0.0, 300.0, 100.0),
            ),
            (
                WritingMode::VerticalRl,
                &leftward,
                rect(-150.0, 0.0, 300.0, 100.0),
            ),
            (
                WritingMode::SidewaysRl,
                &leftward,
                rect(-150.0, 0.0, 300.0, 100.0),
            ),
        ] {
            let overflow = stitched_overflow(&columns_of(pieces), mode, wide);
            assert_eq!(overflow, expected, "{mode:?}");
            let scroll = non_container_scroll_size(
                &style(mode, Direction::Ltr, ScrollbarGutter::Auto),
                Overflow::Visible,
                overflow,
                wide.size,
                PhysicalOffset::zero(),
                BoxStrut::zero(),
                BoxStrut::zero(),
            );
            let recorded = match mode {
                WritingMode::VerticalLr | WritingMode::SidewaysLr => {
                    "vertical-lr-split-overflowing"
                }
                _ => "vertical-rl-split-overflowing",
            };
            let target =
                &scroll_extent_case(&columns, "1", "vertical-columns", recorded)["elements"]["t"];
            assert_eq!(
                [
                    integer_dimension(wide.width()),
                    integer_dimension(wide.height())
                ],
                [int(&target["client"][2]), int(&target["client"][3])],
                "{mode:?}"
            );
            assert_eq!(
                [
                    integer_dimension(scroll.width),
                    integer_dimension(scroll.height)
                ],
                [int(&target["scroll"][0]), int(&target["scroll"][1])],
                "{mode:?}"
            );
        }
    }

    /// Right-to-left blocks: the last piece of a 250 px box split into 120,
    /// 120 and 10 px columns (`scroll-extent-v1`, `vertical-rl-split-fixed`)
    /// is the leftmost part of the unsplit box, so its overflow past the block
    /// end lands left of the padding box and grows the scroll width.
    #[test]
    fn stitched_overflow_places_later_right_to_left_pieces_leftwards() {
        let node = element();
        let pieces = [
            piece(
                node,
                size(120.0, 100.0),
                rect(0.0, 0.0, 120.0, 100.0),
                rect(0.0, 0.0, 120.0, 100.0),
                true,
                false,
            ),
            piece(
                node,
                size(120.0, 100.0),
                rect(0.0, 0.0, 120.0, 100.0),
                rect(0.0, 0.0, 120.0, 100.0),
                false,
                false,
            ),
            piece(
                node,
                size(10.0, 100.0),
                rect(0.0, 0.0, 10.0, 100.0),
                rect(-20.0, 0.0, 30.0, 100.0),
                false,
                true,
            ),
        ];
        let parts: Vec<_> = pieces.iter().zip([lu(0.0), lu(120.0), lu(240.0)]).collect();
        let padding_box = rect(0.0, 0.0, 250.0, 100.0);
        let overflow = stitched_overflow(&parts, WritingMode::VerticalRl, padding_box);
        assert_eq!(overflow, rect(-20.0, 0.0, 270.0, 100.0));
        let scroll = non_container_scroll_size(
            &style(
                WritingMode::VerticalRl,
                Direction::Ltr,
                ScrollbarGutter::Auto,
            ),
            Overflow::Visible,
            overflow,
            padding_box.size,
            PhysicalOffset::zero(),
            BoxStrut::zero(),
            BoxStrut::zero(),
        );
        assert_eq!(scroll, size(270.0, 100.0));
        // The same pieces, read left to right, keep the overflow inside.
        let overflow = stitched_overflow(&parts, WritingMode::VerticalLr, padding_box);
        assert_eq!(overflow, padding_box);
    }

    /// The frame of a right-to-left split box. A `vertical-rl` box split into a
    /// 120 px first piece and a 30 px second piece is 150 px wide unsplit; its
    /// block-start (right) edge is 150 px to the right of the first box's left
    /// edge, so the first piece sits at x 30..150 and the second at 0..30.
    /// Content of the first piece that overflows its own block-end (left) edge
    /// by 40 px passes the unsplit box's block-end edge by only 10 px. Reading
    /// the first piece in its own coordinates would give 40 px.
    #[test]
    fn stitched_overflow_places_the_first_right_to_left_piece_at_the_block_start() {
        let node = element();
        let pieces = [
            piece(
                node,
                size(120.0, 100.0),
                rect(0.0, 0.0, 120.0, 100.0),
                rect(-40.0, 0.0, 160.0, 100.0),
                true,
                false,
            ),
            piece(
                node,
                size(30.0, 100.0),
                rect(0.0, 0.0, 30.0, 100.0),
                rect(0.0, 0.0, 30.0, 100.0),
                false,
                true,
            ),
        ];
        let parts: Vec<_> = pieces.iter().zip([lu(0.0), lu(120.0)]).collect();
        let padding_box = rect(0.0, 0.0, 150.0, 100.0);
        assert_eq!(
            super::super::stitched_size(&parts, WritingMode::VerticalRl),
            padding_box.size
        );
        let overflow = stitched_overflow(&parts, WritingMode::VerticalRl, padding_box);
        assert_eq!(overflow, rect(-10.0, 0.0, 160.0, 100.0));
        let scroll = non_container_scroll_size(
            &style(
                WritingMode::VerticalRl,
                Direction::Ltr,
                ScrollbarGutter::Auto,
            ),
            Overflow::Visible,
            overflow,
            padding_box.size,
            PhysicalOffset::zero(),
            BoxStrut::zero(),
            BoxStrut::zero(),
        );
        assert_eq!(scroll, size(160.0, 100.0));
    }

    /// An unsplit box keeps its own coordinates in every writing mode, parts
    /// without a scroll area add nothing, and no parts leave the fallback.
    #[test]
    fn stitched_overflow_of_one_box_is_its_own_overflow() {
        let node = element();
        let fallback = rect(3.0, 4.0, 100.0, 80.0);
        assert_eq!(
            stitched_overflow(&[], WritingMode::VerticalRl, fallback),
            fallback
        );
        let mut one = whole(node, size(106.0, 88.0), Overflow::Visible);
        one.scroll_area = Some(area(
            fallback,
            rect(-7.0, 4.0, 140.0, 90.0),
            Overflow::Visible,
        ));
        for mode in [
            WritingMode::HorizontalTb,
            WritingMode::VerticalRl,
            WritingMode::VerticalLr,
            WritingMode::SidewaysRl,
            WritingMode::SidewaysLr,
        ] {
            assert_eq!(
                stitched_overflow(&[(&one, lu(0.0))], mode, fallback),
                rect(-7.0, 4.0, 140.0, 90.0),
                "{mode:?}"
            );
        }
        let mut bare = whole(node, size(106.0, 88.0), Overflow::Visible);
        bare.scroll_area = None;
        assert_eq!(
            stitched_overflow(&[(&bare, lu(0.0))], WritingMode::HorizontalTb, fallback),
            fallback
        );
    }

    /// Accessibility scrolls only a first box that owns its scroll box and is
    /// a scroll container; a scroll container is never split.
    #[test]
    fn authored_scroll_area_is_the_first_scroll_container_box() {
        let node = element();
        assert_eq!(authored_scroll_area(&[]), None);
        let scroller = whole(node, size(100.0, 80.0), Overflow::Auto);
        let visible = whole(node, size(100.0, 80.0), Overflow::Visible);
        let clipped = whole(node, size(100.0, 80.0), Overflow::Clip);
        assert_eq!(authored_scroll_area(&[&scroller]), scroller.scroll_area);
        assert_eq!(
            authored_scroll_area(&[&scroller, &visible]),
            scroller.scroll_area
        );
        for hidden in [Overflow::Hidden, Overflow::Scroll] {
            let owner = whole(node, size(10.0, 10.0), hidden);
            assert_eq!(authored_scroll_area(&[&owner]), owner.scroll_area);
        }
        assert_eq!(authored_scroll_area(&[&visible]), None);
        assert_eq!(authored_scroll_area(&[&clipped]), None);
        assert_eq!(authored_scroll_area(&[&visible, &scroller]), None);
        let mut helper = whole(node, size(100.0, 80.0), Overflow::Auto);
        helper.box_ownership = FragmentBoxOwnership::LayoutHelper;
        assert_eq!(authored_scroll_area(&[&helper]), None);
        let mut unscrolled = whole(node, size(100.0, 80.0), Overflow::Auto);
        unscrolled.scroll_area = None;
        assert_eq!(authored_scroll_area(&[&unscrolled]), None);
    }
}
