//! `drawImage`, `imageSmoothingEnabled`, `imageSmoothingQuality` and
//! `createPattern` (see [`crate::image`]).
//!
//! Upstream files (Chromium 147.0.7727.50, BSD-3-Clause):
//! `third_party/blink/renderer/modules/canvas/canvas2d/canvas_2d_recorder_context.cc`
//! and `cc/paint/paint_op.cc`.

use skia_safe::{
    canvas::{SaveLayerRec, SrcRectConstraint},
    Canvas, ClipOp, Matrix, Paint, Picture, Rect,
};

use super::{adjust_rect, CanvasRenderingContext2D, ImageType};
use crate::image::{
    clip_rects_to_image_rect, decode_for_draw, sampling, scaling_operation, CanvasImage,
    CanvasPattern, FilterQuality, ImageKind, ImageSmoothingQuality, PatternRepetition, RectF,
};
use crate::math::clamp_to_f32;
use crate::state::PaintType;
use crate::style::CanvasStyle;
use crate::CanvasError;

impl CanvasRenderingContext2D {
    /// This canvas as a `CanvasImageSource` for another draw (or its own):
    /// its bitmap now. An `InvalidStateError` for an empty canvas.
    pub fn image_source(&mut self) -> Result<CanvasImage, CanvasError> {
        if self.width <= 0 || self.height <= 0 {
            return Err(CanvasError::InvalidState);
        }
        self.ensure_backing();
        CanvasImage::from_bitmap(self.surface.image_snapshot()).ok_or(CanvasError::InvalidState)
    }

    /// `drawImage(image, dx, dy)`: the image at its own size.
    pub fn draw_image(&mut self, image: &CanvasImage, dx: f64, dy: f64) {
        let (w, h) = image.size();
        let (w, h) = (f64::from(w), f64::from(h));
        self.draw_image_sub(image, 0.0, 0.0, w, h, dx, dy, w, h);
    }

    /// `drawImage(image, dx, dy, dw, dh)`.
    pub fn draw_image_scaled(&mut self, image: &CanvasImage, dx: f64, dy: f64, dw: f64, dh: f64) {
        let (w, h) = image.size();
        let (w, h) = (f64::from(w), f64::from(h));
        self.draw_image_sub(image, 0.0, 0.0, w, h, dx, dy, dw, dh);
    }

    /// `drawImage(image, sx, sy, sw, sh, dx, dy, dw, dh)`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_image_sub(
        &mut self,
        image: &CanvasImage,
        sx: f64,
        sy: f64,
        sw: f64,
        sh: f64,
        dx: f64,
        dy: f64,
        dw: f64,
        dh: f64,
    ) {
        // `GetOrCreatePaintCanvas` comes first, so even a call that draws
        // nothing creates the backing.
        self.ensure_backing();
        if ![sx, sy, sw, sh, dx, dy, dw, dh]
            .iter()
            .all(|v| v.is_finite())
        {
            return;
        }
        let (sx, sy, sw, sh) = adjust_rect(sx, sy, sw, sh);
        let (dx, dy, dw, dh) = adjust_rect(dx, dy, dw, dh);
        let mut src = RectF::new(
            clamp_to_f32(sx),
            clamp_to_f32(sy),
            clamp_to_f32(sw),
            clamp_to_f32(sh),
        );
        let mut dst = RectF::new(
            clamp_to_f32(dx),
            clamp_to_f32(dy),
            clamp_to_f32(dw),
            clamp_to_f32(dh),
        );
        if dw == 0.0 || dh == 0.0 || sw == 0.0 || sh == 0.0 {
            return;
        }
        let (width, height) = image.size();
        let bounds = RectF::new(0.0, 0.0, width, height);
        clip_rects_to_image_rect(bounds, &mut src, &mut dst);
        if src.is_empty() {
            return;
        }
        let image_type = if image.is_opaque() {
            ImageType::Opaque
        } else {
            ImageType::NonOpaque
        };
        let quality = self.state().filter_quality();
        let picture = image.clone();
        let (src, dst) = (src.to_skia(), dst.to_skia());
        let bounds = (dst.left, dst.top, dst.width(), dst.height());
        self.draw_typed(
            bounds,
            PaintType::Image,
            image_type,
            move |canvas, paint| {
                draw_image_internal(canvas, &picture, &src, &dst, quality, paint);
            },
        );
    }

    pub fn image_smoothing_enabled(&self) -> bool {
        self.state().image_smoothing_enabled
    }

    pub fn set_image_smoothing_enabled(&mut self, enabled: bool) {
        self.state_mut().image_smoothing_enabled = enabled;
    }

    pub fn image_smoothing_quality(&self) -> &'static str {
        self.state().image_smoothing_quality.as_str()
    }

    /// Sets `imageSmoothingQuality`; an unknown keyword is ignored.
    pub fn set_image_smoothing_quality(&mut self, quality: &str) {
        if let Some(quality) = ImageSmoothingQuality::parse(quality) {
            self.state_mut().image_smoothing_quality = quality;
        }
    }

    /// `createPattern(image, repetition)`: a `SyntaxError` for an unknown
    /// repetition.
    pub fn create_pattern(
        &self,
        image: &CanvasImage,
        repetition: &str,
    ) -> Result<CanvasPattern, CanvasError> {
        let repetition = PatternRepetition::parse(repetition)?;
        Ok(CanvasPattern::new(image.clone(), repetition))
    }

    /// `fillStyle = pattern`.
    pub fn set_fill_pattern(&mut self, pattern: &CanvasPattern) {
        self.state_mut().fill_style = CanvasStyle::Pattern(pattern.clone());
    }

    /// `strokeStyle = pattern`.
    pub fn set_stroke_pattern(&mut self, pattern: &CanvasPattern) {
        self.state_mut().stroke_style = CanvasStyle::Pattern(pattern.clone());
    }
}

