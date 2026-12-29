//! Dynamically loaded Vulkan 1.1. No surface extensions are needed for
//! offscreen rendering. Native handles never escape their owning context.

use super::{Compositor, Device, Target};
use crate::SceneSnapshot;
use ash::{vk, vk::Handle, Entry};
use skia_safe::{gpu, ColorType, Surface};
use std::ffi::CStr;
use std::sync::Arc;

#[cfg(feature = "vulkan-comparison")]
mod timing;
mod window;
pub use window::{GpuPreference, VulkanPreparation, VulkanWindow, WindowFrame};

struct Instance {
    raw: ash::Instance,
    entry: Entry,
    extensions: Vec<&'static CStr>,
}

impl Instance {
    fn new(extensions: &[&'static CStr]) -> Result<Self, String> {
        #[cfg(windows)]
        let path = super::windows_loader::system_loader()?;
        // SAFETY: use the platform Vulkan loader and retain its library in
        // Instance until all calls through its function pointers have ended.
        #[cfg(windows)]
        let entry = unsafe { Entry::load_from(path) };
        #[cfg(not(windows))]
        // SAFETY: ash opens the system Vulkan loader and owns its library.
        let entry = unsafe { Entry::load() };
        let entry = entry.map_err(|e| format!("Vulkan loader: {e}"))?;
        // SAFETY: no instance needed for this loader-level query.
        let version = unsafe { entry.try_enumerate_instance_version() }
            .map_err(|e| format!("Vulkan loader version: {e}"))?
            .unwrap_or(vk::API_VERSION_1_0);
        if version < vk::API_VERSION_1_1 {
            return Err("Vulkan loader predates 1.1".into());
        }
        let app = vk::ApplicationInfo::default()
            .application_name(c"Div")
            .api_version(vk::API_VERSION_1_1);
        let names: Vec<_> = extensions.iter().map(|name| name.as_ptr()).collect();
        let info = vk::InstanceCreateInfo::default()
            .application_info(&app)
            .enabled_extension_names(&names);
        // SAFETY: application info and name are live throughout creation.
        let raw = unsafe { entry.create_instance(&info, None) }
            .map_err(|e| format!("Vulkan instance: {e}"))?;
        Ok(Self {
            raw,
            entry,
            extensions: extensions.to_vec(),
        })
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        // SAFETY: the last owner releases the instance after all its devices.
        unsafe { self.raw.destroy_instance(None) };
    }
}

struct LogicalDevice {
    raw: ash::Device,
    instance: Arc<Instance>,
}

impl Drop for LogicalDevice {
    fn drop(&mut self) {
        // SAFETY: exclusive teardown after all Skia objects have been dropped.
        // No other user can submit to the device during this wait.
        unsafe {
            if let Err(e) = self.raw.device_wait_idle() {
                eprintln!("Vulkan shutdown: {e}");
            }
            self.raw.destroy_device(None);
        }
    }
}

struct Context<S = gpu::DirectContext> {
    // Drop Ganesh before the device, instance and loader, in that order.
    skia: S,
    device: LogicalDevice,
    adapter: vk::PhysicalDevice,
    family: u32,
    queue: vk::Queue,
    // Acquire and present go through ash. Ganesh may not have seen the
    // failure yet when another window tries to use the same queue.
    lost: bool,
    name: String,
}

impl Context {
    fn offscreen(filter: &str) -> Result<Self, String> {
        div_paint::initialize_skia();
        let instance = Arc::new(Instance::new(&[])?);
        // SAFETY: the instance owns the handles throughout the enumeration.
        let adapters = unsafe { instance.raw.enumerate_physical_devices() }
            .map_err(|e| format!("Vulkan enumeration: {e}"))?;
        let mut failures = Vec::new();
        for adapter in adapters {
            // SAFETY: this physical device belongs to the live instance.
            let props = unsafe { instance.raw.get_physical_device_properties(adapter) };
            let name = props
                .device_name_as_c_str()
                .map_err(|e| format!("Vulkan device name: {e}"))?
                .to_string_lossy()
                .into_owned();
            if !name.to_lowercase().contains(&filter.to_lowercase()) {
                failures.push(format!("{name} did not match {filter:?}"));
                continue;
            }
            if props.api_version < vk::API_VERSION_1_1 {
                failures.push(format!("{name} predates Vulkan 1.1"));
                continue;
            }
            // SAFETY: the physical device remains live for this query.
            let queues = unsafe {
                instance
                    .raw
                    .get_physical_device_queue_family_properties(adapter)
            };
            let Some(family) = queues.iter().position(|q| {
                q.queue_count > 0 && q.queue_flags.contains(vk::QueueFlags::GRAPHICS)
            }) else {
                failures.push(format!("{name} has no graphics queue"));
                continue;
            };
            match Self::create(Arc::clone(&instance), adapter, family as u32, &name, &[]) {
                Ok(context) => return Ok(context),
                Err(error) => failures.push(format!("{name}: {error}")),
            }
        }
        Err(format!(
            "no suitable Vulkan 1.1 device ({} adapters checked): {}",
            failures.len(),
            failures.join(", ")
        ))
    }

