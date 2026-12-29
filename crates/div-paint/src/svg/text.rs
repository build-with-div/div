//! Paint seam for SVG text in the document tree. Layout consumes DOM text
//! and computed styles; painting reuses the SVG tree's transforms and effects.

mod layout;

use div_style::Visibility;
use div_svg::glyph_paint::glyph_paint;
use div_svg::{Matrix, Rect};

use super::bounds::{map_rect, union};
use super::embedded::axis_scales;
use super::{style::Viewport, to_sk_matrix, Canvas, Element, Painter, Space};

impl<'a> Painter<'a> {
    pub(super) fn text(&self, canvas: &Canvas, element: &Element<'a>, ctm: &Matrix, space: Space) {
        canvas.save();
        self.enter(canvas, ctm, space);
        // Use a single physical strike size, leaving anisotropy and rotation
        // in the canvas transform. Keep the advance in SVG user units. The
        // canvas counts device pixels, except in the recording of a pattern
        // or a mask, whose units have a size of their own on the device.
        let device_matrix = || {
            let mut matrix = canvas.local_to_device_as_3x3();
            matrix.post_scale(self.recording_scale.get(), None);
            matrix
        };
        // The mean square is taken in f64: a uniform scale must come out as
        // itself, since a strike a rounding error smaller has other masks.
        let (x, y) = axis_scales(&device_matrix());
        let scale = ((f64::from(x).powi(2) + f64::from(y).powi(2)) / 2.0).sqrt() as f32;
        let scale = scale.clamp(0.001, 1024.0);
        if scale.is_finite() {
            let pieces = self.layout_text(element, space.viewport, scale);
            let bounds = pieces
                .iter()
                .map(|p| map_rect(&p.transform, p.cell))
                .reduce(union);
            let inverse_scale = Matrix::scale(1.0 / f64::from(scale), 1.0 / f64::from(scale));
            let mut layers = Vec::new();
            for piece in pieces {
                if *piece.owner.props.visibility != Visibility::Visible {
                    continue;
                }
                let common = layers
                    .iter()
                    .zip(piece.opacity.iter())
                    .take_while(|(active, (node, _))| *active == node)
                    .count();
                for _ in layers.drain(common..) {
                    canvas.restore();
                }
                for &(node, opacity) in &piece.opacity[common..] {
                    canvas.save_layer_alpha_f(None, opacity);
                    layers.push(node);
                }
                let transform = piece.transform.then_apply(&inverse_scale);
                canvas.save();
                canvas.concat(&to_sk_matrix(&transform));
                let style = self.paint_style(&piece.owner, space);
                if let Some(blob) = piece.shape.to_text_blob_on_layer(
                    None,
                    div_text::shaping::TextRasterPolicy::Skia,
                    1.0,
                    Some(&device_matrix()),
                    crate::paint_record::allows_lcd_masks(canvas.raw_tracking_target()),
                ) {
                    for layer in style.paint_order.0 {
                        if let Some(paint) = glyph_paint(&style, layer, bounds, &transform, scale) {
                            canvas.draw_text_blob(&blob, (0.0, 0.0), &paint);
                        }
                    }
                }
                canvas.restore();
            }
            for _ in layers {
                canvas.restore();
            }
        }
        canvas.restore();
    }

    pub(super) fn text_bounds(
        &self,
        element: &Element<'a>,
        viewport: Viewport,
        stroke: bool,
    ) -> Option<Rect> {
        self.layout_text(element, viewport, 1.0)
            .iter()
            .map(|p| {
                let mut cell = p.cell;
                if stroke && *p.owner.props.stroke != div_style::SvgPaintValue::None {
                    let outset = self.stroke_width(&p.owner, viewport) / 2.0;
                    cell.x -= outset;
                    cell.y -= outset;
                    cell.width += outset * 2.0;
                    cell.height += outset * 2.0;
                }
                map_rect(&p.transform, cell)
            })
            .reduce(union)
    }
}
