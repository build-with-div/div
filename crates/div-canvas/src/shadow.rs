//! Canvas shadows: the `shadowColor`, `shadowBlur`, `shadowOffsetX` and
//! `shadowOffsetY` state, and the shadow pass that every drawing operation
//! runs before its foreground (HTML Standard §4.12.5.1.15, "Shadows", and
//! §4.12.5.1.20, "Drawing model").
//!
//! Upstream files (Chromium 147.0.7727.50, BSD-3-Clause):
//! `third_party/blink/renderer/modules/canvas/canvas2d/canvas_rendering_context_2d_state.cc`,
//! `third_party/blink/renderer/modules/canvas/canvas2d/canvas_rendering_context_2d_state.h`,
//! `third_party/blink/renderer/modules/canvas/canvas2d/canvas_2d_recorder_context.h`,
//! `third_party/blink/renderer/platform/graphics/draw_looper_builder.cc`,
//! `cc/paint/draw_looper.cc`, `cc/paint/draw_looper.h`, `cc/paint/paint_filter.cc`,
//! `cc/paint/paint_flags.h`,
//! `ui/gfx/geometry/rect_f.cc`, `ui/gfx/geometry/rect_f.h` and
//! `ui/gfx/geometry/size_f.h`.

use div_style::Color;
use skia_safe::{
    color_filters, image_filters, BlendMode, BlurStyle, Canvas, Color4f, ColorSpace, ImageFilter,
    MaskFilter, Paint,
};

use crate::math::clamp_to_f32;

const NO_CROP: image_filters::CropRect = image_filters::CropRect::NO_CROP_RECT;

/// One state entry's shadow. Each value is stored in single precision, as the
/// attributes read back.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shadow {
    pub offset_x: f32,
    pub offset_y: f32,
    pub blur: f32,
    pub color: Color,
}

impl Default for Shadow {
    /// No offset, no blur and transparent black.
    fn default() -> Self {
        Self {
            offset_x: 0.0,
            offset_y: 0.0,
            blur: 0.0,
            color: Color::TRANSPARENT,
        }
    }
}

/// What a draw paints of its shadow and its shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShadowPass {
    /// The shadow, then the shape over it.
    ShadowAndForeground,
    /// The shadow alone (the first of a composited draw's two passes).
    ShadowOnly,
}

impl Shadow {
    /// Whether a draw casts a shadow: the colour is not transparent, and the
    /// blur or an offset is non-zero.
    pub fn should_draw(&self) -> bool {
        self.color.a != 0.0 && (self.blur != 0.0 || self.offset_x != 0.0 || self.offset_y != 0.0)
    }

    /// Whether the colour is fully transparent.
    pub fn is_transparent(&self) -> bool {
        self.color.a == 0.0
    }

    /// The blur's standard deviation: half of `shadowBlur`.
    fn sigma(&self) -> f32 {
        self.blur * 0.5
    }

    /// `shadowOffsetX`, `shadowOffsetY` and `shadowBlur` setters: the new
    /// value, or `None` to leave the attribute unchanged.
    pub fn offset_value(current: f32, value: f64) -> Option<f32> {
        if !value.is_finite() || f64::from(current) == value {
            return None;
        }
        Some(clamp_to_f32(value))
    }

    /// See [`Shadow::offset_value`]; a negative blur is also ignored.
    pub fn blur_value(current: f32, value: f64) -> Option<f32> {
        if value < 0.0 {
            return None;
        }
        Self::offset_value(current, value)
    }

    /// Draws `draw` with `paint` for `pass`: the shadow layer first, then,
    /// for [`ShadowPass::ShadowAndForeground`], the unchanged shape. Call only
    /// when [`Shadow::should_draw`] holds.
    pub fn draw(
        &self,
        canvas: &Canvas,
        paint: &Paint,
        pass: ShadowPass,
        draw: &impl Fn(&Canvas, &Paint),
    ) {
        let save = canvas.save();
        let mut shadow_paint = paint.clone();
        let sigma = self.sigma();
        if sigma > 0.0 {
            // The blur ignores the transform.
            shadow_paint.set_mask_filter(MaskFilter::blur(BlurStyle::Normal, sigma, false));
        }
        let color = Color4f::new(self.color.r, self.color.g, self.color.b, self.color.a);
        shadow_paint.set_color_filter(color_filters::blend_with_color_space(
            color,
            ColorSpace::new_srgb(),
            BlendMode::SrcIn,
        ));
        // The offset is in canvas pixels, after the transform.
        let mut matrix = canvas.local_to_device();
        matrix.post_translate(self.offset_x, self.offset_y, None);
        canvas.set_matrix(&matrix);
        draw(canvas, &shadow_paint);
        canvas.restore_to_count(save);
        if pass == ShadowPass::ShadowAndForeground {
            let save = canvas.save();
            draw(canvas, paint);
            canvas.restore_to_count(save);
        }
    }

