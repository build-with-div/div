//! The grip of a resizable box: two diagonal lines, each with a light line
//! below.
//!
//! The pinned Chrome 147 pictures in `tests/fidelity/fixtures/textarea-resizer-v1`
//! (Linux and Windows) and `mac-scrollbars-v1` (macOS, ledger F0087) show
//! strokes one CSS pixel wide without antialiasing. They start one CSS pixel
//! from the edges and end at the half and at three quarters of the corner, in
//! whole device pixels. For the width and the distance from the edges, a part
//! of a device pixel counts as a whole one.

use super::{set_paint_css_color, Canvas};
use div_dom::Document;
use div_style::{Color, ScrollbarWidth};
use skia_safe::paint::Cap;
use skia_safe::{Paint, PaintStyle, PathBuilder, Rect};

/// The corner of a box without scroll bars, whose inner border edges meet at
/// `(side, bottom)`. `on_left` is for a corner on the left.
pub(super) fn corner_at(doc: &Document, (side, bottom): (f32, f32), on_left: bool) -> Rect {
    let size =
        div_layout::scrollbar_thickness(doc.scroll_bar_look(), ScrollbarWidth::Auto, doc.zoom())
            .to_f32();
    let left = if on_left { side } else { side - size };
    Rect::from_xywh(left, bottom - size, size, size)
}

