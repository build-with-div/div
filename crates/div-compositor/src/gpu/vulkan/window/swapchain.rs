//! FIFO presentation on the graphics queue. A fence protects acquisition.
//! One semaphore per image protects presentation until that same image
//! returns from the presentation engine.

use super::{Context, NativeSurface, Shared, Target};
use ash::{khr, vk, vk::Handle};
use skia_safe::{gpu, surfaces, ColorSpace, ColorType, Surface};
use std::rc::Rc;

type Result<T> = std::result::Result<T, vk::Result>;

mod requirements;
pub(super) use requirements::check_surface;

struct Frame {
    surface: Surface,
    _target: gpu::BackendRenderTarget,
    ready: vk::Semaphore,
}

pub(super) struct Swapchain {
    context: Shared,
    api: khr::swapchain::Device,
    handle: vk::SwapchainKHR,
    fence: vk::Fence,
    images: Vec<Frame>,
    acquired: Option<u32>,
}

fn format(formats: &[vk::SurfaceFormatKHR]) -> Result<(vk::Format, gpu::vk::Format, ColorType)> {
    // Div already composites into sRGB-encoded bytes. An sRGB attachment
    // would apply the transfer function a second time.
    for choice in [
        (
            vk::Format::B8G8R8A8_UNORM,
            gpu::vk::Format::B8G8R8A8_UNORM,
            ColorType::BGRA8888,
        ),
        (
            vk::Format::R8G8B8A8_UNORM,
            gpu::vk::Format::R8G8B8A8_UNORM,
            ColorType::RGBA8888,
        ),
    ] {
        if formats.iter().any(|f| {
            f.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR
                && (f.format == choice.0 || f.format == vk::Format::UNDEFINED)
        }) {
            return Ok(choice);
        }
    }
    Err(vk::Result::ERROR_FORMAT_NOT_SUPPORTED)
}

fn extent(caps: &vk::SurfaceCapabilitiesKHR, (width, height): (u32, u32)) -> Result<vk::Extent2D> {
    let size = vk::Extent2D { width, height };
    let fixed = caps.current_extent.width != u32::MAX;
    if width == 0
        || height == 0
        || (fixed && caps.current_extent != size)
        || width < caps.min_image_extent.width
        || height < caps.min_image_extent.height
        || width > caps.max_image_extent.width
        || height > caps.max_image_extent.height
    {
        // Never let the compositor stretch an earlier size to the new one.
        return Err(vk::Result::ERROR_OUT_OF_DATE_KHR);
    }
    Ok(size)
}

#[cfg(windows)]
mod warmup;
#[cfg(windows)]
pub(super) use warmup::prepare_presentation;

fn create(
    window: &NativeSurface,
    adapter: vk::PhysicalDevice,
    api: &khr::swapchain::Device,
    dimensions: (u32, u32),
) -> Result<(
    vk::SwapchainKHR,
    gpu::vk::Format,
    ColorType,
    vk::ImageUsageFlags,
)> {
    #[cfg(all(test, windows, feature = "vulkan-win32-test"))]
    let query = super::tests::private_desktop::handoff::Phase::start("surface queries");
    let requirements::Support {
        caps,
        formats: (native_format, skia_format, color),
        usage,
        alpha,
    } = requirements::query(window, adapter)?;
    #[cfg(all(test, windows, feature = "vulkan-win32-test"))]
    drop(query);
    let size = extent(&caps, dimensions)?;
    let count = if caps.max_image_count == 1 {
        1
    } else {
        caps.min_image_count.max(2)
    };
    let info = vk::SwapchainCreateInfoKHR::default()
        .surface(window.handle)
        .min_image_count(count)
        .image_format(native_format)
        .image_color_space(vk::ColorSpaceKHR::SRGB_NONLINEAR)
        .image_extent(size)
        .image_array_layers(1)
        .image_usage(usage)
        .image_sharing_mode(vk::SharingMode::EXCLUSIVE)
        .pre_transform(vk::SurfaceTransformFlagsKHR::IDENTITY)
        .composite_alpha(alpha)
        .present_mode(vk::PresentModeKHR::FIFO)
        .clipped(true);
    #[cfg(all(test, windows, feature = "vulkan-win32-test"))]
    let creation = super::tests::private_desktop::handoff::Phase::start("vkCreateSwapchainKHR");
    // SAFETY: FIFO is required. The other parameters are supported by
    // this surface, whose previous chain has already been released.
    let handle = unsafe { api.create_swapchain(&info, None) }?;
    #[cfg(all(test, windows, feature = "vulkan-win32-test"))]
    drop(creation);
    Ok((handle, skia_format, color, usage))
}

