//! `CanvasImageSource`, `CanvasPattern` and image smoothing.
//!
//! `drawImage`'s rectangle clipping and anti-aliasing rule and the sampling
//! each smoothing quality selects. A decoded image reaches the raster as a
//! decode cache gives it: pre-scaled to a mip level, then sampled
//! bilinearly whatever the smoothing quality. The scaled copies are kept with
//! the image. A canvas's own bitmap is drawn directly with the quality's
//! sampling, and an SVG image as vectors.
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
use std::sync::{Arc, Mutex, PoisonError};

use skia_safe::{
    codecs,
    image::{CachingHint, RequiredProperties},
    images,
    matrix::TypeMask,
    AlphaType, Bitmap, Codec, ColorSpace, ColorType, CubicResampler, Data, FilterMode, IRect,
    Image, ImageInfo, Matrix, MipmapMode, Picture, Pixmap, Rect, SamplingOptions, Shader, TileMode,
};

use crate::affine::AffineTransform;
use crate::path2d::DomMatrix2DInit;
use crate::CanvasError;

/// The scaled copies [`decode_for_draw`] made of one decoded image, most
/// recently used last: the source rectangle, the mip level and the pixels.
#[derive(Default)]
struct ScaledCopies(Vec<((i32, i32, i32, i32), u32, Image)>);

impl ScaledCopies {
    fn find(&mut self, area: (i32, i32, i32, i32), level: u32) -> Option<Image> {
        let index = self.0.iter().position(|c| c.0 == area && c.1 == level)?;
        let copy = self.0.remove(index);
        let image = copy.2.clone();
        self.0.push(copy);
        Some(image)
    }

    /// Keeps `image`, and drops the oldest copies while all of them together
    /// hold more than `limit` pixels.
    fn insert(&mut self, area: (i32, i32, i32, i32), level: u32, image: Image, limit: i64) {
        self.0.push((area, level, image));
        let pixels = |image: &Image| i64::from(image.width()) * i64::from(image.height());
        let mut total: i64 = self.0.iter().map(|copy| pixels(&copy.2)).sum();
        while total > limit && self.0.len() > 1 {
            total -= pixels(&self.0.remove(0).2);
        }
    }
}

#[derive(Clone)]
pub(crate) enum ImageKind {
    /// Pixels drawn directly: another canvas's bitmap, or an application's.
    Bitmap(Image),
    /// Decoded from a file, so drawn through the decode cache.
    Decoded(DecodedImage),
    /// A vector image, drawn at the destination's resolution.
    Vector(Picture),
}

/// A decoded image file and its scaled copies.
#[derive(Clone)]
pub(crate) struct DecodedImage {
    image: Image,
    scaled: Arc<Mutex<ScaledCopies>>,
}

/// A `CanvasImageSource`: a decoded image file, raw pixels or another
/// canvas's bitmap. Clones share the pixels.
#[derive(Clone)]
pub struct CanvasImage {
    kind: ImageKind,
    /// The natural size; a vector image's may be fractional.
    size: (f32, f32),
}

impl CanvasImage {
    /// The bitmap as it is. `None` for an empty one.
    pub(crate) fn from_bitmap(image: Image) -> Option<Self> {
        let size = (image.width() as f32, image.height() as f32);
        (size.0 > 0.0 && size.1 > 0.0).then_some(Self {
            kind: ImageKind::Bitmap(image),
            size,
        })
    }

    /// An image from `width * height` pixels of four bytes each: red, green,
    /// blue and alpha in sRGB, not multiplied by alpha, as in an `ImageData`.
    /// `None` when a dimension is zero or `rgba` has another length.
    pub fn from_rgba(width: u32, height: u32, rgba: &[u8]) -> Option<Self> {
        let size = (i32::try_from(width).ok()?, i32::try_from(height).ok()?);
        let row_bytes = (width as usize).checked_mul(4)?;
        if size.0 == 0 || size.1 == 0 || row_bytes.checked_mul(height as usize)? != rgba.len() {
            return None;
        }
        let info = ImageInfo::new(size, ColorType::RGBA8888, AlphaType::Unpremul, None);
        Self::from_bitmap(images::raster_from_data(
            &info,
            Data::new_copy(rgba),
            row_bytes,
        )?)
    }

