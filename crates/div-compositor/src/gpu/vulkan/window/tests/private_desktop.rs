//! Explicit Win32 driver tests. Never switch the input desktop, show any
//! window, or capture pixels. Only the multi-window test needs a private desktop.
use super::*;
mod cancellation;
pub(in crate::gpu::vulkan::window) mod handoff;
use crate::gpu::tests::{scene, Sample};
use raw_window_handle::{DisplayHandle, HandleError, Win32WindowHandle, WindowHandle};
use std::num::NonZeroIsize;
use std::ptr::{null, null_mut};
use std::time::Instant;
use windows_sys::{
    core::w,
    Win32::{
        Foundation::{HINSTANCE, HWND},
        System::{
            LibraryLoader::GetModuleHandleW,
            ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
            StationsAndDesktops::{
                CloseDesktop, CreateDesktopW, GetThreadDesktop, SetThreadDesktop, HDESK,
            },
            Threading::{GetCurrentProcess, GetCurrentThreadId},
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, IsWindowVisible, SetWindowPos, SWP_NOACTIVATE,
            SWP_NOMOVE, SWP_NOZORDER, WS_EX_NOACTIVATE, WS_POPUP,
        },
    },
};

struct Desktop {
    old: HDESK,
    private: HDESK,
}

impl Desktop {
    fn attach() -> Self {
        let name: Vec<_> = format!("div-vulkan-{}\0", std::process::id())
            .encode_utf16()
            .collect();
        // SAFETY: use a new thread without windows and a terminated name.
        unsafe {
            let old = GetThreadDesktop(GetCurrentThreadId());
            assert!(!old.is_null());
            let private = CreateDesktopW(name.as_ptr(), null(), null(), 0, 0x1000_0000, null());
            assert!(
                !private.is_null(),
                "private desktop: {}",
                std::io::Error::last_os_error()
            );
            assert_ne!(private, old);
            assert_ne!(SetThreadDesktop(private), 0, "attach private desktop");
            Self { old, private }
        }
    }

    fn window(&self) -> Arc<Hidden> {
        Hidden::new()
    }
}

impl Hidden {
    fn new() -> Arc<Hidden> {
        // SAFETY: no WS_VISIBLE, no activation, and a system window class.
        // Both title and class are static.
        unsafe {
            let module = GetModuleHandleW(null());
            assert!(!module.is_null());
            let hwnd = CreateWindowExW(
                WS_EX_NOACTIVATE,
                w!("STATIC"),
                w!("Div"),
                WS_POPUP,
                0,
                0,
                320,
                200,
                null_mut(),
                null_mut(),
                module,
                null(),
            );
            assert!(
                !hwnd.is_null(),
                "private HWND: {}",
                std::io::Error::last_os_error()
            );
            assert_eq!(IsWindowVisible(hwnd), 0);
            Arc::new(Hidden { hwnd, module })
        }
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        // SAFETY: every test window has been destroyed on this thread.
        unsafe {
            if SetThreadDesktop(self.old) != 0 {
                CloseDesktop(self.private);
            }
        }
    }
}

struct Hidden {
    hwnd: HWND,
    module: HINSTANCE,
}

impl Drop for Hidden {
    fn drop(&mut self) {
        // SAFETY: we own this hidden window on its creating thread.
        unsafe {
            DestroyWindow(self.hwnd);
        }
    }
}

impl HasDisplayHandle for Hidden {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Ok(DisplayHandle::windows())
    }
}

impl HasWindowHandle for Hidden {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let mut raw = Win32WindowHandle::new(NonZeroIsize::new(self.hwnd as isize).unwrap());
        raw.hinstance = NonZeroIsize::new(self.module as isize);
        // SAFETY: the borrow keeps this window alive on the creating thread.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(raw)) })
    }
}

fn report(count: usize, phase: &str, start: Instant) {
    let ms = start.elapsed().as_secs_f64() * 1000.;
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let size = std::mem::size_of_val(&counters) as u32;
    counters.cb = size;
    // SAFETY: the output describes the calling process only.
    unsafe {
        assert_ne!(
            K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size),
            0
        );
    }
    eprintln!(
        "windows={count} {phase} ms={ms:.2} rss_MiB={:.2}",
        counters.WorkingSetSize as f64 / 1_048_576.
    );
}

#[test]
fn hidden_windows_share_and_resize() {
    let desktop = Desktop::attach();
    let small = scene(Sample::Text, 320., 200., 1.);
    let large = scene(Sample::Controls, 600., 152., 1.5);
    let mut windows: Vec<(Arc<Hidden>, VulkanWindow)> = Vec::new();
    for count in 1..=4 {
        let hwnd = desktop.window();
        report(count, "before Vulkan", Instant::now());
        let t = Instant::now();
        let surface = NativeSurface::new(Arc::clone(&hwnd)).unwrap();
        report(count, "loader, instance and surface", t);
        let t = Instant::now();
        let mut window =
            VulkanWindow::open(surface, Selection::Hardware(GpuPreference::LowPower)).unwrap();
        report(count, "device and Skia", t);
        eprintln!("adapter {}", window.device_name());
        if let Some((_, first)) = windows.first() {
            assert!(Rc::ptr_eq(
                &first.0.device.context,
                &window.0.device.context
            ));
        }
        let t = Instant::now();
        assert_eq!(
            window.render(&small, (320, 200)).unwrap(),
            WindowFrame::Presented
        );
        report(count, "swapchain and first present", t);
        windows.push((hwnd, window));
    }
    for (hwnd, window) in &mut windows {
        assert_eq!(
            window.render(&small, (0, 0)).unwrap(),
            WindowFrame::Suspended
        );
        for frame in [&large, &small, &large, &small] {
            let size = frame.viewport().physical_size();
            // SAFETY: only resize our own hidden window, with no activation.
            unsafe {
                assert_ne!(
                    SetWindowPos(
                        hwnd.hwnd,
                        null_mut(),
                        0,
                        0,
                        size.0 as i32,
                        size.1 as i32,
                        SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOMOVE
                    ),
                    0
                );
                assert_eq!(IsWindowVisible(hwnd.hwnd), 0);
            }
            assert_eq!(window.render(frame, size).unwrap(), WindowFrame::Presented);
        }
    }
    report(4, "after resize", Instant::now());
    drop(windows);
    report(0, "after close", Instant::now());
}
