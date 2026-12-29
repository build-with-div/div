//! Presents software frames as the contents of a Core Animation layer.
//!
//! Each frame becomes an immutable image in the sRGB color space, which the
//! window server converts to the display's own. The layer is as large as its
//! image, so one pixel of the frame is one pixel of the window.

use crate::{PlatformError, SoftwareFrame};
use div_geometry::PixelBuffer;
use objc2::rc::Retained;
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    kCGColorSpaceSRGB, CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage,
    CGImageAlphaInfo, CGImageByteOrderInfo,
};
use objc2_quartz_core::{CALayer, CATransaction};
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::Arc;
use winit::window::Window;

pub(crate) struct LayerPresenter {
    /// The layer of the window's content view.
    root: Retained<CALayer>,
    /// The layer inside it that shows the frames.
    layer: Retained<CALayer>,
    colors: CFRetained<CGColorSpace>,
    // The view, which `root` belongs to, lives as long as its window.
    _window: Arc<Window>,
}

fn failed(what: &str) -> PlatformError {
    PlatformError::Presentation(what.to_owned())
}

impl LayerPresenter {
    pub(crate) fn new(window: Arc<Window>) -> Result<Self, PlatformError> {
        let view = super::view_of(&window)
            .ok_or_else(|| PlatformError::Initialization("the window has no AppKit view".into()))?;
        view.setWantsLayer(true);
        let root = view.layer().ok_or_else(|| {
            PlatformError::Initialization("the window's view has no layer".into())
        })?;
        let colors = srgb()
            .ok_or_else(|| PlatformError::Initialization("there is no sRGB color space".into()))?;
        let layer = CALayer::new();
        layer.setOpaque(true);
        root.addSublayer(&layer);
        Ok(Self {
            root,
            layer,
            colors,
            _window: window,
        })
    }

    /// Show `frame`, whose size and stride were checked, in a window of
    /// `scale` device pixels per point.
    pub(crate) fn present(
        &mut self,
        frame: SoftwareFrame,
        scale: f64,
    ) -> Result<(), PlatformError> {
        let size = CGSize::new(
            f64::from(frame.width) / scale,
            f64::from(frame.height) / scale,
        );
        // A window's frame is opaque, so the fourth byte is not read.
        let pixels = Pixels {
            width: frame.width as usize,
            height: frame.height as usize,
            stride: frame.stride,
            alpha: CGImageAlphaInfo::NoneSkipLast,
            bytes: frame.pixels,
        };
        let image =
            image_of(pixels, &self.colors).ok_or_else(|| failed("the frame made no image"))?;
        // Without a transaction of its own the layer would fade from one
        // frame to the next.
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        // While a window grows, the last frame stays at the top left corner.
        let bounds = self.root.bounds();
        let top = if self.root.contentsAreFlipped() {
            bounds.origin.y
        } else {
            bounds.origin.y + bounds.size.height - size.height
        };
        self.layer
            .setFrame(CGRect::new(CGPoint::new(bounds.origin.x, top), size));
        self.layer.setContentsScale(scale);
        // SAFETY: a `CGImage` is one of the objects a layer can show.
        unsafe { self.layer.setContents(Some(image.as_ref())) };
        CATransaction::commit();
        Ok(())
    }
}

impl Drop for LayerPresenter {
    fn drop(&mut self) {
        self.layer.removeFromSuperlayer();
    }
}

/// The color space of CSS colors.
pub(super) fn srgb() -> Option<CFRetained<CGColorSpace>> {
    // SAFETY: Core Graphics defines this constant for the life of the process.
    CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))
}

/// Rows of pixels, each red, green, blue and what `alpha` says.
pub(super) struct Pixels {
    pub(super) width: usize,
    pub(super) height: usize,
    /// The bytes from one row to the next.
    pub(super) stride: usize,
    pub(super) alpha: CGImageAlphaInfo,
    pub(super) bytes: PixelBuffer,
}

/// `pixels` as an image that shares their bytes.
pub(super) fn image_of(pixels: Pixels, colors: &CGColorSpace) -> Option<CFRetained<CGImage>> {
    let Pixels {
        width,
        height,
        stride,
        alpha,
        bytes,
    } = pixels;
    let length = stride.checked_mul(height)?;
    if length > bytes.len() {
        return None;
    }
    let bytes = Box::new(bytes);
    let data = bytes.as_ptr().cast::<c_void>();
    let owner = Box::into_raw(bytes).cast::<c_void>();
    // SAFETY: `data` points to at least `length` bytes that `owner` keeps in
    // place. Nobody changes them: whoever else has the buffer writes to a copy
    // while `owner` is there. `free_pixels` frees `owner`, once. Should the
    // call fail, the pixels leak: Core Graphics does not say whether it has
    // released them.
    let provider = unsafe { CGDataProvider::with_data(owner, data, length, Some(free_pixels)) }?;
    // The bytes in the order they have in memory.
    let layout = CGBitmapInfo(alpha.0 | CGImageByteOrderInfo::Order32Big.0);
    // SAFETY: a null `decode` array leaves the components as they are.
    unsafe {
        CGImage::new(
            width,
            height,
            8,
            32,
            stride,
            Some(colors),
            layout,
            Some(&provider),
            std::ptr::null(),
            false,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
    }
}

/// Core Graphics is done with the pixels `image_of` gave it. It may say so
/// on any thread.
unsafe extern "C-unwind" fn free_pixels(owner: *mut c_void, _data: NonNull<c_void>, _size: usize) {
    // SAFETY: `owner` is the box `image_of` turned into a pointer, and this
    // is called once for it.
    drop(unsafe { Box::from_raw(owner.cast::<PixelBuffer>()) });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_becomes_an_image_of_its_size() {
        let pixels = |bytes| Pixels {
            width: 3,
            height: 2,
            // Rows may be longer than the picture is wide.
            stride: 16,
            alpha: CGImageAlphaInfo::NoneSkipLast,
            bytes: vec![0x7f; bytes].into(),
        };
        let colors = srgb().unwrap();
        let image = image_of(pixels(32), &colors).unwrap();
        assert_eq!(CGImage::width(Some(&image)), 3);
        assert_eq!(CGImage::height(Some(&image)), 2);
        assert_eq!(CGImage::bytes_per_row(Some(&image)), 16);
        assert!(image_of(pixels(31), &colors).is_none());
    }
}