/// Draw the grip into a corner, in device pixels.
pub(super) fn paint(canvas: &Canvas, doc: &Document, corner: Rect, on_left: bool, opacity: f32) {
    let line = doc.zoomed(1.0).ceil().max(1.0);
    let bottom = corner.bottom - line;
    let outer = if on_left {
        corner.left + line
    } else {
        corner.right - line
    };
    let inwards = |distance: f32| {
        if on_left {
            corner.right - distance
        } else {
            corner.left + distance
        }
    };
    // The light lines lie over the dark ones where they meet.
    for (level, below) in [(0, 0.0), (255, line)] {
        for part in [0.5, 0.75] {
            let mut path = PathBuilder::new();
            path.move_to((outer, corner.top + (corner.height() * part).floor() + below));
            path.line_to((inwards((corner.width() * part).floor() + below), bottom));
            let mut paint = Paint::default();
            paint.set_style(PaintStyle::Stroke);
            paint.set_stroke_width(line);
            paint.set_stroke_cap(Cap::Butt);
            paint.set_anti_alias(false);
            let alpha = (153.0 * opacity).round() as u8;
            set_paint_css_color(&mut paint, &Color::from_rgba8(level, level, level, alpha));
            canvas.draw_path(&path.detach(), &paint);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::canvas_background_layer::oracle_fixture::{read_fixture, Json};
    use super::{corner_at, paint};
    use div_dom::{Document, ScrollBarLook};
    use skia_safe::{surfaces, Color, Data, Image};
    use std::path::Path;

    /// Every recorded box of at least 20 x 20 that shows the grip and no
    /// scroll bar.
    #[test]
    fn the_grip_has_the_recorded_pixels_at_both_scales() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fidelity/fixtures");
        let mut compared = 0;
        for system in ["linux", "windows"] {
            let record = read_fixture(&format!("textarea-resizer-v1/chromium-{system}.json"));
            for case in record.get("cases").and_then(Json::as_array).unwrap() {
                let text = |key: &str| case.get(key).and_then(Json::as_str).unwrap();
                if text("resize") == "none"
                    || !matches!(text("overflow"), "hidden" | "auto")
                    || case.get("size").and_then(Json::as_f64).unwrap() < 20.0
                {
                    continue;
                }
                let ground = if text("tag") == "textarea" { 255 } else { 0xee };
                for (name, scale) in [("1", 1.0), ("2", 2.0)] {
                    let frame = case.get("frames").and_then(|frames| frames.get(name));
                    let Some(file) = frame.and_then(|frame| frame.get("file")) else {
                        continue;
                    };
                    let file = fixtures
                        .join(format!("textarea-resizer-v1/chromium-{system}"))
                        .join(file.as_str().unwrap());
                    let data = Data::new_copy(&std::fs::read(file).unwrap());
                    let picture = Image::from_encoded(data).unwrap();
                    let (width, height) = (picture.width(), picture.height());
                    let mut surface = surfaces::raster_n32_premul((width, height)).unwrap();
                    surface
                        .canvas()
                        .clear(Color::from_rgb(ground, ground, ground));
                    let mut doc = Document::new();
                    doc.set_zoom(div_geometry::RasterConfiguration::default(), scale);
                    let inner = (width as f32 - scale as f32, height as f32 - scale as f32);
                    let corner = corner_at(&doc, inner, false);
                    paint(surface.canvas(), &doc, corner, false, 1.0);
                    let found = surface.image_snapshot();
                    let found = found.peek_pixels().unwrap();
                    let wanted = picture.make_raster_image(None, None).unwrap();
                    let wanted = wanted.peek_pixels().unwrap();
                    for y in corner.top as i32..corner.bottom as i32 {
                        for x in corner.left as i32..corner.right as i32 {
                            // The round corner of a text area's border.
                            if (x + 1, y + 1) == (corner.right as i32, corner.bottom as i32) {
                                continue;
                            }
                            let (found, wanted) =
                                (found.get_color((x, y)).r(), wanted.get_color((x, y)).r());
                            assert!(
                                found.abs_diff(wanted) <= 1,
                                "{system} {} at {name}, ({x}, {y}): {found}, not {wanted}",
                                text("name")
                            );
                        }
                    }
                    compared += 1;
                }
            }
        }
        assert_eq!(compared, 100);
    }

    /// Every pixel of a box of 40 x 40 with a grip on the right or the left.
    #[test]
    fn the_grip_has_the_recorded_pixels_at_fractional_scales() {
        let record = read_fixture("mac-scrollbars-v1/grips.json");
        let mut compared = 0;
        for (kind, look) in [
            ("classic", ScrollBarLook::MacClassic),
            ("overlay", ScrollBarLook::MacOverlay),
        ] {
            for scale in ["1", "1.1", "1.25", "1.5", "1.75", "2"] {
                let grips = record.get(kind).and_then(|kind| kind.get(scale)).unwrap();
                let grips = grips.get("grips").unwrap();
                for (direction, on_left) in [("ltr", false), ("rtl", true)] {
                    let recorded = pixels(grips.get(direction).unwrap());
                    let size = recorded.len() as i32;
                    let mut surface = surfaces::raster_n32_premul((size, size)).unwrap();
                    surface.canvas().clear(Color::from_rgb(0xee, 0xee, 0xee));
                    let mut doc = Document::new();
                    doc.set_zoom(
                        div_geometry::RasterConfiguration::default(),
                        scale.parse().unwrap(),
                    );
                    doc.set_scroll_bar_look(look);
                    let side = if on_left { 0.0 } else { size as f32 };
                    let corner = corner_at(&doc, (side, size as f32), on_left);
                    paint(surface.canvas(), &doc, corner, on_left, 1.0);
                    let found = surface.image_snapshot();
                    let found = found.peek_pixels().unwrap();
                    for (y, row) in recorded.iter().enumerate() {
                        assert_eq!(row.len() as i32, size);
                        for (x, &wanted) in row.iter().enumerate() {
                            let found = found.get_color((x as i32, y as i32)).r();
                            assert!(
                                found.abs_diff(wanted) <= 1,
                                "{kind} {direction} at {scale}, ({x}, {y}): {found}, not {wanted}"
                            );
                        }
                    }
                    compared += 1;
                }
            }
        }
        assert_eq!(compared, 24);
    }

    /// The red of a picture in `[count, row]`, of `[count, "rrggbb"]`.
    fn pixels(rows: &Json) -> Vec<Vec<u8>> {
        fn runs(list: &Json) -> impl Iterator<Item = (usize, &Json)> {
            list.as_array().unwrap().iter().map(|run| {
                let [count, value] = run.as_array().unwrap() else {
                    panic!("not a run");
                };
                (count.as_f64().unwrap() as usize, value)
            })
        }
        runs(rows)
            .flat_map(|(count, row)| {
                let row: Vec<u8> = runs(row)
                    .flat_map(|(count, color)| {
                        let red = &color.as_str().unwrap()[..2];
                        std::iter::repeat_n(u8::from_str_radix(red, 16).unwrap(), count)
                    })
                    .collect();
                std::iter::repeat_n(row, count)
            })
            .collect()
    }
}
