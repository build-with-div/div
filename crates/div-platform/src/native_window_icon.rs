//! Native window-system integration for icons and application identity.

use crate::{WindowIcon, WindowOptions};
use winit::event_loop::ActiveEventLoop;
use winit::window::{Icon, Window, WindowAttributes};

fn native(icon: &WindowIcon, size: f64) -> Option<Icon> {
    let (size, pixels) = icon.at(size);
    Icon::from_rgba(pixels.clone(), *size, *size).ok()
}

/// The title bar's icon in logical pixels. An X11 window manager scales the
/// one picture it gets.
const SMALL: f64 = if cfg!(target_os = "windows") {
    16.0
} else {
    64.0
};
/// The icon of the task bar and the window switcher on Windows.
#[cfg(target_os = "windows")]
const LARGE: f64 = 32.0;

pub(crate) fn attributes(
    event_loop: &ActiveEventLoop,
    options: &WindowOptions,
    attributes: WindowAttributes,
) -> WindowAttributes {
    #[cfg(target_os = "linux")]
    let attributes = match &options.app_id {
        Some(id) => winit::platform::x11::WindowAttributesExtX11::with_name(attributes, id, id),
        None => attributes,
    };
    let Some(icon) = &options.icon else {
        return attributes;
    };
    #[cfg(target_os = "macos")]
    crate::macos::icon::show(icon);
    let scale = event_loop
        .primary_monitor()
        .or_else(|| event_loop.available_monitors().next())
        .map_or(1.0, |monitor| monitor.scale_factor());
    let attributes = attributes.with_window_icon(native(icon, SMALL * scale));
    #[cfg(target_os = "windows")]
    let attributes = {
        use winit::platform::windows::WindowAttributesExtWindows;
        attributes.with_taskbar_icon(native(icon, LARGE * scale))
    };
    attributes
}

pub(crate) fn set(window: &Window, icon: Option<&WindowIcon>) {
    #[cfg(target_os = "macos")]
    if let Some(icon) = icon {
        crate::macos::icon::show(icon);
    }
    let scale = window.scale_factor();
    window.set_window_icon(icon.and_then(|icon| native(icon, SMALL * scale)));
    #[cfg(target_os = "windows")]
    {
        use winit::platform::windows::WindowExtWindows;
        window.set_taskbar_icon(icon.and_then(|icon| native(icon, LARGE * scale)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_rgba_image_creates_a_native_icon() {
        let icon = WindowIcon::new(vec![(32, vec![0; 32 * 32 * 4])]).unwrap();
        assert!(native(&icon, 24.0).is_some());
    }
}
