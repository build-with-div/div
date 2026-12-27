//! Rounded borders whose sides differ in colour, or have the raised or sunken
//! look of `outset` and `inset`.
//!
//! CSS Backgrounds and Borders 3, section 4.4: such a border fills the space
//! between the outer and the inner curve, and one side's colour meets the
//! next's on the line from the outer to the inner corner. The cases
//! `look-radius` of `tests/fidelity/fixtures/ua-defaults-v1` have Chromium's.

use div_style::{BorderStyle, Color, ComputedStyle};
use skia_safe::{ClipOp, Paint, PathBuilder, Point, RRect, Rect};

use crate::collapsed_table_painter::{css_dark, css_light_side};

type Canvas = dyn crate::paint_record::PaintCanvas;

/// The colour a side is filled with, or `None` for a style drawn otherwise.
fn side_color(style: BorderStyle, color: Color, top_or_left: bool) -> Option<Color> {
    match style {
        BorderStyle::Solid => Some(color),
        BorderStyle::Inset if top_or_left => Some(css_dark(color)),
        BorderStyle::Outset if !top_or_left => Some(css_dark(color)),
        BorderStyle::Inset | BorderStyle::Outset => Some(css_light_side(color)),
        _ => None,
    }
}

/// Fill the border of `outer` with `widths` (top, right, bottom, left) and
/// the outer corners `radii`. `false` when a side isn't a plain fill.
pub(crate) fn paint(
    canvas: &Canvas,
    style: &ComputedStyle,
    outer: Rect,
    widths: [f32; 4],
    radii: [Point; 4],
    inherited: &Color,
) -> bool {
    let sides = [
        (style.border_top_style, &style.border_top_color, true),
        (style.border_right_style, &style.border_right_color, false),
        (style.border_bottom_style, &style.border_bottom_color, false),
        (style.border_left_style, &style.border_left_color, true),
    ];
    let mut colors = [None; 4];
    for (index, (line, color, top_or_left)) in sides.into_iter().enumerate() {
        if widths[index] <= 0.0 {
            continue;
        }
        let Some(color) = side_color(line, color.resolve(inherited), top_or_left) else {
            return false;
        };
        colors[index] = Some(color);
    }
    let [top, right, bottom, left] = widths;
    let inner = Rect::from_ltrb(
        outer.left + left,
        outer.top + top,
        (outer.right - right).max(outer.left + left),
        (outer.bottom - bottom).max(outer.top + top),
    );
    let shrunk = |radius: Point, x: f32, y: f32| {
        Point::new((radius.x - x).max(0.0), (radius.y - y).max(0.0))
    };
    let inner_radii = [
        shrunk(radii[0], left, top),
        shrunk(radii[1], right, top),
        shrunk(radii[2], right, bottom),
        shrunk(radii[3], left, bottom),
    ];
    canvas.save();
    let outer_curve = RRect::new_rect_radii(outer, &radii);
    canvas.clip_rrect(outer_curve, ClipOp::Intersect, true);
    let inner_curve = RRect::new_rect_radii(inner, &inner_radii);
    canvas.clip_rrect(inner_curve, ClipOp::Difference, true);
    // Each join runs on past the inner corner, as far as the corner's curve.
    let middle = Point::new(outer.center_x(), outer.center_y());
    let reach = |corner: Point, x: f32, y: f32, radius: Point| {
        let steps = |radius: f32, width: f32| {
            if width == 0.0 {
                1.0
            } else {
                (radius / width.abs()).max(1.0)
            }
        };
        let far = steps(radius.x, x).max(steps(radius.y, y));
        let end = Point::new(corner.x + x * far, corner.y + y * far);
        let bound = |end: f32, corner: f32, middle: f32| {
            if corner < middle {
                end.min(middle)
            } else {
                end.max(middle)
            }
        };
        Point::new(
            bound(end.x, corner.x, middle.x),
            bound(end.y, corner.y, middle.y),
        )
    };
    let corners = [
        Point::new(outer.left, outer.top),
        Point::new(outer.right, outer.top),
        Point::new(outer.right, outer.bottom),
        Point::new(outer.left, outer.bottom),
    ];
    let ends = [
        reach(corners[0], left, top, radii[0]),
        reach(corners[1], -right, top, radii[1]),
        reach(corners[2], -right, -bottom, radii[2]),
        reach(corners[3], left, -bottom, radii[3]),
    ];
    for (index, color) in colors.into_iter().enumerate() {
        let Some(color) = color else { continue };
        let next = (index + 1) % 4;
        let mut quad = PathBuilder::new();
        quad.move_to(corners[index]);
        quad.line_to(corners[next]);
        quad.line_to(ends[next]);
        quad.line_to(ends[index]);
        quad.close();
        let mut paint = Paint::default();
        // Sides of one colour meet without a seam.
        paint.set_anti_alias(false);
        crate::painter::set_paint_css_color_with_alpha(&mut paint, &color, 1.0);
        canvas.draw_path(&quad.detach(), &paint);
    }
    canvas.restore();
    true
}
