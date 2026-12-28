//! Scroll snap geometry shared by native scroll buttons and keyboard paging.
//!
//! Two measurements live here:
//!
//! - the whole-pixel length, on one axis, of the snapport as it sits at a scroll
//!   position (CSS Scroll Snap 1, section 4.2: the snapport is the scrollport
//!   reduced by `scroll-padding`); paging scrolls by a share of it;
//! - the rectangle of a snap area in its scroll container's coordinates (CSS
//!   Scroll Snap 1, section 5.1: the bounding box of the transformed border box,
//!   axis-aligned in the scroll container's coordinate space), quantized outward
//!   to layout units and measured from the scroll origin (CSS Overflow 3,
//!   section 2.3).
//!
//! The pixel phases are pinned by the Chrome 147 recordings in
//! `tests/fidelity/fixtures/snap-geometry-v1/chromium-linux.json`, which the
//! tests below read.

use super::pixel_snapped_size;
use crate::WorldTransform;
use div_geometry::{LayoutUnit, PhysicalRect};
use div_layout::ScrollArea;

/// The length of the snapport visible at scroll position `offset` on `axis`,
/// snapped to whole device-independent pixels.
///
/// `port` is the snapport `[x, y, width, height]` in the scroller's fragment
/// space (the scrollport `area.client_rect` inset by `scroll-padding`, CSS
/// Scroll Snap 1, section 4.2). `offset` is the scroll position on the axis,
/// measured from the start edge of the scroll origin (CSS Overflow 3, section
/// 2.3). `axis` is 0 for x and 1 for y; there is no length on any other axis,
/// so any other value gives 0.
///
/// Rule (snap-geometry-v1 and keyboard-scroll-v1 oracles): the snapport is a
/// rectangle placed at the scroll position, rounded to layout units, plus the
/// snapport's own inset from the scrollport's start edge. Its length is the
/// whole-pixel size such a rectangle snaps to at that location, so the
/// fractional phase of a `scroll-padding` changes the length (a 139.5 px
/// snapport inset by 10.5 px snaps to 139 px, not 140 px). The result is never
/// negative.
pub(crate) fn visible_snapport_length(
    area: ScrollArea,
    port: [f32; 4],
    offset: f32,
    axis: usize,
) -> i32 {
    let scrollport_start = match axis {
        0 => area.client_rect.x(),
        1 => area.client_rect.y(),
        _ => return 0,
    };
    let inset = LayoutUnit::from_f32_round(port[axis]) - scrollport_start;
    let location = LayoutUnit::from_f32_round(offset) + inset;
    let size = LayoutUnit::from_f32_round(port[axis + 2]);
    pixel_snapped_size(size, location).max(0)
}

