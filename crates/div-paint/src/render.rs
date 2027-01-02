//! Render pipeline — layout a Document and paint to PNG or Skia surface.
//!
//! This is the main public API for headless rendering: build a Document,
//! set styles, call `render_to_png()`, and get a pixel-perfect PNG.

use div_dom::Document;
use div_geometry::{
    LayoutUnit, RasterConfiguration, RasterPixelGeometry, TextEdging, ViewportMetrics,
};
use div_layout::{block_layout, ConstraintSpace, Fragment};
use skia_safe::canvas::SrcRectConstraint;
use skia_safe::{
    surfaces, Canvas, ClipOp, Color as SkColor, ColorSpace, EncodedImageFormat, FilterMode, IRect,
    ImageInfo, Paint, Picture, PictureRecorder, PixelGeometry, Rect, SamplingOptions, Surface,
    SurfaceProps, SurfacePropsFlags,
};
use std::sync::Arc;

use crate::backdrop_raster::Patches;

// Chromium 147's cc::LayerTreeSettings::max_untiled_layer_size.
const MAX_UNTILED_LAYER_SIZE: i32 = 512;
pub(crate) const RASTER_TILE_SIZE_PX: i32 = 256;
pub(crate) const RASTER_TILE_STEP_PX: i32 = RASTER_TILE_SIZE_PX - 2;

fn should_replay_untiled(
    direct_replay: bool,
    width: i32,
    height: i32,
    content_requires_tiling: bool,
) -> bool {
    direct_replay
        || (!content_requires_tiling
            && width <= MAX_UNTILED_LAYER_SIZE
            && height <= MAX_UNTILED_LAYER_SIZE)
}

/// A compositor layer can be wider than the viewport that exposes it. Decide
/// its raster tile phase from the laid-out content footprint, including boxes
/// extending past the viewport edge, rather than from the output surface alone.
fn content_requires_tiling(fragment: &Fragment, scale: f64) -> bool {
    /// Takes the fragments in until their bounds are too large.
    fn is_large(
        fragment: &Fragment,
        parent_x: f64,
        parent_y: f64,
        bounds: &mut [f64; 4],
        scale: f64,
    ) -> bool {
        let div_geometry::PhysicalOffset { left, top } = fragment.offset;
        let x = parent_x + left.to_f64();
        let y = parent_y + top.to_f64();
        bounds[0] = bounds[0].min(x);
        bounds[1] = bounds[1].min(y);
        bounds[2] = bounds[2].max(x + fragment.size.width.to_f64());
        bounds[3] = bounds[3].max(y + fragment.size.height.to_f64());
        let limit = f64::from(MAX_UNTILED_LAYER_SIZE);
        (bounds[2] - bounds[0]) * scale > limit
            || (bounds[3] - bounds[1]) * scale > limit
            || fragment
                .children
                .iter()
                .any(|child| is_large(child, x, y, bounds, scale))
    }

    is_large(fragment, 0.0, 0.0, &mut [0.0; 4], scale)
}

fn has_promoted_non_axis_transform(fragment: &Fragment, doc: &Document) -> bool {
    fn holds_promoted(fragment: &Fragment, doc: &Document) -> bool {
        fragment.owns_element_box()
            && div_dom::StyleQuery::PromotedTransform.matches(&doc.node(fragment.node_id).style)
            || fragment
                .children
                .iter()
                .any(|child| holds_promoted(child, doc))
    }
    // The nodes are quicker to go over than the boxes.
    doc.uses_style(div_dom::StyleQuery::PromotedTransform) && holds_promoted(fragment, doc)
}

fn root_constraint_space(doc: &Document, width: f64, height: f64) -> ConstraintSpace {
    let root_style = &doc.node(doc.root()).style;
    let writing_direction = root_style
        .direction
        .writing_direction(root_style.writing_mode);
    ConstraintSpace::for_root_with_writing_direction(
        LayoutUnit::from_f64(width),
        LayoutUnit::from_f64(height),
        writing_direction,
    )
}

/// Immutable paint recording consumed by both headless and window compositors.
#[derive(Clone)]
pub struct RecordedPicture {
    /// Complete immutable recording, including compositor-owned viewport ink.
    pub picture: Picture,
    /// Document content alone follows the document layer's tiling policy.
    pub(crate) content_picture: Picture,
    /// Viewport controls are compositor quads, replayed after document tiles.
    pub(crate) viewport_overlay: Option<Picture>,
    pub(crate) overlay_ink: Vec<Rect>,
    /// Owned viewport content bounds, background and display-list recording.
    pub(crate) viewport_content_layer: Option<crate::RecordedContentLayer>,
    pub viewport: ViewportMetrics,
    pub raster_configuration: RasterConfiguration,
    pub(crate) lcd_surface: bool,
    pub(crate) direct_replay: bool,
    pub(crate) content_requires_tiling: bool,
    /// The recording's paint chunks, for damage (RFC 0006 A1).
    pub(crate) chunks: Arc<crate::damage::PaintChunks>,
    /// Retains immutable registered bytes for every face referenced by a
    /// scene, even if the live document unregisters that face immediately.
    pub(crate) retained_font_bytes: Arc<[Arc<[u8]>]>,
    // Recordings can be rasterized after their document is destroyed. Retire
    // cached strikes only after every retained picture/font resource above.
    pub(crate) _font_cache_lifetime: div_text::font::FontCacheLifetime,
}

impl RecordedPicture {
    /// The rects, in CSS pixels as `[x, y, width, height]` and clipped to
    /// the viewport, that changed since `previous`, or `None` when only the
    /// whole viewport is safe: a different viewport, scale, raster
    /// configuration or raster strategy, or chunks that cannot be compared
    /// (RFC 0006 A1).
    /// Like [`Self::damage_since`], but content that moved as a whole (a
    /// scroll) comes back as one shift, `([x, y, width, height] of the
    /// clip, [dx, dy])`, beside the damage, instead of as damage: inside the
    /// clip, a pixel no damage rect covers equals the previous recording's
    /// pixel `[dx, dy]` before it.
    #[doc(hidden)]
    pub fn damage_and_shift_since(
        &self,
        previous: &RecordedPicture,
    ) -> Option<(Vec<[f32; 4]>, Option<([f32; 4], [f32; 2])>)> {
        if self.viewport != previous.viewport
            || self.raster_configuration != previous.raster_configuration
            || self.lcd_surface != previous.lcd_surface
            || self.direct_replay != previous.direct_replay
            || self.content_requires_tiling != previous.content_requires_tiling
        {
            return None;
        }
        let viewport = Rect::from_wh(
            self.viewport.logical_width() as f32,
            self.viewport.logical_height() as f32,
        );
        let (mut rects, mut shift) = self.chunks.damage_and_shift_since(&previous.chunks)?;
        if shift.is_some_and(|s| s.fill) && self.viewport.device_scale_factor() != 1.0 {
            return self.damage_since(previous).map(|rects| (rects, None));
        }
        // Moved pixels equal fresh ones only where a pixel's bytes don't
        // depend on where it lies. Dither does: its pattern starts at each
        // tile's corner (tiles step by 254 pixels, not a multiple of the
        // pattern's 8), and inside a layer at the layer's.
        let dithered =
            |chunks: &crate::damage::PaintChunks| chunks.clip_sensitive || chunks.dithered;
        if dithered(&self.chunks) || dithered(&previous.chunks) {
            if let Some(moved) = shift.take() {
                rects.push(moved.clip);
            }
        }
        // A tile edge or the scroll clip itself can change coverage
        // when it cuts an antialiased edge (see `ClipDependent`).
        // Check both positions. Even an uncut curved edge can change
        // coverage after a shift wholly inside a tile.
        if let Some(moved) = &shift {
            let scale = self.viewport.device_scale_factor() as f32;
            let (dx, dy) = moved.delta;
            // The last tile can extend past the viewport. A vertical
            // scroll changes only the top and bottom cuts, and likewise
            // for a horizontal scroll and the side cuts.
            let cut = |rect: &Rect| {
                cut_by_tiles(rect, scale)
                    || (dy != 0.0 && (rect.top < moved.clip.top || rect.bottom > moved.clip.bottom))
                    || (dx != 0.0 && (rect.left < moved.clip.left || rect.right > moved.clip.right))
            };
            for dependent in &self.chunks.dependent {
                let now = dependent.bounds;
                let before = now.with_offset((-dx, -dy));
                let meets = |rect: &Rect| Rect::intersects(rect, &moved.clip);
                if (meets(&now) || meets(&before))
                    && (dependent.curved || cut(&now) || cut(&before))
                {
                    rects.push(now);
                }
            }
        }
        let rects = rects
            .into_iter()
            .filter_map(|mut rect| {
                rect.intersect(viewport)
                    .then(|| [rect.left, rect.top, rect.width(), rect.height()])
            })
            .collect();
        let shift = shift.map(|shift| {
            let clip = shift.clip;
            (
                [clip.left, clip.top, clip.width(), clip.height()],
                [shift.delta.0, shift.delta.1],
            )
        });
        Some((rects, shift))
    }

