//! Presents software frames as the contents of Core Animation layers.
//!
//! A frame is cut into tiles, each in a layer of its own. A tile's pixels are
//! in an `IOSurface`, memory that the window server reads directly, in the
//! sRGB color space, which it converts to the display's own. A frame that
//! says what has changed copies only the tiles that this touches: for a caret
//! or a button that is half a megabyte, where a Retina window has sixteen.
//!
//! The pixels of a surface that is on the screen are never written. A changed
//! tile gets another surface, and the one before is used again when the
//! window server is done with it.

use crate::damage::{clipped_rects, copy_rows, DamageRect};
use crate::{PlatformError, SoftwareFrame};
use div_geometry::PixelBuffer;
use objc2::rc::Retained;
use objc2_core_foundation::{
    CFDictionary, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize,
};
use objc2_core_graphics::{
    kCGColorSpaceSRGB, CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage,
    CGImageAlphaInfo, CGImageByteOrderInfo,
};
use objc2_io_surface::{
    kIOSurfaceBytesPerElement, kIOSurfaceColorSpace, kIOSurfaceHeight, kIOSurfacePixelFormat,
    kIOSurfaceWidth, IOSurfaceLockOptions, IOSurfaceRef,
};
use objc2_quartz_core::{CALayer, CATransaction};
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::Arc;
use winit::window::Window;

/// The size of a tile in pixels: small enough that a change of a few letters
/// copies little, and large enough that a window of 4K has about a hundred.
const TILE: (u32, u32) = (512, 256);

/// Four bytes in the order blue, green, red, alpha.
const BGRA: u32 = u32::from_be_bytes(*b"BGRA");

pub(crate) struct LayerPresenter {
    /// The layer of the window's content view.
    root: Retained<CALayer>,
    /// The layer inside it that holds the tiles.
    layer: Retained<CALayer>,
    tiles: Vec<Tile>,
    /// The size of the frame that the tiles show, and its scale.
    shown: Option<(u32, u32, f64)>,
    // The view, which `root` belongs to, lives as long as its window.
    _window: Arc<Window>,
}

/// A part of the window.
struct Tile {
    layer: Retained<CALayer>,
    /// Where it is in the frame.
    place: DamageRect,
    /// What is on the screen.
    shown: Option<CFRetained<IOSurfaceRef>>,
    /// What was there before, for a tile that changes again and again.
    spare: Option<CFRetained<IOSurfaceRef>>,
}

fn failed(what: &str) -> PlatformError {
    PlatformError::Presentation(what.to_owned())
}

/// The tiles of a frame, row by row.
fn places(width: u32, height: u32) -> impl Iterator<Item = DamageRect> {
    let rows = (0..height).step_by(TILE.1 as usize);
    rows.flat_map(move |y| {
        let columns = (0..width).step_by(TILE.0 as usize);
        columns.map(move |x| DamageRect {
            x,
            y,
            width: TILE.0.min(width - x),
            height: TILE.1.min(height - y),
        })
    })
}

fn touch(one: DamageRect, other: DamageRect) -> bool {
    one.x < other.x + other.width
        && other.x < one.x + one.width
        && one.y < other.y + other.height
        && other.y < one.y + one.height
}

impl LayerPresenter {
    pub(crate) fn new(window: Arc<Window>) -> Result<Self, PlatformError> {
        let view = super::view_of(&window)
            .ok_or_else(|| PlatformError::Initialization("the window has no AppKit view".into()))?;
        view.setWantsLayer(true);
        let root = view.layer().ok_or_else(|| {
            PlatformError::Initialization("the window's view has no layer".into())
        })?;
        let layer = CALayer::new();
        root.addSublayer(&layer);
        Ok(Self {
            root,
            layer,
            tiles: Vec::new(),
            shown: None,
            _window: window,
        })
    }

    /// Show `frame`, whose size and stride were checked, in a window of
    /// `scale` device pixels per point. Its damage counts from the frame that
    /// this showed last.
    pub(crate) fn present(
        &mut self,
        frame: SoftwareFrame,
        scale: f64,
    ) -> Result<(), PlatformError> {
        let (width, height) = (frame.width, frame.height);
        let whole = self.shown != Some((width, height, scale));
        // A frame that fails is shown in part, so the next one counts as new.
        self.shown = None;
        let changed: Option<Vec<DamageRect>> = frame
            .damage
            .as_deref()
            .filter(|_| !whole)
            .map(|rects| clipped_rects(rects, width, height).collect());
        // Without a transaction of its own the layers would fade from one
        // frame to the next, and could change one after the other.
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        if whole {
            self.arrange(width, height, scale);
        }
        self.keep_to_the_top(f64::from(width) / scale, f64::from(height) / scale);
        let result = self.fill(&frame, changed.as_deref());
        CATransaction::commit();
        result?;
        self.shown = Some((width, height, scale));
        Ok(())
    }

