//! One retained document per target. Device owns the presentation surface
//! and lends it only between acquisition and presentation.

use crate::SceneSnapshot;
use div_geometry::{RasterConfiguration, ViewportMetrics};
use skia_safe::{
    BlendMode, ColorSpace, FilterMode, IRect, ImageInfo, Paint, Surface, SurfaceProps,
};

mod overlay;
#[cfg(all(windows, feature = "startup-timing"))]
mod startup;
pub use overlay::WindowOverlay;

#[cfg(all(feature = "metal", target_os = "macos"))]
mod metal;
#[cfg(all(feature = "metal", target_os = "macos"))]
pub use metal::{MetalPreparation, MetalWindow};
#[cfg(any(
    all(feature = "metal", target_os = "macos"),
    all(feature = "vulkan", windows)
))]
mod recording;
#[cfg(feature = "vulkan")]
mod vulkan;
#[cfg(feature = "vulkan")]
pub use vulkan::{VulkanOffscreen, VulkanPreparation, VulkanWindow};
#[cfg(windows)]
mod windows_display;
#[cfg(windows)]
mod windows_loader;

/// Which present-capable hardware adapter to try first.
#[cfg(any(feature = "vulkan", all(feature = "metal", target_os = "macos")))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GpuPreference {
    /// Prefer the display owner on Windows, then integrated graphics.
    #[default]
    LowPower,
    /// Prefer a discrete graphics card.
    HighPerformance,
}

/// Outcome of submitting a recording to a window.
#[cfg(any(feature = "vulkan", all(feature = "metal", target_os = "macos")))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowFrame {
    /// The presentation queue accepted the frame.
    Presented,
    /// The window has no drawable area.
    Suspended,
    /// The surface changed. Refresh the viewport before trying again.
    Retry,
}

#[derive(Clone, Copy, PartialEq)]
struct Target {
    viewport: ViewportMetrics,
    configuration: RasterConfiguration,
    lcd: bool,
    size: (i32, i32),
}

impl Target {
    fn for_scene(scene: &SceneSnapshot) -> Result<Self, String> {
        // Device-pixel layout can give the presentation viewport a different
        // logical size and scale. Replay always uses the recording's scale.
        let picture = &scene.picture;
        let viewport = picture.viewport;
        let width = viewport.physical_width();
        let height = viewport.physical_height();
        if width == 0
            || height == 0
            || width > i32::MAX as u32
            || height > i32::MAX as u32
            || width != scene.viewport.physical_width()
            || height != scene.viewport.physical_height()
        {
            return Err("invalid or mismatched physical viewport".into());
        }
        if picture.raster_configuration.backend == div_geometry::RasterBackend::GaneshGl {
            return Err("window drawing requires an ordinary paint recording".into());
        }
        Ok(Self {
            viewport,
            configuration: picture.raster_configuration,
            lcd: picture.uses_lcd_surface(),
            size: (width as i32, height as i32),
        })
    }

    fn info(self) -> ImageInfo {
        ImageInfo::new_n32_premul(self.size, Some(ColorSpace::new_srgb()))
    }

    fn props(self) -> Option<SurfaceProps> {
        div_paint::raster_surface_properties(self.configuration, self.lcd)
    }
}

/// Cover `frame` with the document, whatever it held before.
fn copy_document(document: &mut Surface, frame: &mut Surface) {
    let mut copy = Paint::default();
    copy.set_blend_mode(BlendMode::Src);
    document.draw(frame.canvas(), (0.0, 0.0), FilterMode::Nearest, Some(&copy));
}

// Construction is backend-specific. Drop releases the target. A backend
// must keep its context alive until all document surfaces are gone.
trait Device {
    fn name(&self) -> &str;
    fn lost(&mut self) -> bool;
    fn resize(&mut self, target: Target) -> Result<(), String>;
    fn document_surface(&mut self, target: Target) -> Result<Surface, String>;
    fn begin_frame(&mut self) -> Result<&mut Surface, String>;
    fn present(&mut self) -> Result<(), String>;
}

struct Content {
    surface: Surface,
    scene: SceneSnapshot,
    target: Target,
}

struct Compositor<D> {
    // Rust drops fields in declaration order. Never let a retained Skia
    // surface outlive the native device that allocated it.
    content: Option<Content>,
    device: D,
}

impl<D: Device> Compositor<D> {
    fn new(device: D) -> Self {
        Self {
            content: None,
            device,
        }
    }

    /// Even when no document paint changed, the acquired buffer can have
    /// arbitrary contents. Cover it completely before adding viewport ink.
    #[cfg(any(feature = "vulkan", test))]
    fn draw(&mut self, scene: &SceneSnapshot) -> Result<Option<IRect>, String> {
        self.draw_with_overlays(scene, &[])
    }

    fn draw_with_overlays(
        &mut self,
        scene: &SceneSnapshot,
        overlays: &[WindowOverlay],
    ) -> Result<Option<IRect>, String> {
        #[cfg(all(windows, feature = "startup-timing"))]
        startup::mark("start");
        if self.device.lost() {
            self.content = None;
            return Err(format!("device lost: {}", self.device.name()));
        }
        let target = Target::for_scene(scene)?;
        // An incomplete frame must never become the basis for later damage.
        let (mut surface, damage) = match self.content.take() {
            Some(old) if old.target == target => {
                let rects = scene
                    .physical_damage_since(&old.scene)
                    .into_iter()
                    .map(|r| {
                        IRect::from_xywh(r.x as i32, r.y as i32, r.width as i32, r.height as i32)
                    })
                    .collect::<Vec<_>>();
                (old.surface, rects)
            }
            _ => {
                self.device.resize(target)?;
                #[cfg(all(windows, feature = "startup-timing"))]
                startup::mark("swapchain");
                let surface = self.device.document_surface(target)?;
                (surface, vec![IRect::from_wh(target.size.0, target.size.1)])
            }
        };
        #[cfg(all(windows, feature = "startup-timing"))]
        startup::mark("allocate");
        let painted = scene.picture.replay_gpu_content(&mut surface, &damage)?;
        #[cfg(all(windows, feature = "startup-timing"))]
        startup::mark("replay");
        let frame = self.device.begin_frame()?;
        if (frame.width(), frame.height()) != target.size {
            return Err("acquired frame and recording sizes differ".into());
        }
        #[cfg(all(windows, feature = "startup-timing"))]
        startup::mark("acquire");
        copy_document(&mut surface, frame);
        scene.picture.replay_window_controls(
            frame,
            scene.fragments.viewport_scrollport,
            scene.viewport.device_scale_factor(),
        )?;
        for overlay in overlays {
            overlay.draw(frame);
        }
        #[cfg(all(windows, feature = "startup-timing"))]
        startup::mark("copy");
        self.device.present()?;
        #[cfg(all(windows, feature = "startup-timing"))]
        startup::mark("present");
        self.content = Some(Content {
            surface,
            scene: scene.clone(),
            target,
        });
        Ok(painted)
    }
}

#[cfg(test)]
mod tests;