    pub fn damage_since(&self, previous: &RecordedPicture) -> Option<Vec<[f32; 4]>> {
        if self.viewport != previous.viewport
            || self.raster_configuration != previous.raster_configuration
            || self.lcd_surface != previous.lcd_surface
            || self.direct_replay != previous.direct_replay
            || self.content_requires_tiling != previous.content_requires_tiling
        {
            return None;
        }
        let viewport = Rect::from_wh(
            self.viewport.logical_width() as f32,
            self.viewport.logical_height() as f32,
        );
        let rects = self.chunks.damage_since(&previous.chunks)?;
        Some(
            rects
                .into_iter()
                .filter_map(|mut rect| {
                    rect.intersect(viewport)
                        .then(|| [rect.left, rect.top, rect.width(), rect.height()])
                })
                .collect(),
        )
    }

    /// The canonical document recording, including viewport controls.
    pub fn canonical_picture(&self) -> &Picture {
        &self.picture
    }

    /// The existing document recording before viewport controls are composed.
    /// This is not an independently recorded arbitrary element subtree.
    pub fn document_content_picture(&self) -> &Picture {
        &self.content_picture
    }

    pub fn retained_font_face_count(&self) -> usize {
        self.retained_font_bytes.len()
    }

    pub fn uses_lcd_surface(&self) -> bool {
        self.lcd_surface
    }

    /// Immutable viewport-control recording, independent of document tiling.
    pub fn viewport_overlay_picture(&self) -> Option<&Picture> {
        self.viewport_overlay.as_ref()
    }

    pub fn viewport_content_layer(&self) -> Option<&crate::RecordedContentLayer> {
        self.viewport_content_layer.as_ref()
    }
}

/// Canonical output and the static operation streams captured by the same walk.
/// Content and viewport controls keep their separate existing raster roles.
#[derive(Clone)]
pub struct RecordedPaintCapture {
    pub canonical: RecordedPicture,
    pub content_program: crate::RecordedPaintProgram,
    pub viewport_overlay_program: Option<crate::RecordedPaintProgram>,
}

impl RecordedPaintCapture {
    /// Re-record the owned operands, retaining canonical tile/clear/scale flags.
    /// This does not admit a compositor layer partition or animation worker.
    pub fn recording_from_program(&self) -> Result<RecordedPicture, String> {
        rebuild_owned_recording(
            &self.canonical,
            |canvas| {
                self.content_program
                    .replay(canvas)
                    .map_err(|status| format!("incomplete content capture: {status:?}"))
            },
            self.viewport_overlay_program.as_ref().map(|program| {
                move |canvas: &Canvas| {
                    program
                        .replay(canvas)
                        .map_err(|status| format!("incomplete viewport capture: {status:?}"))
                }
            }),
        )
    }
}

/// Diagnostic layer sources from one canonical paint walk. The original
/// recording retains opaque viewport/content dependencies. No independent
/// transparent surfaces or presentation-side tracks are admitted here.
#[derive(Clone)]
pub struct LayeredPaintCapture {
    canonical: RecordedPicture,
    content: crate::LayeredPaintProgram,
    viewport_content: Option<crate::LayeredPaintProgram>,
    overlay: Option<crate::LayeredPaintProgram>,
}

/// An opt-in static source plan. The canonical recording remains independently
/// owned and no release presenter selects this renderer automatically.
#[derive(Clone)]
pub struct SourceLayerPaintCapture {
    canonical: RecordedPicture,
    content: crate::SourceLayerProgram,
    viewport_content: Option<crate::SourceLayerProgram>,
    overlay: Option<crate::SourceLayerProgram>,
    unavailable_recordings: Vec<SourceRecordingUnavailable>,
}

#[derive(Clone, Debug)]
pub struct SourceRecordingUnavailable {
    pub role: crate::PaintLayerSourceRole,
    pub capture_status: crate::PaintCaptureStatus,
}

impl LayeredPaintCapture {
    pub fn source_layer_diagnostic(
        &self,
    ) -> Result<SourceLayerPaintCapture, crate::SourceLayerError> {
        // A raw/incomplete child stays an opaque canonical Picture dependency.
        // Its owner ID does not establish that it can be independently replayed.
        let mut unavailable_recordings = Vec::new();
        if let Some(program) = self
            .viewport_content
            .as_ref()
            .filter(|p| p.capture_status() != &crate::PaintCaptureStatus::Complete)
        {
            unavailable_recordings.push(SourceRecordingUnavailable {
                role: crate::PaintLayerSourceRole::ViewportScrollingContent,
                capture_status: program.capture_status().clone(),
            });
        }
        let viewport_content = self
            .viewport_content
            .as_ref()
            .filter(|p| p.capture_status() == &crate::PaintCaptureStatus::Complete)
            .map(|p| p.source_layer_program())
            .transpose()?;
        let content =
            crate::SourceLayerProgram::new(self.content.clone(), viewport_content.clone())?;
        let overlay = self
            .overlay
            .as_ref()
            .map(|p| p.source_layer_program())
            .transpose()?;
        Ok(SourceLayerPaintCapture {
            canonical: self.canonical.clone(),
            content,
            viewport_content,
            overlay,
            unavailable_recordings,
        })
    }
}
impl SourceLayerPaintCapture {
    pub fn content(&self) -> &crate::SourceLayerProgram {
        &self.content
    }
    pub fn viewport_scrolling_content(&self) -> Option<&crate::SourceLayerProgram> {
        self.viewport_content.as_ref()
    }
    pub fn viewport_overlay(&self) -> Option<&crate::SourceLayerProgram> {
        self.overlay.as_ref()
    }
    pub fn recording_programs(&self) -> impl Iterator<Item = &crate::SourceLayerProgram> {
        std::iter::once(&self.content)
            .chain(self.viewport_content.iter())
            .chain(self.overlay.iter())
    }
    pub fn canonical(&self) -> &RecordedPicture {
        &self.canonical
    }
    pub fn unavailable_recordings(&self) -> &[SourceRecordingUnavailable] {
        &self.unavailable_recordings
    }
    pub fn qualification(&self) -> crate::SourceLayerQualification {
        crate::SourceLayerQualification::UnqualifiedStaticDiagnostic
    }
    pub fn damage(&self) -> Rect {
        Rect::from_xywh(
            0.0,
            0.0,
            self.canonical.viewport.logical_width() as f32,
            self.canonical.viewport.logical_height() as f32,
        )
    }
    /// Standalone CPU source raster. Untiled composition is explicit here;
    /// full canonical tiling, Chromium and hardware remain qualification gates.
    pub fn rasterize_diagnostic(&self) -> Result<Surface, crate::SourceLayerError> {
        let viewport = self.canonical.viewport;
        let width = i32::try_from(viewport.physical_width())
            .map_err(|_| crate::SourceLayerError::InvalidBounds)?;
        let height = i32::try_from(viewport.physical_height())
            .map_err(|_| crate::SourceLayerError::InvalidBounds)?;
        let mut surface = create_raster_surface(
            width,
            height,
            self.canonical.raster_configuration,
            self.canonical.lcd_surface,
        )
        .ok_or(crate::SourceLayerError::AllocationFailure)?;
        surface.canvas().clear(SkColor::WHITE);
        let scale = viewport.device_scale_factor() as f32;
        surface.canvas().scale((scale, scale));
        self.content.replay_diagnostic(surface.canvas())?;
        if let Some(overlay) = &self.overlay {
            overlay.replay_diagnostic(surface.canvas())?;
        }
        Ok(surface)
    }
}

impl RecordedPaintCapture {
    pub fn partition_layers(
        self,
        content_role: crate::PaintLayerBinding,
        overlay_role: Option<crate::PaintLayerBinding>,
        resolve: impl FnMut(div_dom::NodeId) -> Option<crate::PaintLayerBinding>,
    ) -> Result<LayeredPaintCapture, crate::LayeredPaintError> {
        // Preserve the existing low-level signature: nested draws inherit its
        // document fallback. Engine publication supplies the distinct existing
        // viewport recording identity through the explicit method below.
        self.partition_layers_with_viewport_content(content_role, None, overlay_role, resolve)
    }

