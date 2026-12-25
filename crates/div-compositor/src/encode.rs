//! Encoding pixels that something was drawn over after a frame was rendered.

use skia_safe::{images, AlphaType, ColorType, Data, EncodedImageFormat, ImageInfo};

use crate::CompositorError;

/// A PNG file of a frame's pixels: rows of RGBA with premultiplied colours.
pub fn encode_png(
    pixels: &[u8],
    width: u32,
    height: u32,
    stride: usize,
) -> Result<Vec<u8>, CompositorError> {
    let info = ImageInfo::new(
        (width as i32, height as i32),
        ColorType::RGBA8888,
        AlphaType::Premul,
        None,
    );
    let image = images::raster_from_data(&info, Data::new_copy(pixels), stride)
        .ok_or(CompositorError::ReadPixels)?;
    let data = image
        .encode(None, EncodedImageFormat::PNG, None)
        .ok_or(CompositorError::ReadPixels)?;
    Ok(data.as_bytes().to_vec())
}
