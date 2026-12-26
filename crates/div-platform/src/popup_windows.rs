//! Popups in windows of their own: a select's list, a picker or a menu may
//! reach past the window that opened it, as far as its monitor's work area.
//!
//! A popup window belongs to its owner: it stays above it, closes with it and
//! never takes the keyboard focus, which stays with the page. Windows makes
//! it an owned tool window that is not activated, X11 an override-redirect
//! drop-down.

use std::num::NonZeroU32;
use std::sync::Arc;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use softbuffer::{Context as SoftContext, Surface as SoftSurface};
use winit::dpi::{LogicalPosition, PhysicalPosition, PhysicalSize};
use winit::event_loop::{ActiveEventLoop, OwnedDisplayHandle};
use winit::window::{Window, WindowAttributes, WindowId};

use crate::damage::copy_frame_rects;
use crate::{PlatformError, PopupFrame, SoftwareFrame};

/// One popup's window and what it shows.
pub(crate) struct PopupWindow {
    pub id: u64,
    pub window: Arc<Window>,
    surface: SoftSurface<OwnedDisplayHandle, Arc<Window>>,
    _context: SoftContext<OwnedDisplayHandle>,
    /// Where it is, in logical pixels from the owner's client area.
    pub x: f32,
    pub y: f32,
    /// Where the pointer last was over it, in the owner's logical pixels.
    pub cursor: LogicalPosition<f64>,
    frame: SoftwareFrame,
}

/// Whether popups can be windows of their own beside `owner`.
pub(crate) fn supported(owner: &Window) -> bool {
    matches!(
        owner.window_handle().map(|handle| handle.as_raw()),
        Ok(RawWindowHandle::Win32(_) | RawWindowHandle::Xlib(_) | RawWindowHandle::Xcb(_))
    )
}

/// The work area of the owner's monitor, in logical pixels from its client
/// area: left, top, width and height.
pub(crate) fn screen_area(owner: &Window, scale: f64) -> Option<(f32, f32, f32, f32)> {
    if !supported(owner) {
        return None;
    }
    let client = owner.inner_position().ok()?;
    let (left, top, right, bottom) = work_area(owner)?;
    let logical = |value: i32, origin: i32| (f64::from(value - origin) / scale) as f32;
    Some((
        logical(left, client.x),
        logical(top, client.y),
        (f64::from(right - left) / scale) as f32,
        (f64::from(bottom - top) / scale) as f32,
    ))
}

/// The monitor's area less the task bar, in physical screen pixels.
#[cfg(target_os = "windows")]
fn work_area(owner: &Window) -> Option<(i32, i32, i32, i32)> {
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    let Ok(RawWindowHandle::Win32(handle)) = owner.window_handle().map(|handle| handle.as_raw())
    else {
        return None;
    };
    // SAFETY: the handle is the live owner window's; MONITORINFO is sized
    // as the call requires.
    unsafe {
        let monitor = MonitorFromWindow(handle.hwnd.get() as _, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
        let work = info.rcWork;
        Some((work.left, work.top, work.right, work.bottom))
    }
}

/// X11 reports the monitor, not its work area: a panel may cover the edge.
#[cfg(not(target_os = "windows"))]
fn work_area(owner: &Window) -> Option<(i32, i32, i32, i32)> {
    let monitor = owner.current_monitor()?;
    let (position, size) = (monitor.position(), monitor.size());
    Some((
        position.x,
        position.y,
        position.x + size.width as i32,
        position.y + size.height as i32,
    ))
}

/// Show `frames` beside `owner`: move and repaint the popups that stay, open
/// the new ones and close the others.
pub(crate) fn sync(
    popups: &mut Vec<PopupWindow>,
    frames: Vec<PopupFrame>,
    owner: &Window,
    scale: f64,
    event_loop: &ActiveEventLoop,
    display: &OwnedDisplayHandle,
) -> Result<(), PlatformError> {
    popups.retain(|popup| frames.iter().any(|frame| frame.id == popup.id));
    let client = owner
        .inner_position()
        .map_err(|error| PlatformError::Window(error.to_string()))?;
    for frame in frames {
        let at = PhysicalPosition::new(
            client.x + (f64::from(frame.x) * scale).round() as i32,
            client.y + (f64::from(frame.y) * scale).round() as i32,
        );
        let size = PhysicalSize::new(frame.frame.width.max(1), frame.frame.height.max(1));
        match popups.iter_mut().find(|popup| popup.id == frame.id) {
            Some(popup) => {
                if popup.window.outer_position().ok() != Some(at) {
                    popup.window.set_outer_position(at);
                }
                if popup.window.inner_size() != size {
                    let _ = popup.window.request_inner_size(size);
                }
                popup.x = frame.x;
                popup.y = frame.y;
                popup.frame = frame.frame;
                popup.present()?;
            }
            None => {
                let mut popup = open(owner, event_loop, display, at, size, frame)?;
                popup.present()?;
                show(&popup.window);
                popups.push(popup);
            }
        }
    }
    Ok(())
}

fn open(
    owner: &Window,
    event_loop: &ActiveEventLoop,
    display: &OwnedDisplayHandle,
    at: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
    frame: PopupFrame,
) -> Result<PopupWindow, PlatformError> {
    let attributes = WindowAttributes::default()
        .with_title("")
        .with_decorations(false)
        .with_resizable(false)
        .with_active(false)
        .with_visible(false)
        .with_position(at)
        .with_inner_size(size);
    let attributes = owned(attributes, owner);
    let window = Arc::new(
        event_loop
            .create_window(attributes)
            .map_err(|error| PlatformError::Window(error.to_string()))?,
    );
    let context = SoftContext::new(display.clone())
        .map_err(|error| PlatformError::Initialization(error.to_string()))?;
    let surface = SoftSurface::new(&context, window.clone())
        .map_err(|error| PlatformError::Presentation(error.to_string()))?;
    Ok(PopupWindow {
        id: frame.id,
        window,
        surface,
        _context: context,
        x: frame.x,
        y: frame.y,
        cursor: LogicalPosition::new(f64::from(frame.x), f64::from(frame.y)),
        frame: frame.frame,
    })
}

/// A point of a popup at (`x`, `y`), from the owner's client area.
fn from_owner(
    (x, y): (f32, f32),
    point: PhysicalPosition<f64>,
    scale: f64,
) -> PhysicalPosition<f64> {
    PhysicalPosition::new(
        point.x + f64::from(x) * scale,
        point.y + f64::from(y) * scale,
    )
}

#[cfg(target_os = "windows")]
fn owned(attributes: WindowAttributes, owner: &Window) -> WindowAttributes {
    use winit::platform::windows::WindowAttributesExtWindows;
    let attributes = attributes.with_skip_taskbar(true);
    match owner.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => attributes.with_owner_window(handle.hwnd.get()),
        _ => attributes,
    }
}

