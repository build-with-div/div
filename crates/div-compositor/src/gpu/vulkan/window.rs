//! A presentation surface belongs to one window. Compatible windows on
//! the UI thread reuse the same Vulkan device, graphics queue and Ganesh.

use super::{Compositor, Context, Device, Instance, SceneSnapshot, Target};
use ash::{khr, vk};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use skia_safe::Surface;
use std::cell::RefCell;
use std::ffi::CStr;
use std::rc::{Rc, Weak};
use std::sync::Arc;

mod adapters;
mod preparation;
pub use preparation::VulkanPreparation;
mod swapchain;
use swapchain::Swapchain;

/// Which present-capable hardware adapter to try first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GpuPreference {
    /// Prefer the display owner on Windows, then integrated graphics.
    #[default]
    LowPower,
    /// Prefer a discrete graphics card.
    HighPerformance,
}

/// Outcome of submitting a recording to a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowFrame {
    /// The presentation queue accepted the frame.
    Presented,
    /// The window has no drawable area.
    Suspended,
    /// The surface changed. Refresh the viewport before trying again.
    Retry,
}

type Shared = Rc<RefCell<Context>>;

thread_local! {
    // Weak references keep the last window's close sufficient for teardown.
    static DEVICES: RefCell<Vec<Weak<RefCell<Context>>>> = const { RefCell::new(Vec::new()) };
}

fn shared_instance(extension: &'static CStr) -> Option<Arc<Instance>> {
    div_paint::initialize_skia();
    DEVICES.with_borrow_mut(|devices| {
        devices.retain(|d| d.strong_count() != 0);
        devices.iter().filter_map(Weak::upgrade).find_map(|device| {
            let mut context = device.borrow_mut();
            if context.lost() {
                return None;
            }
            let instance = &context.device.instance;
            instance
                .extensions
                .contains(&extension)
                .then(|| Arc::clone(instance))
        })
    })
}

fn instance(extension: &'static CStr) -> Result<Arc<Instance>, String> {
    match shared_instance(extension) {
        Some(shared) => Ok(shared),
        None => Instance::new(&[khr::surface::NAME, extension]).map(Arc::new),
    }
}

struct NativeSurface {
    #[cfg(windows)]
    display: Option<crate::gpu::windows_display::Display>,
    handle: vk::SurfaceKHR,
    api: khr::surface::Instance,
    instance: Arc<Instance>,
    // Keep the display and native window alive through destroy_surface.
    _owner: Box<dyn std::any::Any>,
}

impl Drop for NativeSurface {
    fn drop(&mut self) {
        // SAFETY: all swapchains targeting this surface have been dropped.
        unsafe { self.api.destroy_surface(self.handle, None) };
    }
}

