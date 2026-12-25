//! `CanvasImageSource`, `CanvasPattern` and image smoothing.
//!
//! `drawImage`'s rectangle clipping and anti-aliasing rule and the sampling
//! each smoothing quality selects. A decoded image reaches the raster as a
//! decode cache gives it: pre-scaled to a mip level, then sampled
//! bilinearly whatever the smoothing quality. A canvas's own bitmap is drawn
//! directly with the quality's sampling.
//!
//! Upstream files (Chromium 147.0.7727.50, BSD-3-Clause):
//! `third_party/blink/renderer/modules/canvas/canvas2d/canvas_2d_recorder_context.cc`,
//! `third_party/blink/renderer/modules/canvas/canvas2d/canvas_rendering_context_2d_state.cc`,
//! `cc/paint/paint_flags.cc`, `cc/paint/paint_flags.h`, `cc/paint/paint_op.cc`,
//! `cc/paint/paint_shader.cc`, `cc/paint/draw_image.cc`,
//! `cc/tiles/software_image_decode_cache.cc`,
//! `cc/tiles/software_image_decode_cache_utils.cc`, `cc/tiles/mipmap_util.cc`,
//! `ui/gfx/geometry/rect_f.cc`, `ui/gfx/geometry/rect_f.h` and
//! `ui/gfx/geometry/size_f.h`.

use std::cell::RefCell;
use std::rc::Rc;

use skia_safe::{
    image::CachingHint, images, matrix::TypeMask, AlphaType, ColorType, CubicResampler, Data,
    FilterMode, IRect, Image, ImageInfo, Matrix, MipmapMode, Pixmap, Rect, SamplingOptions, Shader,
    TileMode,
};

use crate::affine::AffineTransform;
use crate::path2d::DomMatrix2DInit;
use crate::CanvasError;

/// A `CanvasImageSource`: a decoded bitmap, from an image file or another
/// canvas. Clones share the pixels.
#[derive(Clone)]
pub struct CanvasImage {
    image: Image,
    /// Decoded from a file, so drawn through the decode cache.
    decoded: bool,
}

impl CanvasImage {
    /// The image as it is. `None` for an empty one.
    pub fn new(image: Image) -> Option<Self> {
        (image.width() > 0 && image.height() > 0).then_some(Self {
            image,
            decoded: false,
        })
    }

    /// Decodes an encoded image (PNG, JPEG, GIF, WebP, BMP or ICO): its first
    /// frame, decoded now. `None` if the bytes do not decode, which is an
    /// `HTMLImageElement` in the broken state. Whether it is opaque follows
    /// the file's colour type, not its pixels: an RGBA PNG whose pixels are
    /// all opaque is still drawn as a non-opaque image, as in Chromium.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let deferred = Image::from_encoded(Data::new_copy(bytes))?;
        let image = deferred.make_raster_image(None, CachingHint::Allow)?;
        let mut image = Self::new(image)?;
        image.decoded = true;
        Some(image)
    }

    /// Whether the image came from [`CanvasImage::decode`].
    pub fn is_decoded(&self) -> bool {
        self.decoded
    }

    pub fn width(&self) -> i32 {
        self.image.width()
    }

    pub fn height(&self) -> i32 {
        self.image.height()
    }

    /// The pixels.
    pub fn image(&self) -> &Image {
        &self.image
    }

    /// `CanvasImageSource::IsOpaque`: the bitmap has no alpha, so a shadow can
    /// be drawn with the shape's draw looper instead of a drop-shadow filter.
    pub fn is_opaque(&self) -> bool {
        self.image.is_opaque()
    }

    /// The image as a PNG file, as `toBlob` and `toDataURL` encode a canvas
    /// by default: its pixels without premultiplied alpha. The pixels decode
    /// to Chromium's, but the file's bytes (compression, chunks) may differ.
    pub fn encode_png(&self) -> Option<Vec<u8>> {
        skia_safe::png_encoder::encode_image(
            None,
            &self.image,
            &skia_safe::png_encoder::Options::default(),
        )
        .map(|data| data.as_bytes().to_vec())
    }
}

