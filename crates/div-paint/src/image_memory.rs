//! Memory for the pixels of a picture whose size a file decides. A file of a
//! few bytes can claim billions of pixels, and `vec!` ends the app when the
//! system has not enough memory, so here that is an error.

use skia_safe::image::CachingHint;
use skia_safe::{images, Bitmap, Image, ImageInfo};

/// The most pixels a picture may have: those of 2 GB, the most that one
/// raster image can hold.
const MAX_IMAGE_PIXELS: u64 = i32::MAX as u64 / 4;

/// Say why a picture of this size cannot be shown, if it is too large.
pub(crate) fn check_size(width: i32, height: i32) -> Result<(), String> {
    let pixels = u64::from(width.max(0) as u32) * u64::from(height.max(0) as u32);
    if pixels > MAX_IMAGE_PIXELS {
        return Err(format!("a picture of {width} by {height} is too large"));
    }
    Ok(())
}

/// The pixels of one picture, in rows without gaps.
pub(crate) struct PixelMemory {
    bitmap: Bitmap,
}

impl PixelMemory {
    /// Transparent pixels, or an error when there is no memory for them.
    pub(crate) fn new(info: &ImageInfo) -> Result<Self, String> {
        check_size(info.width(), info.height())?;
        let mut bitmap = Bitmap::new();
        if !bitmap.try_alloc_pixels_flags(info) || bitmap.row_bytes() != info.min_row_bytes() {
            return Err(format!(
                "no memory for a picture of {} by {}",
                info.width(),
                info.height()
            ));
        }
        Ok(Self { bitmap })
    }

    /// The pixels of `image`, converted to what `info` says.
    pub(crate) fn read(
        image: &Image,
        info: &ImageInfo,
        caching: CachingHint,
    ) -> Result<Self, String> {
        let mut memory = Self::new(info)?;
        let row_bytes = info.min_row_bytes();
        if !image.read_pixels(info, memory.bytes(), row_bytes, (0, 0), caching) {
            return Err("failed to read the pixels".into());
        }
        Ok(memory)
    }

    pub(crate) fn bytes(&mut self) -> &mut [u8] {
        let pixels = self.bitmap.peek_pixels();
        pixels
            .and_then(|mut pixels| pixels.bytes_mut())
            .unwrap_or_default()
    }

    /// The picture, which keeps this memory.
    pub(crate) fn into_image(mut self) -> Option<Image> {
        // Otherwise the image would be a copy.
        self.bitmap.set_immutable();
        images::raster_from_bitmap(&self.bitmap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_may_have_the_pixels_a_raster_image_can_hold() {
        for (width, height) in [(65535, 8192), (23170, 23170), (536_870_911, 1), (0, 0)] {
            assert_eq!(check_size(width, height), Ok(()));
        }
        for (width, height) in [
            (65535, 8193),
            (536_870_912, 1),
            (65535, 65535),
            (i32::MAX, i32::MAX),
        ] {
            assert!(check_size(width, height)
                .unwrap_err()
                .contains(&format!("{width} by {height}")));
        }
    }

    #[test]
    fn pixels_start_transparent_and_become_the_picture() {
        let info = ImageInfo::new_n32_premul((3, 2), None);
        let mut memory = PixelMemory::new(&info).unwrap();
        assert_eq!(memory.bytes(), [0; 24]);
        memory.bytes()[..4].fill(255);
        let image = memory.into_image().unwrap();
        let mut copy = PixelMemory::read(&image, &info, CachingHint::Disallow).unwrap();
        assert_eq!(copy.bytes()[..8], [255, 255, 255, 255, 0, 0, 0, 0]);
        let info = ImageInfo::new_n32_premul((65535, 65535), None);
        assert!(PixelMemory::new(&info).is_err());
    }
}