    /// Bind the actual nested viewport recording without flattening it into the
    /// parent stream. The explicit recording identity is separate from authored
    /// element identities, which may legitimately occur in multiple recordings.
    pub fn partition_layers_with_viewport_content(
        self,
        content_role: crate::PaintLayerBinding,
        viewport_content_role: Option<crate::PaintLayerBinding>,
        overlay_role: Option<crate::PaintLayerBinding>,
        mut resolve: impl FnMut(div_dom::NodeId) -> Option<crate::PaintLayerBinding>,
    ) -> Result<LayeredPaintCapture, crate::LayeredPaintError> {
        if content_role.role != crate::PaintLayerSourceRole::DocumentContent
            || viewport_content_role.is_some_and(|role| {
                role.role != crate::PaintLayerSourceRole::ViewportScrollingContent
            })
            || overlay_role
                .is_some_and(|role| role.role != crate::PaintLayerSourceRole::ViewportOverlay)
        {
            return Err(crate::LayeredPaintError::InvalidBinding);
        }
        let content = self
            .content_program
            .partition_layers(content_role, &mut resolve)?;
        let viewport_content = self
            .canonical
            .viewport_content_layer()
            .and_then(|layer| layer.paint_program())
            .map(|program| {
                program
                    .partition_layers(viewport_content_role.unwrap_or(content_role), &mut resolve)
            })
            .transpose()?;
        let overlay = self
            .viewport_overlay_program
            .as_ref()
            .map(|program| {
                program.partition_layers(
                    overlay_role.ok_or(crate::LayeredPaintError::InvalidBinding)?,
                    &mut resolve,
                )
            })
            .transpose()?;
        // Content and viewport controls are separate operation streams within
        // one scene. A shared authored binding is valid in both; a reused key
        // for another owner or recording role would make the scene ambiguous.
        let mut bindings = std::collections::HashMap::new();
        for source in content
            .sources()
            .iter()
            .chain(
                viewport_content
                    .iter()
                    .flat_map(|program| program.sources()),
            )
            .chain(overlay.iter().flat_map(|program| program.sources()))
        {
            let binding = source.binding();
            if bindings
                .insert(binding.id, binding)
                .is_some_and(|previous| previous != binding)
            {
                return Err(crate::LayeredPaintError::ConflictingIdentity(binding.id));
            }
        }
        Ok(LayeredPaintCapture {
            canonical: self.canonical,
            content,
            viewport_content,
            overlay,
        })
    }
}

impl LayeredPaintCapture {
    pub fn canonical(&self) -> &RecordedPicture {
        &self.canonical
    }
    pub fn content(&self) -> &crate::LayeredPaintProgram {
        &self.content
    }
    /// Program captured on the actual viewport content recorder canvas. The
    /// parent continues to contain its original opaque Picture draw.
    pub fn viewport_scrolling_content(&self) -> Option<&crate::LayeredPaintProgram> {
        self.viewport_content.as_ref()
    }
    /// All actual recording streams, including the nested viewport source.
    /// This hierarchy is diagnostic; iterating it does not flatten replay.
    pub fn recording_programs(&self) -> impl Iterator<Item = &crate::LayeredPaintProgram> {
        std::iter::once(&self.content)
            .chain(self.viewport_content.iter())
            .chain(self.overlay.iter())
    }
    /// Conservative counts across actual recordings. A parent Picture draw
    /// and its recorded children both remain visible as separate dependencies.
    pub fn recording_coverage(&self) -> crate::PaintLayerCoverage {
        self.recording_programs().fold(
            crate::PaintLayerCoverage::default(),
            |mut total, program| {
                let coverage = program.coverage();
                total.opaque_picture_draws += coverage.opaque_picture_draws;
                total.unclassified_image_draws += coverage.unclassified_image_draws;
                total.unclassified_image_shader_draws += coverage.unclassified_image_shader_draws;
                total.unclassified_other_shader_draws += coverage.unclassified_other_shader_draws;
                total.fixed_canvas_queries += coverage.fixed_canvas_queries;
                total
            },
        )
    }
    pub fn viewport_overlay(&self) -> Option<&crate::LayeredPaintProgram> {
        self.overlay.as_ref()
    }
    pub fn has_opaque_viewport_content_source(&self) -> bool {
        self.canonical.viewport_content_layer.is_some()
    }
    pub fn qualification(&self) -> crate::LayeredPaintQualification {
        crate::LayeredPaintQualification::UnqualifiedStaticReplay
    }
    /// Rebuilds the same existing content/overlay recording roles. Intrinsic
    /// draw references resolve through immutable per-layer sources, while the
    /// single ordered state spine preserves clips/effects/scroll exactly once.
    /// The caller must retain the existing raster policy; this does not produce
    /// independently composited per-element pictures or admit dynamic tracks.
    pub fn recording_from_layers(&self) -> Result<RecordedPicture, String> {
        rebuild_owned_recording(
            &self.canonical,
            |canvas| {
                self.content
                    .replay(canvas)
                    .map_err(|error| error.to_string())
            },
            self.overlay.as_ref().map(|program| {
                move |canvas: &Canvas| program.replay(canvas).map_err(|error| error.to_string())
            }),
        )
    }
}

fn rebuild_owned_recording(
    canonical: &RecordedPicture,
    replay_content: impl FnOnce(&Canvas) -> Result<(), String>,
    replay_overlay: Option<impl FnOnce(&Canvas) -> Result<(), String>>,
) -> Result<RecordedPicture, String> {
    let bounds = Rect::from_xywh(
        0.0,
        0.0,
        canonical.viewport.logical_width() as f32,
        canonical.viewport.logical_height() as f32,
    );
    let mut recorder = PictureRecorder::new();
    // A bounding-box hierarchy lets a tile's playback skip what it doesn't
    // show (see `replay_tiles`).
    let canvas = recorder.begin_recording(bounds, true);
    replay_content(canvas)?;
    let content = recorder
        .finish_recording_as_picture(None)
        .ok_or_else(|| "failed to replay content program".to_owned())?;
    let overlay = if let Some(replay) = replay_overlay {
        let canvas = recorder.begin_recording(bounds, false);
        replay(canvas)?;
        Some(
            recorder
                .finish_recording_as_picture(None)
                .ok_or_else(|| "failed to replay viewport program".to_owned())?,
        )
    } else {
        None
    };
    let picture = if let Some(overlay) = &overlay {
        let canvas = recorder.begin_recording(bounds, false);
        canvas.draw_picture(&content, None, None);
        canvas.draw_picture(overlay, None, None);
        recorder
            .finish_recording_as_picture(None)
            .ok_or_else(|| "failed to compose replayed programs".to_owned())?
    } else {
        content.clone()
    };
    let mut result = canonical.clone();
    result.content_picture = content;
    result.viewport_overlay = overlay;
    result.picture = picture;
    Ok(result)
}

/// Observe the same phase walk while preserving the canonical output path.
pub fn record_fragment_with_program(
    doc: &Document,
    fragment: &Fragment,
    viewport: ViewportMetrics,
) -> Result<RecordedPaintCapture, String> {
    let (canonical, content, overlay) =
        record_fragment_impl(doc, fragment, viewport, true, &mut Default::default())?;
    Ok(RecordedPaintCapture {
        canonical,
        content_program: content.expect("requested content capture"),
        viewport_overlay_program: overlay,
    })
}

/// Lay out and record a document without rasterizing it.
pub fn record_document(
    doc: &Document,
    viewport: ViewportMetrics,
) -> Result<(Fragment, RecordedPicture), String> {
    let width = logical_dimension(viewport.logical_width())?;
    let height = logical_dimension(viewport.logical_height())?;
    let space = root_constraint_space(doc, width, height);
    let fragment = block_layout(doc, doc.root(), &space);
    let picture = record_fragment(doc, &fragment, viewport)?;
    Ok((fragment, picture))
}

/// Record an already-computed fragment tree into an immutable Skia picture.
pub fn record_fragment(
    doc: &Document,
    fragment: &Fragment,
    viewport: ViewportMetrics,
) -> Result<RecordedPicture, String> {
    record_fragment_impl(doc, fragment, viewport, false, &mut Default::default())
        .map(|(picture, _, _)| picture)
}