    /// Decodes an encoded image (PNG, JPEG, GIF, WebP, BMP or ICO): its first
    /// frame, decoded now and converted from its colour profile to sRGB, the
    /// canvas's colour space. `None` if the bytes do not decode, which is an
    /// `HTMLImageElement` in the broken state. Whether it is opaque follows
    /// the file's colour type, not its pixels: an RGBA PNG whose pixels are
    /// all opaque is still drawn as a non-opaque image, as in Chromium.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let deferred = Image::from_encoded(Data::new_copy(bytes))?;
        let mut image = deferred.make_raster_image(None, CachingHint::Allow)?;
        let converts = image.color_space().is_some_and(|space| !space.is_srgb())
            && !png_has_only_a_neutral_gamma(bytes);
        if converts {
            image = convert_to_srgb(bytes, &image)?;
        }
        let size = (image.width() as f32, image.height() as f32);
        (size.0 > 0.0 && size.1 > 0.0).then(|| Self {
            kind: ImageKind::Decoded(DecodedImage {
                image,
                scaled: Arc::default(),
            }),
            size,
        })
    }

    /// A vector image that `picture` draws in a box of `width` by `height`.
    /// `None` for an empty box. For Div's engine: the type is Skia's, so this
    /// is not stable API.
    #[doc(hidden)]
    pub fn from_picture(picture: Picture, width: f32, height: f32) -> Option<Self> {
        (width > 0.0 && height > 0.0 && width.is_finite() && height.is_finite()).then_some(Self {
            kind: ImageKind::Vector(picture),
            size: (width, height),
        })
    }

    /// The image a pattern repeats: an SVG image is drawn once at its natural
    /// size, and the tile is then scaled as pixels.
    fn pattern_tile(&self) -> Self {
        let ImageKind::Vector(picture) = &self.kind else {
            return self.clone();
        };
        skia_safe::surfaces::raster_n32_premul((self.width(), self.height()))
            .and_then(|mut surface| {
                surface.canvas().draw_picture(picture, None, None);
                Self::from_bitmap(surface.image_snapshot())
            })
            .unwrap_or_else(|| self.clone())
    }

    pub(crate) fn kind(&self) -> &ImageKind {
        &self.kind
    }

    /// The natural size.
    pub(crate) fn size(&self) -> (f32, f32) {
        self.size
    }

    /// The natural width, rounded up for an SVG image.
    pub fn width(&self) -> i32 {
        self.size.0.ceil() as i32
    }

    /// The natural height, rounded up for an SVG image.
    pub fn height(&self) -> i32 {
        self.size.1.ceil() as i32
    }

    /// Whether the source is opaque: the bitmap has no alpha, so a shadow can
    /// be drawn with the shape's own shadow pass instead of a drop-shadow
    /// filter.
    pub fn is_opaque(&self) -> bool {
        match &self.kind {
            ImageKind::Bitmap(image) => image.is_opaque(),
            ImageKind::Decoded(decoded) => decoded.image.is_opaque(),
            ImageKind::Vector(_) => false,
        }
    }

    /// The image as a PNG file, as `toBlob` and `toDataURL` encode a canvas
    /// by default: its pixels without premultiplied alpha. The pixels decode
    /// to Chromium's, but the file's bytes (compression, chunks) may differ.
    /// `None` for an SVG image, which has no pixels.
    pub fn encode_png(&self) -> Option<Vec<u8>> {
        let image = match &self.kind {
            ImageKind::Bitmap(image) => image,
            ImageKind::Decoded(decoded) => &decoded.image,
            ImageKind::Vector(_) => return None,
        };
        skia_safe::png_encoder::encode_image(
            None,
            image,
            &skia_safe::png_encoder::Options::default(),
        )
        .map(|data| data.as_bytes().to_vec())
    }

    /// The image as a JPEG file, as `toBlob` and `toDataURL` encode
    /// `image/jpeg`: baseline, an sRGB profile, and `quality` from 0 to 100
    /// (more is clamped). Chroma is subsampled 4:2:0 below quality 100 and
    /// not at 100, as the canvas-export-v1 capture's files show. JPEG has no alpha, so translucent
    /// pixels are composited onto opaque black (HTML Standard, "serialization
    /// of a bitmap as a file"): the premultiplied colour. An SVG image is
    /// drawn at its natural size first.
    pub fn encode_jpeg(&self, quality: u32) -> Option<Vec<u8>> {
        let image = self.raster()?;
        let info = ImageInfo::new(
            image.dimensions(),
            ColorType::RGBA8888,
            AlphaType::Premul,
            ColorSpace::new_srgb(),
        );
        let row_bytes = info.min_row_bytes();
        let mut pixels = vec![0u8; info.compute_min_byte_size()];
        if !image.read_pixels(&info, &mut pixels, row_bytes, (0, 0), CachingHint::Disallow) {
            return None;
        }
        let pixmap = Pixmap::new(&info, &mut pixels, row_bytes)?;
        let options = skia_safe::jpeg_encoder::Options {
            quality: quality.min(100),
            downsample: if quality >= 100 {
                skia_safe::jpeg_encoder::Downsample::No
            } else {
                skia_safe::jpeg_encoder::Downsample::BothDirections
            },
            // Premultiplied colours are already composited onto black.
            alpha_option: skia_safe::jpeg_encoder::AlphaOption::Ignore,
            ..Default::default()
        };
        skia_safe::jpeg_encoder::encode_pixmap(&pixmap, &options)
            .map(|data| data.as_bytes().to_vec())
    }

    /// The pixels as a raster image: an SVG image drawn once at its natural
    /// size (rounded up). `None` if that fails.
    pub(crate) fn raster(&self) -> Option<Image> {
        match &self.kind {
            ImageKind::Bitmap(image) => Some(image.clone()),
            ImageKind::Decoded(decoded) => Some(decoded.image.clone()),
            ImageKind::Vector(picture) => {
                let mut surface =
                    skia_safe::surfaces::raster_n32_premul((self.width(), self.height()))?;
                surface.canvas().draw_picture(picture, None, None);
                Some(surface.image_snapshot())
            }
        }
    }

    /// Decodes an encoded image as [`Self::decode`] does, but takes its
    /// pixels as sRGB whatever colour profile the file names
    /// (`colorSpaceConversion: "none"`).
    pub fn decode_ignoring_profile(bytes: &[u8]) -> Option<Self> {
        let deferred = Image::from_encoded(Data::new_copy(bytes))?;
        let image = deferred
            .make_raster_image(None, CachingHint::Allow)?
            .reinterpret_color_space(ColorSpace::new_srgb())?;
        let size = (image.width() as f32, image.height() as f32);
        (size.0 > 0.0 && size.1 > 0.0).then(|| Self {
            kind: ImageKind::Decoded(DecodedImage {
                image,
                scaled: Arc::default(),
            }),
            size,
        })
    }
}

