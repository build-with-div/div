//! What an image file is, read from its first bytes.

use skia_safe::{AlphaType, ColorSpace, ColorType, Data, Image, ImageInfo};

/// The type and natural size of an image file (CSS Images 3, section 4.1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImageFile {
    pub mime_type: &'static str,
    /// In CSS pixels. An SVG file may have no size, or only a ratio.
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub ratio: Option<(f32, f32)>,
}

/// The type of the image in `bytes`, by the WHATWG MIME Sniffing Standard's
/// image patterns, or `image/svg+xml` for a document whose root is `svg`.
fn mime_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() >= 14 && bytes.starts_with(b"RIFF") && &bytes[8..14] == b"WEBPVP" {
        Some("image/webp")
    } else if bytes.starts_with(b"BM") {
        Some("image/bmp")
    } else if bytes.starts_with(&[0, 0, 1, 0]) || bytes.starts_with(&[0, 0, 2, 0]) {
        Some("image/x-icon")
    } else if bytes.get(4..12) == Some(b"ftypavif") {
        Some("image/avif")
    } else {
        crate::svg::is_svg_file(std::str::from_utf8(bytes).ok()?).then_some("image/svg+xml")
    }
}

/// Read the type and natural size of an image file, or say why Div cannot
/// show it.
pub fn probe(bytes: &[u8]) -> Result<ImageFile, String> {
    let mime_type = mime_type(bytes).ok_or("the bytes are not an image")?;
    match mime_type {
        "image/svg+xml" => {
            let (width, height, view_box) = crate::image_resource::svg_natural_size(bytes)?;
            Ok(ImageFile {
                mime_type,
                width,
                height,
                ratio: view_box.or(width.zip(height)),
            })
        }
        "image/png" | "image/jpeg" | "image/gif" => {
            let image = Image::from_encoded(Data::new_copy(bytes))
                .ok_or_else(|| format!("the {mime_type} file is damaged"))?;
            crate::image_memory::check_size(image.width(), image.height())?;
            let size = (image.width() as f32, image.height() as f32);
            Ok(ImageFile {
                mime_type,
                width: Some(size.0),
                height: Some(size.1),
                ratio: Some(size),
            })
        }
        other => Err(format!("Div cannot show {other} files yet")),
    }
}

/// The image drawn into a square of `size` pixels, whole and centred, as rows
/// of straight-alpha sRGB RGBA. For icons.
pub fn square_rgba(bytes: &[u8], size: i32) -> Option<Vec<u8>> {
    let image = Image::from_encoded(Data::new_copy(bytes))?;
    let mut surface = skia_safe::surfaces::raster(
        &ImageInfo::new_n32_premul((size, size), ColorSpace::new_srgb()),
        None,
        None,
    )?;
    let scale = size as f32 / image.width().max(image.height()) as f32;
    let (width, height) = (image.width() as f32 * scale, image.height() as f32 * scale);
    let target = skia_safe::Rect::from_xywh(
        (size as f32 - width) / 2.0,
        (size as f32 - height) / 2.0,
        width,
        height,
    );
    // Halving first keeps every source pixel's share when an icon shrinks a
    // lot; one linear step alone would skip most of them.
    let sampling = skia_safe::SamplingOptions::new(
        skia_safe::FilterMode::Linear,
        skia_safe::MipmapMode::Linear,
    );
    surface.canvas().draw_image_rect_with_sampling_options(
        &image,
        None,
        target,
        sampling,
        &skia_safe::Paint::default(),
    );
    let info = ImageInfo::new(
        (size, size),
        ColorType::RGBA8888,
        AlphaType::Unpremul,
        ColorSpace::new_srgb(),
    );
    let mut pixels = vec![0; info.min_row_bytes() * size as usize];
    surface
        .read_pixels(&info, &mut pixels, info.min_row_bytes(), (0, 0))
        .then_some(pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_says_its_type_and_size() {
        let png = include_bytes!("../../../brand/icon/favicon-32.png");
        assert_eq!(
            probe(png),
            Ok(ImageFile {
                mime_type: "image/png",
                width: Some(32.0),
                height: Some(32.0),
                ratio: Some((32.0, 32.0)),
            })
        );
        let svg = b"<?xml version='1.0'?><!-- note --><svg xmlns='http://www.w3.org/2000/svg' \
                    viewBox='0 0 4 2'><rect width='4' height='2' fill='red'/></svg>";
        let file = probe(svg).unwrap();
        assert_eq!(file.mime_type, "image/svg+xml");
        assert_eq!(
            (file.width, file.height, file.ratio),
            (None, None, Some((4.0, 2.0)))
        );
        assert!(probe(b"<html></html>")
            .unwrap_err()
            .contains("not an image"));
        assert!(probe(b"RIFF\0\0\0\0WEBPVP8 ").unwrap_err().contains("webp"));
        assert!(probe(&png[..20]).unwrap_err().contains("damaged"));
    }

    #[test]
    fn a_small_file_cannot_claim_more_pixels_than_an_image_can_hold() {
        use crate::image_decoding::tests::gif_with_two_frames;
        let file = probe(&gif_with_two_frames(65535, 8192)).unwrap();
        assert_eq!((file.width, file.height), (Some(65535.0), Some(8192.0)));
        for (width, height) in [(65535, 8193), (65535, 65535)] {
            assert!(probe(&gif_with_two_frames(width, height))
                .unwrap_err()
                .contains("too large"));
        }
    }

    #[test]
    fn an_icon_keeps_its_proportions_in_a_square() {
        let svgless = include_bytes!("../../../brand/icon/favicon-32.png");
        let pixels = square_rgba(svgless, 16).unwrap();
        assert_eq!(pixels.len(), 16 * 16 * 4);
        assert!(pixels.chunks(4).any(|pixel| pixel[3] == 255));
    }
}