/// Records like [`record_fragment`], reusing the previous frame's fragment
/// recordings as `reuse`'s [`RecordingReuseMode`](crate::RecordingReuseMode)
/// says (RFC 0006 A4): `DryRun` decides which could have been reused and
/// checks each against its fresh recording, `On` replays them, and `Verify`
/// records both ways and reports every difference. `layout_generation` must
/// change whenever the fragment tree does. Not stable API.
#[doc(hidden)]
pub fn record_fragment_with_reuse(
    doc: &Document,
    fragment: &Fragment,
    viewport: ViewportMetrics,
    reuse: &mut crate::RecordingReuse,
    layout_generation: u64,
    changes: crate::RecordingChanges,
) -> Result<RecordedPicture, String> {
    if reuse.mode() == crate::RecordingReuseMode::Off {
        let mut ink = std::mem::take(&mut reuse.ink);
        reuse.forget();
        ink.follow(doc, viewport, &changes);
        let recorded = record_fragment_impl(doc, fragment, viewport, false, &mut ink);
        reuse.ink = ink;
        return recorded.map(|(picture, _, _)| picture);
    }
    // These recordings leave nothing out.
    reuse.ink = Default::default();
    let frame = crate::recording_reuse::FrameKey {
        viewport,
        raster: doc.raster_configuration(),
        layout_generation,
    };
    let record = || {
        record_fragment_impl(doc, fragment, viewport, true, &mut Default::default())
            .map(|(picture, _, _)| picture)
    };
    if reuse.mode() == crate::RecordingReuseMode::Verify {
        return crate::recording_reuse::verify(reuse, doc, frame, changes, record);
    }
    crate::recording_reuse::with_session(reuse, doc, frame, changes, record)
}

fn record_fragment_impl(
    doc: &Document,
    fragment: &Fragment,
    viewport: ViewportMetrics,
    capture_program: bool,
    ink: &mut crate::offscreen::InkMemory,
) -> Result<
    (
        RecordedPicture,
        Option<crate::RecordedPaintProgram>,
        Option<crate::RecordedPaintProgram>,
    ),
    String,
> {
    crate::initialize_skia();
    crate::painter::reset_picture_paint_state();
    let _walk = crate::painter::FragmentTreeWalk::start();
    let _order = crate::paint_order::OrderScope::start(doc);
    crate::image_resource::begin_paint();
    div_text::blob_fingerprint::clear_text_blob_fingerprints();
    crate::damage::clear_registered_pictures();
    let width = logical_dimension(viewport.logical_width())?;
    let height = logical_dimension(viewport.logical_height())?;
    let raster_configuration = doc.raster_configuration();
    let lcd_surface = raster_configuration.author_text.edging == TextEdging::SubpixelAntiAlias
        || doc.uses_native_control_text()
        || (raster_configuration.author_text.edging == TextEdging::Alias
            && doc.uses_lcd_author_text());
    let bounds = Rect::from_xywh(0.0, 0.0, width as f32, height as f32);
    let direct_replay = has_promoted_non_axis_transform(fragment, doc);
    let content_requires_tiling = content_requires_tiling(fragment, viewport.device_scale_factor());
    let physical_width = i32::try_from(viewport.physical_width())
        .map_err(|_| "physical viewport width exceeds Skia limit".to_string())?;
    let physical_height = i32::try_from(viewport.physical_height())
        .map_err(|_| "physical viewport height exceeds Skia limit".to_string())?;
    crate::painter::set_paint_raster_tiled(!should_replay_untiled(
        direct_replay,
        physical_width,
        physical_height,
        content_requires_tiling,
    ));
    let mut recorder = PictureRecorder::new();
    // A bounding-box hierarchy lets a tile's playback skip what it doesn't
    // show (see `replay_tiles`).
    let recording_canvas: &dyn crate::paint_record::PaintCanvas =
        recorder.begin_recording(bounds, true);
    let chunk_scope = crate::damage::ChunkScope::new(recording_canvas.raw_tracking_target(), false);
    let program_scope = capture_program.then(|| {
        crate::paint_program::PaintProgramScope::new(recording_canvas.raw_tracking_target())
    });
    // The document is one Chromium layer; cc decides once for all of its
    // opacity groups whether they keep LCD text.
    let lcd_text_contents = crate::painter::page_lcd_text_contents(fragment, doc);
    let lcd_text_layer = crate::paint_record::LcdTextLayerScope::new(
        recording_canvas.raw_tracking_target(),
        lcd_surface,
        lcd_text_contents.draws_text,
        lcd_text_contents.has_save_layer,
    );
    // The programs name every box of the page, the picture what it shows.
    let shown = if capture_program {
        None
    } else {
        crate::offscreen::without_offscreen(doc, fragment, width as f32, height as f32, ink)
    };
    let fragment = shown.as_ref().unwrap_or(fragment);
    if !crate::page_raster::records_page_area() {
        recording_canvas.clear(SkColor::WHITE);
    }
    if fragment.viewport_scrollport.is_none() {
        crate::painter::paint_canvas_background(
            recording_canvas,
            doc,
            fragment,
            width as f32,
            height as f32,
        );
    } else {
        crate::painter::set_paint_viewport_size(width as f32, height as f32);
    }
    crate::top_layer::paint_page_and_top_layer(
        recording_canvas,
        fragment,
        doc,
        width as f32,
        height as f32,
    );
    drop(lcd_text_layer);
    let viewport_content_layer = crate::painter::take_viewport_content_layer();
    let mut content_program = program_scope.as_ref().map(|scope| scope.snapshot());
    drop(program_scope);
    let content_chunks = chunk_scope.finish();
    let content_picture = recorder
        .finish_recording_as_picture(None)
        .ok_or_else(|| "Failed to record paint commands".to_string())?;
    let mut overlay_program = None;
    let mut overlay_chunks = None;
    let mut overlay_ink = Vec::new();
    let viewport_overlay = if fragment
        .viewport_scrollport
        .is_some_and(|scrollport| scrollport.horizontal_scrollbar || scrollport.vertical_scrollbar)
    {
        let canvas: &dyn crate::paint_record::PaintCanvas = recorder.begin_recording(bounds, false);
        let chunk_scope = crate::damage::ChunkScope::new(canvas.raw_tracking_target(), true);
        let program_scope = capture_program
            .then(|| crate::paint_program::PaintProgramScope::new(canvas.raw_tracking_target()));
        crate::painter::paint_viewport_scrollbars(
            canvas,
            fragment,
            doc,
            div_geometry::PhysicalOffset::zero(),
        );
        overlay_program = program_scope.as_ref().map(|scope| scope.snapshot());
        drop(program_scope);
        let (chunks, ink) = chunk_scope.finish_with_ink();
        overlay_chunks = Some(chunks);
        overlay_ink = ink;
        Some(
            recorder
                .finish_recording_as_picture(None)
                .ok_or_else(|| "Failed to record viewport controls".to_string())?,
        )
    } else {
        None
    };
    let picture = if let Some(overlay) = &viewport_overlay {
        let canvas = recorder.begin_recording(bounds, false);
        canvas.draw_picture(&content_picture, None, None);
        canvas.draw_picture(overlay, None, None);
        recorder
            .finish_recording_as_picture(None)
            .ok_or_else(|| "Failed to compose immutable paint recordings".to_string())?
    } else {
        content_picture.clone()
    };
    let recording = RecordedPicture {
        chunks: Arc::new(crate::damage::concatenate(content_chunks, overlay_chunks)),
        picture,
        content_picture,
        viewport_overlay,
        overlay_ink,
        viewport_content_layer,
        viewport,
        raster_configuration,
        lcd_surface,
        direct_replay,
        content_requires_tiling,
        retained_font_bytes: doc.font_collection().retained_face_bytes(),
        _font_cache_lifetime: doc.font_collection().retain_cache_lifetime(),
    };
    for program in content_program.iter_mut().chain(overlay_program.iter_mut()) {
        program.retain_resources(&recording);
    }
    Ok((recording, content_program, overlay_program))
}

