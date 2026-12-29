//! Popup ink lives on the acquired image, outside the retained document.

use skia_safe::{images, AlphaType, ColorSpace, ColorType, Data, Image, ImageInfo, Surface};

/// A top-down premultiplied sRGB overlay positioned in physical window pixels.
pub struct WindowOverlay {
    position: (i32, i32),
    image: Image,
}

impl WindowOverlay {
    /// Copy a tightly packed RGBA bitmap. Only the overlay crosses to the GPU.
    pub fn new(position: (i32, i32), size: (i32, i32), rgba: &[u8]) -> Result<Self, String> {
        let row = usize::try_from(size.0).ok().and_then(|w| w.checked_mul(4));
        if size.0 <= 0
            || size.1 <= 0
            || row.and_then(|s| s.checked_mul(size.1 as usize)) != Some(rgba.len())
        {
            return Err("invalid window overlay size".into());
        }
        let info = ImageInfo::new(
            size,
            ColorType::RGBA8888,
            AlphaType::Premul,
            ColorSpace::new_srgb(),
        );
        let image = images::raster_from_data(&info, Data::new_copy(rgba), size.0 as usize * 4)
            .ok_or("could not make window overlay")?;
        Ok(Self { position, image })
    }

    pub(super) fn draw(&self, surface: &mut Surface) {
        let (x, y) = self.position;
        surface
            .canvas()
            .draw_image(&self.image, (x as f32, y as f32), None);
    }
}
