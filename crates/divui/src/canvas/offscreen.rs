//! `OffscreenCanvas` and its 2D context: a canvas bitmap with no element.
//!
//! Div has no workers, so an `OffscreenCanvas` lives on the thread that made
//! it (it is `!Send`), and `transferControlToOffscreen` does not exist
//! (named gap). Text on it resolves against the system's fonts, not a
//! document's `@font-face` fonts.
//!
//! Original work.

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

use div_canvas::{CanvasImage, ImageData};
use div_text::FontCollection;

use super::export::FileType;

/// `convertToBlob`'s JPEG quality when `quality` is missing or invalid: the
/// canvas-export-v1 capture's file has quality 100 tables and no chroma
/// subsampling, which only a quality from 0.995 up gives.
const DEFAULT_JPEG_QUALITY: f64 = 1.0;
use super::{
    Blob, CanvasRenderingContext2dSettings, Context2d, ImageBitmap, PredefinedColorSpace, Target,
};
use crate::DomException;

/// The largest bitmap a 2D context holds, as for a `<canvas>` element: past
/// it the context is lost.
const MAX_CANVAS_AREA: u64 = 32768 * 8192;
const MAX_DIMENSION: u32 = 65535;

fn context_can_hold(width: u32, height: u32) -> bool {
    width == 0
        || height == 0
        || (u64::from(width) * u64::from(height) <= MAX_CANVAS_AREA
            && width <= MAX_DIMENSION
            && height <= MAX_DIMENSION)
}

/// An `OffscreenCanvas`'s bitmap and context.
pub(super) struct OffscreenState {
    width: u32,
    height: u32,
    /// The settings of the first `getContext("2d")`, or `None` before it.
    settings: Option<CanvasRenderingContext2dSettings>,
    /// The context; `None` before `getContext` or while lost.
    pub(super) context: Option<div_canvas::CanvasRenderingContext2D>,
    fonts: Option<std::sync::Arc<FontCollection>>,
}

impl OffscreenState {
    /// A context for the current size, or `None` if it is too large.
    fn new_context(&mut self, alpha: bool) -> Option<div_canvas::CanvasRenderingContext2D> {
        if !context_can_hold(self.width, self.height) {
            return None;
        }
        let fonts = self
            .fonts
            .get_or_insert_with(FontCollection::system)
            .clone();
        div_canvas::CanvasRenderingContext2D::with_fonts_and_alpha(
            self.width as i32,
            self.height as i32,
            fonts,
            alpha,
        )
    }

    /// HTML's "set bitmap dimensions" for a new `width` or `height`: the
    /// bitmap is cleared and the context reset to its default state.
    fn set_size(&mut self, width: u32, height: u32) {
        self.width = width;
        self.height = height;
        let Some(settings) = self.settings else {
            return;
        };
        let reset = context_can_hold(width, height)
            && self
                .context
                .as_mut()
                .is_some_and(|context| context.set_bitmap_dimensions(width as i32, height as i32));
        if !reset {
            self.context = self.new_context(settings.alpha);
        }
    }
}

/// An `OffscreenCanvas`: a canvas bitmap with no element, drawn with its
/// own 2D context and usable as a `CanvasImageSource`. Clones are handles to
/// the same canvas.
#[derive(Clone)]
pub struct OffscreenCanvas {
    state: Rc<RefCell<OffscreenState>>,
}

impl fmt::Debug for OffscreenCanvas {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OffscreenCanvas")
            .field("width", &self.width())
            .field("height", &self.height())
            .finish()
    }
}

