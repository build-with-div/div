//! The two arrows at the end of a number field, which show while the pointer
//! is over the field or the keyboard is in it (native-popups-v1, `spins`),
//! and the clear button of a search field, which shows while the field has
//! the focus and a value (form-extras-v1, `search`).

use div_dom::Document;
use div_geometry::PhysicalOffset;
use div_layout::Fragment;
use skia_safe::{Color4f, Paint, Rect};

use crate::paint_record::PaintCanvas;

type Canvas = dyn PaintCanvas;

/// How wide an arrow is at its base, and how far the apex of the upper and of
/// the lower one is from the button's edge, on halves that are `width` wide
/// and `height` high. Whole pixels, fitted to the sizes the capture has.
fn arrow(width: i32, height: i32) -> (i32, [i32; 2]) {
    let base = match height {
        ..=2 => 1,
        4 => 6,
        6 => 7,
        3 | 5 => 5,
        _ if height > width => height / 4 * 2 + 1,
        _ => {
            // Even on an even height and odd on an odd one.
            let base = ((width + 1) / 2).min(height);
            base + (base + height) % 2
        }
    };
    let half = height as f32 / 2.0;
    let raised = match base {
        1 => 0.5,
        5 => 1.5,
        6 | 8 => 2.0,
        7 | 9 => 2.5,
        _ => base as f32 * 0.34,
    };
    let start = (half - raised).floor().max(0.0) as i32;
    let odd_one_out = height > width && height % 2 == 0;
    (base, [start, start + i32::from(odd_one_out)])
}

/// Paint the arrows of a number field that shows them.
pub(super) fn paint(
    canvas: &Canvas,
    doc: &Document,
    fragment: &Fragment,
    offset: PhysicalOffset,
    opacity: f32,
) {
    canvas.legacy_helper_boundary();
    let node = fragment.node_id;
    let Some(control) = doc.node(node).browser_control.as_deref() else {
        return;
    };
    let focused = doc.attribute(node, "data-divui-focused").is_some();
    // In a contrast theme what stands on the field has the colour of text.
    let shade = |own: u8| match &doc.forced_colors {
        Some(theme) => theme.canvas_text,
        None => [own; 3],
    };
    if let Some(button) = div_layout::spin_button::search_cancel_button(doc, fragment) {
        let usable =
            !doc.effective_form_control_disabled(node) && doc.attribute(node, "readonly").is_none();
        if focused && usable && !div_layout::text_control::text_control_value(doc, node).is_empty()
        {
            let color = shade(if control.dark { 0xc8 } else { 0x40 });
            paint_cancel(canvas, button, offset, ink(color, opacity));
        }
        return;
    }
    if !(control.hovered || focused)
        || doc.effective_form_control_disabled(node)
        || doc.attribute(node, "readonly").is_some()
    {
        return;
    }
    if let Some((_, triangle)) = div_layout::spin_button::list_indicator(doc, fragment) {
        let color = shade(if control.dark { 0xff } else { 0 });
        paint_indicator(canvas, triangle, offset, ink(color, opacity));
        return;
    }
    let Some((left, top, right, bottom)) = div_layout::spin_button::spin_button(doc, fragment)
    else {
        return;
    };
    let (x, y) = (offset.left.to_f32(), offset.top.to_f32());
    // Only whole pixels inside the box.
    let area = Rect::from_ltrb(
        (x + left).ceil(),
        (y + top).ceil(),
        (x + right).floor(),
        (y + bottom).floor(),
    );
    if area.width() < 1.0 || area.height() < 2.0 {
        return;
    }
    let paint_of = |color: [u8; 3]| {
        let mut paint = ink(color, opacity);
        paint.set_anti_alias(false);
        paint
    };
    let (face, rest, pressed) = match &doc.forced_colors {
        Some(theme) => (theme.button_face, theme.button_text, theme.button_text),
        None if control.dark => ([0x2c; 3], [0x9f; 3], [0xd1; 3]),
        None => ([0xfc; 3], [0x8b; 3], [0x63; 3]),
    };
    canvas.draw_rect(area, &paint_of(face));
    let height = (area.height() / 2.0).floor();
    if doc.forced_colors.is_some() {
        // A contrast theme has a line around the arrows and one between them.
        let (width, line) = (area.width(), paint_of(rest));
        for (left, top, width, height) in [
            (area.left, area.top, width, 1.0),
            (area.left, area.top + height - 1.0, width, 1.0),
            (area.left, area.bottom - 1.0, width, 1.0),
            (area.left, area.top, 1.0, area.height()),
            (area.right - 1.0, area.top, 1.0, area.height()),
        ] {
            canvas.draw_rect(Rect::from_xywh(left, top, width, height), &line);
        }
    }
    let (base, starts) = arrow(area.width() as i32, height as i32);
    let rows = (base + 1) / 2;
    let start_of_base = area.left + ((area.width() - base as f32) / 2.0).floor();
    for (up, start) in [(true, starts[0]), (false, starts[1])] {
        let color = if control.spinning == Some(up) {
            pressed
        } else {
            rest
        };
        let paint = paint_of(color);
        for row in 0..rows.min(height as i32) {
            // The apex is one pixel wide on an odd base, two on an even one.
            let span = 2 - base % 2 + 2 * row;
            let left = start_of_base + ((base - span) / 2) as f32;
            let down = (start + row) as f32;
            let top = if up {
                area.top + down
            } else {
                area.bottom - down - 1.0
            };
            canvas.draw_rect(Rect::from_xywh(left, top, span as f32, 1.0), &paint);
        }
    }
}