impl Swapchain {
    pub(super) fn new(window: &NativeSurface, context: &Shared, target: Target) -> Result<Self> {
        let (adapter, api) = {
            let ctx = context.borrow();
            (
                ctx.adapter,
                khr::swapchain::Device::new(&window.instance.raw, &ctx.device.raw),
            )
        };
        let (handle, skia_format, color, usage) =
            create(window, adapter, &api, target.viewport.physical_size())?;
        let mut chain = Self {
            context: Rc::clone(context),
            api,
            handle,
            fence: vk::Fence::null(),
            images: Vec::new(),
            acquired: None,
        };
        // Declare the borrow after chain, so cleanup can borrow the context
        // again even when wrapping an intermediate image fails.
        let mut ctx = context.borrow_mut();
        // SAFETY: live device and chain, initially unsignalled fence.
        let images = unsafe {
            chain.fence = ctx
                .device
                .raw
                .create_fence(&vk::FenceCreateInfo::default(), None)?;
            chain.api.get_swapchain_images(handle)?
        };
        for image in images {
            // SAFETY: swapchain images have no client allocation. The owning
            // chain releases all wrappers before destroying the images.
            let mut image_info = unsafe {
                gpu::vk::ImageInfo::new(
                    image.as_raw() as _,
                    gpu::vk::Alloc::default(),
                    gpu::vk::ImageTiling::OPTIMAL,
                    gpu::vk::ImageLayout::UNDEFINED,
                    skia_format,
                    1,
                    ctx.family,
                    None,
                    None,
                    None,
                )
            };
            image_info.image_usage_flags = usage.as_raw();
            let backend = gpu::backend_render_targets::make_vk(target.size, &image_info);
            let surface = gpu::surfaces::wrap_backend_render_target(
                &mut ctx.skia,
                &backend,
                gpu::SurfaceOrigin::TopLeft,
                color,
                ColorSpace::new_srgb(),
                target.props().as_ref(),
            )
            .ok_or(vk::Result::ERROR_FORMAT_NOT_SUPPORTED)?;
            // SAFETY: each image owns a distinct binary semaphore.
            let ready = unsafe {
                ctx.device
                    .raw
                    .create_semaphore(&vk::SemaphoreCreateInfo::default(), None)
            }?;
            chain.images.push(Frame {
                surface,
                _target: backend,
                ready,
            });
        }
        Ok(chain)
    }

    pub(super) fn acquire(&mut self) -> Result<(&mut Surface, bool)> {
        let ctx = self.context.borrow();
        // SAFETY: one acquisition per frame. The fence is either new or
        // reset after the previous successful wait. Bound the wait for a
        // drawable image in case the compositor stops serving the window.
        let (index, suboptimal) = unsafe {
            let acquired = self.api.acquire_next_image(
                self.handle,
                1_000_000_000,
                vk::Semaphore::null(),
                self.fence,
            )?;
            ctx.device
                .raw
                .wait_for_fences(&[self.fence], true, u64::MAX)?;
            ctx.device.raw.reset_fences(&[self.fence])?;
            acquired
        };
        self.acquired = Some(index);
        Ok((&mut self.images[index as usize].surface, suboptimal))
    }

