//! A Metal layer belongs to one window. All windows of the main thread use
//! the same device, command queue and Ganesh.

use super::{Compositor, Context, Device, Target};
use crate::gpu::WindowFrame;
use crate::{SceneSnapshot, WindowOverlay};
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{kCGColorSpaceSRGB, CGColorSpace};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use skia_safe::{gpu, ColorSpace, ColorType, Surface};
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::Arc;

#[link(name = "QuartzCore", kind = "framework")]
unsafe extern "C-unwind" {}

/// `MTLPixelFormatBGRA8Unorm`. Div composites into sRGB-encoded bytes. An
/// sRGB format would apply the transfer function a second time.
const BGRA8_UNORM: usize = 80;

pub(super) type Shared = Rc<RefCell<Context>>;

thread_local! {
    // A weak reference, so the last window's close releases the device.
    static DEVICE: RefCell<Weak<RefCell<Context>>> = const { RefCell::new(Weak::new()) };
}

/// The device the other windows draw with.
pub(super) fn shared() -> Option<Shared> {
    let context = DEVICE.with_borrow(Weak::upgrade)?;
    let lost = context.borrow_mut().lost();
    (!lost).then_some(context)
}

pub(super) fn share(context: Context) -> Shared {
    let context = Rc::new(RefCell::new(context));
    DEVICE.set(Rc::downgrade(&context));
    context
}

/// Changes to layers without their implicit animations.
fn without_animation(change: impl FnOnce()) {
    // SAFETY: these class methods only open and close a transaction of the
    // calling thread.
    unsafe {
        let _: () = msg_send![class!(CATransaction), begin];
        let _: () = msg_send![class!(CATransaction), setDisableActions: true];
    }
    change();
    // SAFETY: as above.
    unsafe {
        let _: () = msg_send![class!(CATransaction), commit];
    }
}

/// The layer that shows the frames, inside the one of the window's view.
struct Layer {
    view: Retained<AnyObject>,
    root: Retained<AnyObject>,
    layer: Retained<AnyObject>,
    // The view lives as long as its window.
    _window: Arc<dyn std::any::Any>,
}

impl Layer {
    /// # Safety
    /// `window` must be live, and this the main thread.
    unsafe fn new<W: HasWindowHandle + 'static>(
        window: Arc<W>,
        device: &AnyObject,
    ) -> Result<Self, String> {
        let handle = window.window_handle().map_err(|e| e.to_string())?.as_raw();
        let RawWindowHandle::AppKit(handle) = handle else {
            return Err("unsupported Metal window".into());
        };
        // SAFETY: the handle has the `NSView` of a live window.
        let view = unsafe { Retained::retain(handle.ns_view.as_ptr().cast::<AnyObject>()) }
            .ok_or("the window has no view")?;
        // SAFETY: AppKit and Core Animation define these methods with these
        // types, and this is the main thread, which views belong to. Core
        // Graphics defines the color space's name for the life of the process.
        let (root, layer) = unsafe {
            let _: () = msg_send![&*view, setWantsLayer: true];
            let root: Option<Retained<AnyObject>> = msg_send![&*view, layer];
            let root = root.ok_or("the window's view has no layer")?;
            let layer: Option<Retained<AnyObject>> = msg_send![class!(CAMetalLayer), new];
            let layer = layer.ok_or("no Metal layer")?;
            let colors =
                CGColorSpace::with_name(Some(kCGColorSpaceSRGB)).ok_or("no sRGB color space")?;
            let _: () = msg_send![&*layer, setDevice: device];
            let _: () = msg_send![&*layer, setPixelFormat: BGRA8_UNORM];
            let _: () = msg_send![&*layer, setColorspace: &*colors];
            let _: () = msg_send![&*layer, setOpaque: true];
            // Skia may read back what it has drawn for a blend mode.
            let _: () = msg_send![&*layer, setFramebufferOnly: false];
            (root, layer)
        };
        Ok(Self {
            view,
            root,
            layer,
            _window: window,
        })
    }

    /// Make room for frames of `size` pixels at the window's top left corner.
    fn resize(&self, size: (i32, i32)) {
        // SAFETY: the methods have these types, on the main thread.
        without_animation(|| unsafe {
            let window: Option<Retained<AnyObject>> = msg_send![&*self.view, window];
            let scale: f64 = match &window {
                Some(window) => msg_send![&**window, backingScaleFactor],
                None => msg_send![&*self.root, contentsScale],
            };
            let scale = if scale > 0.0 { scale } else { 1.0 };
            let pixels = CGSize::new(f64::from(size.0), f64::from(size.1));
            let points = CGSize::new(pixels.width / scale, pixels.height / scale);
            let bounds: CGRect = msg_send![&*self.root, bounds];
            let flipped: bool = msg_send![&*self.root, contentsAreFlipped];
            let top = if flipped {
                bounds.origin.y
            } else {
                bounds.origin.y + bounds.size.height - points.height
            };
            let frame = CGRect::new(CGPoint::new(bounds.origin.x, top), points);
            let parent: Option<Retained<AnyObject>> = msg_send![&*self.layer, superlayer];
            if parent.is_none() {
                let _: () = msg_send![&*self.root, addSublayer: &*self.layer];
            }
            let _: () = msg_send![&*self.layer, setContentsScale: scale];
            let _: () = msg_send![&*self.layer, setDrawableSize: pixels];
            let _: () = msg_send![&*self.layer, setFrame: frame];
        });
    }

    /// Whether the user is dragging an edge of the window.
    fn in_live_resize(&self) -> bool {
        // SAFETY: a view answers this on the main thread.
        unsafe { msg_send![&*self.view, inLiveResize] }
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        // SAFETY: a layer outside another one ignores this.
        without_animation(|| unsafe {
            let _: () = msg_send![&*self.layer, removeFromSuperlayer];
        });
    }
}

