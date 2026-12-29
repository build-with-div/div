//! This test needs no private desktop. It never shows the HWND or reads it.
use super::*;
use std::time::Duration;
use windows_sys::Win32::Graphics::Gdi::{GetDC, PatBlt, ReleaseDC, WHITENESS};

// Split the cold handoff cost without changing production timing.
pub(in crate::gpu::vulkan::window) struct Phase(&'static str, Instant);
impl Phase {
    pub(in crate::gpu::vulkan::window) fn start(name: &'static str) -> Self {
        Self(name, Instant::now())
    }
}
impl Drop for Phase {
    fn drop(&mut self) {
        eprintln!(
            "handoff {} ms={:.2}",
            self.0,
            self.1.elapsed().as_secs_f64() * 1000.
        );
    }
}

#[test]
fn hidden_gdi_to_vulkan() {
    let first = handoff(1);
    let second = handoff(2);
    assert!(Rc::ptr_eq(
        &first.0.device.context,
        &second.0.device.context
    ));
}

fn handoff(count: usize) -> VulkanWindow {
    let hwnd = Hidden::new();
    let scene = scene(Sample::Text, 320., 200., 1.);
    // SAFETY: this thread owns the hidden HWND and releases its DC
    // immediately after filling the client area with a solid color.
    unsafe {
        let dc = GetDC(hwnd.hwnd);
        assert!(!dc.is_null());
        let filled = PatBlt(dc, 0, 0, 320, 200, WHITENESS);
        assert_ne!(ReleaseDC(hwnd.hwnd, dc), 0);
        assert_ne!(filled, 0);
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let start = Instant::now();
    let wake = Arc::new(move || {
        let _ = tx.send(());
    });
    let mut preparation =
        VulkanPreparation::start(hwnd.as_ref(), GpuPreference::LowPower, wake).unwrap();
    let mut window = loop {
        rx.recv_timeout(Duration::from_secs(30)).unwrap();
        // SAFETY: this thread keeps the HWND alive until both objects drop.
        if let Some(window) = unsafe { preparation.poll(hwnd.clone()) }.unwrap() {
            break window;
        }
    };
    report(count, "prepared", start);
    eprintln!("adapter {}", window.device_name());
    assert!(window.0.device.chain.is_none());
    let start = Instant::now();
    assert_eq!(
        window.render(&scene, (320, 200)).unwrap(),
        WindowFrame::Presented
    );
    report(count, "GDI to Vulkan", start);
    assert_eq!(
        window.render(&scene, (320, 200)).unwrap(),
        WindowFrame::Presented
    );
    // SAFETY: inspect only the visibility flag of the live test HWND.
    assert_eq!(unsafe { IsWindowVisible(hwnd.hwnd) }, 0);
    window
}