/// Rasterize an immutable recording using the exact headless tiling policy.
pub fn rasterize_picture(recording: &RecordedPicture) -> Result<Surface, String> {
    crate::initialize_skia();
    let width = i32::try_from(recording.viewport.physical_width())
        .map_err(|_| "physical viewport width exceeds Skia limit".to_string())?;
    let height = i32::try_from(recording.viewport.physical_height())
        .map_err(|_| "physical viewport height exceeds Skia limit".to_string())?;
    let scale = recording.viewport.device_scale_factor() as f32;
    let mut surface = create_raster_surface(
        width,
        height,
        recording.raster_configuration,
        recording.lcd_surface,
    )
    .ok_or_else(|| "Failed to create Skia surface".to_string())?;
    let canvas_color = SkColor::WHITE;
    surface.canvas().clear(canvas_color);
    // Chromium 147 keeps layers no larger than 512x512 physical pixels
    // untiled (`LayerTreeSettings::max_untiled_layer_size`). A viewport can
    // expose only part of a larger layer, so its size alone is insufficient.
    // Replaying truly small pictures through a synthetic 256px tile changes
    // analytic rrect coverage near the tile clip.
    if should_replay_untiled(
        recording.direct_replay,
        width,
        height,
        recording.content_requires_tiling,
    ) {
        surface.canvas().scale((scale, scale));
        surface
            .canvas()
            .draw_picture(&recording.picture, None, None);
        return Ok(surface);
    }
    Patches::of(recording)?.raster_content(recording, &mut surface)?;
    compose_viewport_overlay(recording, &mut surface);
    Ok(surface)
}

/// The physical size and scale a recording rasters at.
pub(crate) fn raster_size(recording: &RecordedPicture) -> Result<(i32, i32, f32), String> {
    let width = i32::try_from(recording.viewport.physical_width())
        .map_err(|_| "physical viewport width exceeds Skia limit".to_string())?;
    let height = i32::try_from(recording.viewport.physical_height())
        .map_err(|_| "physical viewport height exceeds Skia limit".to_string())?;
    Ok((
        width,
        height,
        recording.viewport.device_scale_factor() as f32,
    ))
}

/// Whether a recording rasters as one untiled picture.
pub(crate) fn replays_untiled(recording: &RecordedPicture) -> Result<bool, String> {
    let (width, height, _) = raster_size(recording)?;
    Ok(should_replay_untiled(
        recording.direct_replay,
        width,
        height,
        recording.content_requires_tiling,
    ))
}

/// A cleared surface for a recording's viewport.
pub(crate) fn viewport_surface(recording: &RecordedPicture) -> Result<Surface, String> {
    let (width, height, _) = raster_size(recording)?;
    let mut surface = create_raster_surface(
        width,
        height,
        recording.raster_configuration,
        recording.lcd_surface,
    )
    .ok_or_else(|| "Failed to create Skia surface".to_string())?;
    surface.canvas().clear(SkColor::WHITE);
    Ok(surface)
}

/// Which tile across, or down, shows a physical pixel: the first shows pixels
/// 0 to 254, each later one 254 more.
pub(crate) fn raster_tile_index(pixel: i32) -> i32 {
    if pixel < RASTER_TILE_STEP_PX + 1 {
        0
    } else {
        (pixel - 1) / RASTER_TILE_STEP_PX
    }
}

/// Whether more than one raster tile shows part of `rect`, which is in
/// logical pixels.
fn cut_by_tiles(rect: &Rect, scale: f32) -> bool {
    let first = |edge: f32| raster_tile_index((edge * scale).floor() as i32);
    let last = |edge: f32| raster_tile_index((edge * scale).ceil() as i32 - 1);
    first(rect.left) != last(rect.right) || first(rect.top) != last(rect.bottom)
}

/// A partial replay can include the bleed around the visible tile.
/// Only the visible intersection belongs to the final frame.
pub(crate) enum TileClip {
    Whole,
    Part(IRect),
    /// Keep the tile origin and transfer just the changed pixels.
    Anchored {
        clip: IRect,
        damage: IRect,
    },
}

/// The original surface, including its one-pixel margins. The first
/// tile on each axis starts at zero and has no leading margin.
pub(crate) fn raster_tile_bounds(visible: IRect) -> IRect {
    let origin = |edge: i32| (edge - 1).max(0);
    IRect::from_xywh(
        origin(visible.left),
        origin(visible.top),
        RASTER_TILE_SIZE_PX,
        RASTER_TILE_SIZE_PX,
    )
}

/// Replays the document content tile by tile into `surface`. Every
/// physical pixel belongs to exactly one tile's visible rect; a tile is
/// rastered only when `select` accepts that rect. Each selected rect
/// replaces the pixels there, even on an uncleared surface (RFC 0006
/// A2). Returns the visible rects that were drawn.
pub(crate) fn replay_tiles(
    recording: &RecordedPicture,
    surface: &mut Surface,
    select: &dyn Fn(IRect) -> Option<TileClip>,
) -> Result<Vec<IRect>, String> {
    let (width, height, scale) = raster_size(recording)?;
    let canvas_color = SkColor::WHITE;
    let mut drawn = Vec::new();
    let mut tile = create_raster_surface(
        RASTER_TILE_SIZE_PX,
        RASTER_TILE_SIZE_PX,
        recording.raster_configuration,
        recording.lcd_surface,
    )
    .ok_or_else(|| "Failed to create raster tile".to_string())?;
    for tile_y in (0..height).step_by(RASTER_TILE_STEP_PX as usize) {
        for tile_x in (0..width).step_by(RASTER_TILE_STEP_PX as usize) {
            let crop_left = if tile_x == 0 { 0 } else { 1 };
            let crop_top = if tile_y == 0 { 0 } else { 1 };
            let destination_x = tile_x + crop_left;
            let destination_y = tile_y + crop_top;
            let visible_right = (tile_x + RASTER_TILE_SIZE_PX - 1).min(width);
            let visible_bottom = (tile_y + RASTER_TILE_SIZE_PX - 1).min(height);
            let visible_width = visible_right - destination_x;
            let visible_height = visible_bottom - destination_y;
            if visible_width <= 0 || visible_height <= 0 {
                continue;
            }
            let visible =
                IRect::from_xywh(destination_x, destination_y, visible_width, visible_height);
            let (bounds, region) = match select(visible) {
                None => continue,
                Some(TileClip::Whole) => (visible, None),
                Some(TileClip::Anchored { clip, damage }) => (damage, Some(clip)),
                Some(TileClip::Part(clip)) => {
                    let bounds =
                        IRect::intersect(&clip, &visible).expect("selected inside the tile");
                    (bounds, Some(clip))
                }
            };
            // The tile is rastered as it always is: the same tile origin,
            // matrix and picture. Only its clip shrinks to the parts, which
            // are whole device pixels, so every pixel inside them gets the
            // bytes the whole tile would give it. The recording's
            // bounding-box hierarchy skips draws outside the clip.
            let canvas = tile.canvas();
            canvas.save();
            if let Some(clip) = region {
                let mut tile_region = skia_safe::Region::from_rect(clip);
                tile_region.translate((-tile_x, -tile_y));
                canvas.clip_region(&tile_region, ClipOp::Intersect);
            }
            canvas.clear(canvas_color);
            canvas.translate((-tile_x as f32, -tile_y as f32));
            canvas.scale((scale, scale));
            canvas.draw_picture(&recording.content_picture, None, None);
            canvas.restore();

            // A fully opaque part replaces its destination byte for byte.
            // This also lets Skia convert native order to RGBA in the copy.
            let local = IRect::from_xywh(
                bounds.left - tile_x,
                bounds.top - tile_y,
                bounds.width(),
                bounds.height(),
            );
            if let Some(pixels) = tile.peek_pixels() {
                if let Some(subset) = pixels.extract_subset(local) {
                    if subset.compute_is_opaque() {
                        surface.write_pixels_from_pixmap(&subset, (bounds.left, bounds.top));
                        drawn.push(bounds);
                        continue;
                    }
                }
            }
            let image = tile.image_snapshot();
            let source = Rect::from_xywh(
                crop_left as f32,
                crop_top as f32,
                visible_width as f32,
                visible_height as f32,
            );
            let destination = Rect::from_xywh(
                destination_x as f32,
                destination_y as f32,
                visible_width as f32,
                visible_height as f32,
            );
            let target = surface.canvas();
            target.save();
            if region.is_some() {
                target.clip_region(&skia_safe::Region::from_rect(bounds), ClipOp::Intersect);
            } else {
                target.clip_irect(visible, ClipOp::Intersect);
            }
            // A translucent tile is composited over white, regardless
            // of what the previous frame showed in these pixels.
            target.clear(canvas_color);
            target.draw_image_rect_with_sampling_options(
                image,
                Some((&source, SrcRectConstraint::Strict)),
                destination,
                // Source and destination are identical integral pixel spans.
                // Nearest is a bit-preserving copy; linear filtering here
                // changes edge coverage at every compositor tile boundary.
                SamplingOptions::from(FilterMode::Nearest),
                &Paint::default(),
            );
            target.restore();
            drawn.push(bounds);
        }
    }
    Ok(drawn)
}