impl OffscreenCanvas {
    /// `new OffscreenCanvas(width, height)`: a transparent bitmap of that
    /// size, without a context.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            state: Rc::new(RefCell::new(OffscreenState {
                width,
                height,
                settings: None,
                context: None,
                fonts: None,
            })),
        }
    }

    /// `width`.
    pub fn width(&self) -> u32 {
        self.state.borrow().width
    }

    /// `height`.
    pub fn height(&self) -> u32 {
        self.state.borrow().height
    }

    /// Sets `width`. Setting it, even to its current value, clears the
    /// bitmap and resets the context's state.
    pub fn set_width(&self, width: u32) {
        let height = self.height();
        self.state.borrow_mut().set_size(width, height);
    }

    /// Sets `height`, with the same reset as [`Self::set_width`].
    pub fn set_height(&self, height: u32) {
        let width = self.width();
        self.state.borrow_mut().set_size(width, height);
    }

    /// `getContext("2d", settings)`: the canvas's 2D context. Every call
    /// returns a handle to the same context, which the first call creates
    /// with its `settings`. A bitmap too large to allocate gives a lost
    /// context, as for a `<canvas>`.
    pub fn get_context_2d(
        &self,
        settings: CanvasRenderingContext2dSettings,
    ) -> OffscreenCanvasRenderingContext2d {
        let mut state = self.state.borrow_mut();
        if state.settings.is_none() {
            state.settings = Some(settings);
            state.context = state.new_context(settings.alpha);
        }
        OffscreenCanvasRenderingContext2d {
            canvas: self.clone(),
            base: Context2d {
                target: Target::Offscreen(self.state.clone()),
            },
        }
    }

    /// `transferToImageBitmap()`: the bitmap as an [`ImageBitmap`]; the
    /// canvas is then cleared (transparent black, or opaque black with
    /// `alpha: false`) and its context keeps its state. Without a context it
    /// is an `InvalidStateError`, and for a zero width or height an
    /// `UnknownError`, as Chromium throws.
    pub fn transfer_to_image_bitmap(&self) -> Result<ImageBitmap, DomException> {
        let mut state = self.state.borrow_mut();
        let (width, height) = (state.width, state.height);
        if state.settings.is_none() {
            return Err(DomException::INVALID_STATE);
        }
        if width == 0 || height == 0 {
            return Err(DomException::UNKNOWN);
        }
        let Some(context) = state.context.as_mut() else {
            return Err(DomException::UNKNOWN);
        };
        let image = context.image_source()?;
        // `putImageData` writes the pixels with no transform, clip or
        // compositing: a cleared bitmap that leaves the state alone.
        let blank = ImageData::new(width, height)?;
        context.put_image_data(&blank, 0, 0);
        Ok(ImageBitmap::from_image(image))
    }

    /// The bitmap as a file now, as [`Self::convert_to_blob`] gives it:
    /// `image/jpeg` (in any case) at `quality` from 0 to 1 (1 when it is
    /// missing or out of range, unlike `toBlob`), else a PNG. A
    /// zero width or height is an `IndexSizeError`, and a canvas without a
    /// context an `InvalidStateError`, as in Chromium.
    pub fn encode(&self, mime_type: &str, quality: Option<f64>) -> Result<Blob, DomException> {
        self.convert_check()?;
        let image = self.image_source()?.ok_or(DomException::INVALID_STATE)?;
        FileType::new(mime_type, quality, DEFAULT_JPEG_QUALITY)
            .encode(&image)
            .ok_or(DomException::ENCODING)
    }

    /// The canvas's bitmap now, for a draw: a zero width or height is an
    /// `InvalidStateError`; a canvas without a context draws transparent
    /// black, and a lost one nothing.
    pub(super) fn image_source(&self) -> Result<Option<CanvasImage>, DomException> {
        let mut state = self.state.borrow_mut();
        let (width, height) = (state.width, state.height);
        if width == 0 || height == 0 {
            return Err(DomException::INVALID_STATE);
        }
        if state.settings.is_none() {
            return Ok(
                div_canvas::CanvasRenderingContext2D::new(width as i32, height as i32)
                    .and_then(|mut blank| blank.image_source().ok()),
            );
        }
        Ok(state
            .context
            .as_mut()
            .and_then(|context| context.image_source().ok()))
    }
}

#[cfg(feature = "async")]
impl OffscreenCanvas {
    /// `convertToBlob({type, quality})`: the bitmap is encoded now, as it is
    /// at this call, and `callback` gets the Blob or the error in a later
    /// task. See [`Self::encode`].
    pub fn convert_to_blob(
        &self,
        mime_type: &str,
        quality: Option<f64>,
        callback: impl FnOnce(Result<Blob, DomException>) + 'static,
    ) {
        let blob = self.encode(mime_type, quality);
        crate::task::spawn_local(async move { callback(blob) }).detach();
    }
}

impl OffscreenCanvas {
    /// `convertToBlob`'s checks, in order: the size, then the context.
    fn convert_check(&self) -> Result<(), DomException> {
        let state = self.state.borrow();
        if state.width == 0 || state.height == 0 {
            return Err(DomException::INDEX_SIZE);
        }
        if state.settings.is_none() {
            return Err(DomException::INVALID_STATE);
        }
        Ok(())
    }
}

/// The 2D context of an [`OffscreenCanvas`]
/// (`OffscreenCanvasRenderingContext2D`). The drawing members are on
/// [`Context2d`], which it dereferences to. Clones are handles to the same
/// context.
#[derive(Clone)]
pub struct OffscreenCanvasRenderingContext2d {
    canvas: OffscreenCanvas,
    base: Context2d,
}

impl std::ops::Deref for OffscreenCanvasRenderingContext2d {
    type Target = Context2d;

    fn deref(&self) -> &Context2d {
        &self.base
    }
}

impl fmt::Debug for OffscreenCanvasRenderingContext2d {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OffscreenCanvasRenderingContext2d")
            .field("canvas", &self.canvas)
            .finish()
    }
}

impl OffscreenCanvasRenderingContext2d {
    /// `canvas`: the context's canvas.
    pub fn canvas(&self) -> OffscreenCanvas {
        self.canvas.clone()
    }

    /// The settings the first `getContext("2d")` call asked for.
    pub fn get_context_attributes(&self) -> CanvasRenderingContext2dSettings {
        let settings = self.canvas.state.borrow().settings.unwrap_or_default();
        CanvasRenderingContext2dSettings {
            color_space: PredefinedColorSpace::Srgb,
            ..settings
        }
    }
}
