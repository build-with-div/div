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

/// The same on macOS, where the arrows have a size of their own on a button
/// that is higher than they are. Measured at the scales 1 and 2 on halves from
/// 3 to 64 pixels high (native-popups-v1, `spins-macos.json`, and the test
/// below).
fn mac_arrow(width: i32, height: i32) -> (i32, [i32; 2]) {
    let longer = width.max(height);
    let half = longer / 2;
    // Even along an even side and odd along an odd one.
    let base = (half - (half + longer) % 2).min(width).min(height).max(1);
    let rows = (base + 1) / 2;
    let start = (height - rows) / 2 + 1;
    (base, [start, start - (height + base) % 2])
}

/// The colours of a half of the button and of its arrow.
struct Colors {
    face: [u8; 3],
    arrow: [u8; 3],
}

fn mac_colors(dark: bool, pressed: bool, hovered: bool) -> Colors {
    let (face, arrow) = match (dark, pressed, hovered) {
        (false, true, _) => (0x78, 0xff),
        (false, false, true) => (0xd2, 0x50),
        (false, false, false) => (0xf1, 0x50),
        (true, true, _) => (0xb1, 0x00),
        (true, false, true) => (0x4f, 0xff),
        (true, false, false) => (0x42, 0xff),
    };
    Colors {
        face: [face; 3],
        arrow: [arrow; 3],
    }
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
    let height = (area.height() / 2.0).floor();
    let mac = cfg!(target_os = "macos") && doc.forced_colors.is_none();
    let colors = |up: bool| {
        let pressed = control.spinning == Some(up);
        let (face, arrow) = match &doc.forced_colors {
            Some(theme) => (theme.button_face, theme.button_text),
            None if mac => {
                return mac_colors(control.dark, pressed, control.spin_hovered == Some(up))
            }
            None if control.dark => ([0x2c; 3], if pressed { [0xd1; 3] } else { [0x9f; 3] }),
            None => ([0xfc; 3], if pressed { [0x63; 3] } else { [0x8b; 3] }),
        };
        Colors { face, arrow }
    };
    let area = if mac {
        // Two halves of whole pixels, and only what fits into the field.
        let border = fragment.border;
        canvas.save();
        canvas.clip_rect(
            Rect::from_ltrb(
                x + border.left.to_f32(),
                y + border.top.to_f32(),
                x + (fragment.size.width - border.right).to_f32(),
                y + (fragment.size.height - border.bottom).to_f32(),
            ),
            None,
            false,
        );
        let middle = area.top + height;
        let upper = Rect::from_ltrb(area.left, area.top, area.right, middle);
        canvas.draw_rect(upper, &paint_of(colors(true).face));
        canvas.draw_rect(
            upper.with_offset((0.0, height)),
            &paint_of(colors(false).face),
        );
        Rect::from_ltrb(area.left, area.top, area.right, middle + height)
    } else {
        canvas.draw_rect(area, &paint_of(colors(true).face));
        area
    };
    if let Some(theme) = &doc.forced_colors {
        // A contrast theme has a line around the arrows and one between them.
        let (width, line) = (area.width(), paint_of(theme.button_text));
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
    let arrow = if mac { mac_arrow } else { arrow };
    let (base, starts) = arrow(area.width() as i32, height as i32);
    let rows = (base + 1) / 2;
    let beside = (area.width() - base as f32) / 2.0;
    let start_of_base = area.left + if mac { beside.ceil() } else { beside.floor() };
    for (up, start) in [(true, starts[0]), (false, starts[1])] {
        let paint = paint_of(colors(up).arrow);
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
    if mac {
        canvas.restore();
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
    use super::{arrow, mac_arrow};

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

    /// The same on a Mac, measured at the scales 1 and 2 with lines from 4 to
    /// 64 pixels high.
    #[test]
    fn arrows_have_the_sizes_chromium_paints_on_a_mac() {
        for (width, height, base, starts) in [
            (15, 2, 2, [1, 1]),
            (15, 3, 3, [1, 1]),
            (15, 4, 4, [2, 2]),
            (15, 5, 5, [2, 2]),
            (15, 6, 6, [2, 2]),
            (15, 7, 7, [2, 2]),
            (15, 8, 7, [3, 2]),
            (15, 16, 8, [7, 7]),
            (15, 17, 7, [7, 7]),
            (15, 18, 8, [8, 8]),
            (15, 19, 9, [8, 8]),
            (15, 20, 10, [8, 8]),
            (15, 22, 10, [9, 9]),
            (15, 24, 12, [10, 10]),
            (15, 26, 12, [11, 11]),
            (15, 29, 13, [12, 12]),
            (15, 31, 15, [12, 12]),
            (15, 32, 15, [13, 12]),
            (30, 13, 13, [4, 4]),
            (30, 15, 14, [5, 4]),
            (30, 17, 14, [6, 5]),
            (30, 32, 16, [13, 13]),
            (30, 34, 16, [14, 14]),
            (30, 36, 18, [14, 14]),
            (30, 38, 18, [15, 15]),
            (30, 40, 20, [16, 16]),
            (30, 44, 22, [17, 17]),
            (30, 48, 24, [19, 19]),
            (30, 52, 26, [20, 20]),
            (30, 58, 28, [23, 23]),
            (30, 62, 30, [24, 24]),
            (30, 64, 30, [25, 25]),
        ] {
            assert_eq!(mac_arrow(width, height), (base, starts), "{width} {height}");
        }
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