/// `ImageSmoothingQuality`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ImageSmoothingQuality {
    #[default]
    Low,
    Medium,
    High,
}

impl ImageSmoothingQuality {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "low" => Some(Self::Low),
            "medium" => Some(Self::Medium),
            "high" => Some(Self::High),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

/// `cc::PaintFlags::FilterQuality`: `None` when smoothing is off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FilterQuality {
    None,
    Low,
    Medium,
    High,
}

impl FilterQuality {
    pub fn new(enabled: bool, quality: ImageSmoothingQuality) -> Self {
        match (enabled, quality) {
            (false, _) => Self::None,
            (true, ImageSmoothingQuality::Low) => Self::Low,
            (true, ImageSmoothingQuality::Medium) => Self::Medium,
            (true, ImageSmoothingQuality::High) => Self::High,
        }
    }
}

/// `cc::PaintFlags::ScalingOperation`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScalingOperation {
    Unknown,
    Upscale,
}

/// `MatrixToScalingOperation`: an upscale when both decomposed scales exceed 1.
pub(crate) fn scaling_operation(matrix: &Matrix) -> ScalingOperation {
    match matrix.decompose_scale(None) {
        Some(scale) if scale.width > 1.0 && scale.height > 1.0 => ScalingOperation::Upscale,
        _ => ScalingOperation::Unknown,
    }
}

/// `FilterQualityToSkSamplingOptions(quality, scaling_op)`.
pub(crate) fn sampling(quality: FilterQuality, op: ScalingOperation) -> SamplingOptions {
    match (quality, op) {
        (FilterQuality::High, ScalingOperation::Upscale) => {
            SamplingOptions::from(CubicResampler::mitchell())
        }
        (FilterQuality::High | FilterQuality::Medium, _) => {
            SamplingOptions::new(FilterMode::Linear, MipmapMode::Linear)
        }
        (FilterQuality::Low, _) => SamplingOptions::new(FilterMode::Linear, MipmapMode::None),
        (FilterQuality::None, _) => SamplingOptions::new(FilterMode::Nearest, MipmapMode::None),
    }
}

/// What the decode cache hands the raster for one draw of a decoded image.
pub(crate) struct DecodedDraw {
    pub image: Image,
    /// Added to the source rectangle, then scaled by `scale_adjustment`.
    pub src_offset: (f32, f32),
    pub scale_adjustment: (f32, f32),
    pub sampling: SamplingOptions,
}

impl DecodedDraw {
    /// `AdjustSrcRectForScale` of the offset source rectangle.
    pub fn adjust_src(&self, src: &Rect) -> Rect {
        let (ox, oy) = self.src_offset;
        let (sx, sy) = self.scale_adjustment;
        let moved = src.with_offset((ox, oy));
        if (sx, sy) == (1.0, 1.0) {
            return moved;
        }
        Rect::from_xywh(
            moved.left * sx,
            moved.top * sy,
            moved.width() * sx,
            moved.height() * sy,
        )
    }
}

const MIN_DIMENSION_TO_SUBRECT: i32 = 4 * 1024;
const MEMORY_THRESHOLD_TO_SUBRECT: u64 = 64 * 1024 * 1024;
const MEMORY_RATIO_TO_SUBRECT: f64 = 0.5;

/// `ExtractScale`: the matrix's scale, and whether it decomposes.
fn extract_scale(matrix: &Matrix) -> ((f32, f32), bool) {
    let scale = (matrix.scale_x(), matrix.scale_y());
    if matrix.get_type().contains(TypeMask::AFFINE) {
        return match matrix.decompose_scale(None) {
            Some(size) => ((size.width, size.height), true),
            None => ((1.0, 1.0), false),
        };
    }
    (scale, true)
}

/// `ScaleAxisToMipLevel`: rounds up, as a JPEG decoder sizes its output.
fn scale_axis_to_mip_level(size: i32, level: u32) -> i32 {
    if level == 0 {
        return size;
    }
    let rounded = i64::from(size) + (1i64 << level) - 1;
    let rounded = i32::try_from(rounded).unwrap_or(i32::MAX);
    (rounded >> level).max(1)
}

