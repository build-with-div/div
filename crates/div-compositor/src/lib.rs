//! Immutable, backend-independent scene snapshots.

pub use div_geometry::PixelBuffer;
use div_geometry::{RasterConfiguration, RasterSnapping, ViewportMetrics};
use div_layout::Fragment;
use div_paint::{rasterize_picture, FrameRaster, LayeredPaintCapture, RecordedPicture};
use skia_safe::image::CachingHint;
use skia_safe::{Canvas, EncodedImageFormat};
use std::sync::{Arc, Condvar, Mutex};

mod encode;
#[cfg(any(test, feature = "vulkan", all(feature = "metal", target_os = "macos")))]
mod gpu;
#[cfg(any(test, feature = "vulkan-comparison"))]
pub mod picture_comparison;
#[cfg(any(feature = "vulkan", all(feature = "metal", target_os = "macos")))]
pub use gpu::{GpuPreference, WindowFrame, WindowOverlay};
#[cfg(all(feature = "metal", target_os = "macos"))]
pub use gpu::{MetalPreparation, MetalWindow};
#[cfg(feature = "vulkan")]
pub use gpu::{VulkanOffscreen, VulkanPreparation, VulkanWindow};
mod retained_scene;
pub use encode::encode_png;
pub use retained_scene::*;

#[cfg(feature = "ganesh-gl")]
mod ganesh_gl;
#[cfg(feature = "ganesh-gl")]
pub use ganesh_gl::GaneshGlCompositor;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RasterBackendIdentity {
    pub backend: &'static str,
    pub gl_renderer: Option<String>,
    pub gl_version: Option<String>,
    pub driver: Option<String>,
    pub color_type: &'static str,
    pub sample_count: usize,
    pub surface_properties: &'static str,
}