/// `DrawImageInternal` for a bitmap. A paint with an image filter (a
/// non-opaque image's shadow) draws through a layer in device space.
fn draw_image_internal(
    canvas: &Canvas,
    image: &CanvasImage,
    src: &Rect,
    dst: &Rect,
    quality: FilterQuality,
    paint: &Paint,
) {
    // `DrawImageRectOp::RasterWithFlags`: the image, source rectangle and
    // sampling the raster uses.
    let matrix = Matrix::concat(
        &canvas.local_to_device().to_m33(),
        &Matrix::rect_2_rect(src, dst, skia_safe::matrix::ScaleToFit::Fill).unwrap_or_default(),
    );
    let bitmap = match image.kind() {
        ImageKind::Bitmap(bitmap) => Some((
            bitmap.clone(),
            *src,
            sampling(quality, scaling_operation(&matrix)),
        )),
        ImageKind::Decoded(image) => {
            let Some(decoded) = decode_for_draw(image, src, &matrix, quality) else {
                return;
            };
            let adjusted = decoded.adjust_src(src);
            Some((decoded.image, adjusted, decoded.sampling))
        }
        ImageKind::Vector(_) => None,
    };
    let save = canvas.save();
    let mut image_paint = paint.clone();
    if let Some(filter) = paint.image_filter() {
        let ctm = canvas.local_to_device();
        let Some(inverse) = ctm.invert() else {
            canvas.restore_to_count(save);
            return;
        };
        let (bounds, _) = ctm.to_m33().map_rect(dst);
        if !bounds.is_finite() {
            canvas.restore_to_count(save);
            return;
        }
        canvas.concat_44(&inverse);
        let mut layer = Paint::default();
        layer.set_blend_mode(paint.blend_mode_or(skia_safe::BlendMode::SrcOver));
        layer.set_image_filter(filter);
        canvas.save_layer(&SaveLayerRec::default().bounds(&bounds).paint(&layer));
        canvas.concat_44(&ctm);
        image_paint.set_blend_mode(skia_safe::BlendMode::SrcOver);
        image_paint.set_image_filter(None);
    }
    if let Some((bitmap, src, sampling)) = &bitmap {
        image_paint.set_anti_alias(
            paint.is_anti_alias() && should_antialias(&canvas.local_to_device().to_m33(), dst),
        );
        canvas.draw_image_rect_with_sampling_options(
            bitmap,
            Some((src, SrcRectConstraint::Fast)),
            dst,
            *sampling,
            &image_paint,
        );
    } else if let ImageKind::Vector(picture) = image.kind() {
        draw_vector_image(canvas, picture, src, dst, &image_paint);
    }
    canvas.restore_to_count(save);
}

/// Draws `src` of an SVG image's picture into `dst`, clipped to it. The
/// picture is one object for the paint's alpha and blend mode.
fn draw_vector_image(canvas: &Canvas, picture: &Picture, src: &Rect, dst: &Rect, paint: &Paint) {
    let Some(matrix) = Matrix::rect_2_rect(src, dst, skia_safe::matrix::ScaleToFit::Fill) else {
        return;
    };
    canvas.clip_rect(dst, ClipOp::Intersect, true);
    if paint.alpha_f() < 1.0 || !paint.is_src_over() {
        canvas.save_layer(&SaveLayerRec::default().bounds(dst).paint(paint));
    }
    canvas.concat(&matrix);
    canvas.draw_picture(picture, None, None);
}

/// `ShouldDrawImageAntialiased`: always under a rotation or skew, otherwise
/// only for a destination under one device pixel wide or high.
fn should_antialias(ctm: &Matrix, dst: &Rect) -> bool {
    if !ctm.rect_stays_rect() {
        return true;
    }
    let (width_expansion, height_expansion) =
        if ctm.get_type().contains(skia_safe::matrix::TypeMask::AFFINE) {
            (ctm.skew_y(), ctm.skew_x())
        } else {
            (ctm.scale_x(), ctm.scale_y())
        };
    dst.width() * width_expansion.abs() < 1.0 || dst.height() * height_expansion.abs() < 1.0
}