/// The smooth paint of one colour, to fill or, with a width, to stroke.
fn ink(color: [u8; 3], opacity: f32) -> Paint {
    let [red, green, blue] = color.map(|channel| f32::from(channel) / 255.0);
    let mut paint = Paint::new(Color4f::new(red, green, blue, opacity), None);
    paint.set_anti_alias(true);
    paint
}

/// A cross, 9px square in Chromium's at 100%, centred on the button's line.
fn paint_cancel(
    canvas: &Canvas,
    (left, top, right, bottom): (f32, f32, f32, f32),
    offset: PhysicalOffset,
    mut paint: Paint,
) {
    let (x, y) = (offset.left.to_f32(), offset.top.to_f32());
    let side = (right - left).floor();
    if side < 3.0 {
        return;
    }
    let left = (x + left).round();
    let top = (y + (top + bottom - side) / 2.0).round();
    paint.set_stroke_width((side / 6.0).max(1.0));
    paint.set_style(skia_safe::paint::Style::Stroke);
    let inset = 0.5;
    let (near, far) = (inset, side - inset);
    canvas.draw_line(
        skia_safe::Point::new(left + near, top + near),
        skia_safe::Point::new(left + far, top + far),
        &paint,
    );
    canvas.draw_line(
        skia_safe::Point::new(left + far, top + near),
        skia_safe::Point::new(left + near, top + far),
        &paint,
    );
}

#[cfg(test)]
mod tests {
    use super::arrow;

    /// Half the button's height, the arrow's base and its apex
    /// (`spins`, the `font_*` cases, 15 pixels wide; `zoom`, 30 wide).
    #[test]
    fn arrows_have_the_sizes_chromium_paints() {
        for (height, base, start) in [
            (4, 6, 0),
            (5, 5, 1),
            (6, 7, 0),
            (7, 7, 1),
            (8, 8, 2),
            (9, 9, 2),
            (10, 8, 3),
            (12, 8, 4),
            (14, 8, 5),
            (16, 9, 5),
            (17, 9, 6),
            (20, 11, 6),
            (29, 15, 9),
        ] {
            let lower = start + i32::from(height == 16 || height == 20);
            assert_eq!(arrow(15, height), (base, [start, lower]), "{height}");
        }
        assert_eq!(arrow(30, 15), (15, [2, 2]));
    }
}

/// The picker indicator of a field with a `list`: a filled triangle that
/// points down, black (white on dark) as in datalist-v1.
fn paint_indicator(
    canvas: &Canvas,
    [left, top, right, apex]: [f32; 4],
    offset: PhysicalOffset,
    paint: Paint,
) {
    let (x, y) = (offset.left.to_f32(), offset.top.to_f32());
    let mut path = skia_safe::PathBuilder::new();
    path.move_to(skia_safe::Point::new(x + left, y + top));
    path.line_to(skia_safe::Point::new(x + right, y + top));
    path.line_to(skia_safe::Point::new(x + (left + right) / 2.0, y + apex));
    path.close();
    canvas.draw_path(&path.detach(), &paint);
}