    /// Make the tiles of a frame of this size.
    fn arrange(&mut self, width: u32, height: u32, scale: f64) {
        for tile in self.tiles.drain(..) {
            tile.layer.removeFromSuperlayer();
        }
        let points = |pixels: u32| f64::from(pixels) / scale;
        // The view grows downwards, and so do the layers in it.
        let flipped = self.root.contentsAreFlipped();
        self.tiles.extend(places(width, height).map(|place| {
            let layer = CALayer::new();
            let top = if flipped {
                place.y
            } else {
                height - place.y - place.height
            };
            layer.setFrame(CGRect::new(
                CGPoint::new(points(place.x), points(top)),
                CGSize::new(points(place.width), points(place.height)),
            ));
            layer.setContentsScale(scale);
            // A window's frame has no transparent pixels.
            layer.setOpaque(true);
            self.layer.addSublayer(&layer);
            Tile {
                layer,
                place,
                shown: None,
                spare: None,
            }
        }));
    }

    /// While a window grows, the last frame stays at the top left corner.
    fn keep_to_the_top(&self, width: f64, height: f64) {
        let bounds = self.root.bounds();
        let top = if self.root.contentsAreFlipped() {
            bounds.origin.y
        } else {
            bounds.origin.y + bounds.size.height - height
        };
        let place = CGRect::new(
            CGPoint::new(bounds.origin.x, top),
            CGSize::new(width, height),
        );
        if self.layer.frame() != place {
            self.layer.setFrame(place);
        }
    }

    /// Copy the tiles that `changed` touches, or all with `None`.
    fn fill(
        &mut self,
        frame: &SoftwareFrame,
        changed: Option<&[DamageRect]>,
    ) -> Result<(), PlatformError> {
        let wanted = |tile: &Tile| match changed {
            Some(rects) => rects.iter().any(|rect| touch(*rect, tile.place)),
            None => true,
        };
        let count = self.tiles.iter().filter(|tile| wanted(tile)).count();
        // A spare surface for most of the window would be a second frame in
        // memory, which stays there when nothing moves any more.
        let keep = count * 4 <= self.tiles.len();
        for tile in &mut self.tiles {
            if wanted(tile) {
                tile.fill(frame, keep)?;
            } else {
                tile.spare = None;
            }
        }
        Ok(())
    }
}

impl Drop for LayerPresenter {
    /// What takes the place of this presenter has shown its first frame.
    /// Without a transaction of its own the last one here would fade out.
    fn drop(&mut self) {
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.layer.removeFromSuperlayer();
        CATransaction::commit();
    }
}

impl Tile {
    fn fill(&mut self, frame: &SoftwareFrame, keep: bool) -> Result<(), PlatformError> {
        let spare = self.spare.take().filter(|spare| !spare.is_in_use());
        let surface = match spare {
            Some(surface) => surface,
            None => surface(self.place.width, self.place.height)
                .ok_or_else(|| failed("there is no memory for a part of the frame"))?,
        };
        copy(frame, self.place, &surface)?;
        // SAFETY: an `IOSurface` is one of the objects a layer can show.
        unsafe { self.layer.setContents(Some(surface.as_ref())) };
        let before = self.shown.replace(surface);
        self.spare = before.filter(|_| keep);
        Ok(())
    }
}

/// Memory for `width` by `height` pixels that the window server can read.
fn surface(width: u32, height: u32) -> Option<CFRetained<IOSurfaceRef>> {
    let numbers = [width, height, 4, BGRA].map(|value| CFNumber::new_i64(i64::from(value)));
    // SAFETY: the framework defines these constants for the life of the
    // process, and a surface takes numbers for these properties. The name of
    // a color space is what it takes for its colors.
    unsafe {
        let keys = [
            kIOSurfaceWidth,
            kIOSurfaceHeight,
            kIOSurfaceBytesPerElement,
            kIOSurfacePixelFormat,
        ];
        let values = numbers.each_ref().map(|number| &**number);
        let properties = CFDictionary::<CFString, CFNumber>::from_slices(&keys, &values);
        let surface = IOSurfaceRef::new(properties.as_opaque())?;
        let colors: &CFType = kCGColorSpaceSRGB.as_ref();
        surface.set_value(kIOSurfaceColorSpace, colors);
        Some(surface)
    }
}

/// Copy the pixels at `place` into `surface`, which is as large.
fn copy(
    frame: &SoftwareFrame,
    place: DamageRect,
    surface: &IOSurfaceRef,
) -> Result<(), PlatformError> {
    let options = IOSurfaceLockOptions::empty();
    // SAFETY: a null seed is not written.
    if unsafe { surface.lock(options, std::ptr::null_mut()) } != 0 {
        return Err(failed("a part of the frame cannot be written"));
    }
    let stride = surface.bytes_per_row();
    let pixels = surface.base_address().cast::<u32>();
    if stride % 4 == 0
        && pixels.is_aligned()
        && stride * place.height as usize <= surface.alloc_size()
    {
        // SAFETY: the surface is locked, so its memory is there and nobody
        // else has it: this is a new surface or one that the window server
        // has let go. The rows fit, as was checked.
        let pixels = unsafe {
            std::slice::from_raw_parts_mut(pixels.as_ptr(), stride / 4 * place.height as usize)
        };
        // Opaque: this is the alpha of a pixel in a little-endian word.
        copy_rows::<0xff>(frame, place, pixels, stride / 4);
    }
    // SAFETY: as for the lock above, which this ends.
    unsafe { surface.unlock(options, std::ptr::null_mut()) };
    Ok(())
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