    pub(super) fn present(&mut self, ctx: &mut Context) -> Result<bool> {
        let index = self
            .acquired
            .take()
            .ok_or(vk::Result::ERROR_INITIALIZATION_FAILED)?;
        let image = &mut self.images[index as usize];
        ctx.skia.flush_surface_with_access(
            &mut image.surface,
            surfaces::BackendSurfaceAccess::Present,
            &gpu::FlushInfo::default(),
        );
        #[cfg(all(windows, feature = "startup-timing"))]
        crate::gpu::startup::mark("flush");
        if !ctx.skia.submit(gpu::SyncCpu::No) || ctx.skia.is_device_lost() {
            return Err(vk::Result::ERROR_DEVICE_LOST);
        }
        if ctx.skia.oomed() {
            return Err(vk::Result::ERROR_OUT_OF_DEVICE_MEMORY);
        }
        #[cfg(all(windows, feature = "startup-timing"))]
        crate::gpu::startup::mark("submit");
        let ready = [image.ready];
        let chains = [self.handle];
        let indices = [index];
        // The binding does not expose signal semaphores in FlushInfo.
        // A signal-only submission covers all prior work on this same queue.
        let signal = vk::SubmitInfo::default().signal_semaphores(&ready);
        let present = vk::PresentInfoKHR::default()
            .wait_semaphores(&ready)
            .swapchains(&chains)
            .image_indices(&indices);
        // SAFETY: only the UI thread submits. Waiting for acquisition above
        // guarantees the previous presentation has consumed this semaphore.
        unsafe {
            ctx.device
                .raw
                .queue_submit(ctx.queue, &[signal], vk::Fence::null())?;
            #[cfg(all(test, windows, feature = "vulkan-win32-test"))]
            let _time = super::tests::private_desktop::handoff::Phase::start("vkQueuePresentKHR");
            self.api.queue_present(ctx.queue, &present)
        }
    }
}

impl Drop for Swapchain {
    fn drop(&mut self) {
        let mut ctx = self.context.borrow_mut();
        // A failed paint can leave commands recorded but not yet submitted.
        // Waiting for the queue alone would miss them on a shared context.
        if self.acquired.is_some() && !ctx.lost() {
            ctx.skia.flush_and_submit();
        }
        // SAFETY: idle only at teardown, never on the steady-state path.
        // Finish outstanding uses before dropping borrowed image wrappers.
        unsafe {
            if let Err(e) = ctx.device.raw.queue_wait_idle(ctx.queue) {
                ctx.lost |= e == vk::Result::ERROR_DEVICE_LOST;
                eprintln!("Vulkan swapchain shutdown: {e}");
            }
            ctx.skia.check_async_work_completion();
            for image in self.images.drain(..) {
                ctx.device.raw.destroy_semaphore(image.ready, None);
                drop(image);
            }
            ctx.device.raw.destroy_fence(self.fence, None);
            self.api.destroy_swapchain(self.handle, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_stretch_or_draw_minimized() {
        let mut caps = vk::SurfaceCapabilitiesKHR::default();
        caps.current_extent = vk::Extent2D {
            width: u32::MAX,
            height: u32::MAX,
        };
        caps.min_image_extent = vk::Extent2D {
            width: 1,
            height: 1,
        };
        caps.max_image_extent = vk::Extent2D {
            width: 4000,
            height: 3000,
        };
        assert!(extent(&caps, (0, 0)).is_err());
        assert!(extent(&caps, (4001, 3000)).is_err());
        caps.current_extent = extent(&caps, (800, 600)).unwrap();
        assert!(extent(&caps, (800, 600)).is_ok());
        assert!(extent(&caps, (801, 600)).is_err());
    }

    #[test]
    fn require_an_encoded_byte_target() {
        let mut f = vk::SurfaceFormatKHR::default()
            .color_space(vk::ColorSpaceKHR::SRGB_NONLINEAR)
            .format(vk::Format::B8G8R8A8_SRGB);
        assert!(format(&[f]).is_err());
        f.format = vk::Format::R8G8B8A8_UNORM;
        assert_eq!(format(&[f]).unwrap().2, ColorType::RGBA8888);
    }
}
