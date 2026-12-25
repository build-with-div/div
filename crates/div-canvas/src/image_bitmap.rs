//! The pixels of an `ImageBitmap`: HTML's "cropped to the source rectangle
//! with formatting" for `createImageBitmap`.
//!
//! Original work.

use skia_safe::{
    image::CachingHint, images, AlphaType, ColorType, Data, Image, ImageInfo, Matrix, Pixmap,
};

use crate::image::{sampling, scaling_operation, CanvasImage, FilterQuality};
use crate::CanvasError;

/// `ImageOrientation`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ImageOrientation {
    /// `"from-image"`: as the image is (a file's own orientation applied).
    #[default]
    FromImage,
    /// `"flipY"`: upside down.
    FlipY,
    /// `"none"`: as `"from-image"` for every source Div decodes.
    None,
}

impl ImageOrientation {
    /// The keyword's value; `None` for another string, which is a
    /// `TypeError` in the dictionary.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "from-image" => Some(Self::FromImage),
            "flipY" => Some(Self::FlipY),
            "none" => Some(Self::None),
            _ => None,
        }
    }
}

/// `PremultiplyAlpha`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PremultiplyAlpha {
    /// `"default"`: the source's own form; `ImageData` pixels stay
    /// unpremultiplied, so a resize filters them unpremultiplied.
    #[default]
    Default,
    /// `"premultiply"`.
    Premultiply,
    /// `"none"`.
    None,
}

impl PremultiplyAlpha {
    /// The keyword's value; `None` for another string.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "default" => Some(Self::Default),
            "premultiply" => Some(Self::Premultiply),
            "none" => Some(Self::None),
            _ => None,
        }
    }
}

/// `ColorSpaceConversion`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorSpaceConversion {
    /// `"default"`: a decoded file is converted to sRGB.
    #[default]
    Default,
    /// `"none"`: a decoded file's pixels are taken as they are.
    None,
}

impl ColorSpaceConversion {
    /// The keyword's value; `None` for another string.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "default" => Some(Self::Default),
            "none" => Some(Self::None),
            _ => None,
        }
    }
}

/// `ResizeQuality`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ResizeQuality {
    /// `"pixelated"`: the nearest pixel.
    Pixelated,
    /// `"low"`.
    #[default]
    Low,
    /// `"medium"`.
    Medium,
    /// `"high"`.
    High,
}

impl ResizeQuality {
    /// The keyword's value; `None` for another string.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "pixelated" => Some(Self::Pixelated),
            "low" => Some(Self::Low),
            "medium" => Some(Self::Medium),
            "high" => Some(Self::High),
            _ => None,
        }
    }

    fn filter(self) -> FilterQuality {
        match self {
            Self::Pixelated => FilterQuality::None,
            Self::Low => FilterQuality::Low,
            Self::Medium => FilterQuality::Medium,
            Self::High => FilterQuality::High,
        }
    }
}

/// `ImageBitmapOptions`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ImageBitmapOptions {
    /// `imageOrientation`.
    pub image_orientation: ImageOrientation,
    /// `premultiplyAlpha`.
    pub premultiply_alpha: PremultiplyAlpha,
    /// `colorSpaceConversion`.
    pub color_space_conversion: ColorSpaceConversion,
    /// `resizeWidth`.
    pub resize_width: Option<u32>,
    /// `resizeHeight`.
    pub resize_height: Option<u32>,
    /// `resizeQuality`.
    pub resize_quality: ResizeQuality,
}

/// A crop rectangle: `sx`, `sy`, `sw` and `sh`.
pub type CropRect = (i32, i32, i32, i32);

/// The pixels an `ImageBitmap` is made from.
#[derive(Clone, Copy)]
pub enum ImageBitmapPixels<'a> {
    /// An image: a canvas's bitmap, a decoded file, another `ImageBitmap`.
    Image(&'a CanvasImage),
    /// `ImageData` pixels: `width * height` RGBA, not premultiplied.
    Rgba {
        /// The width in pixels.
        width: u32,
        /// The height in pixels.
        height: u32,
        /// The pixels.
        data: &'a [u8],
    },
}

/// The checks `createImageBitmap` makes before it looks at its source: a crop
/// with a zero width or height is a `RangeError`, a `resizeWidth` or
/// `resizeHeight` of zero an `InvalidStateError`.
pub fn check_image_bitmap_arguments(
    crop: Option<CropRect>,
    options: &ImageBitmapOptions,
) -> Result<(), CanvasError> {
    if crop.is_some_and(|(_, _, sw, sh)| sw == 0 || sh == 0) {
        return Err(CanvasError::Range);
    }
    if options.resize_width == Some(0) || options.resize_height == Some(0) {
        return Err(CanvasError::InvalidState);
    }
    Ok(())
}