struct Frame {
    surface: Surface,
    drawable: Retained<AnyObject>,
}

struct WindowDevice {
    // Release the drawable before its layer, and both before the context.
    frame: Option<Frame>,
    layer: Layer,
    context: Shared,
    name: String,
    target: Option<Target>,
    /// The next frame appears together with the other changes to the window,
    /// its new size among them.
    together: bool,
    retry: bool,
}

impl WindowDevice {
    fn take_drawable(&mut self) -> Result<Frame, String> {
        let target = self.target.ok_or("the Metal layer has no size")?;
        // SAFETY: a Metal layer hands out its drawables one at a time; the
        // types are those of `CAMetalLayer` and `CAMetalDrawable`.
        let drawable: Option<Retained<AnyObject>> = unsafe {
            let _: () = msg_send![&*self.layer.layer, setPresentsWithTransaction: self.together];
            msg_send![&*self.layer.layer, nextDrawable]
        };
        let Some(drawable) = drawable else {
            // The window server kept them all for a second.
            self.retry = true;
            return Err("no Metal drawable".into());
        };
        // SAFETY: the texture is the drawable's own, and Ganesh retains it.
        let (texture, size) = unsafe {
            let texture: Retained<AnyObject> = msg_send![&*drawable, texture];
            let width: usize = msg_send![&*texture, width];
            let height: usize = msg_send![&*texture, height];
            (texture, (width as i32, height as i32))
        };
        // SAFETY: as above.
        let info = unsafe { gpu::mtl::TextureInfo::new(Retained::as_ptr(&texture).cast()) };
        let render_target = gpu::backend_render_targets::make_mtl(size, &info);
        let surface = gpu::surfaces::wrap_backend_render_target(
            &mut self.context.borrow_mut().skia,
            &render_target,
            gpu::SurfaceOrigin::TopLeft,
            ColorType::BGRA8888,
            ColorSpace::new_srgb(),
            target.props().as_ref(),
        )
        .ok_or("Ganesh rejected the Metal drawable")?;
        Ok(Frame { surface, drawable })
    }
}

impl Device for WindowDevice {
    fn name(&self) -> &str {
        &self.name
    }

    fn lost(&mut self) -> bool {
        self.context.borrow_mut().lost()
    }

    fn resize(&mut self, target: Target) -> Result<(), String> {
        self.frame = None;
        self.layer.resize(target.size);
        self.target = Some(target);
        self.together = true;
        Ok(())
    }

    fn document_surface(&mut self, target: Target) -> Result<Surface, String> {
        self.context.borrow_mut().surface(target)
    }