impl NativeSurface {
    fn new<W: HasDisplayHandle + HasWindowHandle + 'static>(owner: Arc<W>) -> Result<Self, String> {
        Self::with_instance(owner, instance)
    }

    fn with_instance<W: HasDisplayHandle + HasWindowHandle + 'static>(
        owner: Arc<W>,
        instance: impl FnOnce(&'static CStr) -> Result<Arc<Instance>, String>,
    ) -> Result<Self, String> {
        let display = owner.display_handle().map_err(|e| e.to_string())?.as_raw();
        let window = owner.window_handle().map_err(|e| e.to_string())?.as_raw();
        let (instance, result) = match (display, window) {
            (RawDisplayHandle::Windows(_), RawWindowHandle::Win32(w)) => {
                let instance = instance(khr::win32_surface::NAME)?;
                let api = khr::win32_surface::Instance::new(&instance.entry, &instance.raw);
                let info = vk::Win32SurfaceCreateInfoKHR::default()
                    .hinstance(w.hinstance.ok_or("window has no module handle")?.get())
                    .hwnd(w.hwnd.get());
                // SAFETY: both handles describe the retained window on this thread.
                let result = unsafe { api.create_win32_surface(&info, None) };
                (instance, result)
            }
            (RawDisplayHandle::Xlib(d), RawWindowHandle::Xlib(w)) => {
                let instance = instance(khr::xlib_surface::NAME)?;
                let api = khr::xlib_surface::Instance::new(&instance.entry, &instance.raw);
                let info = vk::XlibSurfaceCreateInfoKHR::default()
                    .dpy(
                        d.display
                            .ok_or("window has no Xlib display")?
                            .as_ptr()
                            .cast(),
                    )
                    .window(w.window);
                // SAFETY: the window and display are a matching, retained pair.
                let result = unsafe { api.create_xlib_surface(&info, None) };
                (instance, result)
            }
            (RawDisplayHandle::Xcb(d), RawWindowHandle::Xcb(w)) => {
                let instance = instance(khr::xcb_surface::NAME)?;
                let api = khr::xcb_surface::Instance::new(&instance.entry, &instance.raw);
                let info = vk::XcbSurfaceCreateInfoKHR::default()
                    .connection(
                        d.connection
                            .ok_or("window has no XCB connection")?
                            .as_ptr()
                            .cast(),
                    )
                    .window(w.window.get());
                // SAFETY: both handles come from the same retained window.
                let result = unsafe { api.create_xcb_surface(&info, None) };
                (instance, result)
            }
            _ => return Err("unsupported Vulkan window handles".into()),
        };
        Ok(Self {
            #[cfg(windows)]
            display: match window {
                RawWindowHandle::Win32(w) => {
                    Some(crate::gpu::windows_display::Display::new(w.hwnd))
                }
                _ => None,
            },
            handle: result.map_err(|e| format!("create Vulkan surface: {e}"))?,
            api: khr::surface::Instance::new(&instance.entry, &instance.raw),
            instance,
            _owner: Box::new(owner),
        })
    }

    fn candidates(&self, selection: &Selection) -> Result<preparation::Candidates, String> {
        let instance = &self.instance;
        // SAFETY: the instance outlives enumeration and the selected device.
        let adapters = unsafe { instance.raw.enumerate_physical_devices() }
            .map_err(|e| format!("Vulkan enumeration: {e}"))?;
        let several = adapters.len() > 1;
        let display = if several {
            self.display_adapter()
        } else {
            None
        };
        let mut candidates = Vec::new();
        let mut rejected = Vec::new();
        for adapter in adapters {
            // SAFETY: adapter was returned by this instance.
            let props = unsafe { instance.raw.get_physical_device_properties(adapter) };
            let name = props
                .device_name_as_c_str()
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .into_owned();
            let Some(rank) = selection.rank(props.device_type, &name) else {
                rejected.push(format!("{name} excluded by adapter policy"));
                continue;
            };
            if props.api_version < vk::API_VERSION_1_1 {
                rejected.push(format!("{name} predates Vulkan 1.1"));
                continue;
            }
            match self.presentation_queue(adapter) {
                Ok(family) => {
                    let priority = selection.priority(rank, self.drives(adapter, display));
                    candidates.push((priority, adapter, family, name));
                }
                Err(reason) => rejected.push(format!("{name}: {reason}")),
            }
        }
        candidates.sort_by_key(|candidate| candidate.0);
        Ok(preparation::Candidates::new(candidates, rejected, several))
    }

    fn shared(&self, adapter: vk::PhysicalDevice, family: u32) -> Option<Shared> {
        let instance = &self.instance;
        DEVICES.with_borrow(|devices| {
            devices.iter().filter_map(Weak::upgrade).find(|device| {
                let mut context = device.borrow_mut();
                Arc::ptr_eq(&context.device.instance, instance)
                    && context.adapter == adapter
                    && context.family == family
                    && !context.lost()
            })
        })
    }

    fn context(&self, selection: &Selection) -> Result<Shared, String> {
        let instance = &self.instance;
        let mut choices = self.candidates(selection)?;
        while let Some((adapter, family, name)) = choices.next(self) {
            if let Some(device) = self.shared(adapter, family) {
                return Ok(device);
            }
            match Context::create(
                Arc::clone(instance),
                adapter,
                family,
                &name,
                &[khr::swapchain::NAME],
            ) {
                Ok(context) => return Ok(preparation::share(context)),
                Err(e) => choices.rejected.push(format!("{name}: {e}")),
            }
        }
        Err(adapters::no_adapter(&choices.rejected))
    }
}

enum Selection {
    Hardware(GpuPreference),
    #[cfg(all(test, feature = "vulkan-comparison"))]
    Diagnostic(String),
}

impl Selection {
    fn rank(&self, kind: vk::PhysicalDeviceType, name: &str) -> Option<u8> {
        let name = name.to_ascii_lowercase();
        #[cfg(all(test, feature = "vulkan-comparison"))]
        if let Self::Diagnostic(filter) = self {
            return name.contains(&filter.to_ascii_lowercase()).then_some(0);
        }
        if [
            "llvmpipe",
            "lavapipe",
            "swiftshader",
            "softpipe",
            "basic render",
            "basic display",
            "microsoft warp",
            "warp adapter",
            "software rasterizer",
            "virtio",
            "parallels",
            "virtualbox",
            "vmware",
            "virgl",
        ]
        .iter()
        .any(|marker| name.contains(marker))
        {
            return None;
        }
        let discrete = matches!(self, Self::Hardware(GpuPreference::HighPerformance));
        match kind {
            vk::PhysicalDeviceType::INTEGRATED_GPU => Some(u8::from(discrete)),
            vk::PhysicalDeviceType::DISCRETE_GPU => Some(u8::from(!discrete)),
            _ => None,
        }
    }
}

struct WindowDevice {
    // Drop the chain before its surface and every surface before its context.
    chain: Option<Swapchain>,
    surface: NativeSurface,
    context: Shared,
    name: String,
    retry: bool,
    rebuild: bool,
    selection: Selection,
    reselect: bool,
}

