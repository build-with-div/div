//! The frame a canvas slot shows (RFC 0008 §1). `div-dom` holds it as an
//! opaque value, so this is the only code that knows it holds a Skia image.

use std::sync::Arc;

use div_dom::CanvasFrame;
use skia_safe::{surfaces, AlphaType, Color, Image, ImageInfo};

/// Wraps a canvas snapshot's image as a frame for `Document::set_canvas_frame`.
pub fn canvas_frame(image: Image) -> CanvasFrame {
    Arc::new(image)
}

/// The frame of an opaque canvas before its first draw: a black bitmap of its
/// size, as HTML's `alpha: false` canvas starts. `None` for an empty size or
/// one that cannot be allocated.
pub fn opaque_black_canvas_frame(width: i32, height: i32) -> Option<CanvasFrame> {
    let info = ImageInfo::new_n32((width, height), AlphaType::Opaque, None);
    let mut surface = surfaces::raster(&info, None, None)?;
    surface.canvas().clear(Color::BLACK);
    Some(canvas_frame(surface.image_snapshot()))
}

/// The image in a frame made by [`canvas_frame`].
pub(crate) fn canvas_frame_image(frame: &CanvasFrame) -> Option<&Image> {
    frame.downcast_ref::<Image>()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A failed downcast would paint a blank canvas without an error.
    #[test]
    fn a_frame_returns_the_image_it_was_made_from() {
        let mut surface = surfaces::raster_n32_premul((2, 2)).unwrap();
        surface.canvas().clear(Color::RED);
        let image = surface.image_snapshot();
        let id = image.unique_id();
        let frame = canvas_frame(image);
        assert_eq!(canvas_frame_image(&frame).unwrap().unique_id(), id);
    }

    #[test]
    fn an_opaque_canvas_starts_black() {
        let frame = opaque_black_canvas_frame(3, 2).unwrap();
        let image = canvas_frame_image(&frame).unwrap();
        assert_eq!((image.width(), image.height()), (3, 2));
        assert_eq!(image.alpha_type(), AlphaType::Opaque);
        assert!(opaque_black_canvas_frame(0, 2).is_none());
    }

    #[test]
    fn a_value_of_another_type_is_not_an_image() {
        let frame: CanvasFrame = Arc::new(7_u32);
        assert!(canvas_frame_image(&frame).is_none());
    }
}