    fn begin_frame(&mut self) -> Result<&mut Surface, String> {
        self.frame = None;
        self.together |= self.layer.in_live_resize();
        let frame = autoreleasepool(|_| self.take_drawable())?;
        Ok(&mut self.frame.insert(frame).surface)
    }

    fn present(&mut self) -> Result<(), String> {
        let Frame {
            mut surface,
            drawable,
        } = self.frame.take().ok_or("no acquired Metal drawable")?;
        let mut context = self.context.borrow_mut();
        context
            .skia
            .flush_and_submit_surface(&mut surface, gpu::SyncCpu::No);
        drop(surface);
        if context.skia.oomed() || context.lost() {
            return Err(format!("Metal submission failed on {}", self.name));
        }
        let queue = &*context.queue.0;
        let shown = autoreleasepool(|_| {
            // SAFETY: the queue is the one Ganesh has just committed the
            // frame to, so this buffer runs after it. The types are those of
            // `MTLCommandQueue`, `MTLCommandBuffer` and `MTLDrawable`.
            unsafe {
                let buffer: Option<Retained<AnyObject>> = msg_send![queue, commandBuffer];
                let Some(buffer) = buffer else {
                    return false;
                };
                if self.together {
                    // With a transaction, the drawable is presented by hand
                    // once the work on it is on its way to the card.
                    let _: () = msg_send![&*buffer, commit];
                    let _: () = msg_send![&*buffer, waitUntilScheduled];
                    let _: () = msg_send![&*drawable, present];
                } else {
                    let _: () = msg_send![&*buffer, presentDrawable: &*drawable];
                    let _: () = msg_send![&*buffer, commit];
                }
            }
            true
        });
        if !shown {
            return Err(format!("no Metal command buffer on {}", self.name));
        }
        self.together = false;
        Ok(())
    }
}

/// Metal presentation for a single window on the main thread.
pub struct MetalWindow(Compositor<WindowDevice>);

impl MetalWindow {
    /// Open a layer in the window and load the driver, or use the one the
    /// other windows draw with.
    ///
    /// # Safety
    /// Call it on the main thread. The window's view must stay valid until
    /// this renderer drops.
    pub unsafe fn new<W: HasWindowHandle + 'static>(window: Arc<W>) -> Result<Self, String> {
        let context = match shared() {
            Some(context) => context,
            None => share(Context::new()?),
        };
        // SAFETY: the caller promises the same.
        unsafe { Self::with_context(window, context) }
    }

    /// # Safety
    /// As for [`Self::new`].
    pub(super) unsafe fn with_context<W: HasWindowHandle + 'static>(
        window: Arc<W>,
        context: Shared,
    ) -> Result<Self, String> {
        let (layer, name) = {
            let context = context.borrow();
            // SAFETY: the caller promises a live window on the main thread.
            let layer = unsafe { Layer::new(window, &context.device.0) }?;
            (layer, context.name.clone())
        };
        Ok(Self(Compositor::new(WindowDevice {
            frame: None,
            layer,
            context,
            name,
            target: None,
            together: true,
            retry: false,
        })))
    }

    /// The name of the graphics card that draws this window.
    pub fn device_name(&self) -> &str {
        self.0.device.name()
    }

    /// True when this shared device must be released before retrying a frame.
    pub fn is_device_lost(&mut self) -> bool {
        self.0.device.lost()
    }

    /// Present a recording that matches the window's size in pixels, with
    /// in-window popups after the viewport's controls.
    pub fn render_with_overlays(
        &mut self,
        scene: &SceneSnapshot,
        size: (u32, u32),
        overlays: &[WindowOverlay],
    ) -> Result<WindowFrame, String> {
        if size.0 == 0 || size.1 == 0 {
            return Ok(WindowFrame::Suspended);
        }
        if scene.viewport().physical_size() != size {
            return Ok(WindowFrame::Retry);
        }
        self.0.device.retry = false;
        match self.0.draw_with_overlays(scene, overlays) {
            Ok(_) => Ok(WindowFrame::Presented),
            Err(_) if self.0.device.retry => Ok(WindowFrame::Retry),
            Err(error) => Err(error),
        }
    }
}
