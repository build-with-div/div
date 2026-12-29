//! Some Win32 drivers initialize presentation on the first swapchain.
//! A worker must never wait for messages sent to the app's HWND, or
//! take ownership of that HWND while softbuffer can still be painting.
//! Pay the cold cost with a private, never shown window on this thread.
use super::{create, khr, vk, Context, NativeSurface};
use std::ptr::null_mut;
use windows_sys::{
    core::w,
    Win32::{
        Foundation::HWND,
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
        },
    },
};

struct Hidden(HWND);
impl Drop for Hidden {
    fn drop(&mut self) {
        // SAFETY: created on this thread and no surface still refers to it.
        unsafe { DestroyWindow(self.0) };
    }
}

const SIZE: u32 = 16;

fn surface(ctx: &Context) -> Option<NativeSurface> {
    let instance = ctx.device.instance.clone();
    let api = khr::win32_surface::Instance::new(&instance.entry, &instance.raw);
    // SAFETY: system class, no parent or menu, no WS_VISIBLE or activation.
    // Surface ownership keeps the window alive until vkDestroySurfaceKHR.
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        if module.is_null() {
            return None;
        }
        let hwnd = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            w!("STATIC"),
            w!(""),
            WS_POPUP,
            0,
            0,
            SIZE as i32,
            SIZE as i32,
            null_mut(),
            null_mut(),
            module,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return None;
        }
        let owner = Hidden(hwnd);
        let info = vk::Win32SurfaceCreateInfoKHR::default()
            .hinstance(module as _)
            .hwnd(hwnd as _);
        Some(NativeSurface {
            display: None,
            handle: api.create_win32_surface(&info, None).ok()?,
            api: khr::surface::Instance::new(&instance.entry, &instance.raw),
            instance,
            _owner: Box::new(owner),
        })
    }
}

fn initialize_swapchain(ctx: &Context) -> Result<(), String> {
    // An unsupported probe says nothing about the actual app surface.
    let Some(window) = surface(ctx) else {
        return Ok(());
    };
    if window.presentation_queue(ctx.adapter) != Ok(ctx.family) {
        return Ok(());
    }
    let api = khr::swapchain::Device::new(&window.instance.raw, &ctx.device.raw);
    match create(&window, ctx.adapter, &api, (SIZE, SIZE)) {
        Ok((handle, ..)) => {
            // SAFETY: no images acquired, no submissions. Release before
            // destroying the probe surface and passing Ganesh to the UI.
            unsafe { api.destroy_swapchain(handle, None) };
        }
        Err(vk::Result::ERROR_DEVICE_LOST) => {
            return Err(format!("Vulkan device lost during setup on {}", ctx.name));
        }
        Err(_) => {}
    }
    Ok(())
}

// Ganesh and the driver can defer shader setup to the first submission.
// Exercise the document-to-frame copy on two tiny offscreen surfaces.
#[path = "recording.rs"]
mod recording;

fn prepare_copy(ctx: &mut Context) -> Option<()> {
    use skia_safe::{gpu, BlendMode, Color, ColorSpace, FilterMode, ImageInfo, Paint};
    let info = ImageInfo::new_n32_premul((SIZE as i32, SIZE as i32), Some(ColorSpace::new_srgb()));
    let mut allocate = || {
        gpu::surfaces::render_target(
            &mut ctx.skia,
            gpu::Budgeted::No,
            &info,
            0,
            gpu::SurfaceOrigin::TopLeft,
            None,
            false,
            false,
        )
    };
    let mut document = allocate()?;
    let mut frame = allocate()?;
    document.canvas().clear(Color::WHITE);
    let mut copy = Paint::default();
    copy.set_blend_mode(BlendMode::Src);
    document.draw(frame.canvas(), (0., 0.), FilterMode::Nearest, Some(&copy));
    ctx.skia
        .flush_and_submit_surface(&mut frame, gpu::SyncCpu::Yes);
    Some(())
}

pub(in crate::gpu::vulkan::window) fn prepare_presentation(
    mut ctx: Context,
    scene: Option<&crate::SceneSnapshot>,
    live: std::sync::Weak<()>,
) -> Result<Context, String> {
    initialize_swapchain(&ctx)?;
    live.upgrade().ok_or("window suspended")?;
    if let Some(scene) = scene {
        let _ = recording::prime(&mut ctx, scene);
    }
    live.upgrade().ok_or("window suspended")?;
    let _ = prepare_copy(&mut ctx);
    if ctx.lost() || ctx.skia.oomed() {
        return Err(format!("Vulkan initialization failed on {}", ctx.name));
    }
    Ok(ctx)
}
