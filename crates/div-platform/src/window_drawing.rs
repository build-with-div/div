//! A window can consume the application's own retained scene or a CPU frame.

use crate::SoftwareFrame;
#[cfg(any(
    all(feature = "metal", target_os = "macos"),
    all(feature = "vulkan", any(target_os = "linux", target_os = "windows"))
))]
use div_compositor::{SceneSnapshot, WindowFrame, WindowOverlay};

/// Work on a retained window, independent of event loop wakeups.
#[derive(Clone, Copy, Default)]
pub struct WindowWorkload {
    /// Time spent rasterizing the last software frame, excluding layout.
    pub raster: std::time::Duration,
    /// Whether the document is advancing an animation.
    pub animation: bool,
    /// Changes when a viewport or element actually scrolls.
    pub scroll_generation: u64,
}

/// Result of the application draw callback.
pub enum WindowDrawing {
    Software(SoftwareFrame),
    #[cfg(any(
        all(feature = "metal", target_os = "macos"),
        all(feature = "vulkan", any(target_os = "linux", target_os = "windows"))
    ))]
    Direct(WindowFrame),
    /// A frame callback changed nothing. Only a frame that may be skipped
    /// returns this, and the window keeps its last presentation.
    #[cfg(any(
        all(feature = "metal", target_os = "macos"),
        all(feature = "vulkan", any(target_os = "linux", target_os = "windows"))
    ))]
    Unchanged,
}

/// Return None when the application should rasterize the same recording
/// on the CPU. Never advance the application clock twice for one frame.
#[cfg(any(
    all(feature = "metal", target_os = "macos"),
    all(feature = "vulkan", any(target_os = "linux", target_os = "windows"))
))]
pub type DrawScene<'a> = dyn FnMut(&SceneSnapshot, &[WindowOverlay]) -> Option<WindowFrame> + 'a;