/// The bitmap `createImageBitmap(source, crop, options)` makes: the crop
/// rectangle (a negative width or height counts from the other edge, and
/// pixels outside the source are transparent black), scaled to the resize
/// size with the resize quality's sampling, then flipped. With only one of
/// `resizeWidth` and `resizeHeight` the other keeps the crop's aspect ratio,
/// rounded up.
pub fn create_image_bitmap(
    source: ImageBitmapPixels<'_>,
    crop: Option<CropRect>,
    options: &ImageBitmapOptions,
) -> Result<CanvasImage, CanvasError> {
    check_image_bitmap_arguments(crop, options)?;
    let image = match source {
        ImageBitmapPixels::Image(image) => image.raster(),
        ImageBitmapPixels::Rgba {
            width,
            height,
            data,
        } => CanvasImage::from_rgba(width, height, data).and_then(|image| image.raster()),
    }
    .ok_or(CanvasError::InvalidState)?;

    let (sx, sy, sw, sh) = match crop {
        Some((sx, sy, sw, sh)) => {
            let (sx, sw) = normalize(sx, sw);
            let (sy, sh) = normalize(sy, sh);
            (sx, sy, sw, sh)
        }
        None => (0, 0, i64::from(image.width()), i64::from(image.height())),
    };
    let (width, height) = match (options.resize_width, options.resize_height) {
        (Some(width), Some(height)) => (i64::from(width), i64::from(height)),
        (Some(width), None) => (
            i64::from(width),
            (sh as f64 * f64::from(width) / sw as f64).ceil() as i64,
        ),
        (None, Some(height)) => (
            (sw as f64 * f64::from(height) / sh as f64).ceil() as i64,
            i64::from(height),
        ),
        (None, None) => (sw, sh),
    };

    let unpremultiplied = match options.premultiply_alpha {
        PremultiplyAlpha::None => true,
        PremultiplyAlpha::Premultiply => false,
        PremultiplyAlpha::Default => image.alpha_type() == AlphaType::Unpremul,
    };
    let alpha_type = if unpremultiplied {
        AlphaType::Unpremul
    } else {
        AlphaType::Premul
    };

    // The crop at its own size.
    let mut cropped = Bitmap::new(sw, sh, alpha_type, &image)?;
    let origin = (
        i32::try_from(sx).map_err(|_| CanvasError::InvalidState)?,
        i32::try_from(sy).map_err(|_| CanvasError::InvalidState)?,
    );
    let meets = sx < i64::from(image.width())
        && sy < i64::from(image.height())
        && sx + sw > 0
        && sy + sh > 0;
    if meets {
        let row_bytes = cropped.info.min_row_bytes();
        // Only the part inside the image is copied; the rest stays zero.
        image.read_pixels(
            &cropped.info,
            &mut cropped.pixels,
            row_bytes,
            origin,
            CachingHint::Disallow,
        );
    }

    // Then scaled.
    let mut bitmap = if (width, height) == (sw, sh) {
        cropped
    } else {
        let mut scaled = Bitmap::new(width, height, alpha_type, &image)?;
        let scale = Matrix::scale((width as f32 / sw as f32, height as f32 / sh as f32));
        let sampling = sampling(options.resize_quality.filter(), scaling_operation(&scale));
        let source = cropped.image()?;
        let row_bytes = scaled.info.min_row_bytes();
        let target = Pixmap::new(&scaled.info, &mut scaled.pixels, row_bytes)
            .ok_or(CanvasError::InvalidState)?;
        if !source.scale_pixels(&target, sampling, CachingHint::Disallow) {
            return Err(CanvasError::InvalidState);
        }
        scaled
    };

    if options.image_orientation == ImageOrientation::FlipY {
        let row = bitmap.info.min_row_bytes();
        let rows = bitmap.pixels.len() / row.max(1);
        for top in 0..rows / 2 {
            let bottom = rows - 1 - top;
            let (upper, lower) = bitmap.pixels.split_at_mut(bottom * row);
            upper[top * row..(top + 1) * row].swap_with_slice(&mut lower[..row]);
        }
    }
    CanvasImage::from_bitmap(bitmap.image()?).ok_or(CanvasError::InvalidState)
}

/// A crop edge and length with a negative length counted from the other
/// edge.
fn normalize(start: i32, length: i32) -> (i64, i64) {
    let (start, length) = (i64::from(start), i64::from(length));
    if length < 0 {
        (start + length, -length)
    } else {
        (start, length)
    }
}

/// Pixels being made into a bitmap.
struct Bitmap {
    info: ImageInfo,
    pixels: Vec<u8>,
}

impl Bitmap {
    /// Transparent black pixels in `like`'s colour space, or an
    /// `InvalidStateError` for a size that cannot be allocated.
    fn new(
        width: i64,
        height: i64,
        alpha_type: AlphaType,
        like: &Image,
    ) -> Result<Self, CanvasError> {
        let too_large = CanvasError::InvalidState;
        let width = i32::try_from(width).map_err(|_| too_large)?;
        let height = i32::try_from(height).map_err(|_| too_large)?;
        if width <= 0 || height <= 0 {
            return Err(too_large);
        }
        let info = ImageInfo::new(
            (width, height),
            ColorType::RGBA8888,
            alpha_type,
            like.color_space(),
        );
        let size = (width as usize)
            .checked_mul(height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .filter(|size| *size <= isize::MAX as usize)
            .ok_or(too_large)?;
        let mut pixels = Vec::new();
        pixels.try_reserve_exact(size).map_err(|_| too_large)?;
        pixels.resize(size, 0);
        Ok(Self { info, pixels })
    }

    fn image(&self) -> Result<Image, CanvasError> {
        images::raster_from_data(
            &self.info,
            Data::new_copy(&self.pixels),
            self.info.min_row_bytes(),
        )
        .ok_or(CanvasError::InvalidState)
    }
}