/// Draws the viewport controls over the document tiles and closes a
/// rounded-up physical viewport. Returns whether the last scanline was
/// rewritten.
pub(crate) fn compose_viewport_overlay(recording: &RecordedPicture, surface: &mut Surface) -> bool {
    let Ok((width, height, scale)) = raster_size(recording) else {
        return false;
    };
    if let Some(overlay) = &recording.viewport_overlay {
        surface.canvas().save();
        surface.canvas().scale((scale, scale));
        surface.canvas().draw_picture(overlay, None, None);
        surface.canvas().restore();
    }
    let exact_physical_height = recording.viewport.logical_height() as f32 * scale;
    if height as f32 > exact_physical_height + f32::EPSILON {
        // CDP/Chromium closes a rounded-up physical viewport by repeating the
        // first canvas scanline into the fractional terminal scanline. This
        // is observable when the first row contains edge-to-edge ink. Apply
        // the same deterministic closure after tiled replay.
        // On a borrowed raster a snapshot copies the requested pixels.
        // Read just the row we draw, never the rest of the window.
        let image = surface
            .image_snapshot_with_bounds(IRect::from_wh(width, 1))
            .unwrap_or_else(|| surface.image_snapshot());
        surface.canvas().draw_image_rect_with_sampling_options(
            image,
            Some((
                &Rect::from_xywh(0.0, 0.0, width as f32, 1.0),
                SrcRectConstraint::Strict,
            )),
            Rect::from_xywh(0.0, height as f32 - 1.0, width as f32, 1.0),
            SamplingOptions::from(FilterMode::Nearest),
            &Paint::default(),
        );
        return true;
    }
    false
}

/// Render a Document tree to a PNG file.
///
/// 1. Performs block layout starting from the viewport root.
/// 2. Creates a Skia raster surface at the given dimensions.
/// 3. Paints the fragment tree to the surface.
/// 4. Encodes the surface to PNG and writes to the given path.
pub fn render_to_png(doc: &Document, viewport: ViewportMetrics, path: &str) -> Result<(), String> {
    let mut surface = render_to_surface(doc, viewport)?;

    // Encode to PNG
    let image = surface.image_snapshot();
    let data = image
        .encode(None, EncodedImageFormat::PNG, None)
        .ok_or_else(|| "Failed to encode PNG".to_string())?;

    std::fs::write(path, data.as_bytes()).map_err(|e| format!("Failed to write PNG: {}", e))?;

    Ok(())
}

/// Render a Document tree to a Skia surface (for testing / compositing).
///
/// Returns the surface with the rendered content. The surface uses
/// raster (CPU) backend — same pixels as Blink's software renderer.
pub fn render_to_surface(doc: &Document, viewport: ViewportMetrics) -> Result<Surface, String> {
    let (_, recording) = record_document(doc, viewport)?;
    rasterize_picture(&recording)
}

fn logical_dimension(value: f64) -> Result<f64, String> {
    if !value.is_finite() || value <= 0.0 || value > 33_554_431.0 {
        return Err("logical viewport dimensions exceed the layout limit".to_string());
    }
    Ok(value)
}

pub fn raster_surface_properties(
    configuration: RasterConfiguration,
    lcd_surface: bool,
) -> Option<SurfaceProps> {
    if !lcd_surface && !configuration.has_grayscale_gamma() {
        return None;
    }
    Some(SurfaceProps::new_with_text_properties(
        SurfacePropsFlags::default(),
        match configuration.pixel_geometry {
            _ if !lcd_surface => PixelGeometry::Unknown,
            RasterPixelGeometry::Unknown => PixelGeometry::Unknown,
            RasterPixelGeometry::RgbHorizontal => PixelGeometry::RGBH,
            RasterPixelGeometry::BgrHorizontal => PixelGeometry::BGRH,
            RasterPixelGeometry::RgbVertical => PixelGeometry::RGBV,
            RasterPixelGeometry::BgrVertical => PixelGeometry::BGRV,
        },
        configuration.contrast(),
        configuration.gamma(),
    ))
}

