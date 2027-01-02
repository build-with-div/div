//! Date and time fields as the browser draws them: the parts, the one the
//! keyboard edits, and the button at the end.
//!
//! Positions and colours are measured from pinned Chromium 147: cases
//! `date-*`, `time-*` and `focus-*` of `tests/fidelity/fixtures/ua-defaults-v1`.
//! The picker glyphs are drawn from simple shapes sized to their boxes.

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
/// or the browser's where the system has none. A contrast theme names both.
fn highlight(doc: &Document, dark: bool) -> (Color, Color) {
    if let Some(theme) = &doc.forced_colors {
        (theme.highlight_color(), theme.highlight_text_color())
    } else if dark {
        (Color::from_rgba8(153, 200, 255, 255), Color::BLACK)
    } else {
        let ground = doc
            .platform_accent_color(false)
            .unwrap_or(Color::from_rgba8(51, 103, 209, 255));
        (ground, Color::WHITE)
    }
}

fn paint_picture(canvas: &Canvas, picker: ControlPicker, area: Rect, paint: &Paint) {
    let side = area.width().min(area.height());
    if side <= 0.0 {
        return;
    }
    let center = area.center();
    let weight = side * 0.08;
    let mut path = PathBuilder::new_with_fill_type(PathFillType::EvenOdd);
    match picker {
        ControlPicker::Calendar => {
            let half_width = side * 0.4;
            let sheet = Rect::from_ltrb(
                center.x - half_width,
                center.y - side * 0.3,
                center.x + half_width,
                center.y + side * 0.4,
            );
            path.add_rrect(RRect::new_rect_xy(sheet, weight, weight), None, None);
            path.add_rect(
                Rect::from_ltrb(
                    sheet.left + weight,
                    sheet.top + 2.5 * weight,
                    sheet.right - weight,
                    sheet.bottom - weight,
                ),
                None,
                None,
            );
            for tab_center in [center.x - half_width / 2.0, center.x + half_width / 2.0] {
                path.add_rect(
                    Rect::from_xywh(
                        tab_center - weight / 2.0,
                        sheet.top - weight,
                        weight,
                        weight,
                    ),
                    None,
                    None,
                );
            }
        }
        ControlPicker::Clock => {
            let outer_radius = side * 0.42;
            path.add_circle(center, outer_radius, None);
            path.add_circle(center, outer_radius - weight, None);
            // The hands meet at an edge so the even-odd fill leaves no hole.
            let hand_left = center.x - weight / 2.0;
            let hand_top = center.y - weight / 2.0;
            let reach = side * 0.23;
            path.add_rect(
                Rect::from_ltrb(hand_left, center.y - reach, hand_left + weight, hand_top),
                None,
                None,
            );
            path.add_rect(
                Rect::from_ltrb(hand_left, hand_top, center.x + reach, hand_top + weight),
                None,
                None,
            );
        }
    }
    canvas.draw_path(&path.detach(), paint);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check_picker(picker: ControlPicker, marks: &[(f32, f32, bool)]) {
        for side in [32, 64] {
            let mut surface =
                skia_safe::surfaces::raster_n32_premul((side + 24, side + 16)).unwrap();
            let area = Rect::from_xywh(4.0, 8.0, side as f32 + 16.0, side as f32);
            let canvas = surface.canvas();
            canvas.clear(skia_safe::Color::TRANSPARENT);
            let mut paint = Paint::default();
            paint.set_anti_alias(true);
            paint_picture(canvas, picker, area, &paint);
            let info = skia_safe::ImageInfo::new(
                (1, 1),
                skia_safe::ColorType::RGBA8888,
                skia_safe::AlphaType::Premul,
                None,
            );
            let center = area.center();
            for &(x, y, filled) in marks {
                let point = (
                    (center.x + x * side as f32).floor() as i32,
                    (center.y + y * side as f32).floor() as i32,
                );
                let mut pixel = [0; 4];
                assert!(surface.read_pixels(&info, &mut pixel, 4, point));
                assert_eq!(pixel[3], if filled { 255 } else { 0 }, "at {point:?}");
            }
        }
    }

    #[test]
    fn clock_has_a_hollow_ring_and_joined_hands() {
        check_picker(
            ControlPicker::Clock,
            &[
                (0.0, -0.38, true),  // Ring
                (0.0, -0.28, false), // Inside the ring, above the hand
                (0.0, -0.17, true),  // Upright hand
                (0.0, 0.0, true),    // Join
                (0.17, 0.0, true),   // Rightward hand
                (0.16, 0.16, false),
                (0.46, 0.0, false),
            ],
        );
    }

    #[test]
    fn calendar_has_a_hollow_sheet_and_two_tabs() {
        check_picker(
            ControlPicker::Calendar,
            &[
                (-0.2, -0.34, true),
                (0.2, -0.34, true),
                (0.0, -0.34, false), // Gap between tabs
                (0.0, -0.2, true),   // Header
                (0.0, 0.0, false),   // Inside the sheet
                (0.0, 0.36, true),   // Bottom edge
                (0.46, 0.0, false),
            ],
        );
    }
}
