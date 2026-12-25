//! Shared SVG paint-server and stroke setup for independently laid out glyphs.

use crate::paint::{prepare_paint, setup_stroke, PaintLayer, SvgPaintStyle};
use crate::{Matrix, Rect};
use skia_safe::Paint;

/// Creates the paint for a glyph draw under `glyph_to_user`, using the
/// enclosing text element's fill box for object-bounding-box paint servers.
/// `font_scale` is the number of glyph-space units in one SVG user unit.
pub fn glyph_paint(
    style: &SvgPaintStyle,
    layer: PaintLayer,
    reference_box: Option<Rect>,
    glyph_to_user: &Matrix,
    font_scale: f32,
) -> Option<Paint> {
    let (source, opacity) = match layer {
        PaintLayer::Fill if style.has_fill() => (&style.fill, style.fill_opacity),
        PaintLayer::Stroke if style.has_visible_stroke() => (&style.stroke, style.stroke_opacity),
        _ => return None,
    };
    let user_to_glyph = glyph_to_user.inverse()?;
    let mut paint = prepare_paint(source, opacity, reference_box, Some(&user_to_glyph))?;
    paint.set_anti_alias(true);
    if layer == PaintLayer::Stroke {
        let mut stroke = style.stroke_style.clone();
        stroke.width *= font_scale;
        setup_stroke(&stroke, font_scale, &mut paint);
    }
    Some(paint)
}