/// `MipMapUtil::GetLevelForSize`: the smallest level whose next level would be
/// smaller than the target on either axis.
fn mip_level_for_size(src: (i32, i32), target: (i32, i32)) -> u32 {
    let (mut next_w, mut next_h) = src;
    let mut level = 0;
    loop {
        let (w, h) = (next_w, next_h);
        next_w = scale_axis_to_mip_level(src.0, level + 1);
        next_h = scale_axis_to_mip_level(src.1, level + 1);
        if next_h < target.1 || next_w < target.0 || (w == 1 && h == 1) || level >= 31 {
            return level;
        }
        level += 1;
    }
}

fn size_for_level(src: (i32, i32), level: u32) -> (i32, i32) {
    (
        scale_axis_to_mip_level(src.0, level),
        scale_axis_to_mip_level(src.1, level),
    )
}

/// `SkScalarRoundToInt`.
fn round_to_int(value: f32) -> i32 {
    (value + 0.5).floor() as i32
}

/// The decode cache's result for drawing `src` of the decoded `image` under
/// `matrix` (the canvas transform times the source-to-destination mapping),
/// or `None` when nothing is drawn.
pub(crate) fn decode_for_draw(
    image: &Image,
    src: &Rect,
    matrix: &Matrix,
    quality: FilterQuality,
) -> Option<DecodedDraw> {
    let (scale, decomposable) = extract_scale(matrix);
    // `roundOut`, then `GetSrcRect`.
    let int_src = (
        src.left.floor() as i32,
        src.top.floor() as i32,
        src.right.ceil() as i32,
        src.bottom.ceil() as i32,
    );
    let x = int_src.0.max(0);
    let y = int_src.1.max(0);
    let right = image.width().min(int_src.2);
    let bottom = image.height().min(int_src.3);
    let src_rect = if x >= right || y >= bottom {
        (0, 0, 0, 0)
    } else {
        (x, y, right - x, bottom - y)
    };
    let target = (
        round_to_int((src_rect.2 as f32 * scale.0).abs()),
        round_to_int((src_rect.3 as f32 * scale.1).abs()),
    );
    if target.0 <= 0 || target.1 <= 0 {
        return None;
    }
    let nearest = quality == FilterQuality::None;
    let level = mip_level_for_size((src_rect.2, src_rect.3), target);
    let sampling = if nearest {
        SamplingOptions::new(FilterMode::Nearest, MipmapMode::None)
    } else {
        SamplingOptions::new(FilterMode::Linear, MipmapMode::None)
    };
    if nearest || level == 0 || !decomposable {
        // `kOriginal`, or `kSubrectOriginal` for a large image.
        let (w, h) = (image.width(), image.height());
        if w >= MIN_DIMENSION_TO_SUBRECT || h >= MIN_DIMENSION_TO_SUBRECT {
            let original = 4 * w as u64 * h as u64;
            let sub = 4 * src_rect.2 as u64 * src_rect.3 as u64;
            if original > MEMORY_THRESHOLD_TO_SUBRECT
                && (sub as f64) <= original as f64 * MEMORY_RATIO_TO_SUBRECT
            {
                let area = IRect::from_xywh(src_rect.0, src_rect.1, src_rect.2, src_rect.3);
                let subset = image.make_subset(
                    None,
                    area,
                    skia_safe::image::RequiredProperties::default(),
                )?;
                return Some(DecodedDraw {
                    image: subset,
                    src_offset: (-src_rect.0 as f32, -src_rect.1 as f32),
                    scale_adjustment: (1.0, 1.0),
                    sampling,
                });
            }
        }
        return Some(DecodedDraw {
            image: image.clone(),
            src_offset: (0.0, 0.0),
            scale_adjustment: (1.0, 1.0),
            sampling,
        });
    }
    // `kSubrectAndScale`: the source rectangle scaled to the mip level's size
    // with medium quality.
    let size = size_for_level((src_rect.2, src_rect.3), level);
    let pixmap = image.peek_pixels()?;
    let area = IRect::from_xywh(src_rect.0, src_rect.1, src_rect.2, src_rect.3);
    let sub = pixmap.extract_subset(area)?;
    let info = ImageInfo::new(size, ColorType::N32, AlphaType::Premul, image.color_space());
    let row_bytes = info.min_row_bytes();
    let mut pixels = vec![0u8; info.compute_min_byte_size()];
    {
        let mut target_pixmap = Pixmap::new(&info, &mut pixels, row_bytes)?;
        if !sub.scale_pixels(
            &mut target_pixmap,
            SamplingOptions::new(FilterMode::Linear, MipmapMode::Nearest),
        ) {
            return None;
        }
    }
    let scaled = images::raster_from_data(&info, Data::new_copy(&pixels), row_bytes)?;
    // `GetScaleAdjustmentForSize(src, target)`, with the mip size as target.
    let adjust_level = mip_level_for_size((src_rect.2, src_rect.3), size);
    let adjusted = size_for_level((src_rect.2, src_rect.3), adjust_level);
    Some(DecodedDraw {
        image: scaled,
        src_offset: (-src_rect.0 as f32, -src_rect.1 as f32),
        scale_adjustment: (
            adjusted.0 as f32 / src_rect.2 as f32,
            adjusted.1 as f32 / src_rect.3 as f32,
        ),
        sampling,
    })
}

