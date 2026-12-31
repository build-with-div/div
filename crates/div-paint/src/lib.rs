//! Fragment-to-Skia paint pipeline. Parts are ported from or follow Blink's
//! paint system.
//!
//! Source: core/paint/box_fragment_painter.cc, box_painter_base.cc,
//!         core/paint/text_painter.cc, core/paint/text_decoration_painter.cc
//!
//! Each file that ports or follows Blink names its sources, and
//! `THIRD_PARTY.md` lists them with their notices.
//!
//! This renders layout fragments to a Skia canvas using the exact same
//! draw calls, paint flags, and coordinate handling as Blink.

mod applied_decorations;
mod backdrop_raster;
mod blur_mask_filters;
mod broken_image_sign;
mod byte_lru;
mod canvas_frame;
#[cfg(test)]
mod capture_pixels;
mod collapsed_table_painter;
mod content_layer;
mod damage;
pub mod data_url;
mod decoration_baseline;
pub mod decoration_painter;
mod effects;
pub mod emphasis_painter;
mod fixed_background;
mod focus_ring;
mod forced_scrollbar;
mod gpu_replay;
pub mod image_decoding;
mod image_memory;
pub mod image_probe;
pub mod image_resource;
mod layer_blending;
mod layer_text;
mod layered_program;
mod list_marker;
mod offscreen;
mod outline;
mod page_raster;
pub mod paint_order;
mod paint_program;
mod paint_record;
mod painter;
mod partial_raster;
mod recording_reuse;
mod render;
mod replaced_clip;
mod rounded_sides;
mod selection_painter;
mod source_layer_program;
mod surface_program;
mod svg;
mod table_part_clip;
mod text_backplate;
pub mod text_painter;
mod theme_zoom;
mod top_layer;
mod underline_place;
mod video_frame;
mod visible_part;

pub use canvas_frame::{canvas_frame, opaque_black_canvas_frame};
pub use content_layer::RecordedContentLayer;
pub use layered_program::*;
pub use page_raster::PageBitmap;
#[doc(hidden)]
pub use page_raster::{
    raster_page, record_page_area, write_pdf, PageContent, PdfLinkTarget, PdfPage,
};
pub use paint_program::{
    IntrinsicPictureStatus, PaintCaptureIncompleteReason, PaintCaptureStatus, PaintLayoutScopeRole,
    PaintOwnerPhase, PaintProgramChunk, PaintProgramOwner, PaintShaderDependency,
    RecordedPaintProgram,
};
pub use painter::paint_fragment;
pub use painter::{
    clips_overflow, compute_clip_rect, compute_overflow_clip_geometry, has_overflow_border_radius,
    overflow_border_radius_reference_box, scroll_bars, OverflowClipContour,
    OverflowClipContourPurpose, OverflowClipGeometry, ScrollBar,
};
#[doc(hidden)]
pub use partial_raster::{FrameRaster, RasterUpdate, RetainedRaster};
#[doc(hidden)]
pub use recording_reuse::{
    FullRecordReason, NotComparable, RecordingChanges, RecordingReuse, RecordingReuseMode,
    RecordingReuseReport, ReuseMismatch, ReuseRefusal,
};
pub use render::{
    raster_surface_properties, rasterize_picture, record_document, record_fragment,
    record_fragment_with_program, record_fragment_with_reuse, render_to_png, render_to_surface,
    LayeredPaintCapture, RecordedPaintCapture, RecordedPicture, SourceLayerPaintCapture,
    SourceRecordingUnavailable,
};
pub use source_layer_program::*;
pub use surface_program::*;
#[doc(hidden)]
pub use svg::{presentation_transform, svg_element_at, svg_element_rect, BoxClipRegion};
pub use svg::{set_svg_html, svg_html_is_open_at, svg_html_transform, svg_html_viewport, SvgHtml};
#[doc(hidden)]
pub use svg::{svg_declared_properties, svg_presentation_declarations};
pub use video_frame::{video_frame, video_frame_image};

pub use div_text::initialize_skia;
#[doc(hidden)]
pub use div_text::initialize_skia_at_load;

// The unit tests draw through internal painters with `skia_safe` directly,
// so this binary initializes Skia when it loads, before any test runs, and no
// result depends on test order.
#[cfg(test)]
initialize_skia_at_load!();