    /// The drop-shadow image filter that casts this shadow from a non-opaque
    /// image: the shadow alone, or with the image over it (`foreground`). The
    /// offset and blur are in the layer's device pixels, and the colour is
    /// rounded to 8 bits a channel (`DropShadowPaintFilter`, `cc/paint/paint_filter.cc`).
    pub fn image_filter(&self, foreground: bool) -> Option<ImageFilter> {
        let sigma = self.sigma();
        let color = Color4f::from(
            Color4f::new(self.color.r, self.color.g, self.color.b, self.color.a).to_color(),
        );
        let offset = (self.offset_x, self.offset_y);
        if foreground {
            image_filters::drop_shadow(
                offset,
                (sigma, sigma),
                color,
                None::<ColorSpace>,
                None::<ImageFilter>,
                NO_CROP,
            )
        } else {
            image_filters::drop_shadow_only(
                offset,
                (sigma, sigma),
                color,
                None::<ColorSpace>,
                None::<ImageFilter>,
                NO_CROP,
            )
        }
    }

    /// The device rectangle a draw may touch: `rect` (the shape's transformed
    /// bounds as x, y, width and height) joined with the shadow's rectangle
    /// when the shadow colour is not transparent.
    pub fn inflate_dirty_rect(&self, rect: (f32, f32, f32, f32)) -> (f32, f32, f32, f32) {
        let canvas_rect = RectF::new(rect.0, rect.1, rect.2, rect.3);
        if self.is_transparent() {
            return canvas_rect.xywh();
        }
        let mut shadow_rect = canvas_rect;
        shadow_rect.x += self.offset_x;
        shadow_rect.y += self.offset_y;
        shadow_rect.outset(self.blur);
        canvas_rect.union(&shadow_rect).xywh()
    }
}

/// A float rectangle whose width and height are never negative or trivially
/// small, with the float arithmetic of the dirty-rectangle computation.
#[derive(Clone, Copy, Debug)]
struct RectF {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

/// Sizes at or below this are zero.
const TRIVIAL: f32 = 8.0 * f32::EPSILON;

fn clamp_size(value: f32) -> f32 {
    if value > TRIVIAL {
        value
    } else {
        0.0
    }
}

fn next_size(value: f32) -> f32 {
    let value = value.max(TRIVIAL);
    // The next float towards infinity; `value` is positive and finite here.
    f32::from_bits(value.to_bits() + 1)
}

impl RectF {
    fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width: clamp_size(width),
            height: clamp_size(height),
        }
    }

    fn xywh(&self) -> (f32, f32, f32, f32) {
        (self.x, self.y, self.width, self.height)
    }

    fn is_empty(&self) -> bool {
        self.width == 0.0 || self.height == 0.0
    }

    fn right(&self) -> f32 {
        self.x + self.width
    }

    fn bottom(&self) -> f32 {
        self.y + self.height
    }

    /// Grows each side by `outset`.
    fn outset(&mut self, outset: f32) {
        let inset = -outset;
        self.x += inset;
        self.y += inset;
        self.width = clamp_size(self.width - (inset + inset));
        self.height = clamp_size(self.height - (inset + inset));
    }

    /// The smallest rectangle containing both; an empty one adds nothing.
    fn union(&self, other: &RectF) -> RectF {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        let right = self.right().max(other.right());
        let bottom = self.bottom().max(other.bottom());
        let mut result = RectF::new(x, y, right - x, bottom - y);
        // Rounding may leave the right or bottom edge short of the union's.
        if result.right() < right && result.width < f32::MAX {
            result.width = next_size(result.width);
        }
        if result.bottom() < bottom && result.height < f32::MAX {
            result.height = next_size(result.height);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::{RectF, Shadow};

    #[test]
    fn setters_ignore_non_finite_and_unchanged_values() {
        assert_eq!(Shadow::offset_value(0.0, f64::NAN), None);
        assert_eq!(Shadow::offset_value(0.0, f64::INFINITY), None);
        assert_eq!(Shadow::offset_value(0.0, -0.0), None);
        assert_eq!(Shadow::offset_value(0.0, 1e40), Some(f32::MAX));
        assert_eq!(Shadow::blur_value(0.0, -0.5), None);
        assert_eq!(Shadow::blur_value(2.0, 0.1), Some(0.1));
    }

    #[test]
    fn union_with_an_empty_rect_is_the_other_rect() {
        let empty = RectF::new(5.0, 5.0, 0.0, 10.0);
        let full = RectF::new(1.0, 2.0, 3.0, 4.0);
        assert_eq!(empty.union(&full).xywh(), (1.0, 2.0, 3.0, 4.0));
        assert_eq!(full.union(&empty).xywh(), (1.0, 2.0, 3.0, 4.0));
    }
}