/// The file's pixels in sRGB. They are converted before they are multiplied
/// by alpha, which decides how translucent ones round.
fn convert_to_srgb(bytes: &[u8], image: &Image) -> Option<Image> {
    let (source, alpha_type) = if image.is_opaque() {
        (image.clone(), AlphaType::Opaque)
    } else {
        // `images::deferred_from_encoded_data` passes Skia a pointer to an
        // alpha type that is already gone, so which type it reads is chance.
        let codec = Codec::from_data(Data::new_copy(bytes))?;
        let unpremultiplied = codecs::deferred_image(codec, AlphaType::Unpremul)?;
        (Image::clone(&unpremultiplied), AlphaType::Premul)
    };
    let info = ImageInfo::new_n32(image.dimensions(), alpha_type, ColorSpace::new_srgb());
    // Memory that may be refused, where `vec!` would end the app: the file
    // decides how much it is.
    let mut bitmap = Bitmap::new();
    if !bitmap.try_alloc_pixels_flags(&info) {
        return None;
    }
    let row_bytes = bitmap.row_bytes();
    let pixels = bitmap.peek_pixels()?.bytes_mut()?;
    if !source.read_pixels(&info, pixels, row_bytes, (0, 0), CachingHint::Disallow) {
        return None;
    }
    bitmap.set_immutable();
    images::raster_from_bitmap(&bitmap)
}

