//! A validated window icon, independent of the window system.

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
    #[cfg(not(target_os = "macos"))]
    pub const SIZES: [u32; 9] = [16, 20, 24, 32, 40, 48, 64, 80, 128];
    /// The sizes to give: that of the Dock, 128 points, at both scales.
    #[cfg(target_os = "macos")]
    pub const SIZES: [u32; 2] = [128, 256];

    /// `images` is each size with its rows of straight-alpha RGBA. `None`
    /// when there is none, or a picture does not have its size.
    pub fn new(mut images: Vec<(u32, Vec<u8>)>) -> Option<Self> {
        images.sort_by_key(|(size, _)| *size);
        let fits = |(size, pixels): &(u32, Vec<u8>)| {
            *size > 0 && pixels.len() as u64 == u64::from(*size) * u64::from(*size) * 4
        };
        (!images.is_empty() && images.iter().all(fits)).then(|| Self(images.into()))
    }

    /// The smallest picture that is at least `size`, or the largest one.
    #[cfg(any(
        test,
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    pub(crate) fn at(&self, size: f64) -> &(u32, Vec<u8>) {
        self.0
            .iter()
            .find(|(have, _)| f64::from(*have) >= size)
            .unwrap_or_else(|| self.0.last().expect("an icon has a picture"))
    }

    /// Every picture, the smallest first.
    #[cfg(all(feature = "tray", feature = "linux", target_os = "linux"))]
    pub(crate) fn pictures(&self) -> &[(u32, Vec<u8>)] {
        &self.0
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
        assert_eq!(WindowIcon::new(vec![(16, vec![0; 4])]), None);
        assert_eq!(WindowIcon::new(Vec::new()), None);
    }
}
