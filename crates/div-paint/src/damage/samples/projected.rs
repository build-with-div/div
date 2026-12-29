//! A perspective transform magnifies differences between glyph masks and
//! outlines. Find the projected ink, rather than projecting the font-wide
//! bounding box of the blob, which can reach behind the camera.
use super::{with_observer, ComputedStyle, Matrix, PaintCanvas, Rect, Samples};
use div_text::shaping::ShapeResult;

pub(crate) fn projected_text(
    canvas: &dyn PaintCanvas,
    device: &Matrix,
    shape: &ShapeResult,
    origin: (f32, f32),
    style: &ComputedStyle,
) {
    if !device.has_perspective() {
        return;
    }
    with_observer(canvas.raw_tracking_target(), |observer| {
        // Allow for subpixel positioning and stroke outside the glyph.
        let room = 1. + style.text_stroke_width.value().max(0.) * 0.5;
        let mut x = origin.0;
        let mut bounds = Rect::new_empty();
        let mut glyphs = Vec::new();
        for run in &shape.runs {
            glyphs.resize(run.glyphs.len(), Rect::new_empty());
            run.font_data
                .sk_font()
                .get_bounds(&run.glyphs, &mut glyphs, None);
            for ((ink, &(dx, dy)), &advance) in glyphs.iter().zip(&run.offsets).zip(&run.advances) {
                if !ink.is_empty() {
                    let local = ink
                        .with_offset((x + dx, origin.1 + dy))
                        .with_outset((room, room));
                    let Some(mapped) = project(device, local) else {
                        // Leave a run crossing the camera plane to Ganesh.
                        return;
                    };
                    bounds.join(mapped);
                }
                x += advance;
            }
        }
        if !bounds.is_empty() {
            observer.chunks.samples.push(Samples::ProjectedText(bounds));
        }
    });
}

fn project(matrix: &Matrix, r: Rect) -> Option<Rect> {
    // Homogeneous w is linear over the rectangle. Its minimum is at
    // one of the four corners.
    let w = (matrix[6] * r.left).min(matrix[6] * r.right)
        + (matrix[7] * r.top).min(matrix[7] * r.bottom)
        + matrix[8];
    if !w.is_finite() || w <= 0. {
        return None;
    }
    let mapped = matrix.map_rect(r).0;
    mapped.is_finite().then_some(mapped)
}

#[test]
fn projection_excludes_the_horizon() {
    let mut m = Matrix::default();
    m.set_persp_x(-0.125);
    let front = Rect::from_xywh(0., 0., 4., 3.);
    assert_eq!(project(&m, front), Some(Rect::from_wh(8., 6.)));
    assert!(project(&m, front.with_offset((4., 0.))).is_none());
    assert!(project(&m, front.with_offset((6., 0.))).is_none());
    assert!(project(&m, front.with_offset((10., 0.))).is_none());
}