/// The snap area of a border box, as `[left, top, right, bottom]` relative to
/// the scroll origin.
///
/// `world` maps the box's fragment space into the scroller's scrolling content
/// space without scroll offsets; `border_box` is the box's border box in its
/// fragment space; `minimum` is the scroll origin's offset `[x, y]` in the
/// scrolling content space.
///
/// Rules:
/// - CSS Scroll Snap 1, section 5.1 (with CSS Transforms 1, section 3): the
///   area starts from the transformed border box and takes its rectangular,
///   axis-aligned bounding box in the scroll container's coordinate space.
///   Each edge is the extreme coordinate of the four mapped corners itself, so
///   an edge is never moved by arithmetic on another corner. `scroll-margin`
///   outsets are the caller's.
/// - Emptiness is decided on that bounding box before any quantization: an
///   axis on which the mapped box has no extent stays empty (its far edge is
///   its near edge), wherever it sits between layout units.
/// - Each edge of a non-empty axis is quantized outward to layout units
///   (1/64 px): left and top down, right and bottom up, so the area covers the
///   mapped box and edges already on the grid are kept. The snap-geometry-v1
///   oracle's fractional and transformed areas, all on the grid, agree.
/// - CSS Overflow 3, section 2.3: positions are then measured from the scroll
///   origin by subtracting `minimum`.
///
/// An empty or degenerate box gives `right <= left` or `bottom <= top`; the
/// caller drops such areas.
pub(super) fn snap_area_edges(
    world: WorldTransform,
    border_box: PhysicalRect,
    minimum: [f32; 2],
) -> [f32; 4] {
    let placed = world.then(WorldTransform::translate(
        border_box.x().to_f64(),
        border_box.y().to_f64(),
    ));
    let width = border_box.width().to_f64();
    let height = border_box.height().to_f64();
    let corner = |x: f64, y: f64| {
        // A zero-size rectangle maps to exactly the image of its one corner.
        let point = placed
            .then(WorldTransform::translate(x, y))
            .map_rect(0.0, 0.0);
        [point.x, point.y]
    };
    let corners = [
        corner(0.0, 0.0),
        corner(width, 0.0),
        corner(width, height),
        corner(0.0, height),
    ];
    let mut edges = [0.0; 4];
    for axis in 0..2 {
        let near = corners
            .iter()
            .map(|c| c[axis])
            .fold(f32::INFINITY, f32::min);
        let far = corners
            .iter()
            .map(|c| c[axis])
            .fold(f32::NEG_INFINITY, f32::max);
        let start = LayoutUnit::from_f32_floor(near);
        let end = if far > near {
            LayoutUnit::from_f32_ceil(far)
        } else {
            start
        };
        edges[axis] = start.to_f32() - minimum[axis];
        edges[axis + 2] = end.to_f32() - minimum[axis];
    }
    edges
}

#[cfg(test)]
mod tests {
    use super::super::page_step;
    use super::*;
    use div_geometry::{PhysicalOffset, PhysicalSize};
    use div_style::Overflow;
    use serde_json::Value;

    const ORACLE: &str = "tests/fidelity/fixtures/snap-geometry-v1/chromium-linux.json";

