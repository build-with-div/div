//! The microsyntaxes of SVG attributes and the geometry made from them.

use crate::input::utf8;
use div_svg::geometry::{FillRule, StrokeStyle};
use div_svg::{
    geometry, length, marker, paint_server, shapes, text, transform, viewport, PathData, Point,
};

pub fn svg_path_data(data: &[u8]) {
    let Some(source) = utf8(data) else { return };
    let path = PathData::parse(source);
    if path.segments.len() <= 512 {
        let outline = geometry::path_from_data(&path);
        let bounds = geometry::bounding_box(&outline);
        let _ = geometry::contains_in_fill(&outline, Point::default(), FillRule::EvenOdd);
        if path.segments.len() <= 64 && bounds.right.abs() < 1e6 && bounds.bottom.abs() < 1e6 {
            let _ = geometry::stroke_outline(&outline, &StrokeStyle::default());
        }
        let _ = marker::marker_positions(&path.segments);
        let length = geometry::total_length(&outline);
        assert!(!length.is_nan() && length >= 0.0, "length {length}");
        for part in [0.0, 0.5, 1.0] {
            let _ = geometry::point_at_length(&outline, length * part);
        }
    }
    if let Some(matrix) = transform::parse_transform_list(source) {
        let _ = matrix.inverse();
        let _ = matrix.to_f32();
    }
    let _ = shapes::poly(source, true);
    let _ = length::Length::parse(source);
    let _ = viewport::parse_view_box(source);
    let _ = viewport::is_empty_view_box(source);
    let _ = text::parse_length_list(source);
    let numbers = text::parse_number_list(source);
    let _ = geometry::dash_intervals(&numbers);
    let offset = paint_server::parse_stop_offset(source);
    assert!((0.0..=1.0).contains(&offset), "offset {offset}");
}