/// Whether the only colour information in a PNG file is a `gAMA` chunk close
/// to 1/2.2. Chromium takes such pixels as sRGB; the decoder here gives them
/// a power-curve profile. The canvas-sources-v1 capture records it.
fn png_has_only_a_neutral_gamma(bytes: &[u8]) -> bool {
    let Some(mut chunks) = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n") else {
        return false;
    };
    let mut neutral = false;
    while let Some((header, rest)) = chunks.split_at_checked(8) {
        let length = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
        match &header[4..] {
            b"cICP" | b"iCCP" | b"sRGB" | b"cHRM" => return false,
            b"gAMA" => {
                let Some(&[a, b, c, d]) = rest.first_chunk::<4>() else {
                    return false;
                };
                let relative = f64::from(u32::from_be_bytes([a, b, c, d])) / 100_000.0 * 2.2;
                neutral = relative > 0.95 && relative < 1.05;
            }
            b"IDAT" => break,
            _ => {}
        }
        // The data, then a four-byte checksum.
        let Some(next) = length.checked_add(4).and_then(|end| rest.get(end..)) else {
            return false;
        };
        chunks = next;
    }
    neutral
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

/// The sampling quality of an image draw: `None` when smoothing is off.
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

/// Whether an image draw scales up, or anything else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScalingOperation {
    Unknown,
    Upscale,
}

/// Classifies a transform: an upscale when both decomposed scales exceed 1.
pub(crate) fn scaling_operation(matrix: &Matrix) -> ScalingOperation {
    match matrix.decompose_scale(None) {
        Some(scale) if scale.width > 1.0 && scale.height > 1.0 => ScalingOperation::Upscale,
        _ => ScalingOperation::Unknown,
    }
}

/// The sampling options for a quality and scaling direction.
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
    /// The offset source rectangle, adjusted for the scale.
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

/// The matrix's scale, and whether it decomposes.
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

/// One axis's size at a mip level: rounds up, as a JPEG decoder sizes its
/// output.
fn scale_axis_to_mip_level(size: i32, level: u32) -> i32 {
    if level == 0 {
        return size;
    }
    let rounded = i64::from(size) + (1i64 << level) - 1;
    let rounded = i32::try_from(rounded).unwrap_or(i32::MAX);
    (rounded >> level).max(1)
}

/// The mip level for a target size: the smallest level whose next level
/// would be smaller than the target on either axis.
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

/// Rounds half up to an integer (`floor(x + 0.5)`).
fn round_to_int(value: f32) -> i32 {
    (value + 0.5).floor() as i32
}