/// A `CanvasPattern`'s repetition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatternRepetition {
    Repeat,
    RepeatX,
    RepeatY,
    NoRepeat,
}

impl PatternRepetition {
    /// `CanvasPattern::ParseRepetitionType`: the empty string is `repeat`;
    /// anything else unknown throws a `SyntaxError`.
    pub fn parse(value: &str) -> Result<Self, CanvasError> {
        match value {
            "" | "repeat" => Ok(Self::Repeat),
            "repeat-x" => Ok(Self::RepeatX),
            "repeat-y" => Ok(Self::RepeatY),
            "no-repeat" => Ok(Self::NoRepeat),
            _ => Err(CanvasError::Syntax),
        }
    }

    fn tile_modes(self) -> (TileMode, TileMode) {
        let mode = |repeats: bool| {
            if repeats {
                TileMode::Repeat
            } else {
                TileMode::Decal
            }
        };
        match self {
            Self::Repeat => (TileMode::Repeat, TileMode::Repeat),
            Self::RepeatX => (TileMode::Repeat, mode(false)),
            Self::RepeatY => (mode(false), TileMode::Repeat),
            Self::NoRepeat => (mode(false), mode(false)),
        }
    }
}

struct Pattern {
    image: CanvasImage,
    repetition: PatternRepetition,
    transform: AffineTransform,
}

/// A `CanvasPattern`. Clones are the same object: `set_transform` through one
/// shows in every style that holds it, at the next draw.
#[derive(Clone)]
pub struct CanvasPattern(Rc<RefCell<Pattern>>);

impl CanvasPattern {
    pub(crate) fn new(image: CanvasImage, repetition: PatternRepetition) -> Self {
        Self(Rc::new(RefCell::new(Pattern {
            image,
            repetition,
            transform: AffineTransform::IDENTITY,
        })))
    }

    pub fn repetition(&self) -> PatternRepetition {
        self.0.borrow().repetition
    }

    /// `setTransform(transform)`: a matrix with a non-finite value is ignored,
    /// and an inconsistent `DOMMatrix2DInit` throws a `TypeError`.
    pub fn set_transform(&self, init: &DomMatrix2DInit) -> Result<(), CanvasError> {
        let m = init.validate_and_fixup()?;
        if !m.iter().all(|v| v.is_finite()) {
            return Ok(());
        }
        self.0.borrow_mut().transform = AffineTransform::new(m[0], m[1], m[2], m[3], m[4], m[5]);
        Ok(())
    }

