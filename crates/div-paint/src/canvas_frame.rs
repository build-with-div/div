//! The frame a canvas slot shows (RFC 0008 §1). `div-dom` holds it as an
//! opaque value, so this is the only code that knows it holds a Skia image.

use std::sync::Arc;

use div_dom::CanvasFrame;
use skia_safe::Image;

/// Wraps a canvas snapshot's image as a frame for `Document::set_canvas_frame`.
pub fn canvas_frame(image: Image) -> CanvasFrame {
    Arc::new(image)
}

/// The image in a frame made by [`canvas_frame`].
pub(crate) fn canvas_frame_image(frame: &CanvasFrame) -> Option<&Image> {
    frame.downcast_ref::<Image>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use skia_safe::{surfaces, Color};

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
    fn a_value_of_another_type_is_not_an_image() {
        let frame: CanvasFrame = Arc::new(7_u32);
        assert!(canvas_frame_image(&frame).is_none());
    }
}