#[cfg(not(target_os = "windows"))]
fn owned(attributes: WindowAttributes, _owner: &Window) -> WindowAttributes {
    use winit::platform::x11::{WindowAttributesExtX11, WindowType};
    attributes
        .with_override_redirect(true)
        .with_x11_window_type(vec![WindowType::DropdownMenu])
}

/// Show a new popup without taking the focus from its owner.
#[cfg(target_os = "windows")]
fn show(window: &Window) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, ShowWindow, GWL_EXSTYLE, SW_SHOWNOACTIVATE,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };
    let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|handle| handle.as_raw())
    else {
        return;
    };
    let hwnd = handle.hwnd.get() as _;
    // SAFETY: the handle is this live popup's own window.
    unsafe {
        // A press on it doesn't activate it either.
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(
            hwnd,
            GWL_EXSTYLE,
            style | (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW) as isize,
        );
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
}

/// Take a window that is about to be dropped off the screen. winit destroys
/// it with a message, which nobody reads once the event loop has ended: the
/// window would stay until the process ends.
#[cfg(target_os = "windows")]
pub(crate) fn hide(window: &Window) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
    if let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|handle| handle.as_raw())
    {
        // SAFETY: the handle is this live window's own.
        unsafe { ShowWindow(handle.hwnd.get() as _, SW_HIDE) };
    }
}

#[cfg(target_os = "windows")]
impl Drop for PopupWindow {
    fn drop(&mut self) {
        hide(&self.window);
    }
}

/// An override-redirect window is never given the focus.
#[cfg(not(target_os = "windows"))]
fn show(window: &Window) {
    window.set_visible(true);
}

impl PopupWindow {
    /// Take the popup off the screen. winit doesn't know that `show` showed
    /// it, so its own `set_visible(false)` would do nothing.
    #[cfg(target_os = "windows")]
    pub(crate) fn hide(&self) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
        if let Ok(RawWindowHandle::Win32(handle)) =
            self.window.window_handle().map(|handle| handle.as_raw())
        {
            // SAFETY: the handle is this live popup's own window.
            unsafe { ShowWindow(handle.hwnd.get() as _, SW_HIDE) };
        }
    }

    /// Take the popup off the screen.
    #[cfg(not(target_os = "windows"))]
    pub(crate) fn hide(&self) {
        self.window.set_visible(false);
    }

    /// A point of this window, from the owner's client area.
    pub(crate) fn from_owner(
        &self,
        point: PhysicalPosition<f64>,
        scale: f64,
    ) -> PhysicalPosition<f64> {
        from_owner((self.x, self.y), point, scale)
    }

    /// Paint the last frame, again when the window system lost it.
    pub(crate) fn present(&mut self) -> Result<(), PlatformError> {
        let (width, height) = (self.frame.width.max(1), self.frame.height.max(1));
        let (Some(columns), Some(rows)) = (NonZeroU32::new(width), NonZeroU32::new(height)) else {
            return Ok(());
        };
        self.surface
            .resize(columns, rows)
            .map_err(|error| PlatformError::Presentation(error.to_string()))?;
        let mut buffer = self
            .surface
            .buffer_mut()
            .map_err(|error| PlatformError::Presentation(error.to_string()))?;
        if self.frame.width == 0 || self.frame.height == 0 {
            buffer.fill(0);
        } else {
            copy_frame_rects(&self.frame, width, height, &mut buffer, None)?;
        }
        buffer
            .present()
            .map_err(|error| PlatformError::Presentation(error.to_string()))
    }

    pub(crate) fn owns(&self, window: WindowId) -> bool {
        self.window.id() == window
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_popups_point_counts_from_the_owners_client_area() {
        let point = PhysicalPosition::new(15.0, 30.0);
        let at = from_owner((10.0, 190.0), point, 1.5);
        assert_eq!(at, PhysicalPosition::new(30.0, 315.0));
        assert_eq!(
            at.to_logical::<f64>(1.5),
            LogicalPosition::new(20.0, 210.0),
            "10 and 20 pixels into the popup"
        );
        // A popup may be left of and above the client area.
        let at = from_owner((-40.0, -8.0), point, 1.0);
        assert_eq!(at, PhysicalPosition::new(-25.0, 22.0));
    }
}