    fn oracle() -> Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(ORACLE);
        let text = std::fs::read_to_string(&path).expect("snap-geometry-v1 oracle is readable");
        serde_json::from_str(&text).expect("snap-geometry-v1 oracle is JSON")
    }

    fn unit(value: f32) -> LayoutUnit {
        LayoutUnit::from_f32(value)
    }

    fn rect(x: f32, y: f32, width: f32, height: f32) -> PhysicalRect {
        PhysicalRect::new(
            PhysicalOffset::new(unit(x), unit(y)),
            PhysicalSize::new(unit(width), unit(height)),
        )
    }

    fn scroll_area(client: PhysicalRect) -> ScrollArea {
        ScrollArea {
            client_rect: client,
            content_rect: client,
            contents_snap_origin: PhysicalOffset::zero(),
            overflow_x: Overflow::Auto,
            overflow_y: Overflow::Auto,
            negative_x: false,
            negative_y: false,
            table_gutters: PhysicalSize::zero(),
            integer_offsets: true,
        }
    }

    /// The snapport of `area` with the given top padding, as `scroll_snapport`
    /// builds it from layout-unit lengths.
    fn padded_port(area: ScrollArea, top: f32) -> [f32; 4] {
        let client = area.client_rect;
        let top = unit(top).to_f32();
        [
            client.x().to_f32(),
            client.y().to_f32() + top,
            client.width().to_f32(),
            client.height().to_f32() - top,
        ]
    }

    /// The number before `px` after each `name:` in `text`.
    fn lengths_after(text: &str, name: &str) -> Vec<f32> {
        text.split(name)
            .skip(1)
            .filter_map(|rest| rest.split("px").next()?.trim().parse().ok())
            .collect()
    }

    fn number(value: &Value) -> f64 {
        value.as_f64().expect("oracle value is a number")
    }

    /// snap-geometry-v1: every Page Down or Page Up whose landing is not a snap
    /// position (nor a scroll limit) moved by exactly `page_step` of the
    /// visible snapport length, in device pixels, at device scales 1 and 1.25,
    /// with and without a fractional `scroll-padding-top`.
    #[test]
    fn unsnapped_pages_move_by_the_visible_snapport_length() {
        let oracle = oracle();
        let mut checked = 0;
        let mut padded = 0;
        for (scale_name, sets) in oracle["scales"].as_object().unwrap() {
            let scale: f64 = scale_name.parse().unwrap();
            for (set_name, record) in sets.as_object().unwrap() {
                let base = set_name.split(" | ").next().unwrap();
                let source = &oracle["sets"][base];
                let padding = lengths_after(
                    source["extra_style"].as_str().unwrap(),
                    "scroll-padding-top:",
                )
                .first()
                .copied()
                .unwrap_or(0.0);
                let margin = lengths_after(source["html"].as_str().unwrap(), "scroll-margin-top:")
                    .first()
                    .copied()
                    .unwrap_or(0.0) as f64;
                let client_height = number(&record["client_height"]);
                let limit = (number(&record["scroll_height"]) - client_height) * scale;
                let area = scroll_area(rect(
                    0.0,
                    0.0,
                    (200.0 * scale) as f32,
                    (client_height * scale) as f32,
                ));
                let port = padded_port(area, (padding as f64 * scale) as f32);
                let scrolled = number(&record["top"]);
                // Every aligned position of every area, in device pixels.
                let mut snaps = vec![0.0, limit];
                for value in record["areas"].as_object().unwrap().values() {
                    let top = (number(&value[0]) + scrolled) * scale;
                    let height = number(&value[1]) * scale;
                    let pad = padding as f64 * scale;
                    let port_height = client_height * scale - pad;
                    snaps.push(top - pad);
                    snaps.push(top - pad - margin * scale);
                    snaps.push(top - pad + (height - port_height) / 2.0);
                    snaps.push(top - pad + height - port_height);
                }
                for run in record["runs"].as_array().unwrap() {
                    let mut previous = (number(&run["scroll_to"]) * scale).round();
                    for step in run["keys"].as_array().unwrap() {
                        let now = (number(&step[1]) * scale).round();
                        if snaps.iter().all(|snap| (now - snap).abs() >= 1.0) {
                            let length = visible_snapport_length(area, port, previous as f32, 1);
                            assert_eq!(
                                f64::from(page_step(length)),
                                (now - previous).abs(),
                                "{set_name} at {scale_name}: {previous} -> {now}"
                            );
                            checked += 1;
                            if padding != 0.0 {
                                padded += 1;
                            }
                        }
                        previous = now;
                    }
                }
            }
        }
        assert!(checked >= 200, "only {checked} unsnapped pages");
        assert!(padded >= 10, "only {padded} unsnapped padded pages");
    }

    /// The `scroll-padding` inset sets the snapping phase (snap-geometry-v1,
    /// set `scroll-padding` at scale 1: Page Down from 176 lands on 297, a
    /// 121 px step, which is `page_step(139)`).
    #[test]
    fn padding_phase_sets_the_whole_pixel_length() {
        let area = scroll_area(rect(0.0, 0.0, 200.0, 150.0));
        let port = padded_port(area, 10.5);
        assert_eq!(visible_snapport_length(area, port, 176.0, 1), 139);
        assert_eq!(page_step(139), 121.0);
        // The same 139.5 px snapport with no inset snaps to 140 px.
        let flush = [0.0, 0.0, 200.0, 139.5];
        assert_eq!(visible_snapport_length(area, flush, 176.0, 1), 140);
        // Scale 1.25: 174.375 px inset by 13.125 px at 219 is 175 px.
        let scaled = scroll_area(rect(0.0, 0.0, 250.0, 187.5));
        let port = padded_port(scaled, 13.125);
        assert_eq!(visible_snapport_length(scaled, port, 219.0, 1), 175);
        assert_eq!(page_step(175), 153.0);
    }

    /// The inset is measured from the scrollport, not from the border box or
    /// the fragment origin, on either axis.
    #[test]
    fn inset_is_measured_from_the_scrollport_start() {
        let area = scroll_area(rect(7.25, 3.0, 139.5, 80.0));
        let unpadded = [7.25, 3.0, 139.5, 80.0];
        assert_eq!(visible_snapport_length(area, unpadded, 0.0, 0), 140);
        let padded = [7.75, 3.0, 139.0, 80.0];
        assert_eq!(visible_snapport_length(area, padded, 0.0, 0), 139);
        assert_eq!(visible_snapport_length(area, padded, 0.5, 0), 139);
        let vertical = [7.25, 3.5, 139.5, 79.5];
        assert_eq!(visible_snapport_length(area, vertical, 10.0, 1), 79);
        assert_eq!(visible_snapport_length(area, vertical, 10.5, 1), 80);
    }

    /// The scroll position is rounded to layout units before snapping.
    #[test]
    fn scroll_position_rounds_to_layout_units() {
        let area = scroll_area(rect(0.0, 0.0, 100.0, 99.5));
        let port = [0.0, 0.0, 100.0, 99.5];
        // 0.49 px is 31.36/64 and rounds to 31/64, below the half pixel.
        assert_eq!(visible_snapport_length(area, port, 0.49, 1), 100);
        // 0.495 px is 31.68/64 and rounds to 32/64, the half pixel.
        assert_eq!(visible_snapport_length(area, port, 0.495, 1), 99);
    }

    #[test]
    fn length_is_never_negative_and_other_axes_have_none() {
        let area = scroll_area(rect(0.0, 0.0, 100.0, 80.0));
        assert_eq!(
            visible_snapport_length(area, [0.0, 0.0, 0.0, 0.0], 5.0, 1),
            0
        );
        assert_eq!(
            visible_snapport_length(area, [0.0, 0.0, -30.0, -1.0], 5.0, 0),
            0
        );
        assert_eq!(
            visible_snapport_length(area, [0.0, 0.0, 100.0, 80.0], 5.0, 2),
            0
        );
        assert_eq!(
            visible_snapport_length(area, [0.0, 0.0, 100.0, 80.0], 5.0, usize::MAX),
            0
        );
        for offset in [
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::MAX,
            -1.0e30,
        ] {
            assert!(visible_snapport_length(area, [0.0, 0.0, 100.0, 80.0], offset, 1) >= 0);
        }
        let huge = [f32::MAX, f32::MIN, f32::MAX, f32::INFINITY];
        assert!(visible_snapport_length(area, huge, 0.0, 0) >= 0);
        assert!(visible_snapport_length(area, huge, 0.0, 1) >= 0);
    }

    /// snap-geometry-v1: the transformed areas' `getBoundingClientRect()` at
    /// scales 1 and 1.25 match the snap area edges of their border boxes
    /// (CSS Scroll Snap 1, section 5.1). The oracle records CSS px floats;
    /// each is turned back into device px on the layout-unit grid the edges
    /// live on.
    #[test]
    fn transformed_areas_match_their_client_rects() {
        let oracle = oracle();
        let mut checked = 0;
        for (scale_name, sets) in oracle["scales"].as_object().unwrap() {
            let scale: f64 = scale_name.parse().unwrap();
            for (base, origin_ratio, transform) in [
                ("fractional-start", None, None),
                ("translate-half", None, Some([1.0, 0.0, 0.0, 1.0, 0.0, 0.5])),
                (
                    "translate-half-fractional",
                    None,
                    Some([1.0, 0.0, 0.0, 1.0, 0.0, 0.5]),
                ),
                (
                    "scale-center-origin",
                    Some(0.5),
                    Some([1.5, 0.0, 0.0, 1.5, 0.0, 0.0]),
                ),
                (
                    "scale-top-left-origin",
                    Some(0.0),
                    Some([1.5, 0.0, 0.0, 1.5, 0.0, 0.0]),
                ),
                ("scale-end", Some(0.5), Some([1.5, 0.0, 0.0, 1.5, 0.0, 0.0])),
            ] {
                let html = oracle["sets"][base]["html"].as_str().unwrap();
                for snap in ["y mandatory", "y proximity"] {
                    let record = &sets[&format!("{base} | {snap}")];
                    let scrolled = (number(&record["top"]) * scale).round();
                    for (index, top) in lengths_after(html, "top:").into_iter().enumerate() {
                        let width = (200.0 * scale) as f32;
                        let height = (50.0 * scale) as f32;
                        let placed = WorldTransform::translate(
                            0.0,
                            LayoutUnit::from_f32(top * scale as f32).to_f64(),
                        );
                        let world = match transform {
                            None => placed,
                            Some([a, b, c, d, e, f]) => {
                                let ratio = origin_ratio.unwrap_or(0.0);
                                let (ox, oy) =
                                    (f64::from(width) * ratio, f64::from(height) * ratio);
                                placed
                                    .then(WorldTransform::translate(ox, oy))
                                    .then(WorldTransform::affine([
                                        a,
                                        b,
                                        c,
                                        d,
                                        e * scale,
                                        f * scale,
                                    ]))
                                    .then(WorldTransform::translate(-ox, -oy))
                            }
                        };
                        let [_, top_edge, _, bottom_edge] =
                            snap_area_edges(world, rect(0.0, 0.0, width, height), [0.0, 0.0]);
                        let client = &record["areas"][format!("a{index}")];
                        let device = |css: f64| LayoutUnit::from_f64_round(css * scale).to_f64();
                        assert_eq!(
                            f64::from(top_edge),
                            device(number(&client[0])) + scrolled,
                            "{base} | {snap} a{index} top at {scale_name}"
                        );
                        assert_eq!(
                            f64::from(bottom_edge - top_edge),
                            device(number(&client[1])),
                            "{base} | {snap} a{index} height at {scale_name}"
                        );
                        checked += 1;
                    }
                }
            }
        }
        assert_eq!(checked, 2 * 2 * (5 + 3 + 5 + 3 + 3 + 3));
    }

    /// Edges off the layout-unit grid move outward; edges on it stay.
    #[test]
    fn edges_quantize_outward_to_layout_units() {
        let world = WorldTransform::translate(0.3, 10.0);
        let edges = snap_area_edges(world, rect(0.0, 0.0, 10.0, 20.296875), [0.0, 0.0]);
        // 0.3 px is 19.2/64: left goes down to 19/64, right (10.3) up to 660/64.
        assert_eq!(edges, [19.0 / 64.0, 10.0, 660.0 / 64.0, 30.296875]);
    }

    /// The bounding box of a rotated box covers all four mapped corners and
    /// lies within one layout unit of them (CSS Scroll Snap 1, section 5.1).
    #[test]
    fn rotated_border_box_uses_its_axis_aligned_bounding_box() {
        let (sin, cos) = std::f64::consts::FRAC_PI_4.sin_cos();
        let world = WorldTransform::translate(100.0, 100.0)
            .then(WorldTransform::affine([cos, sin, -sin, cos, 0.0, 0.0]))
            .then(WorldTransform::translate(-50.0, -50.0));
        let [left, top, right, bottom] =
            snap_area_edges(world, rect(0.0, 0.0, 100.0, 100.0), [0.0, 0.0]);
        let reach = 50.0 * std::f64::consts::SQRT_2;
        let step = 1.0 / 64.0;
        for (edge, exact, outward) in [
            (left, 100.0 - reach, -1.0),
            (top, 100.0 - reach, -1.0),
            (right, 100.0 + reach, 1.0),
            (bottom, 100.0 + reach, 1.0),
        ] {
            let edge = f64::from(edge);
            assert_eq!((edge * 64.0).fract(), 0.0, "{edge} is on the layout grid");
            let beyond = (edge - exact) * outward;
            assert!((0.0..step).contains(&beyond), "{edge} encloses {exact}");
        }
    }

    /// The border box's own offset in its fragment space is mapped too, and
    /// the result is measured from the scroll origin.
    #[test]
    fn edges_are_relative_to_the_scroll_origin() {
        let world = WorldTransform::translate(-40.0, 5.0);
        let border_box = rect(2.5, 1.0, 30.0, 12.0);
        assert_eq!(
            snap_area_edges(world, border_box, [0.0, 0.0]),
            [-37.5, 6.0, -7.5, 18.0]
        );
        assert_eq!(
            snap_area_edges(world, border_box, [-60.0, -10.0]),
            [22.5, 16.0, 52.5, 28.0]
        );
    }

    /// An axis with no extent stays empty wherever it lies between layout
    /// units: `height: 0` under `translateY(0.3px)` is as empty as under
    /// `translateY(0.5px)`.
    #[test]
    fn empty_and_singular_boxes_give_empty_areas() {
        let edges = snap_area_edges(WorldTransform::IDENTITY, rect(4.0, 4.0, 0.0, 9.0), [0.0; 2]);
        assert!(edges[2] <= edges[0]);
        let shifted = WorldTransform::translate(0.3, 10.0);
        let edges = snap_area_edges(shifted, rect(4.0, 4.0, 0.0, 9.0), [0.0; 2]);
        assert!(edges[2] <= edges[0], "{edges:?}");
        assert!(edges[3] > edges[1], "{edges:?}");
        for (dy, flat) in [
            (0.0, [1.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
            (0.3, [1.0, 0.0, 0.0, 0.0, 0.0, 0.3]),
        ] {
            let edges = snap_area_edges(
                WorldTransform::affine(flat),
                rect(0.0, 0.0, 10.0, 10.0),
                [0.0; 2],
            );
            assert!(edges[3] <= edges[1], "translateY({dy}): {edges:?}");
            assert_eq!(edges[2], 10.0);
        }
        for dy in [0.3, 0.5] {
            let edges = snap_area_edges(
                WorldTransform::translate(0.0, dy),
                rect(0.0, 0.0, 200.0, 0.0),
                [0.0; 2],
            );
            assert!(edges[3] <= edges[1], "translateY({dy}): {edges:?}");
        }
        let wild = WorldTransform::affine([f64::NAN, f64::INFINITY, 1.0e300, -1.0e300, 0.0, 0.0]);
        let edges = snap_area_edges(wild, rect(0.0, 0.0, 10.0, 10.0), [f32::MAX, f32::MIN]);
        assert!(edges.iter().all(|edge| !edge.is_nan()), "{edges:?}");
    }

    /// A far edge comes from its own corner: under the skew
    /// `matrix(1, 0, -1/3, 1, 0, 0)` the near x edge comes from the bottom left
    /// corner and is off the grid, while the right edge, from the top right
    /// corner, is exactly on it and must stay there.
    #[test]
    fn far_edges_come_from_their_own_corner() {
        let skew = WorldTransform::affine([1.0, 0.0, -1.0 / 3.0, 1.0, 0.0, 0.0]);
        for width in [118.0, 7.0] {
            let [left, top, right, bottom] =
                snap_area_edges(skew, rect(0.0, 0.0, width, 44.0), [0.0; 2]);
            // -44/3 px is -938.67/64: floor gives -939/64.
            assert_eq!(left, -939.0 / 64.0, "width {width}");
            assert_eq!(right, width, "width {width}");
            assert_eq!([top, bottom], [0.0, 44.0], "width {width}");
        }
    }
}
