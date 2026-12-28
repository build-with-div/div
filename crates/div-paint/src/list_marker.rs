//! Painting list markers. Sizes and distances are
//! `div_layout::list_marker`'s; this places them on the item's first line.

use div_dom::Document;
use div_layout::list_marker::{
    edge_on_bare_line, first_line, is_before_block, list_marker, marker_style, own_line,
    MarkerShape,
};
use div_layout::Fragment;
use div_style::{ComputedStyle, Direction, ListStylePosition, ListStyleType};
use skia_safe::{Paint, PaintStyle, PathBuilder, Point, Rect};

use crate::paint_record::PaintCanvas;

use crate::text_painter::paint_text_tracked;

/// Paint the marker of the list item `fragment`, whose border box is at
/// (`left`, `top`).
pub(crate) fn paint(
    canvas: &dyn PaintCanvas,
    fragment: &Fragment,
    doc: &Document,
    style: &ComputedStyle,
    (left, top): (f32, f32),
) {
    let Some(marker) = list_marker(doc, fragment.node_id, style) else {
        return;
    };
    let marker_style = marker_style(style);
    let inside = style.list_style_position == ListStylePosition::Inside;
    let rtl = style.direction == Direction::Rtl;
    let advance = marker.advance.to_f32();
    let content_left = (fragment.border.left + fragment.padding.left).to_f32();
    let content_top = (fragment.border.top + fragment.padding.top).to_f32();
    let own_baseline = content_top + own_line(doc, style).0;
    // An inside marker before a block has a line of its own.
    let line = if is_before_block(doc, fragment.node_id, style) {
        None
    } else {
        first_line(fragment, doc, 0.0, 0.0)
    };
    let baseline = top + line.as_ref().map_or(own_baseline, |line| line.baseline);
    let own_edge = || {
        let width = fragment.size.width
            - (fragment.border.left + fragment.padding.left)
            - (fragment.border.right + fragment.padding.right);
        content_left + edge_on_bare_line(doc, fragment.node_id, style, width).to_f32()
    };
    let line = line.filter(|line| !inside || !line.is_bare);
    // `start` is the marker's edge away from the text.
    let start = match (inside, rtl) {
        (true, false) => line.map_or_else(own_edge, |line| line.left - advance),
        (true, true) => line.map_or_else(own_edge, |line| line.right + advance),
        (false, false) => 0.0,
        (false, true) => fragment.size.width.to_f32(),
    };
    let baseline = baseline.round();
    let mut paint = Paint::default();
    crate::painter::set_paint_css_color_with_alpha(&mut paint, &marker_style.color, 1.0);
    paint.set_anti_alias(true);
    match marker.shape {
        MarkerShape::Text(shaped) => {
            let x = left
                + if inside != rtl {
                    start
                } else {
                    start - advance
                };
            paint_text_tracked(canvas, &shaped, (x, baseline), marker_style);
        }
        MarkerShape::Symbol { size, gap, top } => {
            let x = match (inside, rtl) {
                (true, false) => start,
                (true, true) => start - size,
                (false, false) => start - gap - size,
                (false, true) => start + gap,
            };
            let x = (left + x).round();
            let y = baseline - marker.ascent + top;
            let rect = Rect::from_xywh(x, y, size, size);
            match style.list_style_type {
                ListStyleType::Square => {
                    paint.set_style(PaintStyle::Fill);
                    canvas.draw_rect(rect, &paint);
                }
                ListStyleType::Circle => {
                    paint.set_style(PaintStyle::Stroke);
                    paint.set_stroke_width(1.0);
                    canvas.draw_oval(rect, &paint);
                }
                _ => {
                    paint.set_style(PaintStyle::Fill);
                    canvas.draw_oval(rect, &paint);
                }
            }
        }
        MarkerShape::Disclosure { side, open } => {
            const OUTSIDE_GAP: f32 = 8.0;
            const DISCLOSURE_HEIGHT: f32 = 0.86;
            let x = left
                + match (inside, rtl) {
                    (true, false) => start,
                    (true, true) => start - side,
                    (false, false) => start - OUTSIDE_GAP - side,
                    (false, true) => start + OUTSIDE_GAP,
                };
            let height = side * DISCLOSURE_HEIGHT;
            let mut path = PathBuilder::new();
            if open {
                let top = baseline - (side + height) / 2.0;
                path.move_to(Point::new(x, top));
                path.line_to(Point::new(x + side, top));
                path.line_to(Point::new(x + side / 2.0, top + height));
            } else {
                let (from, to) = if rtl {
                    (x + side, x + side - height)
                } else {
                    (x, x + height)
                };
                path.move_to(Point::new(from, baseline - side));
                path.line_to(Point::new(to, baseline - side / 2.0));
                path.line_to(Point::new(from, baseline));
            }
            path.close();
            paint.set_style(PaintStyle::Fill);
            canvas.draw_path(&path.detach(), &paint);
        }
    }
}
