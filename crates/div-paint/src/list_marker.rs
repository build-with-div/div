//! Painting list markers. Sizes and distances are
//! `div_layout::list_marker`'s; this places them on the item's first line.

use div_dom::Document;
use div_layout::list_marker::{line_height, list_marker, marker_style, MarkerShape};
use div_layout::{Fragment, FragmentKind};
use div_style::{ComputedStyle, Direction, Float, ListStylePosition, ListStyleType};
use skia_safe::{Canvas, Paint, PaintStyle, PathBuilder, Point, Rect};

use crate::text_painter::paint_text_tracked;

/// The start of a line, relative to the item's border box.
struct Line {
    left: f32,
    right: f32,
    baseline: f32,
}

/// The first line of the item, in its own or a descendant's block.
fn first_line(fragment: &Fragment, doc: &Document, left: f32, top: f32) -> Option<Line> {
    for child in &fragment.children {
        if !child.node_id.is_none() {
            let style = &doc.node(child.node_id).style;
            if style.float != Float::None || style.position.is_absolutely_positioned() {
                continue;
            }
        }
        let (x, y) = (
            left + child.offset.left.to_f32(),
            top + child.offset.top.to_f32(),
        );
        if child.node_id.is_none() && child.kind == FragmentKind::Box && child.baseline_offset > 0.0
        {
            let (mut start, mut end) = (f32::INFINITY, f32::NEG_INFINITY);
            for item in &child.children {
                let item_left = item.offset.left.to_f32();
                start = start.min(item_left);
                end = end.max(item_left + item.size.width.to_f32());
            }
            if start > end {
                (start, end) = (0.0, child.size.width.to_f32());
            }
            return Some(Line {
                left: x + start,
                right: x + end,
                baseline: y + child.baseline_offset,
            });
        }
        if let Some(line) = first_line(child, doc, x, y) {
            return Some(line);
        }
    }
    None
}

/// Paint the marker of the list item `fragment`, whose border box is at
/// (`left`, `top`).
pub(crate) fn paint(
    canvas: &Canvas,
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
    let content_right =
        (fragment.size.width - fragment.border.right - fragment.padding.right).to_f32();
    let content_top = (fragment.border.top + fragment.padding.top).to_f32();
    let line_height = line_height(doc, style).to_f32();
    let own_baseline = content_top
        + ((line_height - marker.ascent - marker.descent) / 2.0).floor()
        + marker.ascent;
    let line = first_line(fragment, doc, 0.0, 0.0);
    // An inside marker before a block has a line of its own.
    let line = line.filter(|line| !inside || line.baseline < content_top + line_height);
    let baseline = top + line.as_ref().map_or(own_baseline, |line| line.baseline);
    // `start` is the marker's edge away from the text.
    let start = match (inside, rtl) {
        (true, false) => line.map_or(content_left, |line| line.left - advance),
        (true, true) => line.map_or(content_right, |line| line.right + advance),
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
            // Fitted: Chromium's varies by a third of a pixel with the size.
            const DISCLOSURE_HEIGHT: f32 = 0.855;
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