pub(crate) fn create_raster_surface(
    width: i32,
    height: i32,
    configuration: RasterConfiguration,
    lcd_surface: bool,
) -> Option<Surface> {
    // Chromium composites CSS colors and color-managed replaced images into an
    // sRGB destination. An untagged Skia surface skips conversion for images
    // carrying an embedded ICC profile, leaving their encoded source samples
    // in the output bitmap.
    let image_info = ImageInfo::new_n32_premul((width, height), Some(ColorSpace::new_srgb()));
    if let Some(props) = raster_surface_properties(configuration, lcd_surface) {
        // Chromium's Linux Skia build pins these in //skia/BUILD.gn. Passing
        // them explicitly avoids inheriting the independently-built skia-safe
        // defaults (0.5 contrast and sRGB gamma).
        surfaces::raster(&image_info, None, Some(&props))
    } else {
        surfaces::raster(&image_info, None, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_dom::ElementTag;
    use div_geometry::Length;
    use div_style::*;

    #[test]
    #[cfg_attr(
        not(target_os = "linux"),
        ignore = "linux-oracle: FreeType grayscale glyph mask coverage"
    )]
    fn large_grayscale_glyph_mask_keeps_raw_coverage_as_chromium_skia() {
        // Chromium's //skia leaves SK_GAMMA_APPLY_TO_A8 undefined on Linux,
        // so FreeType drops the text gamma and contrast preblend from a
        // grayscale mask. Text above 48 device pixels falls back from LCD to
        // such a mask. multicol-rule-none-000 at 1.25x: 50px Ahem's bottom
        // edge lies at 87.5 device pixels, over a black background edge that
        // covers the same half pixel. Chrome's capture is 63; with the
        // preblend the mask is thinner and the pixel is 64.
        let mut surface =
            create_raster_surface(64, 100, RasterConfiguration::chromium_linux_lcd(), true)
                .expect("surface");
        let canvas = surface.canvas();
        canvas.clear(SkColor::WHITE);
        canvas.save();
        canvas.scale((1.25, 1.25));
        let mut background = Paint::new(skia_safe::Color4f::new(0.0, 0.0, 0.0, 1.0), None);
        background.set_anti_alias(true);
        canvas.draw_rect(Rect::from_ltrb(0.0, 20.0, 50.0, 70.0), &background);
        canvas.restore();
        let typeface = skia_safe::FontMgr::new()
            .new_from_data(include_bytes!("../../div-text/fonts/Ahem.ttf"), None)
            .expect("Ahem");
        let mut font = skia_safe::Font::from_typeface(&typeface, 62.5);
        font.set_edging(skia_safe::font::Edging::SubpixelAntiAlias);
        font.set_hinting(skia_safe::FontHinting::None);
        font.set_subpixel(true);
        let blob = skia_safe::TextBlob::from_str("X", &font).expect("blob");
        let text = Paint::new(skia_safe::Color4f::new(0.0, 0.0, 0.0, 1.0), None);
        canvas.draw_text_blob(&blob, (0.0, 75.0), &text);
        let image = surface.image_snapshot();
        let pixels = image.peek_pixels().expect("pixels");
        assert_eq!(pixels.get_color((40, 86)), SkColor::BLACK, "glyph interior");
        assert_eq!(
            pixels.get_color((40, 87)),
            SkColor::from_rgb(63, 63, 63),
            "half-covered bottom edge"
        );
    }

    #[test]
    fn viewport_control_recording_survives_document_mutation_and_drop() {
        let mut document = Document::new();
        let root = document.root();
        document.update_resolved_style(root, |style| {
            style.overflow_x = Overflow::Scroll;
            style.overflow_y = Overflow::Scroll;
        });
        document.set_raster_context(document.raster_configuration(), 2.0);
        let viewport = ViewportMetrics::from_logical_size(320.0, 240.0, 2.0).unwrap();
        let (_, first) = record_document(&document, viewport).unwrap();
        assert!(first.viewport_overlay_picture().is_some());
        let png = |recording: &RecordedPicture| {
            rasterize_picture(recording)
                .unwrap()
                .image_snapshot()
                .encode(None, EncodedImageFormat::PNG, None)
                .unwrap()
                .as_bytes()
                .to_vec()
        };
        let before = png(&first);
        document.update_resolved_style(root, |style| {
            style.scrollbar_track_color = Some(Color::RED);
        });
        let (_, second) = record_document(&document, viewport).unwrap();
        assert_ne!(before, png(&second));
        drop(document);
        assert_eq!(before, png(&first));
    }

    #[test]
    fn layered_capture_checks_identity_across_content_and_overlay_programs() {
        use crate::{
            LayeredPaintError, PaintLayerBinding, PaintLayerNodeIdentity, PaintLayerSourceId,
            PaintLayerSourceRole,
        };

        let mut document = Document::new();
        let node = document.create_node(ElementTag::Div);
        document.update_resolved_style(node, |style| {
            style.display = Display::Block;
            style.background_color = Color::RED;
        });
        let fragment = Fragment::new_box(
            node,
            div_geometry::PhysicalSize::new(LayoutUnit::from_i32(20), LayoutUnit::from_i32(20)),
        );
        let viewport = ViewportMetrics::from_logical_size(40.0, 40.0, 1.0).unwrap();
        let mut capture = record_fragment_with_program(&document, &fragment, viewport).unwrap();
        // A public capture can retain one authored source in both recording
        // roles. Copying this actual operation stream exercises that boundary.
        capture.viewport_overlay_program = Some(capture.content_program.clone());
        let content_role = PaintLayerBinding {
            id: PaintLayerSourceId(1),
            owner: None,
            role: PaintLayerSourceRole::DocumentContent,
        };
        let overlay_role = PaintLayerBinding {
            id: PaintLayerSourceId(2),
            owner: None,
            role: PaintLayerSourceRole::ViewportOverlay,
        };
        let authored = PaintLayerBinding {
            id: PaintLayerSourceId(3),
            owner: Some(PaintLayerNodeIdentity {
                document: 1,
                index: 1,
                generation: 1,
            }),
            role: PaintLayerSourceRole::AuthoredBox,
        };
        let resolve = |owner| {
            assert_eq!(owner, node);
            Some(authored)
        };

        let shared = capture
            .clone()
            .partition_layers(content_role, Some(overlay_role), resolve)
            .unwrap();
        for program in [shared.content(), shared.viewport_overlay().unwrap()] {
            assert!(program
                .sources()
                .iter()
                .any(|source| source.binding() == authored));
        }
        assert!(matches!(
            capture.clone().partition_layers(
                content_role,
                Some(PaintLayerBinding {
                    id: content_role.id,
                    ..overlay_role
                }),
                resolve,
            ),
            Err(LayeredPaintError::ConflictingIdentity(PaintLayerSourceId(
                1
            )))
        ));

        let mut content_owner_calls = 0;
        capture
            .content_program
            .partition_layers(content_role, |owner| {
                assert_eq!(owner, node);
                content_owner_calls += 1;
                Some(authored)
            })
            .unwrap();
        assert!(content_owner_calls > 0);
        for conflicting_owner in [
            PaintLayerNodeIdentity {
                document: 2,
                ..authored.owner.unwrap()
            },
            PaintLayerNodeIdentity {
                generation: 2,
                ..authored.owner.unwrap()
            },
        ] {
            let mut calls = 0;
            assert!(matches!(
                capture
                    .clone()
                    .partition_layers(content_role, Some(overlay_role), |owner| {
                        assert_eq!(owner, node);
                        calls += 1;
                        Some(if calls <= content_owner_calls {
                            authored
                        } else {
                            PaintLayerBinding {
                                owner: Some(conflicting_owner),
                                ..authored
                            }
                        })
                    },),
                Err(LayeredPaintError::ConflictingIdentity(PaintLayerSourceId(
                    3
                )))
            ));
            assert_eq!(calls, content_owner_calls * 2);
        }
    }

    #[test]
    fn actual_nested_viewport_program_replays_and_validates_cross_stream_bindings() {
        use crate::{
            LayeredPaintError, PaintLayerBinding, PaintLayerNodeIdentity, PaintLayerSourceId,
            PaintLayerSourceRole,
        };
        let mut doc = Document::new();
        let root = doc.root();
        doc.update_resolved_style(root, |style| {
            style.overflow_x = Overflow::Scroll;
            style.overflow_y = Overflow::Scroll;
        });
        let child = doc.create_node(ElementTag::Div);
        doc.append_child(root, child);
        doc.update_resolved_style(child, |style| {
            style.display = Display::Block;
            style.width = Length::px(80.0);
            style.height = Length::px(80.0);
            style.background_color = Color::RED;
        });
        let viewport = ViewportMetrics::from_logical_size(40.0, 40.0, 1.0).unwrap();
        let (fragment, _) = record_document(&doc, viewport).unwrap();
        let capture = record_fragment_with_program(&doc, &fragment, viewport).unwrap();
        let content = PaintLayerBinding {
            id: PaintLayerSourceId(1),
            owner: None,
            role: PaintLayerSourceRole::DocumentContent,
        };
        let nested = PaintLayerBinding {
            id: PaintLayerSourceId(2),
            owner: None,
            role: PaintLayerSourceRole::ViewportScrollingContent,
        };
        let overlay = PaintLayerBinding {
            id: PaintLayerSourceId(3),
            owner: None,
            role: PaintLayerSourceRole::ViewportOverlay,
        };
        let root_binding = PaintLayerBinding {
            id: PaintLayerSourceId(4),
            owner: Some(PaintLayerNodeIdentity {
                document: 1,
                index: 1,
                generation: 1,
            }),
            role: PaintLayerSourceRole::AuthoredBox,
        };
        let child_binding = PaintLayerBinding {
            id: PaintLayerSourceId(5),
            owner: Some(PaintLayerNodeIdentity {
                document: 1,
                index: 2,
                generation: 1,
            }),
            role: PaintLayerSourceRole::AuthoredBox,
        };
        let resolve = |node| {
            if node == root {
                Some(root_binding)
            } else if node == child {
                Some(child_binding)
            } else {
                None
            }
        };
        let layered = capture
            .clone()
            .partition_layers_with_viewport_content(content, Some(nested), Some(overlay), resolve)
            .unwrap();
        let original = capture
            .canonical
            .viewport_content_layer()
            .expect("actual viewport recorder");
        let recorded_program = original.paint_program().expect("actual child capture");
        let nested_program = layered
            .viewport_scrolling_content()
            .expect("published child capture");
        assert!(nested_program
            .sources()
            .iter()
            .any(|source| source.binding() == child_binding));
        for scale in [1.0_f32, 1.25, 1.5, 1.75, 2.0] {
            let size = ((80.0 * scale) as i32, (80.0 * scale) as i32);
            let pixels = |draw: &dyn Fn(&Canvas)| {
                let mut surface = surfaces::raster_n32_premul(size).unwrap();
                surface.canvas().clear(skia_safe::Color::TRANSPARENT);
                surface.canvas().scale((scale, scale));
                draw(surface.canvas());
                surface
                    .image_snapshot()
                    .encode(None, EncodedImageFormat::PNG, None)
                    .unwrap()
                    .as_bytes()
                    .to_vec()
            };
            let canonical = pixels(&|canvas| {
                canvas.draw_picture(&original.picture, None, None);
            });
            assert_eq!(
                pixels(&|canvas| recorded_program.replay(canvas).unwrap()),
                canonical
            );
            assert_eq!(
                pixels(&|canvas| nested_program.replay(canvas).unwrap()),
                canonical
            );
        }
        assert!(matches!(
            capture.clone().partition_layers_with_viewport_content(
                content,
                Some(PaintLayerBinding {
                    id: content.id,
                    ..nested
                }),
                Some(overlay),
                resolve
            ),
            Err(LayeredPaintError::ConflictingIdentity(PaintLayerSourceId(
                1
            )))
        ));
        assert!(matches!(
            capture.partition_layers_with_viewport_content(
                content,
                Some(PaintLayerBinding {
                    owner: child_binding.owner,
                    ..nested
                }),
                Some(overlay),
                resolve
            ),
            Err(LayeredPaintError::InvalidBinding)
        ));
    }

    #[test]
    fn chromium_sized_small_layers_replay_untiled() {
        assert!(should_replay_untiled(false, 512, 512, false));
        assert!(!should_replay_untiled(false, 513, 512, false));
        assert!(!should_replay_untiled(false, 512, 513, false));
        assert!(!should_replay_untiled(false, 320, 240, true));
        assert!(should_replay_untiled(true, 4096, 4096, true));
    }

    #[test]
    fn a_page_has_the_lcd_text_contents_of_its_boxes() {
        use div_dom::ElementTag;
        for (blurs, words) in [(false, false), (false, true), (true, false), (true, true)] {
            let mut doc = Document::new();
            let mut page = Fragment::new_box(doc.root(), Default::default());
            for index in 0..3 {
                let node = doc.create_node(ElementTag::Div);
                doc.append_child(doc.root(), node);
                if blurs && index == 2 {
                    doc.update_resolved_style(node, |style| style.filter_blur = 1.0);
                }
                let mut child = Fragment::new_box(node, Default::default());
                if words {
                    let mut text = Fragment::new_box(node, Default::default());
                    text.kind = div_layout::FragmentKind::Text;
                    text.text_content = Some("words".into());
                    child.children.push(text);
                }
                page.children.push(child);
            }
            let page_contents = crate::painter::page_lcd_text_contents(&page, &doc);
            assert_eq!(
                (page_contents.has_save_layer, page_contents.draws_text),
                (blurs, words)
            );
            let boxes = crate::painter::layer_lcd_text_contents(std::slice::from_ref(&page), &doc);
            assert_eq!(boxes.has_save_layer, page_contents.has_save_layer);
            assert_eq!(boxes.draws_text, page_contents.draws_text);
        }
    }

    #[test]
    fn overflowing_content_uses_its_layer_size_for_tiling() {
        let mut viewport = Fragment::new_box(
            div_dom::NodeId::NONE,
            div_geometry::PhysicalSize::new(LayoutUnit::from_i32(320), LayoutUnit::from_i32(240)),
        );
        let mut overflow = Fragment::new_box(
            div_dom::NodeId::NONE,
            div_geometry::PhysicalSize::new(
                LayoutUnit::from_f64(396.875),
                LayoutUnit::from_i32(57),
            ),
        );
        overflow.offset =
            div_geometry::PhysicalOffset::new(LayoutUnit::from_i32(20), LayoutUnit::zero());
        viewport.children.push(overflow);

        assert!(!content_requires_tiling(&viewport, 1.0));
        assert!(content_requires_tiling(&viewport, 1.25));
        assert!(content_requires_tiling(&viewport, 1.5));
    }

    #[test]
    fn root_constraint_uses_computed_writing_direction() {
        let mut doc = Document::new();
        let root = doc.root();
        doc.update_resolved_style(root, |style| style.writing_mode = WritingMode::VerticalRl);
        doc.update_resolved_style(root, |style| style.direction = Direction::Rtl);

        let space = root_constraint_space(&doc, 800.0, 600.0);
        assert!(!space.writing_direction.is_horizontal());
        assert!(space.writing_direction.is_flipped_blocks());
        assert!(space.writing_direction.is_rtl());
        assert_eq!(space.available_inline_size, LayoutUnit::from_i32(600));
        assert_eq!(space.available_block_size, LayoutUnit::from_i32(800));
    }

    #[test]
    fn render_simple_red_box() {
        let mut doc = Document::new();
        let vp = doc.root();

        let div = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(div, |style| style.display = Display::Block);
        doc.update_resolved_style(div, |style| style.width = Length::px(100.0));
        doc.update_resolved_style(div, |style| style.height = Length::px(100.0));
        doc.update_resolved_style(div, |style| style.background_color = Color::RED);
        doc.append_child(vp, div);

        // Should not panic
        let mut surface = render_to_surface(
            &doc,
            div_geometry::ViewportMetrics::from_logical_size(200 as f64, 200 as f64, 1.0).unwrap(),
        )
        .unwrap();
        let image = surface.image_snapshot();
        assert_eq!(image.width(), 200);
        assert_eq!(image.height(), 200);
    }

    #[test]
    fn render_nested_boxes() {
        let mut doc = Document::new();
        let vp = doc.root();

        // Outer: blue background, 10px padding
        let outer = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(outer, |style| style.display = Display::Block);
        doc.update_resolved_style(outer, |style| style.width = Length::px(200.0));
        doc.update_resolved_style(outer, |style| style.padding_top = Length::px(10.0));
        doc.update_resolved_style(outer, |style| style.padding_left = Length::px(10.0));
        doc.update_resolved_style(outer, |style| style.padding_right = Length::px(10.0));
        doc.update_resolved_style(outer, |style| style.padding_bottom = Length::px(10.0));
        doc.update_resolved_style(outer, |style| style.background_color = Color::BLUE);
        doc.append_child(vp, outer);

        // Inner: red box
        let inner = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(inner, |style| style.display = Display::Block);
        doc.update_resolved_style(inner, |style| style.height = Length::px(50.0));
        doc.update_resolved_style(inner, |style| style.background_color = Color::RED);
        doc.append_child(outer, inner);

        let mut surface = render_to_surface(
            &doc,
            div_geometry::ViewportMetrics::from_logical_size(400 as f64, 300 as f64, 1.0).unwrap(),
        )
        .unwrap();
        let image = surface.image_snapshot();
        assert_eq!(image.width(), 400);
    }

    #[test]
    fn render_with_borders() {
        let mut doc = Document::new();
        let vp = doc.root();

        let div = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(div, |style| style.display = Display::Block);
        doc.update_resolved_style(div, |style| style.width = Length::px(150.0));
        doc.update_resolved_style(div, |style| style.height = Length::px(100.0));
        doc.update_resolved_style(div, |style| {
            style.background_color = Color::from_rgba8(200, 200, 200, 255)
        });
        doc.update_resolved_style(div, |style| style.border_top_width = 3);
        doc.update_resolved_style(div, |style| style.border_right_width = 3);
        doc.update_resolved_style(div, |style| style.border_bottom_width = 3);
        doc.update_resolved_style(div, |style| style.border_left_width = 3);
        doc.update_resolved_style(div, |style| style.border_top_style = BorderStyle::Solid);
        doc.update_resolved_style(div, |style| style.border_right_style = BorderStyle::Solid);
        doc.update_resolved_style(div, |style| style.border_bottom_style = BorderStyle::Solid);
        doc.update_resolved_style(div, |style| style.border_left_style = BorderStyle::Solid);
        doc.update_resolved_style(div, |style| {
            style.border_top_color = StyleColor::Resolved(Color::BLACK)
        });
        doc.update_resolved_style(div, |style| {
            style.border_right_color = StyleColor::Resolved(Color::BLACK)
        });
        doc.update_resolved_style(div, |style| {
            style.border_bottom_color = StyleColor::Resolved(Color::BLACK)
        });
        doc.update_resolved_style(div, |style| {
            style.border_left_color = StyleColor::Resolved(Color::BLACK)
        });
        doc.append_child(vp, div);

        let mut surface = render_to_surface(
            &doc,
            div_geometry::ViewportMetrics::from_logical_size(400 as f64, 300 as f64, 1.0).unwrap(),
        )
        .unwrap();
        let image = surface.image_snapshot();
        assert_eq!(image.width(), 400);
    }

    #[test]
    fn render_to_png_file() {
        let mut doc = Document::new();
        let vp = doc.root();

        let div = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(div, |style| style.display = Display::Block);
        doc.update_resolved_style(div, |style| style.width = Length::px(100.0));
        doc.update_resolved_style(div, |style| style.height = Length::px(100.0));
        doc.update_resolved_style(div, |style| {
            style.background_color = Color::from_rgba8(50, 150, 50, 255)
        });
        doc.append_child(vp, div);

        let path_buf = std::env::temp_dir().join("divui_test_render.png");
        let path = path_buf.to_str().unwrap();
        render_to_png(
            &doc,
            div_geometry::ViewportMetrics::from_logical_size(200 as f64, 200 as f64, 1.0).unwrap(),
            path,
        )
        .unwrap();
        assert!(std::path::Path::new(path).exists());
        // Cleanup
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn real_font_surface_uses_horizontal_rgb_geometry() {
        let surface =
            create_raster_surface(16, 16, RasterConfiguration::chromium_linux_lcd(), true).unwrap();
        let props = surface.props();
        assert_eq!(props.pixel_geometry(), PixelGeometry::RGBH);
        assert_eq!(props.text_contrast(), 0.2);
        assert_eq!(props.text_gamma(), 1.2);
    }

    #[test]
    fn legacy_surface_keeps_unknown_pixel_geometry() {
        let surface = create_raster_surface(16, 16, RasterConfiguration::default(), false).unwrap();
        assert_eq!(surface.props().pixel_geometry(), PixelGeometry::Unknown);
    }
}
