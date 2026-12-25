//! `ImageBitmap` and `createImageBitmap`.
//!
//! Original work.

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

use div_canvas::{CanvasImage, CropRect, ImageBitmapOptions, ImageBitmapPixels, ImageData};

use super::image::{source_image, CanvasImageSource};
use super::{Blob, HtmlCanvasElement, OffscreenCanvas};
use crate::{DomException, Element};

/// An `ImageBitmap`: pixels made by [`ImageBitmap::create`] or
/// [`OffscreenCanvas::transfer_to_image_bitmap`], drawn as a
/// [`CanvasImageSource`]. Clones are handles to the same bitmap, so closing
/// one closes them all.
#[derive(Clone)]
pub struct ImageBitmap {
    image: Rc<RefCell<Option<CanvasImage>>>,
}

impl fmt::Debug for ImageBitmap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImageBitmap")
            .field("width", &self.width())
            .field("height", &self.height())
            .finish()
    }
}

/// What `createImageBitmap` takes (`ImageBitmapSource`).
#[derive(Clone, Copy)]
pub enum ImageBitmapSource<'a> {
    /// A `CanvasImageSource`: an `<img>` or `<canvas>` element, an image, an
    /// `ImageBitmap` or an `OffscreenCanvas`.
    Canvas(CanvasImageSource<'a>),
    /// `ImageData`.
    ImageData(&'a ImageData),
    /// A file's bytes (a `Blob`), decoded: PNG, JPEG, GIF, WebP, BMP or ICO.
    Encoded(&'a [u8]),
}

impl<'a> From<CanvasImageSource<'a>> for ImageBitmapSource<'a> {
    fn from(source: CanvasImageSource<'a>) -> Self {
        Self::Canvas(source)
    }
}

impl<'a> From<&'a CanvasImage> for ImageBitmapSource<'a> {
    fn from(image: &'a CanvasImage) -> Self {
        Self::Canvas(image.into())
    }
}

impl<'a> From<&'a Element> for ImageBitmapSource<'a> {
    fn from(element: &'a Element) -> Self {
        Self::Canvas(element.into())
    }
}

impl<'a> From<&'a HtmlCanvasElement> for ImageBitmapSource<'a> {
    fn from(canvas: &'a HtmlCanvasElement) -> Self {
        Self::Canvas(canvas.into())
    }
}

impl<'a> From<&'a ImageBitmap> for ImageBitmapSource<'a> {
    fn from(bitmap: &'a ImageBitmap) -> Self {
        Self::Canvas(bitmap.into())
    }
}

impl<'a> From<&'a OffscreenCanvas> for ImageBitmapSource<'a> {
    fn from(canvas: &'a OffscreenCanvas) -> Self {
        Self::Canvas(canvas.into())
    }
}

impl<'a> From<&'a ImageData> for ImageBitmapSource<'a> {
    fn from(data: &'a ImageData) -> Self {
        Self::ImageData(data)
    }
}

impl<'a> From<&'a Blob> for ImageBitmapSource<'a> {
    fn from(blob: &'a Blob) -> Self {
        Self::Encoded(blob.bytes())
    }
}

impl<'a> From<&'a [u8]> for ImageBitmapSource<'a> {
    fn from(bytes: &'a [u8]) -> Self {
        Self::Encoded(bytes)
    }
}

impl ImageBitmap {
    pub(super) fn from_image(image: CanvasImage) -> Self {
        Self {
            image: Rc::new(RefCell::new(Some(image))),
        }
    }

    /// `createImageBitmap(image, options)`, done now: the source's pixels as
    /// they are at this call, formatted by `options`.
    ///
    /// Errors, as `createImageBitmap` rejects: a `resizeWidth` or
    /// `resizeHeight` of zero, a source without pixels (an `<img>` without a
    /// picture, a canvas with a zero width or height, a closed
    /// `ImageBitmap`) or bytes that do not decode are an
    /// `InvalidStateError`; a node that is neither an image nor a canvas a
    /// `TypeError`.
    pub fn create<'a>(
        source: impl Into<ImageBitmapSource<'a>>,
        options: &ImageBitmapOptions,
    ) -> Result<Self, DomException> {
        Self::make(source.into(), None, options)
    }

    /// `createImageBitmap(image, sx, sy, sw, sh, options)`: the rectangle
    /// `sx, sy, sw, sh` of the source; a negative width or height counts
    /// from the other edge, and pixels outside the source are transparent
    /// black. A zero `sw` or `sh` is a `RangeError`; otherwise as
    /// [`Self::create`].
    pub fn create_cropped<'a>(
        source: impl Into<ImageBitmapSource<'a>>,
        crop: CropRect,
        options: &ImageBitmapOptions,
    ) -> Result<Self, DomException> {
        Self::make(source.into(), Some(crop), options)
    }

    fn make(
        source: ImageBitmapSource<'_>,
        crop: Option<CropRect>,
        options: &ImageBitmapOptions,
    ) -> Result<Self, DomException> {
        div_canvas::check_image_bitmap_arguments(crop, options)?;
        let image = match source {
            ImageBitmapSource::Canvas(source) => {
                source_image(source)?.ok_or(DomException::INVALID_STATE)?
            }
            ImageBitmapSource::ImageData(data) => {
                let pixels = ImageBitmapPixels::Rgba {
                    width: data.width(),
                    height: data.height(),
                    data: data.data(),
                };
                return Ok(Self::from_image(div_canvas::create_image_bitmap(
                    pixels, crop, options,
                )?));
            }
            ImageBitmapSource::Encoded(bytes) => match options.color_space_conversion {
                div_canvas::ColorSpaceConversion::Default => CanvasImage::decode(bytes),
                div_canvas::ColorSpaceConversion::None => {
                    CanvasImage::decode_ignoring_profile(bytes)
                }
            }
            .ok_or(DomException::INVALID_STATE)?,
        };
        let image =
            div_canvas::create_image_bitmap(ImageBitmapPixels::Image(&image), crop, options)?;
        Ok(Self::from_image(image))
    }

    /// `width`: 0 once closed.
    pub fn width(&self) -> u32 {
        self.image
            .borrow()
            .as_ref()
            .map_or(0, |image| image.width() as u32)
    }

    /// `height`: 0 once closed.
    pub fn height(&self) -> u32 {
        self.image
            .borrow()
            .as_ref()
            .map_or(0, |image| image.height() as u32)
    }

    /// `close()`: drops the pixels. Drawing a closed bitmap, or making a
    /// bitmap or pattern from it, is an `InvalidStateError`.
    pub fn close(&self) {
        self.image.borrow_mut().take();
    }

    /// The pixels, or `None` once closed.
    pub(super) fn image(&self) -> Option<CanvasImage> {
        self.image.borrow().clone()
    }
}

/// `createImageBitmap(image, sx, sy, sw, sh, options)` as the web runs it:
/// the source is read now, as it is at this call, and `callback` gets the
/// bitmap or the error in a later task. `crop` is `None` for the whole
/// source. See [`ImageBitmap::create`] and [`ImageBitmap::create_cropped`].
#[cfg(feature = "async")]
pub fn create_image_bitmap<'a>(
    source: impl Into<ImageBitmapSource<'a>>,
    crop: Option<CropRect>,
    options: &ImageBitmapOptions,
    callback: impl FnOnce(Result<ImageBitmap, DomException>) + 'static,
) {
    let result = ImageBitmap::make(source.into(), crop, options);
    crate::task::spawn_local(async move { callback(result) }).detach();
}
