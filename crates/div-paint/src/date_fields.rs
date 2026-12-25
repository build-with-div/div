//! Date and time fields as the browser draws them: the parts, the one the
//! keyboard edits, and the button at the end.
//!
//! Places, colours and the two pictures are measured from pinned Chromium 147:
//! cases `date-*`, `time-*` and `focus-*` of
//! `tests/fidelity/fixtures/ua-defaults-v1`. The outlines of the pictures were
//! read off captures at sizes from 10 to 240 pixels.

use div_dom::ControlPicker;
use div_layout::browser_control::{label_line, label_top};
use div_layout::date_control::{part_width, picker_size, PART_PADDING};
use skia_safe::PathFillType;

use super::browser_controls::{content_box, dark, label_style, shaped};
use super::*;

/// Draw a field that has parts. `false` leaves it to the caller.
pub(super) fn paint(
    canvas: &Canvas,
    doc: &Document,
    fragment: &Fragment,
    offset: PhysicalOffset,
    opacity: f32,
) -> bool {
    let node = fragment.node_id;
    let Some(control) = doc
        .node(node)
        .browser_control
        .as_ref()
        .filter(|control| !control.parts.is_empty())
    else {
        return false;
    };
    let Some(top) = label_top(doc, fragment) else {
        return true;
    };
    let style = label_style(&doc.node(node).style, opacity);
    let font = doc.resolve_font(crate::text_painter::style_to_font_description(&style));
    let space = content_box(fragment, offset);
    let (ascent, line) = label_line(doc, &style);
    let line_top = (offset.top + top).to_f32();
    let padding = doc.zoomed(PART_PADDING);
    let (mark, marked_text) = highlight(doc, dark(doc, node));
    let mut paint = Paint::default();
    paint.set_anti_alias(true);

    // The parts run from left to right in every direction.
    let mut left = space.left;
    canvas.save();
    canvas.clip_rect(space, ClipOp::Intersect, true);
    for part in &control.parts {
        let beside = if part.editable { padding } else { 0.0 };
        let width = part_width(&font, &part.text);
        let mut style = style.clone();
        if part.current {
            set_paint_css_color_with_alpha(&mut paint, &mark, opacity);
            let area = Rect::from_xywh(
                left,
                line_top - padding,
                width + 2.0 * beside,
                line + 2.0 * padding,
            );
            canvas.draw_rect(text_control_painter::snapped(area), &paint);
            style = style.derive(|style| style.color = marked_text);
        }
        let shape = shaped(doc, &style, &part.text);
        crate::text_painter::paint_text_tracked(
            canvas,
            &shape,
            (left + beside, line_top + ascent),
            &style,
        );
        left += width + 2.0 * beside;
    }
    canvas.restore();

    if let Some(picker) = control.picker {
        let (side, around) = picker_size(doc, node, picker);
        let left = space.right - around - side;
        let top = space.top + (space.height() - side) / 2.0;
        // The picture fills whole pixels from the box's top left.
        let area = text_control_painter::snapped(Rect::from_xywh(left, top, side, side));
        let ink = if dark(doc, node) {
            Color::WHITE
        } else {
            Color::BLACK
        };
        set_paint_css_color_with_alpha(&mut paint, &ink, opacity);
        paint_picture(canvas, picker, area, &paint);
    }
    true
}

/// The ground and the text of the part that is edited: the system's selection,
/// or the browser's where the system has none.
fn highlight(doc: &Document, dark: bool) -> (Color, Color) {
    if dark {
        (Color::from_rgba8(153, 200, 255, 255), Color::BLACK)
    } else {
        let ground = doc
            .platform_accent_color()
            .unwrap_or(Color::from_rgba8(51, 103, 209, 255));
        (ground, Color::WHITE)
    }
}

fn paint_picture(canvas: &Canvas, picker: ControlPicker, area: Rect, paint: &Paint) {
    let side = area.width().min(area.height());
    let mut path = PathBuilder::new_with_fill_type(PathFillType::EvenOdd);
    canvas.save();
    match picker {
        // A sheet with two rings, on a grid of 12 units that are 15/16 of the
        // box.
        ControlPicker::Calendar => {
            let width = (side * 15.0 / 16.0).round();
            canvas.translate((area.left + (side - width) / 2.0, area.top));
            canvas.scale((width / 12.0, width / 12.0));
            for left in [2.5, 8.5] {
                path.add_rect(Rect::from_ltrb(left, 0.5, left + 1.0, 1.5), None, None);
            }
            add_round_rect(&mut path, Rect::from_ltrb(1.0, 1.5, 11.0, 11.5), 1.0);
            path.add_rect(Rect::from_ltrb(2.0, 4.0, 10.0, 10.5), None, None);
        }
        // A ring with two hands, on a grid of 24 units.
        ControlPicker::Clock => {
            canvas.translate((area.left, area.top));
            canvas.scale((side / 24.0, side / 24.0));
            add_round_rect(&mut path, Rect::from_ltrb(2.0, 2.0, 22.0, 22.0), 10.0);
            add_round_rect(&mut path, Rect::from_ltrb(4.0, 4.0, 20.0, 20.0), 8.0);
            path.move_to((11.0, 7.0));
            for (x, y) in [
                (12.5, 7.0),
                (12.5, 12.25),
                (17.0, 14.92),
                (16.25, 16.15),
                (11.0, 13.0),
            ] {
                path.line_to((x, y));
            }
            path.close();
        }
    }
    canvas.draw_path(&path.detach(), paint);
    canvas.restore();
}

/// A rectangle whose corners are quarter circles of cubic Bézier curves, as in
/// a drawing, not of the arcs that Skia's own shapes have: their smoothed
/// pixels differ.
fn add_round_rect(path: &mut PathBuilder, area: Rect, radius: f32) {
    // The usual distance of the inner points from the corner.
    let near = radius * (1.0 - 0.552);
    let Rect {
        left,
        top,
        right,
        bottom,
    } = area;
    path.move_to((left + radius, top));
    path.line_to((right - radius, top));
    path.cubic_to(
        (right - near, top),
        (right, top + near),
        (right, top + radius),
    );
    path.line_to((right, bottom - radius));
    path.cubic_to(
        (right, bottom - near),
        (right - near, bottom),
        (right - radius, bottom),
    );
    path.line_to((left + radius, bottom));
    path.cubic_to(
        (left + near, bottom),
        (left, bottom - near),
        (left, bottom - radius),
    );
    path.line_to((left, top + radius));
    path.cubic_to((left, top + near), (left + near, top), (left + radius, top));
    path.close();
}
