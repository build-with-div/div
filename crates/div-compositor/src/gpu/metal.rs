//! Metal through Ganesh, for windows on macOS. Objective-C objects never
//! escape their owning context. The few calls Div makes to Metal and Core
//! Animation go through the Objective-C runtime.

use super::{Compositor, Device, Target};
use crate::SceneSnapshot;
use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use skia_safe::{gpu, ColorType, Surface};
use std::ffi::{c_char, CStr};

mod preparation;
#[cfg(test)]
mod tests;
mod window;
pub use preparation::MetalPreparation;
pub use window::MetalWindow;

#[link(name = "Metal", kind = "framework")]
unsafe extern "C-unwind" {
    fn MTLCreateSystemDefaultDevice() -> *mut AnyObject;
}

/// A Metal device or command queue. Metal lets every thread use both.
struct Handle(Retained<AnyObject>);

// SAFETY: Apple's Metal Programming Guide, "Command Organization and
// Execution Model", names devices and command queues as thread-safe.
unsafe impl Send for Handle {}

impl Handle {
    fn raw(&self) -> gpu::mtl::Handle {
        Retained::as_ptr(&self.0).cast()
    }
}

struct Context<S = gpu::DirectContext> {
    // Drop Ganesh before the queue and the device.
    skia: S,
    queue: Handle,
    device: Handle,
    name: String,
}

impl Context {
    fn new() -> Result<Self, String> {
        div_paint::initialize_skia();
        // SAFETY: the function takes nothing and returns an object the
        // caller owns, or null.
        let device = unsafe { Retained::from_raw(MTLCreateSystemDefaultDevice()) }
            .ok_or("this Mac has no Metal device")?;
        let name = device_name(&device);
        // SAFETY: a `newCommandQueue` takes nothing and returns an owned
        // object, or nil.
        let queue: Option<Retained<AnyObject>> = unsafe { msg_send![&*device, newCommandQueue] };
        let queue = queue.ok_or_else(|| format!("{name} has no command queue"))?;
        Self::attach(Handle(device), Handle(queue), name)
    }

    fn attach(device: Handle, queue: Handle, name: String) -> Result<Self, String> {
        // SAFETY: both are live Metal objects of one device, which Ganesh
        // retains for itself.
        let backend = unsafe { gpu::mtl::BackendContext::new(device.raw(), queue.raw()) };
        let mut options = gpu::ContextOptions::default();
        // Keep masks for ordinary UI text, including headings, as with Vulkan.
        options.min_distance_field_font_size = options.glyphs_as_paths_font_size;
        let mut skia = gpu::direct_contexts::make_metal(&backend, &options)
            .ok_or_else(|| format!("Ganesh could not initialize Metal on {name}"))?;
        skia.set_resource_cache_limit(64 * 1024 * 1024);
        Ok(Self {
            skia,
            queue,
            device,
            name,
        })
    }

    fn lost(&mut self) -> bool {
        self.skia.is_device_lost() || self.skia.abandoned()
    }

    fn surface(&mut self, target: Target) -> Result<Surface, String> {
        gpu::surfaces::render_target(
            &mut self.skia,
            gpu::Budgeted::No,
            &target.info(),
            0,
            gpu::SurfaceOrigin::TopLeft,
            target.props().as_ref(),
            false,
            false,
        )
        .ok_or_else(|| format!("Metal surface allocation failed for {:?}", target.size))
    }

    /// Ganesh and the driver build pipelines at the first flush. Draw the
    /// picture of the last software frame, and the copy from the document to
    /// a window, once on the calling thread.
    fn prime(&mut self, scene: &SceneSnapshot) -> Result<(), String> {
        let target = Target::for_scene(scene)?;
        let mut document = self.surface(target)?;
        let size = target.size;
        scene
            .picture
            .replay_gpu_content(&mut document, &[skia_safe::IRect::from_wh(size.0, size.1)])?;
        let info = target.info().with_color_type(ColorType::BGRA8888);
        let mut frame = gpu::surfaces::render_target(
            &mut self.skia,
            gpu::Budgeted::No,
            &info,
            0,
            gpu::SurfaceOrigin::TopLeft,
            target.props().as_ref(),
            false,
            false,
        )
        .ok_or("no surface for the copy")?;
        super::copy_document(&mut document, &mut frame);
        self.skia
            .flush_and_submit_surface(&mut frame, gpu::SyncCpu::Yes);
        Ok(())
    }
}

fn device_name(device: &AnyObject) -> String {
    // SAFETY: a Metal device's `name` is an `NSString`, whose UTF-8 form is
    // terminated and lives as long as the string's autorelease pool.
    objc2::rc::autoreleasepool(|_| unsafe {
        let name: Option<Retained<AnyObject>> = msg_send![device, name];
        let text: *const c_char = match &name {
            Some(name) => msg_send![&**name, UTF8String],
            None => std::ptr::null(),
        };
        if text.is_null() {
            "unnamed Metal device".into()
        } else {
            CStr::from_ptr(text).to_string_lossy().into_owned()
        }
    })
}

/// A virtual machine's graphics card passes its work to another driver. As
/// with Vulkan, windows there are drawn by the processor.
fn is_virtual(name: &str) -> bool {
    name.to_ascii_lowercase().contains("paravirtual")
}
