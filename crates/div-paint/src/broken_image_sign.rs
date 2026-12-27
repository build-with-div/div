//! Vector artwork for the failed-image slot. The caller owns fallback layout.

use skia_safe::{Canvas, ClipOp, Color, Paint, PaintCap, PaintStyle, PathBuilder, Rect};

const INK: Color = Color::from_rgb(42, 52, 64);
const PAPER: Color = Color::from_rgb(241, 245, 249);

/// Draw a picture frame with a break across its mountain line.
pub(crate) fn draw(canvas: &Canvas, bounds: Rect, opacity: f32) {
    if bounds.is_empty() || opacity <= 0.0 {
        return;
    }
    let _restore = skia_safe::AutoCanvasRestore::guard(canvas, true);
    canvas.clip_rect(bounds, ClipOp::Intersect, true);
    if opacity < 1.0 {
        canvas.save_layer_alpha_f(bounds, opacity);
    }

    let x = |fraction: f32| bounds.left + bounds.width() * fraction;
    let y = |fraction: f32| bounds.top + bounds.height() * fraction;
    let matrix = canvas.local_to_device_as_3x3();
    let snap = |rect: Rect| {
        if matrix.is_scale_translate() && matrix.scale_x() > 0.0 && matrix.scale_y() > 0.0 {
            let axis = |edge: f32, scale: f32, offset: f32| {
                ((edge * scale + offset).round() - offset) / scale
            };
            Rect::from_ltrb(
                axis(rect.left, matrix.scale_x(), matrix.translate_x()),
                axis(rect.top, matrix.scale_y(), matrix.translate_y()),
                axis(rect.right, matrix.scale_x(), matrix.translate_x()),
                axis(rect.bottom, matrix.scale_y(), matrix.translate_y()),
            )
        } else {
            rect
        }
    };
    let plate = |inset_x, inset_y| {
        snap(Rect::from_ltrb(
            x(inset_x),
            y(inset_y),
            x(1.0 - inset_x),
            y(1.0 - inset_y),
        ))
    };
    let mut paint = Paint::default();
    paint.set_anti_alias(true);
    // Two contrasting flat tones keep the frame legible on either a dark
    // or a light surface. The light plate also defines the gap in the line.
    paint.set_color(INK);
    canvas.draw_rect(plate(1.0 / 16.0, 2.0 / 16.0), &paint);
    paint.set_color(PAPER);
    canvas.draw_rect(plate(2.0 / 16.0, 3.0 / 16.0), &paint);

    paint.set_color(INK);
    paint.set_style(PaintStyle::Stroke);
    paint.set_stroke_width(bounds.width().min(bounds.height()) * 1.5 / 16.0);
    paint.set_stroke_cap(PaintCap::Round);
    paint.set_stroke_join(skia_safe::PaintJoin::Round);
    let mut ridge = PathBuilder::new();
    ridge
        .move_to((x(3.5 / 16.0), y(10.5 / 16.0)))
        .line_to((x(6.0 / 16.0), y(7.5 / 16.0)))
        .line_to((x(8.0 / 16.0), y(9.5 / 16.0)))
        .line_to((x(10.5 / 16.0), y(6.0 / 16.0)))
        .line_to((x(12.5 / 16.0), y(8.0 / 16.0)));
    canvas.draw_path(&ridge.detach(), &paint);

    paint.set_color(PAPER);
    paint.set_stroke_width(bounds.width().min(bounds.height()) * 2.0 / 16.0);
    canvas.draw_line(
        (x(4.0 / 16.0), y(12.0 / 16.0)),
        (x(12.0 / 16.0), y(4.0 / 16.0)),
        &paint,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use skia_safe::{surfaces, AlphaType, ColorType, IRect, ImageInfo, RoundOut};

    #[test]
    fn broken_image_sign_stays_inside_its_slot_at_every_scale() {
        const SIZE: usize = 56;
        let rgba = |color: Color| [color.r(), color.g(), color.b(), color.a()];
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for background in [Color::WHITE, Color::BLACK] {
                let mut surface = surfaces::raster_n32_premul((SIZE as i32, SIZE as i32)).unwrap();
                let canvas = surface.canvas();
                canvas.clear(background);
                canvas.scale((scale, scale));
                let bounds = Rect::from_xywh(7.0, 9.0, 16.0, 16.0);
                let device = canvas.local_to_device_as_3x3().map_rect(bounds).0;
                draw(canvas, bounds, 1.0);

                let info = ImageInfo::new(
                    (SIZE as i32, SIZE as i32),
                    ColorType::RGBA8888,
                    AlphaType::Premul,
                    None,
                );
                let mut pixels = vec![0; SIZE * SIZE * 4];
                assert!(surface.read_pixels(&info, &mut pixels, SIZE * 4, (0, 0)));
                let mut ink = 0;
                let mut paper = 0;
                let slot: IRect = device.round_out();
                for (i, pixel) in pixels.chunks_exact(4).enumerate() {
                    let (x, y) = ((i % SIZE) as i32, (i / SIZE) as i32);
                    if x < slot.left || y < slot.top || x >= slot.right || y >= slot.bottom {
                        assert_eq!(pixel, rgba(background), "scale {scale}, pixel {x},{y}");
                    } else {
                        ink += usize::from(pixel == rgba(INK));
                        paper += usize::from(pixel == rgba(PAPER));
                    }
                }
                assert!(ink > 0 && paper > 0, "missing sign at scale {scale}");
            }
        }
    }
}