    fn create(
        instance: Arc<Instance>,
        adapter: vk::PhysicalDevice,
        family: u32,
        name: &str,
        extensions: &[&CStr],
    ) -> Result<Self, String> {
        let queues = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(family)
            .queue_priorities(&[1.0])];
        let names: Vec<_> = extensions.iter().map(|name| name.as_ptr()).collect();
        let info = vk::DeviceCreateInfo::default()
            .queue_create_infos(&queues)
            .enabled_extension_names(&names);
        // SAFETY: family advertises a graphics queue, and all referenced
        // creation data lives through this call. No optional features needed.
        let raw = unsafe { instance.raw.create_device(adapter, &info, None) }
            .map_err(|e| format!("create device: {e}"))?;
        Self::attach(
            LogicalDevice { raw, instance },
            adapter,
            family,
            name,
            extensions,
        )
    }

    fn attach(
        device: LogicalDevice,
        adapter: vk::PhysicalDevice,
        family: u32,
        name: &str,
        extensions: &[&CStr],
    ) -> Result<Self, String> {
        let instance = &device.instance;
        // SAFETY: queue zero is the one requested above.
        let queue = unsafe { device.raw.get_device_queue(family, 0) };
        let unresolved = std::cell::OnceCell::new();
        let resolve = |request| {
            // SAFETY: Ganesh supplies a terminated function name and a live
            // dispatch handle (or null instance for a global function).
            let proc = unsafe {
                match request {
                    gpu::vk::GetProcOf::Instance(handle, symbol) => instance
                        .entry
                        .get_instance_proc_addr(vk::Instance::from_raw(handle as u64), symbol),
                    gpu::vk::GetProcOf::Device(handle, symbol) => instance
                        .raw
                        .get_device_proc_addr(vk::Device::from_raw(handle as u64), symbol),
                }
            };
            if let Some(function) = proc {
                return function as *const std::ffi::c_void;
            }
            // Keep the first failed lookup for diagnostics. Only Ganesh
            // knows which of its requests are mandatory.
            unresolved.get_or_init(|| {
                // SAFETY: copy the supplied C string before returning to Ganesh.
                unsafe { request.name() }.to_string_lossy().into_owned()
            });
            std::ptr::null()
        };
        // Ganesh transitions to PRESENT_SRC_KHR only when told that the
        // Vulkan device actually enabled the swapchain extension.
        let instance_extensions = extension_names(&instance.extensions)?;
        let device_extensions = extension_names(extensions)?;
        // SAFETY: the borrowed handles all come from this instance. Both
        // backend and resolver are scoped to context creation. The owning
        // LogicalDevice outlives Ganesh, including on initialization failure.
        let mut backend = unsafe {
            gpu::vk::BackendContext::new_with_extensions(
                instance.raw.handle().as_raw() as _,
                adapter.as_raw() as _,
                device.raw.handle().as_raw() as _,
                (queue.as_raw() as _, family as usize),
                &resolve,
                &instance_extensions,
                &device_extensions,
            )
        };
        backend.set_max_api_version(vk::API_VERSION_1_1);
        let mut options = gpu::ContextOptions::default();
        // Keep hinted masks for ordinary UI text, including headings.
        options.min_distance_field_font_size = options.glyphs_as_paths_font_size;
        // The bindings supply no allocator. Ganesh creates one only in
        // Skia builds compiled with SK_USE_VMA.
        let failure = || match unresolved.get() {
            Some(symbol) => format!("Ganesh could not initialize Vulkan (unresolved {symbol})"),
            None => {
                "Ganesh could not initialize Vulkan (check Skia was built with -DSK_USE_VMA)".into()
            }
        };
        let mut skia = gpu::direct_contexts::make_vulkan(&backend, &options).ok_or_else(failure)?;
        drop(backend);
        skia.set_resource_cache_limit(64 * 1024 * 1024);
        Ok(Self {
            skia,
            device,
            adapter,
            family,
            queue,
            lost: false,
            name: name.to_owned(),
        })
    }

