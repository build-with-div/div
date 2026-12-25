//! A window's icon, and the name that ties a window to its desktop entry.

use std::sync::Arc;

/// One picture as squares of several sizes, so each place that shows it gets
/// one that fits.
#[derive(Clone, PartialEq, Eq)]
pub struct WindowIcon(Arc<[(u32, Vec<u8>)]>);

impl std::fmt::Debug for WindowIcon {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let sizes: Vec<u32> = self.0.iter().map(|(size, _)| *size).collect();
        f.debug_tuple("WindowIcon").field(&sizes).finish()
    }
}

impl WindowIcon {
    /// The sizes to give: Windows' small and large icon at 100 % to 250 %,
    /// and larger ones for X11 window managers.
    pub const SIZES: [u32; 9] = [16, 20, 24, 32, 40, 48, 64, 80, 128];

    /// `images` is each size with its rows of straight-alpha RGBA. `None`
    /// when there is none, or a picture does not have its size.
    pub fn new(mut images: Vec<(u32, Vec<u8>)>) -> Option<Self> {
        images.sort_by_key(|(size, _)| *size);
        let fits = |(size, pixels): &(u32, Vec<u8>)| {
            *size > 0 && pixels.len() as u64 == u64::from(*size) * u64::from(*size) * 4
        };
        (!images.is_empty() && images.iter().all(fits)).then(|| Self(images.into()))
    }
}

/// What needs a native window: a platform build only.
#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "windows", target_os = "windows")
))]
mod native {
    use super::WindowIcon;
    use crate::WindowOptions;
    use winit::event_loop::ActiveEventLoop;
    use winit::window::{Icon, Window, WindowAttributes};

    impl WindowIcon {
        /// The smallest picture that is at least `size`, or the largest one.
        fn at(&self, size: f64) -> &(u32, Vec<u8>) {
            self.0
                .iter()
                .find(|(have, _)| f64::from(*have) >= size)
                .unwrap_or_else(|| self.0.last().expect("an icon has a picture"))
        }

        fn native(&self, size: f64) -> Option<Icon> {
            let (size, pixels) = self.at(size);
            Icon::from_rgba(pixels.clone(), *size, *size).ok()
        }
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
            // One call sets both the Wayland app id and the X11 class.
            Some(id) => {
                winit::platform::wayland::WindowAttributesExtWayland::with_name(attributes, id, id)
            }
            None => attributes,
        };
        let Some(icon) = &options.icon else {
            return attributes;
        };
        let scale = event_loop
            .primary_monitor()
            .or_else(|| event_loop.available_monitors().next())
            .map_or(1.0, |monitor| monitor.scale_factor());
        let attributes = attributes.with_window_icon(icon.native(SMALL * scale));
        #[cfg(target_os = "windows")]
        let attributes = {
            use winit::platform::windows::WindowAttributesExtWindows;
            attributes.with_taskbar_icon(icon.native(LARGE * scale))
        };
        attributes
    }

    pub(crate) fn set(window: &Window, icon: Option<&WindowIcon>) {
        let scale = window.scale_factor();
        window.set_window_icon(icon.and_then(|icon| icon.native(SMALL * scale)));
        #[cfg(target_os = "windows")]
        {
            use winit::platform::windows::WindowExtWindows;
            window.set_taskbar_icon(icon.and_then(|icon| icon.native(LARGE * scale)));
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_place_gets_the_picture_that_covers_it() {
            let picture = |size: u32| (size, vec![0; (size * size * 4) as usize]);
            let icon = WindowIcon::new([32, 16, 48].map(picture).to_vec()).unwrap();
            assert_eq!(icon.at(16.0).0, 16);
            assert_eq!(icon.at(20.0).0, 32);
            assert_eq!(icon.at(64.0).0, 48);
            assert!(icon.native(24.0).is_some());
            assert_eq!(WindowIcon::new(vec![(16, vec![0; 4])]), None);
            assert_eq!(WindowIcon::new(Vec::new()), None);
        }
    }
}
#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "windows", target_os = "windows")
))]
pub(crate) use native::{attributes, set};