impl RasterBackendIdentity {
    pub fn cpu_skia() -> Self {
        Self {
            backend: "cpu-skia",
            gl_renderer: None,
            gl_version: None,
            driver: None,
            color_type: "N32-premultiplied",
            sample_count: 0,
            surface_properties: "scene-raster-configuration-v1",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Damage bounds snapped outward to physical surface pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhysicalSceneRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SceneGeneration(pub u64);

/// Content that moved as a whole between two scenes (a scroll): inside
/// `clip`, a pixel that the damage beside it does not cover equals the
/// earlier scene's pixel `(dx, dy)` before it, where that lies inside
/// `clip` too.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhysicalShift {
    pub clip: PhysicalSceneRect,
    pub dx: i32,
    pub dy: i32,
}

/// `value` in physical pixels, when it is a whole number of them.
fn whole_physical(value: f32, scale: f64) -> Option<i64> {
    let physical = f64::from(value) * scale;
    let rounded = physical.round();
    ((physical - rounded).abs() < 1e-3).then_some(rounded as i64)
}

/// A complete immutable frame. It contains no callbacks or mutable DOM state.
#[derive(Clone)]
pub struct SceneSnapshot {
    generation: SceneGeneration,
    viewport: ViewportMetrics,
    raster_configuration: RasterConfiguration,
    picture: Arc<RecordedPicture>,
    fragments: Arc<Fragment>,
    logical_damage: Arc<[SceneRect]>,
    physical_damage: Arc<[PhysicalSceneRect]>,
    retained_scene: Option<Arc<RetainedSceneSnapshot>>,
    layered_paint: Option<Arc<LayeredPaintCapture>>,
    source_layer_paint: Option<Arc<div_paint::SourceLayerPaintCapture>>,
}

impl SceneSnapshot {
    pub fn new(
        generation: SceneGeneration,
        picture: RecordedPicture,
        fragments: Arc<Fragment>,
        damage: Vec<SceneRect>,
    ) -> Self {
        let viewport = picture.viewport;
        let physical_damage = damage
            .iter()
            .filter_map(|rect| physical_damage_rect(*rect, viewport))
            .collect::<Vec<_>>();
        Self {
            generation,
            viewport,
            raster_configuration: picture.raster_configuration,
            picture: Arc::new(picture),
            fragments,
            logical_damage: damage.into(),
            physical_damage: physical_damage.into(),
            retained_scene: None,
            layered_paint: None,
            source_layer_paint: None,
        }
    }

    /// Report this scene's viewport, raster configuration and damage in the
    /// caller's terms when the recording is in the device pixels of a scaled
    /// display (RFC 0011). Replay and physical damage keep the recording's
    /// own viewport, and [`Self::fragments`] keep the layout's units.
    #[doc(hidden)]
    pub fn with_presentation(
        mut self,
        viewport: ViewportMetrics,
        raster_configuration: RasterConfiguration,
    ) -> Self {
        let recorded = self.picture.viewport.device_scale_factor();
        let scale = (viewport.device_scale_factor() / recorded) as f32;
        if scale != 1.0 {
            self.logical_damage = self
                .logical_damage
                .iter()
                .map(|rect| SceneRect {
                    x: rect.x / scale,
                    y: rect.y / scale,
                    width: rect.width / scale,
                    height: rect.height / scale,
                })
                .collect();
        }
        self.viewport = viewport;
        self.raster_configuration = raster_configuration;
        self
    }

    /// Publish explicitly requested diagnostic draw partitions from the same
    /// canonical walk. Static replay and dynamic layer admission remain separate
    /// unqualified gates; the ordinary presenter still uses the canonical picture.
    pub fn new_with_layered_capture(
        generation: SceneGeneration,
        capture: LayeredPaintCapture,
        fragments: Arc<Fragment>,
        damage: Vec<SceneRect>,
    ) -> Self {
        let mut scene = Self::new(generation, capture.canonical().clone(), fragments, damage);
        scene.layered_paint = Some(Arc::new(capture));
        scene
    }

    pub fn layered_paint_capture(&self) -> Option<&Arc<LayeredPaintCapture>> {
        self.layered_paint.as_ref()
    }

    /// Explicit static source-layer publication, independent of canonical and
    /// exact-spine replay selection. Failure leaves the input scene immutable.
    pub fn with_source_layer_diagnostic(mut self) -> Result<Self, div_paint::SourceLayerError> {
        if self.source_layer_paint.is_some() {
            return Ok(self);
        }
        let capture = self
            .layered_paint
            .as_ref()
            .ok_or(div_paint::SourceLayerError::InvalidHierarchy)?;
        let source = Arc::new(capture.source_layer_diagnostic()?);
        if let Some(retained) = &self.retained_scene {
            let mut copy = (**retained).clone();
            copy.attach_source_layer_diagnostic(Arc::clone(&source));
            self.retained_scene = Some(Arc::new(copy));
        }
        self.source_layer_paint = Some(source);
        Ok(self)
    }
    pub fn source_layer_paint_capture(&self) -> Option<&Arc<div_paint::SourceLayerPaintCapture>> {
        self.source_layer_paint.as_ref()
    }

    /// Attach owned layer metadata to this exact recording. Canonical replay
    /// and the CPU raster cache continue to use the original picture.
    pub fn with_retained_scene(
        mut self,
        plan: RetainedScenePlan,
    ) -> Result<Self, RetainedSceneError> {
        let mut retained = RetainedSceneSnapshot::bind(plan, Arc::clone(&self.picture))?;
        if let Some(source) = &self.source_layer_paint {
            retained.attach_source_layer_diagnostic(Arc::clone(source));
        }
        self.retained_scene = Some(Arc::new(retained));
        Ok(self)
    }

    pub fn retained_scene(&self) -> Option<&Arc<RetainedSceneSnapshot>> {
        self.retained_scene.as_ref()
    }

    pub fn generation(&self) -> SceneGeneration {
        self.generation
    }
    pub fn viewport(&self) -> ViewportMetrics {
        self.viewport
    }
    pub fn raster_configuration(&self) -> RasterConfiguration {
        self.raster_configuration
    }
    pub fn fragments(&self) -> &Arc<Fragment> {
        &self.fragments
    }
    pub fn damage(&self) -> &[SceneRect] {
        &self.logical_damage
    }
    /// The physical pixels that can differ between `previous` and this
    /// scene (RFC 0006 A1): the old and new bounds of every paint chunk
    /// that changed, or the whole viewport when the two cannot be compared.
    ///
    /// It compares the two recordings directly, so `previous` can be any
    /// earlier scene. The engine also builds scenes for geometry reads, so
    /// a presenter passes the scene it last presented.
    pub fn physical_damage_since(&self, previous: &SceneSnapshot) -> Vec<PhysicalSceneRect> {
        if Arc::ptr_eq(&self.picture, &previous.picture) {
            return Vec::new();
        }
        match self.picture.damage_since(&previous.picture) {
            Some(rects) => rects
                .into_iter()
                .filter_map(|[x, y, width, height]| {
                    physical_damage_rect(
                        SceneRect {
                            x,
                            y,
                            width,
                            height,
                        },
                        self.picture.viewport,
                    )
                })
                .collect(),
            None => vec![PhysicalSceneRect {
                x: 0,
                y: 0,
                width: self.viewport.physical_width(),
                height: self.viewport.physical_height(),
            }],
        }
    }
    /// Like [`Self::physical_damage_since`], but a scroll that moved
    /// content by whole physical pixels comes back as a [`PhysicalShift`]
    /// beside the damage instead of as damage.
    #[doc(hidden)]
    pub fn physical_damage_and_shift_since(
        &self,
        previous: &SceneSnapshot,
    ) -> (Vec<PhysicalSceneRect>, Option<PhysicalShift>) {
        if Arc::ptr_eq(&self.picture, &previous.picture) {
            return (Vec::new(), None);
        }
        let viewport = self.picture.viewport;
        let to_physical = |[x, y, width, height]: [f32; 4]| {
            physical_damage_rect(
                SceneRect {
                    x,
                    y,
                    width,
                    height,
                },
                viewport,
            )
        };
        let Some((rects, shift)) = self.picture.damage_and_shift_since(&previous.picture) else {
            return (self.physical_damage_since(previous), None);
        };
        let mut damage: Vec<PhysicalSceneRect> =
            rects.into_iter().filter_map(to_physical).collect();
        let Some((clip, [dx, dy])) = shift else {
            return (damage, None);
        };
        let scale = viewport.device_scale_factor();
        let exact = (|| {
            let left = whole_physical(clip[0], scale)?;
            let top = whole_physical(clip[1], scale)?;
            let right = whole_physical(clip[0] + clip[2], scale)?;
            let bottom = whole_physical(clip[1] + clip[3], scale)?;
            let dx = i32::try_from(whole_physical(dx, scale)?).ok()?;
            let dy = i32::try_from(whole_physical(dy, scale)?).ok()?;
            let width = i64::from(viewport.physical_width());
            let height = i64::from(viewport.physical_height());
            let (left, top) = (left.clamp(0, width), top.clamp(0, height));
            let (right, bottom) = (right.clamp(0, width), bottom.clamp(0, height));
            (right > left && bottom > top).then(|| PhysicalShift {
                clip: PhysicalSceneRect {
                    x: left as u32,
                    y: top as u32,
                    width: (right - left) as u32,
                    height: (bottom - top) as u32,
                },
                dx,
                dy,
            })
        })();
        match exact {
            Some(shift) => (damage, Some(shift)),
            None => {
                // Not a whole-pixel shift: everything inside the clip can
                // have changed.
                damage.extend(to_physical(clip));
                (damage, None)
            }
        }
    }
    pub fn physical_damage(&self) -> &[PhysicalSceneRect] {
        &self.physical_damage
    }
    /// Number of immutable application-font byte buffers retained by this scene.
    pub fn retained_font_face_count(&self) -> usize {
        self.picture.retained_font_face_count()
    }

    /// Replay this immutable scene into a caller-owned Skia canvas.
    ///
    /// GPU and software presenters use this exact recording, so backend
    /// selection cannot affect layout or scene construction.
    /// The caller's transform, clip and save stack are preserved, including
    /// when the same scene is embedded or replayed more than once.
    pub fn replay(&self, canvas: &Canvas) {
        let save_count = canvas.save();
        let scale = self.picture.viewport.device_scale_factor() as f32;
        canvas.scale((scale, scale));
        canvas.draw_picture(&self.picture.picture, None, None);
        canvas.restore_to_count(save_count);
    }
}

fn physical_damage_rect(rect: SceneRect, viewport: ViewportMetrics) -> Option<PhysicalSceneRect> {
    if !rect.x.is_finite()
        || !rect.y.is_finite()
        || !rect.width.is_finite()
        || !rect.height.is_finite()
        || rect.width <= 0.0
        || rect.height <= 0.0
    {
        return None;
    }
    let snapping = RasterSnapping::new(viewport.device_scale_factor());
    let max_x = f64::from(viewport.physical_width());
    let max_y = f64::from(viewport.physical_height());
    let (left, right) = snapping.outward_physical_span(rect.x, rect.width)?;
    let (top, bottom) = snapping.outward_physical_span(rect.y, rect.height)?;
    let left = (left as f64).clamp(0.0, max_x) as u32;
    let top = (top as f64).clamp(0.0, max_y) as u32;
    let right = (right as f64).clamp(0.0, max_x) as u32;
    let bottom = (bottom as f64).clamp(0.0, max_y) as u32;
    (right > left && bottom > top).then_some(PhysicalSceneRect {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// Physical raster width.
    pub width: u32,
    /// Physical raster height.
    pub height: u32,
    pub viewport: ViewportMetrics,
    pub raster_configuration: RasterConfiguration,
    pub raster_backend_identity: RasterBackendIdentity,
    pub stride: usize,
    /// Top-to-bottom RGBA8888 rows with premultiplied color channels. The
    /// compositor that made the frame may still share them.
    pub pixels: PixelBuffer,
    pub scene_generation: SceneGeneration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompositorError {
    Raster(String),
    ReadPixels,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CompositorStats {
    pub submitted: u64,
    pub rasterized: u64,
    pub reused: u64,
    pub dropped_before_present: u64,
}

impl std::fmt::Display for CompositorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Raster(value) => write!(f, "rasterization failed: {value}"),
            Self::ReadPixels => f.write_str("could not read raster pixels"),
        }
    }
}

impl std::error::Error for CompositorError {}

/// Retain the immutable recording while its frame is cached. Scene generations
/// belong to individual documents, so a generation alone cannot identify pixels.
///
/// Software keeps the updatable raster, Ganesh the completed frame.
struct CachedFrame<T> {
    scene: SceneSnapshot,
    raster: T,
}

impl<T> CachedFrame<T> {
    fn new(scene: &SceneSnapshot, raster: T) -> Self {
        Self {
            scene: scene.clone(),
            raster,
        }
    }

    fn matches(&self, scene: &SceneSnapshot) -> bool {
        self.scene.generation == scene.generation
            && Arc::ptr_eq(&self.scene.picture, &scene.picture)
            && self.scene.viewport == scene.viewport
            && self.scene.raster_configuration == scene.raster_configuration
    }
}

impl CachedFrame<FrameRaster> {
    /// The raster and all frames handed to presenters share one buffer.
    fn frame(&self) -> Frame {
        let scene = &self.scene;
        Frame {
            width: scene.viewport.physical_width(),
            height: scene.viewport.physical_height(),
            viewport: scene.viewport,
            raster_configuration: scene.raster_configuration,
            raster_backend_identity: RasterBackendIdentity::cpu_skia(),
            stride: scene.viewport.physical_width() as usize * 4,
            pixels: self.raster.pixels().clone(),
            scene_generation: scene.generation,
        }
    }
}

struct CachedLayeredFrame {
    capture: Arc<LayeredPaintCapture>,
    frame: Frame,
}

pub struct SoftwareCompositor {
    last_presented: Option<SceneGeneration>,
    last_frame: Option<CachedFrame<FrameRaster>>,
    last_layered_frame: Option<CachedLayeredFrame>,
    last_source_frame: Option<(Arc<div_paint::SourceLayerPaintCapture>, Frame)>,
    stats: CompositorStats,
    partial: PartialRasterStats,
    last_damage: Option<Vec<PhysicalSceneRect>>,
}

/// Frames rastered from the previous frame's raster, and the tiles they
/// rastered again (RFC 0006 A2).
#[doc(hidden)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PartialRasterStats {
    pub frames: u64,
    pub tiles: u64,
    /// Physical pixels rastered again in those frames.
    pub pixels: u64,
}

impl Default for SoftwareCompositor {
    fn default() -> Self {
        div_paint::initialize_skia();
        Self {
            last_presented: None,
            last_frame: None,
            last_layered_frame: None,
            last_source_frame: None,
            stats: CompositorStats::default(),
            partial: PartialRasterStats::default(),
            last_damage: None,
        }
    }
}

impl SoftwareCompositor {
    pub fn render_source_layer_diagnostic(
        &mut self,
        scene: &SceneSnapshot,
    ) -> Result<Frame, CompositorError> {
        if scene.raster_configuration.backend == div_geometry::RasterBackend::GaneshGl {
            return Err(CompositorError::Raster(
                "source-layer diagnostic requires CPU Skia".into(),
            ));
        }
        let capture = scene.source_layer_paint_capture().ok_or_else(|| {
            CompositorError::Raster("scene has no source-layer diagnostic".into())
        })?;
        self.stats.submitted += 1;
        if let Some((previous, frame)) = &self.last_source_frame {
            if frame.scene_generation == scene.generation && Arc::ptr_eq(previous, capture) {
                self.stats.reused += 1;
                return Ok(frame.clone());
            }
        }
        let mut surface = capture
            .rasterize_diagnostic()
            .map_err(|e| CompositorError::Raster(e.to_string()))?;
        let frame = frame_from_surface(scene, &mut surface)?;
        self.stats.rasterized += 1;
        self.last_presented = Some(scene.generation);
        self.last_source_frame = Some((Arc::clone(capture), frame.clone()));
        Ok(frame)
    }
    pub fn render(&mut self, scene: &SceneSnapshot) -> Result<Frame, CompositorError> {
        if scene.raster_configuration.backend == div_geometry::RasterBackend::GaneshGl {
            return Err(CompositorError::Raster(
                "Ganesh scene requires GaneshGlCompositor".into(),
            ));
        }
        self.stats.submitted += 1;
        // Until this render succeeds, any pixel can differ from what the
        // previous render returned.
        self.last_damage = None;
        if scene.viewport.physical_size() != scene.picture.viewport.physical_size() {
            return Err(CompositorError::Raster(
                "presentation and recording pixel sizes differ".into(),
            ));
        }
        if let Some(frame) = self
            .last_frame
            .as_ref()
            .filter(|cached| cached.matches(scene))
            .map(CachedFrame::frame)
        {
            self.stats.reused += 1;
            self.last_damage = Some(Vec::new());
            return Ok(frame);
        }
        let (cached, damage) = match self.last_frame.take() {
            Some(previous) => self.raster_since(previous, scene)?,
            None => {
                let raster = FrameRaster::new(&scene.picture).map_err(CompositorError::Raster)?;
                (CachedFrame::new(scene, raster), None)
            }
        };
        self.last_damage = damage;
        let frame = cached.frame();
        self.stats.rasterized += 1;
        self.last_presented = Some(scene.generation);
        self.last_frame = Some(cached);
        Ok(frame)
    }

    /// Reuse the previous frame, moving pixels for scrolls and replaying
    /// damaged tiles. Return the changed rects, or `None` when any pixel
    /// can have changed.
    fn raster_since(
        &mut self,
        previous: CachedFrame<FrameRaster>,
        scene: &SceneSnapshot,
    ) -> Result<(CachedFrame<FrameRaster>, Option<Vec<PhysicalSceneRect>>), CompositorError> {
        let CachedFrame {
            scene: previous_scene,
            mut raster,
        } = previous;
        let to_irect = |rect: PhysicalSceneRect| {
            skia_safe::IRect::from_xywh(
                rect.x as i32,
                rect.y as i32,
                rect.width as i32,
                rect.height as i32,
            )
        };
        let (damage, shift) = scene.physical_damage_and_shift_since(&previous_scene);
        let damage = damage.into_iter().map(to_irect).collect::<Vec<_>>();
        let shift = shift.map(|shift| (to_irect(shift.clip), (shift.dx, shift.dy)));
        // Damage without moving any pixels bounds what the presenter
        // has to copy. It also bounds the destinations we need to move
        // in the saved bitmap, so long as we have no separate controls
        // to restore or composite.
        let small = shift.and_then(|(clip, _)| {
            let area = clip.width() as u64 * clip.height() as u64;
            if area < 128 * 1024 {
                return None;
            }
            let column_width = clip.width() as u32 / 4;
            let mut rects = scene.physical_damage_since(&previous_scene);
            group_columns(&mut rects, column_width);
            scroll_damage(rects, column_width, area / 2)
        });
        let destinations = small
            .as_ref()
            .filter(|_| {
                matches!(shift,Some((_,(0,dy))) if dy!=0)
                    && previous_scene.picture.viewport_overlay_picture().is_none()
                    && scene.picture.viewport_overlay_picture().is_none()
            })
            .map(|rects| rects.iter().copied().map(to_irect).collect::<Vec<_>>());
        let update = raster
            .update_with_destinations(&scene.picture, &damage, shift, destinations.as_deref())
            .map_err(CompositorError::Raster)?;
        if let Some(tiles) = update.tiles {
            self.partial.frames += 1;
            self.partial.tiles += tiles as u64;
            self.partial.pixels += update.pixels.unwrap_or(0);
        }
        let damage = update
            .changed
            .filter(|_| {
                previous_scene.viewport == scene.viewport
                    && previous_scene.raster_configuration == scene.raster_configuration
            })
            .map(|changed| small.unwrap_or_else(|| frame_rects(scene.viewport, &changed)));
        Ok((CachedFrame::new(scene, raster), damage))
    }

    /// Frames rastered partially, and their re-rastered tiles.
    #[doc(hidden)]
    pub fn partial_raster_stats(&self) -> PartialRasterStats {
        self.partial
    }

    /// The physical rects of the frame the last [`Self::render`] returned
    /// whose pixels can differ from the frame the render before it returned,
    /// or `None` when any pixel can: after the first frame, a full raster, a
    /// failed render or a change of size or raster configuration. A frame
    /// reused for an unchanged scene has no rects. A presenter that still
    /// shows the earlier frame needs to copy only these rects (RFC 0006 A3).
    #[doc(hidden)]
    pub fn last_render_damage(&self) -> Option<&[PhysicalSceneRect]> {
        self.last_damage.as_deref()
    }

    /// Explicit static layer diagnostic using the existing CPU tile, clear,
    /// scale and viewport-overlay policy. It neither changes canonical render
    /// selection nor admits independently bounded layers or animated tracks.
    pub fn render_layered_diagnostic(
        &mut self,
        scene: &SceneSnapshot,
    ) -> Result<Frame, CompositorError> {
        if scene.raster_configuration.backend == div_geometry::RasterBackend::GaneshGl {
            return Err(CompositorError::Raster(
                "layered diagnostic requires CPU Skia".into(),
            ));
        }
        let capture = scene.layered_paint_capture().ok_or_else(|| {
            CompositorError::Raster("scene has no explicit layered paint capture".into())
        })?;
        self.stats.submitted += 1;
        if let Some(cached) = &self.last_layered_frame {
            if cached.frame.scene_generation == scene.generation
                && Arc::ptr_eq(&cached.capture, capture)
            {
                self.stats.reused += 1;
                return Ok(cached.frame.clone());
            }
        }
        let recording = capture
            .recording_from_layers()
            .map_err(CompositorError::Raster)?;
        let mut surface = rasterize_picture(&recording).map_err(CompositorError::Raster)?;
        let frame = frame_from_surface(scene, &mut surface)?;
        self.stats.rasterized += 1;
        self.last_presented = Some(scene.generation);
        self.last_layered_frame = Some(CachedLayeredFrame {
            capture: Arc::clone(capture),
            frame: frame.clone(),
        });
        Ok(frame)
    }

    pub fn last_presented(&self) -> Option<SceneGeneration> {
        self.last_presented
    }

    pub fn stats(&self) -> CompositorStats {
        self.stats
    }

    pub fn render_png(&mut self, scene: &SceneSnapshot) -> Result<Vec<u8>, CompositorError> {
        if scene.raster_configuration.backend == div_geometry::RasterBackend::GaneshGl {
            return Err(CompositorError::Raster(
                "Ganesh scene requires GaneshGlCompositor".into(),
            ));
        }
        self.stats.submitted += 1;
        let mut surface = rasterize_picture(&scene.picture).map_err(CompositorError::Raster)?;
        let data = surface
            .image_snapshot()
            .encode(None, EncodedImageFormat::PNG, None)
            .ok_or(CompositorError::ReadPixels)?;
        self.last_presented = Some(scene.generation);
        self.last_frame = None;
        self.stats.rasterized += 1;
        Ok(data.as_bytes().to_vec())
    }
}

const MAX_COPIES: usize = 64;
const MAX_SCROLL_RECTS: usize = 4 * MAX_COPIES;

// A tall list can have hundreds of changed glyph runs along the same
// two or three columns. Give the bounded merge below a chance to use
// them. Keep wide items such as horizontal rules out of the columns.
// All bounds have already been clipped to the physical viewport.
fn group_columns(rects: &mut Vec<PhysicalSceneRect>, column_width: u32) {
    if rects.len() <= MAX_SCROLL_RECTS || rects.len() > 4 * MAX_SCROLL_RECTS {
        return;
    }
    rects.sort_unstable_by_key(|r| (r.width > column_width, r.x, r.y));
    rects.dedup_by(|next, column| {
        if column.width > column_width
            || next.width > column_width
            || next.x > column.x + column.width
        {
            return false;
        }
        let right = (column.x + column.width).max(next.x + next.width);
        if right - column.x > column_width {
            return false;
        }
        let bottom = (column.y + column.height).max(next.y + next.height);
        column.y = column.y.min(next.y);
        column.height = bottom - column.y;
        column.width = right - column.x;
        true
    });
}

// The ordinary scene comparison covers the old and new bounds of
// every change, including shifts. Combine nearby rects only by enclosing
// them. Bound the number of native copies and use the tile report when
// a smaller update cannot be established cheaply.
fn scroll_damage(
    mut rects: Vec<PhysicalSceneRect>,
    column_width: u32,
    budget: u64,
) -> Option<Vec<PhysicalSceneRect>> {
    if rects.is_empty() || rects.len() > MAX_SCROLL_RECTS {
        return None;
    }
    let area = |r: PhysicalSceneRect| u64::from(r.width) * u64::from(r.height);
    // All inputs are already clipped to the same physical viewport.
    let mut kept = 0;
    for i in 0..rects.len() {
        let next = rects[i];
        let mut merged = false;
        for r in &mut rects[..kept] {
            let x = r.x.min(next.x);
            let y = r.y.min(next.y);
            let bounds = PhysicalSceneRect {
                x,
                y,
                width: (r.x + r.width).max(next.x + next.width) - x,
                height: (r.y + r.height).max(next.y + next.height) - y,
            };
            // Allow a larger gap in a narrow column (e.g. a list of
            // labels). Keep thin full-width separators independent.
            let small = area(*r).min(area(next));
            let gap = if r.x == next.x && bounds.width <= column_width {
                small.saturating_mul(2)
            } else {
                small / 2
            };
            if area(bounds) <= area(*r).saturating_add(area(next)).saturating_add(gap) {
                *r = bounds;
                merged = true;
                break;
            }
        }
        if !merged {
            if kept == MAX_COPIES {
                return None;
            }
            rects[kept] = next;
            kept += 1;
        }
    }
    rects.truncate(kept);
    rects
        .iter()
        .try_fold(budget, |left, &r| left.checked_sub(area(r)))?;
    Some(rects)
}

/// Clip the changed rects to the frame.
fn frame_rects(viewport: ViewportMetrics, changed: &[skia_safe::IRect]) -> Vec<PhysicalSceneRect> {
    let bounds = skia_safe::IRect::from_wh(
        viewport.physical_width() as i32,
        viewport.physical_height() as i32,
    );
    let mut copies = Vec::new();
    for rect in changed {
        let Some(visible) = skia_safe::IRect::intersect(rect, &bounds) else {
            continue;
        };
        if !visible.is_empty() {
            append_copy(
                &mut copies,
                PhysicalSceneRect {
                    x: visible.left as u32,
                    y: visible.top as u32,
                    width: visible.width() as u32,
                    height: visible.height() as u32,
                },
            );
        }
    }
    copies
}

// A tile and the overlay above it can both report the same pixels.
// Fold contained rectangles and adjacent pieces of a row or column.
// Inspect a bounded suffix so even many isolated tiles take linear time.
fn append_copy(copies: &mut Vec<PhysicalSceneRect>, mut next: PhysicalSceneRect) {
    let mut i = copies.len().saturating_sub(4);
    while i < copies.len() {
        if let Some(joined) = rectangular_union(copies[i], next) {
            copies.swap_remove(i);
            next = joined;
        } else {
            i += 1;
        }
    }
    copies.push(next);
}

// Both inputs are nonempty and clipped to the same physical viewport.
// Never fill the missing corner of an L or the gap between two strips.
fn rectangular_union(a: PhysicalSceneRect, b: PhysicalSceneRect) -> Option<PhysicalSceneRect> {
    let (ar, ab) = (a.x + a.width, a.y + a.height);
    let (br, bb) = (b.x + b.width, b.y + b.height);
    if a.x <= b.x && a.y <= b.y && ar >= br && ab >= bb {
        return Some(a);
    }
    if b.x <= a.x && b.y <= a.y && br >= ar && bb >= ab {
        return Some(b);
    }
    if a.x == b.x && ar == br && a.y <= bb && b.y <= ab {
        let y = a.y.min(b.y);
        return Some(PhysicalSceneRect {
            y,
            height: ab.max(bb) - y,
            ..a
        });
    }
    if a.y == b.y && ab == bb && a.x <= br && b.x <= ar {
        let x = a.x.min(b.x);
        return Some(PhysicalSceneRect {
            x,
            width: ar.max(br) - x,
            ..a
        });
    }
    None
}

// The two layer diagnostics read their own independent Skia surfaces.
fn frame_from_surface(
    scene: &SceneSnapshot,
    surface: &mut skia_safe::Surface,
) -> Result<Frame, CompositorError> {
    let image = surface.image_snapshot();
    // Raster surfaces use platform-native N32 (BGRA on our Linux hosts).
    // Native apps and both Linux presenters consume explicit RGBA bytes.
    let info = image
        .image_info()
        .with_color_type(skia_safe::ColorType::RGBA8888);
    let width = scene.viewport.physical_width();
    let height = scene.viewport.physical_height();
    let stride = (width as usize)
        .checked_mul(4)
        .ok_or_else(|| CompositorError::Raster("frame stride overflow".into()))?;
    let pixel_len = stride
        .checked_mul(height as usize)
        .ok_or_else(|| CompositorError::Raster("frame allocation overflow".into()))?;
    let mut pixels = vec![0; pixel_len];
    if !image.read_pixels(&info, &mut pixels, stride, (0, 0), CachingHint::Allow) {
        return Err(CompositorError::ReadPixels);
    }
    Ok(Frame {
        width,
        height,
        viewport: scene.viewport,
        raster_configuration: scene.raster_configuration,
        raster_backend_identity: RasterBackendIdentity::cpu_skia(),
        stride,
        pixels: pixels.into(),
        scene_generation: scene.generation,
    })
}

/// A one-slot scene mailbox for a render thread.
///
/// Submissions replace older unconsumed snapshots, ensuring the renderer
/// always receives the newest complete immutable scene and never observes a
/// partially-mutated document.
#[derive(Default)]
pub struct SceneMailbox {
    state: Mutex<MailboxState>,
    ready: Condvar,
}

#[derive(Default)]
struct MailboxState {
    latest: Option<SceneSnapshot>,
    closed: bool,
    stats: CompositorStats,
}

impl SceneMailbox {
    pub fn submit(&self, scene: SceneSnapshot) -> bool {
        let mut state = self.state.lock().expect("scene mailbox poisoned");
        if state.closed {
            return false;
        }
        state.stats.submitted += 1;
        if state.latest.replace(scene).is_some() {
            state.stats.dropped_before_present += 1;
        }
        self.ready.notify_one();
        true
    }

    pub fn take_latest(&self) -> Option<SceneSnapshot> {
        self.state
            .lock()
            .expect("scene mailbox poisoned")
            .latest
            .take()
    }

    pub fn wait_latest(&self) -> Option<SceneSnapshot> {
        let mut state = self.state.lock().expect("scene mailbox poisoned");
        while state.latest.is_none() && !state.closed {
            state = self.ready.wait(state).expect("scene mailbox poisoned");
        }
        state.latest.take()
    }

    pub fn close(&self) {
        let mut state = self.state.lock().expect("scene mailbox poisoned");
        state.closed = true;
        self.ready.notify_all();
    }

    pub fn stats(&self) -> CompositorStats {
        self.state.lock().expect("scene mailbox poisoned").stats
    }
}

#[cfg(test)]
mod tests {
    mod channel_order;
    use super::*;

    // `embedded_scene_replays_preserve_host_composition_at_each_device_scale`
    // draws with `skia_safe` directly.
    div_paint::initialize_skia_at_load!();

    fn recorded_scene(
        viewport: ViewportMetrics,
        configuration: RasterConfiguration,
    ) -> SceneSnapshot {
        let mut document = div_dom::Document::new();
        document.set_raster_context(configuration, viewport.device_scale_factor());
        let (fragment, picture) = div_paint::record_document(&document, viewport).unwrap();
        SceneSnapshot::new(SceneGeneration(1), picture, Arc::new(fragment), Vec::new())
    }

    #[test]
    fn joined_copies_cover_only_the_requested_pixels() {
        let mut rectangles = Vec::new();
        for y in 0..4 {
            for x in 0..4 {
                for height in 1..=4 - y {
                    for width in 1..=4 - x {
                        rectangles.push(PhysicalSceneRect {
                            x,
                            y,
                            width,
                            height,
                        });
                    }
                }
            }
        }
        let mask = |r: PhysicalSceneRect| {
            let mut pixels = 0u32;
            for y in r.y..r.y + r.height {
                for x in r.x..r.x + r.width {
                    pixels |= 1 << (4 * y + x);
                }
            }
            pixels
        };
        for &a in &rectangles {
            for &b in &rectangles {
                let pixels = mask(a) | mask(b);
                let x = a.x.min(b.x);
                let y = a.y.min(b.y);
                let width = (a.x + a.width).max(b.x + b.width) - x;
                let height = (a.y + a.height).max(b.y + b.height) - y;
                let expected =
                    (pixels.count_ones() == width * height).then_some(PhysicalSceneRect {
                        x,
                        y,
                        width,
                        height,
                    });
                assert_eq!(rectangular_union(a, b), expected, "{a:?}, {b:?}");
            }
        }
    }

    #[test]
    fn a_scroller_and_repeated_scrollbar_reports_need_one_copy() {
        use skia_safe::IRect;
        let viewport = ViewportMetrics::from_logical_size(1280., 900., 1.).unwrap();
        let bar = IRect::from_xywh(1265, 0, 15, 900);
        let changes = [
            bar,
            bar,
            bar,
            IRect::from_xywh(1271, 763, 9, 137),
            IRect::from_xywh(1265, 0, 6, 255),
            IRect::from_xywh(1271, 0, 9, 255),
            IRect::from_xywh(1265, 763, 6, 137),
            IRect::from_xywh(0, 0, 1265, 900),
        ];
        assert_eq!(
            frame_rects(viewport, &changes),
            [PhysicalSceneRect {
                x: 0,
                y: 0,
                width: 1280,
                height: 900
            }]
        );
        assert!(frame_rects(viewport, &[IRect::from_xywh(1280, 2, 15, 900)]).is_empty());
        assert_eq!(
            frame_rects(
                viewport,
                &[IRect::from_xywh(-1, 0, 2, 4), IRect::from_xywh(3, 0, 1, 4)]
            )
            .len(),
            2
        );
    }

    #[test]
    fn tall_scroller_reports_columns_and_both_edges_of_moving_rules() {
        let mut input = Vec::new();
        for i in (0..24).rev() {
            for y in [i * 90, i * 90 + 18] {
                for (x, width) in [(20, 50), (50, 110), (78, 320), (120, 100), (3700, 120)] {
                    input.push(PhysicalSceneRect {
                        x,
                        y: y + 4,
                        width,
                        height: 22,
                    });
                }
                input.push(PhysicalSceneRect {
                    x: 0,
                    y,
                    width: 3840,
                    height: 5,
                });
            }
        }
        assert!(input.len() > MAX_SCROLL_RECTS);
        let mut rects = input.clone();
        group_columns(&mut rects, 960);
        assert_eq!(rects.len(), 50);
        assert!(scroll_damage(rects.clone(), 960, 200_000).is_none());
        let copies = scroll_damage(rects, 960, 3840 * 2160 / 2).unwrap();
        assert!(copies.len() <= MAX_COPIES);
        for r in input {
            assert!(copies.iter().any(|c| c.x <= r.x
                && c.y <= r.y
                && c.x + c.width >= r.x + r.width
                && c.y + c.height >= r.y + r.height));
        }
    }

    #[test]
    fn columns_stay_bounded_and_keep_the_original_rectangle_limit() {
        let r = PhysicalSceneRect {
            x: u32::MAX - 8,
            y: u32::MAX - 5,
            width: 8,
            height: 5,
        };
        let mut rects = vec![r; MAX_SCROLL_RECTS + 1];
        rects[1].y = 0;
        group_columns(&mut rects, 8);
        assert_eq!(
            rects,
            [PhysicalSceneRect {
                y: 0,
                height: u32::MAX,
                ..r
            }]
        );
        for count in [MAX_SCROLL_RECTS, 4 * MAX_SCROLL_RECTS + 1] {
            let mut rects = vec![r; count];
            group_columns(&mut rects, 8);
            assert_eq!(rects.len(), count);
        }
    }

    #[test]
    fn small_scroll_damage_keeps_both_positions_and_rejects_dense_frames() {
        let rect = |x, y, width, height| PhysicalSceneRect {
            x,
            y,
            width,
            height,
        };
        let input = vec![
            rect(0, 0, 32, 12),
            rect(0, 10, 32, 14),
            rect(10, 85, 900, 1),
            rect(10, 95, 900, 1),
        ];
        assert_eq!(
            scroll_damage(input.clone(), 250, 3000),
            Some(vec![
                rect(0, 0, 32, 24),
                rect(10, 85, 900, 1),
                rect(10, 95, 900, 1)
            ])
        );
        assert_eq!(scroll_damage(input, 250, 2567), None);
        assert_eq!(
            scroll_damage((0..65).map(|i| rect(0, i * 3, 1, 1)).collect(), 1, 1000),
            Some(vec![rect(0, 0, 1, 193)])
        );
        assert_eq!(
            scroll_damage((0..65).map(|i| rect(0, i * 4, 1, 1)).collect(), 1, 1000),
            None
        );
        assert_eq!(scroll_damage(vec![rect(0, 0, 1, 1); 257], 1, 1000), None);
        assert_eq!(
            scroll_damage(vec![rect(0, 0, u32::MAX, u32::MAX); 3], 1, 1000),
            None
        );
    }

    #[test]
    fn immutable_scenes_can_cross_render_threads() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<SceneSnapshot>();
    }

    #[test]
    fn embedded_scene_replays_preserve_host_composition_at_each_device_scale() {
        use skia_safe::{surfaces, Color, Paint, PictureRecorder, Rect};

        for scale in [1.0, 1.25, 1.5, 2.0, 3.0] {
            let viewport = ViewportMetrics::from_logical_size(8.0, 8.0, scale).unwrap();
            let document = div_dom::Document::new();
            let (fragment, mut picture) = div_paint::record_document(&document, viewport).unwrap();
            let mut recorder = PictureRecorder::new();
            let recording = recorder.begin_recording(Rect::from_xywh(0.0, 0.0, 8.0, 8.0), false);
            let mut red = Paint::default();
            red.set_color(Color::RED);
            recording.draw_rect(Rect::from_xywh(0.0, 0.0, 3.0, 4.0), &red);
            picture.picture = recorder.finish_recording_as_picture(None).unwrap();
            let scene =
                SceneSnapshot::new(SceneGeneration(1), picture, Arc::new(fragment), Vec::new());

            let mut actual = surfaces::raster_n32_premul((48, 40)).unwrap();
            let mut expected = surfaces::raster_n32_premul((48, 40)).unwrap();
            let mut blue = Paint::default();
            blue.set_color(Color::BLUE);
            for canvas in [actual.canvas(), expected.canvas()] {
                canvas.clear(Color::WHITE);
                canvas.save();
                canvas.translate((3.0, 5.0));
                canvas.clip_rect(Rect::from_xywh(0.0, 0.0, 24.0, 24.0), None, false);
                canvas.scale((1.5, 1.25));
            }
            let host_transform = actual.canvas().local_to_device_as_3x3();
            let host_clip = actual.canvas().device_clip_bounds();
            let host_save_count = actual.canvas().save_count();
            for _ in 0..2 {
                scene.replay(actual.canvas());
                assert_eq!(actual.canvas().local_to_device_as_3x3(), host_transform);
                assert_eq!(actual.canvas().device_clip_bounds(), host_clip);
                assert_eq!(actual.canvas().save_count(), host_save_count);
                actual
                    .canvas()
                    .draw_rect(Rect::from_xywh(14.0, 12.0, 1.0, 1.0), &blue);
            }
            expected.canvas().draw_rect(
                Rect::from_xywh(0.0, 0.0, 3.0 * scale as f32, 4.0 * scale as f32),
                &red,
            );
            expected
                .canvas()
                .draw_rect(Rect::from_xywh(14.0, 12.0, 1.0, 1.0), &blue);
            let actual = actual
                .image_snapshot()
                .encode(None, EncodedImageFormat::PNG, None)
                .unwrap();
            let expected = expected
                .image_snapshot()
                .encode(None, EncodedImageFormat::PNG, None)
                .unwrap();
            assert_eq!(
                actual.as_bytes(),
                expected.as_bytes(),
                "device scale {scale}"
            );
        }
    }

    #[test]
    fn mailbox_coalesces_to_the_newest_complete_scene() {
        use div_dom::Document;
        use div_geometry::ViewportMetrics;
        use div_paint::record_document;

        let document = Document::new();
        let viewport = ViewportMetrics::from_logical_size(10.0, 10.0, 1.0).unwrap();
        let (fragment, first) = record_document(&document, viewport).unwrap();
        let first = SceneSnapshot::new(
            SceneGeneration(1),
            first,
            Arc::new(fragment.clone()),
            Vec::new(),
        );
        let (_, second) = record_document(&document, viewport).unwrap();
        let second = SceneSnapshot::new(SceneGeneration(2), second, Arc::new(fragment), Vec::new());
        let mailbox = SceneMailbox::default();
        assert!(mailbox.submit(first));
        assert!(mailbox.submit(second));
        assert_eq!(
            mailbox.take_latest().unwrap().generation(),
            SceneGeneration(2)
        );
        assert_eq!(mailbox.stats().dropped_before_present, 1);
    }

    #[test]
    fn software_compositor_reuses_unchanged_frames() {
        use div_dom::Document;
        use div_geometry::ViewportMetrics;
        use div_paint::record_document;

        let document = Document::new();
        let viewport = ViewportMetrics::from_logical_size(10.0, 10.0, 1.0).unwrap();
        let (fragment, picture) = record_document(&document, viewport).unwrap();
        let scene = SceneSnapshot::new(SceneGeneration(1), picture, Arc::new(fragment), Vec::new());
        let mut compositor = SoftwareCompositor::default();
        assert_eq!(
            compositor.render(&scene).unwrap(),
            compositor.render(&scene).unwrap()
        );
        assert_eq!(compositor.stats().rasterized, 1);
        assert_eq!(compositor.stats().reused, 1);
    }

    #[test]
    fn software_frame_cache_accepts_new_viewports_with_equal_generations() {
        let first = recorded_scene(
            ViewportMetrics::from_logical_size(10.0, 10.0, 1.0).unwrap(),
            RasterConfiguration::default(),
        );
        let second = recorded_scene(
            ViewportMetrics::from_logical_size(16.0, 12.0, 2.0).unwrap(),
            RasterConfiguration::chromium_linux_lcd(),
        );
        let mut compositor = SoftwareCompositor::default();
        assert_eq!(compositor.render(&first).unwrap().width, 10);
        let frame = compositor.render(&second).unwrap();
        assert_eq!((frame.width, frame.height), (32, 24));
        assert_eq!(frame.viewport, second.viewport());
        assert_eq!(frame.raster_configuration, second.raster_configuration());
        assert_eq!(compositor.render(&second.clone()).unwrap(), frame);
        assert_eq!(compositor.stats().rasterized, 2);
        assert_eq!(compositor.stats().reused, 1);
    }

    #[test]
    fn presentation_changes_invalidate_damage_but_keep_the_recorded_pixels() {
        let viewport = ViewportMetrics::from_logical_size(960., 720., 1.).unwrap();
        let scene = recorded_scene(viewport, RasterConfiguration::default());
        let scaled = ViewportMetrics::from_logical_size(640., 480., 1.5).unwrap();
        let presented = scene
            .clone()
            .with_presentation(scaled, scene.raster_configuration());
        let mut compositor = SoftwareCompositor::default();
        let before = compositor.render(&scene).unwrap();
        let after = compositor.render(&presented).unwrap();
        assert_eq!(after.viewport, scaled);
        assert_eq!(before.pixels.as_ptr(), after.pixels.as_ptr());
        assert_eq!(compositor.last_render_damage(), None);
        let changed =
            presented.with_presentation(scaled, RasterConfiguration::chromium_linux_lcd());
        let frame = compositor.render(&changed).unwrap();
        assert_eq!(frame.raster_configuration, changed.raster_configuration());
        assert_eq!(compositor.last_render_damage(), None);
        assert_eq!(compositor.render(&changed).unwrap(), frame);
        assert_eq!(compositor.last_render_damage(), Some([].as_slice()));
        let larger = ViewportMetrics::from_logical_size(961., 720., 1.).unwrap();
        let invalid = scene.with_presentation(larger, RasterConfiguration::default());
        assert!(compositor.render(&invalid).is_err());
        assert_eq!(compositor.last_render_damage(), None);
    }

    #[test]
    fn frame_cache_releases_recordings_on_replacement_png_and_drop() {
        let viewport = ViewportMetrics::from_logical_size(10.0, 10.0, 1.0).unwrap();
        let first = recorded_scene(viewport, RasterConfiguration::default());
        let first_picture = Arc::downgrade(&first.picture);
        let mut compositor = SoftwareCompositor::default();
        compositor.render(&first).unwrap();
        drop(first);
        assert!(first_picture.upgrade().is_some());

        let second = recorded_scene(viewport, RasterConfiguration::default());
        let second_picture = Arc::downgrade(&second.picture);
        compositor.render(&second).unwrap();
        assert!(first_picture.upgrade().is_none());
        drop(second);
        assert!(second_picture.upgrade().is_some());

        let third = recorded_scene(viewport, RasterConfiguration::default());
        let third_picture = Arc::downgrade(&third.picture);
        compositor.render_png(&third).unwrap();
        assert!(second_picture.upgrade().is_none());
        drop(third);
        assert!(third_picture.upgrade().is_none());

        let fourth = recorded_scene(viewport, RasterConfiguration::default());
        let fourth_picture = Arc::downgrade(&fourth.picture);
        compositor.render(&fourth).unwrap();
        drop(fourth);
        assert!(fourth_picture.upgrade().is_some());
        drop(compositor);
        assert!(fourth_picture.upgrade().is_none());
    }

    #[cfg(feature = "ganesh-gl")]
    #[test]
    fn ganesh_frame_cache_distinguishes_recordings_and_rejects_cpu_scenes() {
        let first = recorded_scene(
            ViewportMetrics::from_logical_size(10.0, 10.0, 1.0).unwrap(),
            RasterConfiguration::chromium_linux_ganesh(),
        );
        let second = recorded_scene(
            ViewportMetrics::from_logical_size(16.0, 12.0, 2.0).unwrap(),
            RasterConfiguration::chromium_linux_ganesh(),
        );
        let cpu = recorded_scene(first.viewport(), RasterConfiguration::default());
        let mut compositor = GaneshGlCompositor::new().unwrap();
        let first_frame = compositor.render(&first).unwrap();
        assert_eq!(compositor.render(&first.clone()).unwrap(), first_frame);
        assert!(matches!(
            compositor.render(&cpu),
            Err(CompositorError::Raster(_))
        ));
        assert_eq!(compositor.stats().rasterized, 1);
        assert_eq!(compositor.stats().reused, 1);

        let second_frame = compositor.render(&second).unwrap();
        assert_eq!((second_frame.width, second_frame.height), (32, 24));
        assert_eq!(compositor.render(&second.clone()).unwrap(), second_frame);
        assert_eq!(compositor.stats().rasterized, 2);
        assert_eq!(compositor.stats().reused, 2);
        compositor.render_png(&first).unwrap();
        assert_eq!(compositor.render(&second).unwrap(), second_frame);
        assert_eq!(compositor.stats().rasterized, 4);
        assert_eq!(compositor.stats().reused, 2);
    }

    #[test]
    fn damage_is_converted_outward_to_physical_pixels() {
        use div_dom::Document;
        use div_geometry::ViewportMetrics;
        use div_paint::record_document;

        let document = Document::new();
        let viewport = ViewportMetrics::from_logical_size(10.0, 10.0, 1.25).unwrap();
        let (fragment, picture) = record_document(&document, viewport).unwrap();
        let scene = SceneSnapshot::new(
            SceneGeneration(1),
            picture,
            Arc::new(fragment),
            vec![SceneRect {
                x: 0.25,
                y: 1.25,
                width: 2.0,
                height: 3.0,
            }],
        );
        assert_eq!(
            scene.physical_damage(),
            &[PhysicalSceneRect {
                x: 0,
                y: 1,
                width: 3,
                height: 5,
            }]
        );
    }
}
