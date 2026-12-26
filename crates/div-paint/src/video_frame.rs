//! A frame of video as pixels that an application hands over, ready to draw.

use crate::canvas_frame::{canvas_frame, canvas_frame_image};
use div_dom::CanvasFrame;
use skia_safe::{images, surfaces, AlphaType, BlendMode, ColorType, Data, Image, ImageInfo, Paint};

/// The frame of `height` rows of `width` pixels, each four bytes: red, green,
/// blue and alpha in sRGB, not multiplied by alpha. A row starts `stride`
/// bytes after the one before. It copies the pixels, on whichever thread
/// calls it. `None` for an empty size, one that is too large, or fewer bytes
/// than it needs.
pub fn video_frame(width: u32, height: u32, stride: usize, rgba: &[u8]) -> Option<CanvasFrame> {
    let size = (i32::try_from(width).ok()?, i32::try_from(height).ok()?);
    let row = (width as usize).checked_mul(4)?;
    if size.0 == 0 || size.1 == 0 || stride < row {
        return None;
    }
    let length = stride.checked_mul(height as usize - 1)?.checked_add(row)?;
    let rgba = rgba.get(..length)?;
    crate::initialize_skia();
    let is_opaque = rgba
        .chunks(stride)
        .all(|line| line[..row].chunks_exact(4).all(|pixel| pixel[3] == 255));
    let alpha = if is_opaque {
        AlphaType::Opaque
    } else {
        AlphaType::Unpremul
    };
    let info = ImageInfo::new(size, ColorType::RGBA8888, alpha, None);
    let image = images::raster_from_data(&info, Data::new_copy(rgba), stride)?;
    if is_opaque {
        return Some(canvas_frame(image));
    }
    // Scaling mixes neighbours, which is right only for multiplied pixels.
    let info = ImageInfo::new_n32(size, AlphaType::Premul, None);
    let mut surface = surfaces::raster(&info, None, None)?;
    let mut paint = Paint::default();
    paint.set_blend_mode(BlendMode::Src);
    surface.canvas().draw_image(image, (0, 0), Some(&paint));
    Some(canvas_frame(surface.image_snapshot()))
}

/// The picture in a frame, for a canvas that draws it.
pub fn video_frame_image(frame: &CanvasFrame) -> Option<Image> {
    canvas_frame_image(frame).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(frame: &CanvasFrame, x: i32, y: i32) -> [u8; 4] {
        let image = video_frame_image(frame).unwrap();
        let info = ImageInfo::new((1, 1), ColorType::RGBA8888, AlphaType::Unpremul, None);
        let mut pixel = [0; 4];
        assert!(image.read_pixels(
            &info,
            &mut pixel,
            4,
            (x, y),
            skia_safe::image::CachingHint::Disallow
        ));
        pixel
    }

    #[test]
    fn rows_can_be_longer_than_the_picture() {
        // Two rows of one pixel with a spare pixel between them.
        let bytes = [1, 2, 3, 255, 9, 9, 9, 9, 4, 5, 6, 255];
        let frame = video_frame(1, 2, 8, &bytes).unwrap();
        assert_eq!(pixel(&frame, 0, 0), [1, 2, 3, 255]);
        assert_eq!(pixel(&frame, 0, 1), [4, 5, 6, 255]);
        // The spare bytes do not make the picture transparent.
        let image = video_frame_image(&frame).unwrap();
        assert_eq!(image.alpha_type(), AlphaType::Opaque);
    }

    #[test]
    fn a_transparent_pixel_is_multiplied_by_its_alpha() {
        let frame = video_frame(2, 1, 8, &[255, 0, 0, 255, 255, 0, 0, 0]).unwrap();
        assert_eq!(pixel(&frame, 0, 0), [255, 0, 0, 255]);
        assert_eq!(pixel(&frame, 1, 0), [0, 0, 0, 0]);
        let image = video_frame_image(&frame).unwrap();
        assert_eq!(image.alpha_type(), AlphaType::Premul);
    }

    #[test]
    fn sizes_that_do_not_fit_the_bytes_are_refused() {
        let bytes = [0; 16];
        assert!(video_frame(2, 2, 8, &bytes).is_some());
        for (width, height, stride) in [
            (0, 2, 8),
            (2, 0, 8),
            (2, 2, 7),
            (2, 3, 8),
            (3, 2, 12),
            (u32::MAX, 1, usize::MAX),
            (1, u32::MAX, 4),
        ] {
            assert!(
                video_frame(width, height, stride, &bytes).is_none(),
                "{width}x{height} with {stride}"
            );
        }
    }
}