    /// The pattern's shader for a draw with `quality` under `ctm`. A decoded
    /// image goes through the decode cache (`CreateDecodedImage`); a canvas's
    /// bitmap is sampled with the quality (`GetSkShader`).
    pub(crate) fn shader(&self, quality: FilterQuality, ctm: &Matrix) -> Option<Shader> {
        let pattern = self.0.borrow();
        let local: Matrix = pattern.transform.to_sk_matrix();
        let tiles = Some(pattern.repetition.tile_modes());
        let image = &pattern.image;
        if !image.decoded {
            return image.image.to_shader(
                tiles,
                sampling(quality, ScalingOperation::Unknown),
                Some(&local),
            );
        }
        let total = Matrix::concat(&local, ctm);
        let full = Rect::from_iwh(image.width(), image.height());
        let decoded = decode_for_draw(&image.image, &full, &total, quality)?;
        let mut final_matrix = local;
        if decoded.scale_adjustment != (1.0, 1.0) {
            final_matrix.pre_scale(
                (
                    1.0 / decoded.scale_adjustment.0,
                    1.0 / decoded.scale_adjustment.1,
                ),
                None,
            );
        }
        decoded
            .image
            .to_shader(tiles, decoded.sampling, Some(&final_matrix))
    }
}

impl PartialEq for CanvasPattern {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for CanvasPattern {}

impl std::fmt::Debug for CanvasPattern {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CanvasPattern")
    }
}

/// `gfx::RectF`: sizes below eight float epsilons are zero.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RectF {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

const TRIVIAL: f32 = 8.0 * f32::EPSILON;

fn clamp_size(value: f32) -> f32 {
    if value > TRIVIAL {
        value
    } else {
        0.0
    }
}

impl RectF {
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width: clamp_size(width),
            height: clamp_size(height),
        }
    }

    fn right(&self) -> f32 {
        self.x + self.width
    }

    fn bottom(&self) -> f32 {
        self.y + self.height
    }

    pub fn is_empty(&self) -> bool {
        self.width == 0.0 || self.height == 0.0
    }

    fn contains(&self, other: &RectF) -> bool {
        other.x >= self.x
            && other.right() <= self.right()
            && other.y >= self.y
            && other.bottom() <= self.bottom()
    }

    fn intersect(&mut self, other: &RectF) {
        if self.is_empty() || other.is_empty() {
            *self = RectF::new(0.0, 0.0, 0.0, 0.0);
            return;
        }
        let rx = self.x.max(other.x);
        let ry = self.y.max(other.y);
        let rr = self.right().min(other.right());
        let rb = self.bottom().min(other.bottom());
        if rx >= rr || ry >= rb {
            *self = RectF::new(0.0, 0.0, 0.0, 0.0);
            return;
        }
        *self = RectF::new(rx, ry, rr - rx, rb - ry);
    }

    pub fn to_skia(self) -> skia_safe::Rect {
        skia_safe::Rect::from_xywh(self.x, self.y, self.width, self.height)
    }
}

/// `ClipRectsToImageRect`: clips `src` to the image and `dst` in the same
/// proportion.
pub(crate) fn clip_rects_to_image_rect(image: RectF, src: &mut RectF, dst: &mut RectF) {
    if image.contains(src) {
        return;
    }
    let scale = (dst.width / src.width, dst.height / src.height);
    let offset = (dst.x - src.x * scale.0, dst.y - src.y * scale.1);
    src.intersect(&image);
    *dst = RectF::new(
        src.x * scale.0 + offset.0,
        src.y * scale.1 + offset.1,
        src.width * scale.0,
        src.height * scale.1,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repetitions_parse_as_the_bindings_do() {
        assert_eq!(PatternRepetition::parse(""), Ok(PatternRepetition::Repeat));
        assert_eq!(
            PatternRepetition::parse("repeat-x"),
            Ok(PatternRepetition::RepeatX)
        );
        assert_eq!(PatternRepetition::parse("Repeat"), Err(CanvasError::Syntax));
    }

    #[test]
    fn a_clipped_source_clips_the_destination_in_proportion() {
        let image = RectF::new(0.0, 0.0, 10.0, 10.0);
        let mut src = RectF::new(-5.0, 0.0, 10.0, 10.0);
        let mut dst = RectF::new(0.0, 0.0, 20.0, 20.0);
        clip_rects_to_image_rect(image, &mut src, &mut dst);
        assert_eq!(src, RectF::new(0.0, 0.0, 5.0, 10.0));
        assert_eq!(dst, RectF::new(10.0, 0.0, 10.0, 20.0));
    }
}