    fn lost(&mut self) -> bool {
        self.lost = self.lost || self.skia.is_device_lost() || self.skia.abandoned();
        self.lost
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
        .ok_or_else(|| format!("Vulkan surface allocation failed for {:?}", target.size))
    }
}

fn extension_names<'a>(names: &[&'a CStr]) -> Result<Vec<&'a str>, String> {
    names
        .iter()
        .map(|name| name.to_str().map_err(|e| e.to_string()))
        .collect()
}

struct Offscreen {
    frame: Option<Surface>,
    context: Context,
}

impl Device for Offscreen {
    fn name(&self) -> &str {
        &self.context.name
    }
    fn lost(&mut self) -> bool {
        self.context.lost()
    }
    fn resize(&mut self, target: Target) -> Result<(), String> {
        self.frame = Some(self.context.surface(target)?);
        Ok(())
    }
    fn document_surface(&mut self, target: Target) -> Result<Surface, String> {
        self.context.surface(target)
    }
    fn begin_frame(&mut self) -> Result<&mut Surface, String> {
        self.frame
            .as_mut()
            .ok_or_else(|| "Vulkan target is missing".into())
    }
    fn present(&mut self) -> Result<(), String> {
        let ctx = &mut self.context.skia;
        ctx.flush(None);
        if !ctx.submit(gpu::SyncCpu::No) || ctx.oomed() || self.lost() {
            return Err(format!("Vulkan submission failed on {}", self.name()));
        }
        Ok(())
    }
}

/// Offscreen diagnostic. Unlike automatic window selection, this allows
/// software Vulkan so comparisons can run without a display or graphics card.
pub struct VulkanOffscreen(Compositor<Offscreen>);

impl VulkanOffscreen {
    /// Use the first working Vulkan 1.1 graphics device whose name contains
    /// the given string. An empty string permits any device.
    pub fn new(device_filter: &str) -> Result<Self, String> {
        let context = Context::offscreen(device_filter)?;
        Ok(Self(Compositor::new(Offscreen {
            frame: None,
            context,
        })))
    }

    /// Physical device name reported by the Vulkan driver.
    pub fn device_name(&self) -> &str {
        self.0.device.name()
    }

    /// Draw and synchronously read this diagnostic's own surface as top-down
    /// premultiplied sRGB RGBA. Presentation itself never needs this copy.
    pub fn render_rgba(&mut self, scene: &SceneSnapshot) -> Result<Vec<u8>, String> {
        self.0.draw(scene)?;
        self.read_rgba()
    }

    fn read_rgba(&mut self) -> Result<Vec<u8>, String> {
        let surface = self
            .0
            .device
            .frame
            .as_mut()
            .ok_or("missing offscreen frame")?;
        let info = surface.image_info().with_color_type(ColorType::RGBA8888);
        let stride = (surface.width() as usize)
            .checked_mul(4)
            .ok_or("RGBA row too wide")?;
        let len = stride
            .checked_mul(surface.height() as usize)
            .ok_or("RGBA frame too large")?;
        let mut pixels = Vec::new();
        pixels
            .try_reserve_exact(len)
            .map_err(|e| format!("RGBA allocation: {e}"))?;
        pixels.resize(len, 0);
        if !surface.read_pixels(&info, &mut pixels, stride, (0, 0)) {
            return Err("Vulkan surface readback failed".into());
        }
        Ok(pixels)
    }
}