fn failure(context: &Shared, retry: &mut bool, operation: &str, error: vk::Result) -> String {
    *retry = error == vk::Result::ERROR_OUT_OF_DATE_KHR;
    if error == vk::Result::ERROR_DEVICE_LOST {
        context.borrow_mut().lost = true;
    }
    format!("{operation}: {error}")
}

impl Device for WindowDevice {
    fn name(&self) -> &str {
        &self.name
    }
    fn lost(&mut self) -> bool {
        self.context.borrow_mut().lost()
    }
    fn document_surface(&mut self, target: Target) -> Result<Surface, String> {
        self.context.borrow_mut().surface(target)
    }
    fn resize(&mut self, target: Target) -> Result<(), String> {
        #[cfg(all(test, windows, feature = "vulkan-win32-test"))]
        let _time = tests::private_desktop::handoff::Phase::start("swapchain");
        self.chain.take();
        self.refresh_adapter()?;
        self.rebuild = false;
        match Swapchain::new(&self.surface, &self.context, target) {
            Ok(chain) => {
                self.chain = Some(chain);
                Ok(())
            }
            Err(e) => Err(failure(
                &self.context,
                &mut self.retry,
                "create swapchain",
                e,
            )),
        }
    }
    fn begin_frame(&mut self) -> Result<&mut Surface, String> {
        #[cfg(all(test, windows, feature = "vulkan-win32-test"))]
        let _time = tests::private_desktop::handoff::Phase::start("acquire");
        let chain = self.chain.as_mut().ok_or("Vulkan swapchain unavailable")?;
        match chain.acquire() {
            Ok((surface, suboptimal)) => {
                self.rebuild |= suboptimal;
                Ok(surface)
            }
            Err(e) => Err(failure(
                &self.context,
                &mut self.retry,
                "acquire swapchain image",
                e,
            )),
        }
    }
    fn present(&mut self) -> Result<(), String> {
        let chain = self.chain.as_mut().ok_or("Vulkan swapchain unavailable")?;
        #[cfg(all(test, windows, feature = "vulkan-win32-test"))]
        let _time = tests::private_desktop::handoff::Phase::start("submit and present");
        let result = chain.present(&mut self.context.borrow_mut());
        match result {
            Ok(suboptimal) => {
                self.rebuild |= suboptimal;
                Ok(())
            }
            Err(e) => Err(failure(
                &self.context,
                &mut self.retry,
                "present swapchain image",
                e,
            )),
        }
    }
}

/// Vulkan presentation for a single native window on its owning thread.
pub struct VulkanWindow(Compositor<WindowDevice>);

impl VulkanWindow {
    /// Open a surface and select a hardware graphics queue that can present to it.
    ///
    /// # Safety
    /// The window and its display must remain valid and unchanged until this
    /// renderer drops. Use the owning thread and no other swapchain for this window.
    pub unsafe fn new<W: HasDisplayHandle + HasWindowHandle + 'static>(
        window: Arc<W>,
        preference: GpuPreference,
    ) -> Result<Self, String> {
        Self::open(NativeSurface::new(window)?, Selection::Hardware(preference))
    }

    fn open(surface: NativeSurface, selection: Selection) -> Result<Self, String> {
        let context = surface.context(&selection)?;
        Ok(Self::from_context(surface, selection, context))
    }

    fn from_context(surface: NativeSurface, selection: Selection, context: Shared) -> Self {
        let name = context.borrow().name.clone();
        Self(Compositor::new(WindowDevice {
            chain: None,
            surface,
            context,
            name,
            retry: false,
            rebuild: false,
            selection,
            reselect: false,
        }))
    }

    /// Driver-reported name of the adapter drawing this window.
    pub fn device_name(&self) -> &str {
        self.0.device.name()
    }

    /// True when this shared device must be released before retrying a frame.
    pub fn is_device_lost(&mut self) -> bool {
        self.0.device.lost()
    }

    /// Present only a recording matching the current physical window size.
    pub fn render(
        &mut self,
        scene: &SceneSnapshot,
        size: (u32, u32),
    ) -> Result<WindowFrame, String> {
        self.render_with_overlays(scene, size, &[])
    }

    /// Add in-window popups after viewport controls, before presentation.
    pub fn render_with_overlays(
        &mut self,
        scene: &SceneSnapshot,
        size: (u32, u32),
        overlays: &[crate::WindowOverlay],
    ) -> Result<WindowFrame, String> {
        if size.0 == 0 || size.1 == 0 {
            return Ok(WindowFrame::Suspended);
        }
        if scene.viewport().physical_size() != size {
            return Ok(WindowFrame::Retry);
        }
        if self.0.device.rebuild {
            self.0.content = None;
        }
        self.0.device.retry = false;
        match self.0.draw_with_overlays(scene, overlays) {
            Ok(_) => Ok(WindowFrame::Presented),
            Err(_) if self.0.device.retry => Ok(WindowFrame::Retry),
            Err(error) => Err(error),
        }
    }
}

#[cfg(test)]
mod tests;
