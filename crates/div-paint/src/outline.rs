//! Outlines that aren't four straight solid edges: other line styles, and
//! outlines around rounded corners.
//!
//! An outline looks like a border around a larger box (CSS UI 4, section
//! 3.2), so the border painter draws it. `everyday-css-paint-v1` has Chromium's
//! frames.

use div_layout::Fragment;
use div_style::{BorderStyle, ComputedStyle};
use skia_safe::{Point, Rect};

type Canvas = dyn crate::paint_record::PaintCanvas;

/// A corner of a box `spread` larger on every side (CSS Backgrounds 3,
/// section 7.1.1): a radius smaller than the spread grows by less, so that a
/// nearly sharp corner stays nearly sharp.
pub(crate) fn outset_corner(radius: Point, spread: f32, box_size: (f32, f32)) -> Point {
    if radius.x <= 0.0 || radius.y <= 0.0 || spread == 0.0 {
        return radius;
    }
    let coverage = if box_size.0 > 0.0 && box_size.1 > 0.0 {
        2.0 * (radius.x / box_size.0).min(radius.y / box_size.1)
    } else {
        1.0
    };
    let adjust = |value: f32| {
        if spread < 0.0 || value > spread || coverage > 1.0 {
            return (value + spread).max(0.0);
        }
        let ratio = value / spread;
        (value + spread * (1.0 - (1.0 - ratio).powi(3) * (1.0 - coverage.powi(3)))).max(0.0)
    };
    Point::new(adjust(radius.x), adjust(radius.y))
}

/// Draw the outline of the `border_box`, whose used corners are `radii`, if
/// this module is the one that draws it.
pub(crate) fn paint(
    canvas: &Canvas,
    fragment: &Fragment,
    style: &ComputedStyle,
    border_box: Rect,
    radii: &[Point; 4],
) -> bool {
    // The round corners of a control with the browser's own look belong to that
    // look; the box that an outline goes around has square ones.
    let own_look = style.native_frame || style.native_button_text_metrics;
    let radii = &if own_look {
        [Point::default(); 4]
    } else {
        *radii
    };
    let rounded = radii.iter().any(|radius| radius.x > 0.0 && radius.y > 0.0);
    if !rounded && style.outline_style == BorderStyle::Solid {
        return false;
    }
    let width = style.effective_outline_width();
    // An outline inside the box never turns inside out.
    let shortest = border_box.width().min(border_box.height());
    let expand = (style.outline_offset as f32 + width as f32).max(width as f32 - shortest / 2.0);
    let outer = border_box.with_outset((expand, expand));
    if outer.width() <= 0.0 || outer.height() <= 0.0 {
        return true;
    }
    let corners = radii.map(|radius| {
        // Unlike a shadow's, a small radius grows by the whole distance.
        if radius.x <= 0.0 || radius.y <= 0.0 {
            return (0.0, 0.0);
        }
        ((radius.x + expand).max(0.0), (radius.y + expand).max(0.0))
    });
    let color = style.outline_color.resolve(&style.color);
    let border = style.derive(|border| {
        border.border_top_width = width;
        border.border_right_width = width;
        border.border_bottom_width = width;
        border.border_left_width = width;
        border.border_top_style = style.outline_style;
        border.border_right_style = style.outline_style;
        border.border_bottom_style = style.outline_style;
        border.border_left_style = style.outline_style;
        border.border_top_color = div_style::StyleColor::Resolved(color);
        border.border_right_color = div_style::StyleColor::Resolved(color);
        border.border_bottom_color = div_style::StyleColor::Resolved(color);
        border.border_left_color = div_style::StyleColor::Resolved(color);
        [
            border.border_top_left_radius,
            border.border_top_right_radius,
            border.border_bottom_right_radius,
            border.border_bottom_left_radius,
        ] = corners;
        border.border_radius_percent = [(false, false); 4];
        border.border_radius_lengths = [None; 4];
        border.border_image = None;
        border.background_color = div_style::Color::TRANSPARENT;
        border.background_layers = Default::default();
        border.background_linear_gradient = None;
    });
    let size = div_geometry::PhysicalSize::new(
        div_geometry::LayoutUnit::from_f32(outer.width()),
        div_geometry::LayoutUnit::from_f32(outer.height()),
    );
    let ring = Fragment::new_box(fragment.node_id, size);
    crate::painter::paint_borders(
        canvas,
        &ring,
        &border,
        outer.left,
        outer.top,
        outer.width(),
        outer.height(),
        false,
        true,
        false,
    );
    true
}