/// The decode cache's result for drawing `src` of the decoded `image` under
/// `matrix` (the canvas transform times the source-to-destination mapping),
/// or `None` when nothing is drawn.
pub(crate) fn decode_for_draw(
    decoded: &DecodedImage,
    src: &Rect,
    matrix: &Matrix,
    quality: FilterQuality,
) -> Option<DecodedDraw> {
    let image = &decoded.image;
    let (scale, decomposable) = extract_scale(matrix);
    // Round the source rectangle outward to whole pixels, then take it from
    // the image.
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
        // Decode at the original size, or only the needed sub-rectangle for a
        // large image.
        let (w, h) = (image.width(), image.height());
        if w >= MIN_DIMENSION_TO_SUBRECT || h >= MIN_DIMENSION_TO_SUBRECT {
            let original = 4 * w as u64 * h as u64;
            let sub = 4 * src_rect.2 as u64 * src_rect.3 as u64;
            if original > MEMORY_THRESHOLD_TO_SUBRECT
                && (sub as f64) <= original as f64 * MEMORY_RATIO_TO_SUBRECT
            {
                let area = IRect::from_xywh(src_rect.0, src_rect.1, src_rect.2, src_rect.3);
                let subset = image.make_subset(None, area, RequiredProperties::default())?;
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
    // The needed sub-rectangle, scaled to the mip level's size with medium
    // quality.
    let size = size_for_level((src_rect.2, src_rect.3), level);
    let scaled = scaled_copy(decoded, src_rect, level, size)?;
    // The scale adjustment from the source size to the mip size.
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

/// `src_rect` of the image at `size`, its size at mip `level`: the copy an
/// earlier draw made, or a new one.
fn scaled_copy(
    decoded: &DecodedImage,
    src_rect: (i32, i32, i32, i32),
    level: u32,
    size: (i32, i32),
) -> Option<Image> {
    let lock = || {
        decoded
            .scaled
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    };
    if let Some(copy) = lock().find(src_rect, level) {
        return Some(copy);
    }
    let image = &decoded.image;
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
    let limit = i64::from(image.width()) * i64::from(image.height());
    lock().insert(src_rect, level, scaled.clone(), limit);
    Some(scaled)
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
    /// The `repetition` argument, as the HTML standard's `createPattern` steps
    /// read it: the empty string is `repeat`; anything else unknown throws a
    /// `SyntaxError`.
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
            image: image.pattern_tile(),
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
    /// image goes through the decode cache; a canvas's bitmap is sampled
    /// directly with the quality.
    pub(crate) fn shader(&self, quality: FilterQuality, ctm: &Matrix) -> Option<Shader> {
        let pattern = self.0.borrow();
        let local: Matrix = pattern.transform.to_sk_matrix();
        let tiles = Some(pattern.repetition.tile_modes());
        let (width, height) = pattern.image.size();
        let full = Rect::from_wh(width, height);
        let image = match pattern.image.kind() {
            ImageKind::Bitmap(image) => {
                return image.to_shader(
                    tiles,
                    sampling(quality, ScalingOperation::Unknown),
                    Some(&local),
                );
            }
            // Too large for a tile (see `pattern_tile`).
            ImageKind::Vector(_) => return None,
            ImageKind::Decoded(image) => image,
        };
        let total = Matrix::concat(&local, ctm);
        let decoded = decode_for_draw(image, &full, &total, quality)?;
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

/// A float rectangle: sizes below eight float epsilons count as zero.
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

/// Clips `src` to the image and `dst` in the same proportion.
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
    fn a_scaled_copy_is_made_once_and_the_copies_stay_bounded() {
        let pixels = vec![200; 64 * 64 * 4];
        let png = CanvasImage::from_rgba(64, 64, &pixels)
            .unwrap()
            .encode_png()
            .unwrap();
        let image = CanvasImage::decode(&png).unwrap();
        let ImageKind::Decoded(decoded) = image.kind() else {
            panic!("a decoded file");
        };
        let draw = |src: Rect, scale: f32| {
            decode_for_draw(
                decoded,
                &src,
                &Matrix::scale((scale, scale)),
                FilterQuality::Low,
            )
            .unwrap()
            .image
        };
        let full = Rect::from_wh(64.0, 64.0);
        let first = draw(full, 0.25);
        assert_eq!((first.width(), first.height()), (16, 16));
        assert_eq!(draw(full, 0.25).unique_id(), first.unique_id());
        assert_ne!(draw(full, 0.5).unique_id(), first.unique_id());
        for x in 0..32 {
            draw(Rect::from_xywh(x as f32, 0.0, 32.0, 64.0), 0.5);
        }
        let held: i32 = decoded
            .scaled
            .lock()
            .unwrap()
            .0
            .iter()
            .map(|copy| copy.2.width() * copy.2.height())
            .sum();
        assert!(held <= 64 * 64, "{held} pixels held");
    }

    #[test]
    fn raw_pixels_need_the_length_of_their_size() {
        assert!(CanvasImage::from_rgba(2, 2, &[0; 16]).is_some());
        assert!(CanvasImage::from_rgba(2, 2, &[0; 15]).is_none());
        assert!(CanvasImage::from_rgba(0, 2, &[]).is_none());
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
