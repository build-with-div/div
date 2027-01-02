//! `<canvas>` and its 2D context (RFC 0008 §3): the WebIDL members in snake
//! case.
//!
//! [`HtmlCanvasElement`] is a typed view of an [`Element`] whose tag is
//! `canvas`. [`CanvasRenderingContext2d`] is a handle to that canvas's one 2D
//! context. Each call goes straight to the context in the engine's canvas
//! table and does not run the document's lifecycle, except that a font size
//! in `em`, `rem` or `%` and the colour `currentcolor` update it to read the
//! canvas element's computed style. Whatever was drawn before a frame is painted shows in that frame, so drawing in a
//! [`Document::request_animation_frame`] callback appears in the same frame.
//!
//! As on the web, only the calls whose IDL throws return a [`DomException`].
//! A non-finite number makes a call do nothing, and a style, font or keyword
//! string that does not parse is ignored. Calls on a lost context, whose
//! bitmap is too large to allocate, do nothing and read initial values.
//!
//! The handles are `!Send` and keep their document alive. A context call
//! panics if it runs while the document's engine is already borrowed, which
//! divui never does while application code runs.

use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::{Rc, Weak};

pub use div_canvas::{
    CanvasDirection, CanvasFontKerning, CanvasFontStretch, CanvasFontVariantCaps, CanvasGradient,
    CanvasImage, CanvasPattern, CanvasStyleValue, CanvasTextRendering, DomMatrix2DInit,
    FillRule as CanvasFillRule, ImageData, Path2D, PatternRepetition, RoundRectRadius, TextAlign,
    TextBaseline, TextMetrics,
};

pub(crate) mod export;
mod image;
mod image_bitmap;
mod offscreen;
pub use div_canvas::{
    ColorSpaceConversion, ImageBitmapOptions, ImageOrientation, PremultiplyAlpha, ResizeQuality,
};
pub use export::Blob;
pub use image::CanvasImageSource;
#[cfg(feature = "async")]
pub use image_bitmap::create_image_bitmap;
pub use image_bitmap::{ImageBitmap, ImageBitmapSource};
pub use offscreen::{OffscreenCanvas, OffscreenCanvasRenderingContext2d};

use crate::document::DocumentInner;
use crate::element::WeakElement;
use crate::{AnimationFrameHandle, Document, DomException, Element, Error, IntoView, ViewNode};

/// The largest value `width` and `height` take; a larger one sets the
/// attribute's default instead (HTML's reflection of `unsigned long`).
const MAX_DIMENSION: u32 = 0x7fff_ffff;

/// A `<canvas>` element (`HTMLCanvasElement`).
#[derive(Clone)]
pub struct HtmlCanvasElement {
    element: Element,
}

impl fmt::Debug for HtmlCanvasElement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("HtmlCanvasElement")
            .field(&self.element)
            .finish()
    }
}

impl HtmlCanvasElement {
    /// Creates a `<canvas>` element in `document`, 300 by 150 until its
    /// `width` or `height` is set.
    pub fn create(document: &Document) -> Result<Self, Error> {
        let element = Element::create(document, "canvas")?;
        Ok(Self { element })
    }

    /// The element as a canvas, or `None` if it is not a `<canvas>`.
    pub fn from_element(element: &Element) -> Option<Self> {
        let is_canvas = element
            .document
            .with_engine(|engine| engine.canvas_bitmap_size(element.handle).is_ok())
            .unwrap_or(false);
        is_canvas.then(|| Self {
            element: element.clone(),
        })
    }

    /// The canvas as an untyped element.
    pub fn element(&self) -> &Element {
        &self.element
    }

    /// `width`: the bitmap's width in pixels, from the `width` attribute
    /// (300 if it is missing or not a valid non-negative integer).
    pub fn width(&self) -> Result<u32, Error> {
        Ok(self.bitmap_size()?.0)
    }

    /// `height`: the bitmap's height in pixels, from the `height` attribute
    /// (150 if it is missing or not a valid non-negative integer).
    pub fn height(&self) -> Result<u32, Error> {
        Ok(self.bitmap_size()?.1)
    }

    /// Sets `width`, which sets the `width` attribute. Setting it, even to
    /// its current value, clears the bitmap and resets the context's state.
    pub fn set_width(&self, width: u32) -> Result<(), Error> {
        self.set_dimension("width", width, 300)
    }

    /// Sets `height`, which sets the `height` attribute, with the same reset
    /// as [`HtmlCanvasElement::set_width`].
    pub fn set_height(&self, height: u32) -> Result<(), Error> {
        self.set_dimension("height", height, 150)
    }

    /// `getContext("2d", settings)`: the canvas's 2D context. Every call
    /// returns a handle to the same context, which the first call creates
    /// with its `settings`; later calls' settings are ignored. `None` is
    /// for a canvas that already has a context of another kind, which Div
    /// cannot create yet.
    pub fn get_context_2d(
        &self,
        settings: CanvasRenderingContext2dSettings,
    ) -> Result<Option<CanvasRenderingContext2d>, Error> {
        let handle = self.element.handle;
        let settings = div_engine::CanvasContextSettings {
            alpha: settings.alpha,
            will_read_frequently: settings.will_read_frequently,
            desynchronized: settings.desynchronized,
        };
        self.element.document.with_engine_mut(|engine| {
            engine
                .canvas_context_2d_with_settings(handle, settings)
                .map(|_| ())
        })?;
        Ok(Some(CanvasRenderingContext2d::new(self.clone())))
    }

    /// Calls `draw` with the canvas's 2D context at the start of every
    /// frame, with the frame's time in milliseconds, as a
    /// `requestAnimationFrame` callback that requests the next one. What it
    /// draws shows in that frame. The loop runs until
    /// [`FrameLoop::stop`], or until the canvas or its document is gone; it
    /// keeps neither alive. In a component, stop it in
    /// [`on_cleanup`](crate::on_cleanup).
    pub fn draw_every_frame(
        &self,
        settings: CanvasRenderingContext2dSettings,
        draw: impl FnMut(&CanvasRenderingContext2d, f64) + 'static,
    ) -> Result<FrameLoop, Error> {
        self.get_context_2d(settings)?;
        let state = Rc::new(FrameLoopState {
            document: Rc::downgrade(&self.element.document.inner),
            canvas: self.element.downgrade(),
            pending: Cell::new(None),
            stopped: Cell::new(false),
            draw: RefCell::new(Box::new(draw)),
        });
        FrameLoopState::schedule(&state);
        Ok(FrameLoop { state })
    }

    fn bitmap_size(&self) -> Result<(u32, u32), Error> {
        let handle = self.element.handle;
        self.element
            .document
            .with_engine(|engine| engine.canvas_bitmap_size(handle))?
            .map_err(Into::into)
    }

    fn set_dimension(&self, name: &str, value: u32, default: u32) -> Result<(), Error> {
        let value = if value > MAX_DIMENSION {
            default
        } else {
            value
        };
        self.element.set_attribute(name, &value.to_string())
    }
}

/// The canvas element's computed font size and the root element's, for
/// relative `font` sizes; 10px each when the canvas is not connected
/// (`setFont` without a computed style).
fn font_size_base(
    engine: &mut div_engine::Engine,
    canvas: div_engine::NodeHandle,
    root: div_engine::NodeHandle,
) -> (f32, f32) {
    const NO_STYLE: (f32, f32) = (10.0, 10.0);
    if !engine.is_connected(canvas).unwrap_or(false) || engine.update().is_err() {
        return NO_STYLE;
    }
    let size = |handle| {
        engine
            .computed_style(handle)
            .map(|style| style.em_size())
            .ok()
            .filter(|size| size.is_finite() && *size > 0.0)
    };
    match (size(canvas), size(root)) {
        (Some(em), Some(rem)) => (em, rem),
        (Some(em), None) => (em, em),
        _ => NO_STYLE,
    }
}

/// The canvas element's computed `color`, or black when it is not connected
/// or style cannot be updated.
fn current_color(
    engine: &mut div_engine::Engine,
    canvas: div_engine::NodeHandle,
) -> div_style::Color {
    if !engine.is_connected(canvas).unwrap_or(false) || engine.update().is_err() {
        return div_style::Color::BLACK;
    }
    engine
        .computed_style(canvas)
        .map(|style| style.color)
        .unwrap_or(div_style::Color::BLACK)
}

impl IntoView for HtmlCanvasElement {
    fn into_view(self) -> ViewNode {
        ViewNode::Element(self.element)
    }
}

/// A loop that [`HtmlCanvasElement::draw_every_frame`] started. Dropping
/// the handle leaves the loop running; [`FrameLoop::stop`] ends it.
#[derive(Clone)]
pub struct FrameLoop {
    state: Rc<FrameLoopState>,
}

impl fmt::Debug for FrameLoop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FrameLoop")
            .field("stopped", &self.state.stopped.get())
            .finish()
    }
}

impl FrameLoop {
    /// Ends the loop: no later frame calls its closure.
    pub fn stop(&self) {
        self.state.stopped.set(true);
        if let (Some(handle), Some(document)) = (self.state.pending.take(), self.state.document()) {
            document.cancel_animation_frame(handle);
        }
    }

    /// Whether the loop still runs.
    pub fn is_running(&self) -> bool {
        !self.state.stopped.get()
    }
}

type DrawFn = Box<dyn FnMut(&CanvasRenderingContext2d, f64)>;

struct FrameLoopState {
    document: Weak<DocumentInner>,
    canvas: WeakElement,
    pending: Cell<Option<AnimationFrameHandle>>,
    stopped: Cell<bool>,
    draw: RefCell<DrawFn>,
}

impl FrameLoopState {
    fn document(&self) -> Option<Document> {
        self.document.upgrade().map(|inner| Document { inner })
    }

    fn schedule(state: &Rc<Self>) {
        let Some(document) = state.document() else {
            state.stopped.set(true);
            return;
        };
        // The document holds the callback and the callback holds the state,
        // which holds the document and the canvas weakly: no cycle.
        let state_for_frame = state.clone();
        let handle = document.request_animation_frame(move |time_ms| {
            let state = state_for_frame;
            state.pending.set(None);
            if state.stopped.get() {
                return;
            }
            let Some(canvas) = state
                .canvas
                .upgrade()
                .and_then(|element| HtmlCanvasElement::from_element(&element))
            else {
                state.stopped.set(true);
                return;
            };
            let context = CanvasRenderingContext2d::new(canvas);
            (state.draw.borrow_mut())(&context, time_ms);
            if !state.stopped.get() {
                Self::schedule(&state);
            }
        });
        state.pending.set(Some(handle));
    }
}

/// `PredefinedColorSpace`: the colour space of a canvas's bitmap.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PredefinedColorSpace {
    /// `"srgb"`.
    #[default]
    Srgb,
}

/// `CanvasRenderingContext2DSettings`, the second argument of
/// `getContext("2d")`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CanvasRenderingContext2dSettings {
    /// `alpha`: `false` makes the bitmap opaque, starting black.
    pub alpha: bool,
    /// `willReadFrequently`: accepted. Div's canvas is always in CPU memory,
    /// so it changes nothing.
    pub will_read_frequently: bool,
    /// `colorSpace`.
    pub color_space: PredefinedColorSpace,
    /// `desynchronized`: accepted. Div's canvas is already synchronous, so
    /// it changes nothing.
    pub desynchronized: bool,
}

impl Default for CanvasRenderingContext2dSettings {
    fn default() -> Self {
        Self {
            alpha: true,
            will_read_frequently: false,
            color_space: PredefinedColorSpace::Srgb,
            desynchronized: false,
        }
    }
}

/// A handle to a canvas's 2D context (`CanvasRenderingContext2D`). Clones
/// are handles to the same context. The drawing members are on
/// [`Context2d`], which it dereferences to.
#[derive(Clone)]
pub struct CanvasRenderingContext2d {
    canvas: HtmlCanvasElement,
    base: Context2d,
}

impl CanvasRenderingContext2d {
    fn new(canvas: HtmlCanvasElement) -> Self {
        Self {
            base: Context2d {
                target: Target::Element(canvas.clone()),
            },
            canvas,
        }
    }
}

impl std::ops::Deref for CanvasRenderingContext2d {
    type Target = Context2d;

    fn deref(&self) -> &Context2d {
        &self.base
    }
}

impl fmt::Debug for CanvasRenderingContext2d {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CanvasRenderingContext2d")
            .field("canvas", &self.canvas)
            .finish()
    }
}

/// The members every 2D context has (the `CanvasRenderingContext2D` and
/// `OffscreenCanvasRenderingContext2D` mixins), whether its canvas is a
/// `<canvas>` element ([`CanvasRenderingContext2d`]) or an
/// [`OffscreenCanvas`] ([`OffscreenCanvasRenderingContext2d`]). Clones are
/// handles to the same context.
#[derive(Clone)]
pub struct Context2d {
    target: Target,
}

impl fmt::Debug for Context2d {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.target {
            Target::Element(canvas) => f.debug_tuple("Context2d").field(canvas).finish(),
            Target::Offscreen(_) => f.write_str("Context2d(OffscreenCanvas)"),
        }
    }
}

/// Where a context's bitmap lives.
#[derive(Clone)]
enum Target {
    /// In the engine's canvas table, for a `<canvas>` element.
    Element(HtmlCanvasElement),
    /// In an [`OffscreenCanvas`].
    Offscreen(Rc<RefCell<offscreen::OffscreenState>>),
}

/// Forwards web members that cannot throw to the context. `lost` is what a
/// lost context returns.
macro_rules! forward {
    ($(
        $(#[$meta:meta])*
        fn $name:ident(&self $(, $arg:ident: $ty:ty)*) $(-> $ret:ty = $lost:expr)?;
    )*) => {
        $(
            $(#[$meta])*
            pub fn $name(&self $(, $arg: $ty)*) $(-> $ret)? {
                self.with(forward!(@lost $($lost)?), |context| context.$name($($arg),*))
            }
        )*
    };
    (@lost) => { () };
    (@lost $lost:expr) => { $lost };
}

/// Forwards web members whose IDL throws.
macro_rules! forward_throwing {
    ($(
        $(#[$meta:meta])*
        fn $name:ident(&self $(, $arg:ident: $ty:ty)*) -> $ret:ty = $lost:expr;
    )*) => {
        $(
            $(#[$meta])*
            pub fn $name(&self $(, $arg: $ty)*) -> Result<$ret, DomException> {
                self.with(Ok($lost), |context| {
                    context.$name($($arg),*).map_err(DomException::from)
                })
            }
        )*
    };
}

impl CanvasRenderingContext2d {
    /// `canvas`: the context's canvas.
    pub fn canvas(&self) -> HtmlCanvasElement {
        self.canvas.clone()
    }

    /// `getContextAttributes()`: the settings the first `getContext("2d")`
    /// call asked for.
    pub fn get_context_attributes(&self) -> CanvasRenderingContext2dSettings {
        let element = &self.canvas.element;
        let settings = element
            .document
            .with_engine(|engine| engine.canvas_context_settings(element.handle))
            .ok()
            .and_then(Result::ok)
            .flatten()
            .unwrap_or_default();
        CanvasRenderingContext2dSettings {
            alpha: settings.alpha,
            will_read_frequently: settings.will_read_frequently,
            color_space: PredefinedColorSpace::Srgb,
            desynchronized: settings.desynchronized,
        }
    }

    /// `drawFocusIfNeeded(element)`: draws a focus ring around the current
    /// path when `element` has focus and is fallback content of this canvas
    /// (a descendant of the `<canvas>` element, not the canvas itself). The
    /// ring follows the transform and the clip only, and the path is kept.
    /// A screen reader and a magnifier are told the place of the path.
    pub fn draw_focus_if_needed(&self, element: &Element) {
        if self.is_focused_fallback(element) {
            let place = self.with(None, |context| context.draw_focus_ring());
            self.tell_focus_place(element, place);
        }
    }

    /// `drawFocusIfNeeded(path, element)`: the same, around `path`.
    pub fn draw_focus_if_needed_path2d(&self, path: &Path2D, element: &Element) {
        if self.is_focused_fallback(element) {
            let place = self.with(None, |context| context.draw_focus_ring_path2d(path));
            self.tell_focus_place(element, place);
        }
    }

    fn tell_focus_place(&self, element: &Element, place: Option<[f32; 4]>) {
        let Some([left, top, right, bottom]) = place else {
            return;
        };
        let (Ok(width), Ok(height)) = (self.canvas.width(), self.canvas.height()) else {
            return;
        };
        let (width, height) = (f64::from(width), f64::from(height));
        if width == 0.0 || height == 0.0 {
            return;
        }
        let rect = [
            f64::from(left) / width,
            f64::from(top) / height,
            f64::from(right) / width,
            f64::from(bottom) / height,
        ];
        let canvas = self.canvas.element.handle;
        if let Ok(mut engine) = element.document.inner.engine.try_borrow_mut() {
            engine.set_canvas_focus_place(canvas, element.handle, rect);
        }
    }

    fn is_focused_fallback(&self, element: &Element) -> bool {
        let canvas = &self.canvas.element;
        canvas.handle != element.handle
            && canvas.contains(element).unwrap_or(false)
            && element.has_focus().unwrap_or(false)
    }
}

impl Context2d {
    /// Sets `font`; a string that does not parse as a CSS font is ignored.
    /// A size in `em`, `rem` or `%` resolves against the canvas element's
    /// computed font size (`rem` against the root element's), or against
    /// 10px for a canvas that is not connected to its document, or of an
    /// [`OffscreenCanvas`].
    pub fn set_font(&self, font: &str) {
        let element = match &self.target {
            Target::Element(canvas) => &canvas.element,
            Target::Offscreen(_) => return self.with((), |context| context.set_font(font)),
        };
        let root = element.document.document_element().handle;
        let mut engine = element
            .document
            .inner
            .engine
            .try_borrow_mut()
            .expect("a canvas context call ran while divui held the document's engine");
        // Only a relative size needs the computed style, which a change to
        // the document makes expensive to read.
        let base = div_canvas::font_size_is_relative(font)
            .then(|| font_size_base(&mut engine, element.handle, root));
        if let Ok(Some(context)) = engine.canvas_context_2d(element.handle, true) {
            if let Some((em, rem)) = base {
                context.set_font_size_base(em, rem);
            }
            context.set_font(font);
        }
    }

    /// Sets `fillStyle` to a colour; a string that does not parse is
    /// ignored. `currentcolor` is the canvas element's computed `color`
    /// (black for a canvas that is not connected, or an [`OffscreenCanvas`]).
    pub fn set_fill_style(&self, color: &str) {
        self.with_current_color(color, |context| context.set_fill_style(color));
    }

    /// Sets `strokeStyle` to a colour; a string that does not parse is
    /// ignored. `currentcolor` resolves as in [`Self::set_fill_style`].
    pub fn set_stroke_style(&self, color: &str) {
        self.with_current_color(color, |context| context.set_stroke_style(color));
    }

    /// Sets `shadowColor`; a string that does not parse is ignored.
    /// `currentcolor` resolves as in [`Self::set_fill_style`].
    pub fn set_shadow_color(&self, color: &str) {
        self.with_current_color(color, |context| context.set_shadow_color(color));
    }

    /// `filter`: the last valid value set, `none` at first.
    pub fn filter(&self) -> String {
        self.with("none".to_owned(), |context| context.filter().to_owned())
    }

    /// Sets `filter` to `none` or a list of CSS filter functions; any other
    /// string is ignored. `currentcolor` in `drop-shadow()` resolves as in
    /// [`Self::set_fill_style`]; `em` resolves against the current `font`.
    pub fn set_filter(&self, value: &str) {
        self.with_current_color(value, |context| context.set_filter(value));
    }

    /// Runs `f` after giving the context the canvas element's computed
    /// `color`, which only a value naming `currentcolor` needs (reading it
    /// flushes style).
    fn with_current_color(
        &self,
        value: &str,
        f: impl FnOnce(&mut div_canvas::CanvasRenderingContext2D),
    ) {
        let element = match &self.target {
            Target::Element(canvas) => &canvas.element,
            // A new offscreen context's current colour is black, and nothing
            // changes it.
            Target::Offscreen(_) => return self.with((), f),
        };
        let mut engine = element
            .document
            .inner
            .engine
            .try_borrow_mut()
            .expect("a canvas context call ran while divui held the document's engine");
        let current = if value.to_ascii_lowercase().contains("currentcolor") {
            current_color(&mut engine, element.handle)
        } else {
            div_style::Color::BLACK
        };
        if let Ok(Some(context)) = engine.canvas_context_2d(element.handle, true) {
            context.set_current_color(current);
            f(context);
        }
    }

    /// `isContextLost()`: true while the bitmap is too large to allocate.
    /// Setting a size that fits restores the context, cleared.
    pub fn is_context_lost(&self) -> bool {
        self.with(true, |_| false)
    }

    /// Runs `f` on the context, or returns `lost` if the context is lost or
    /// its canvas is gone.
    fn with<T>(
        &self,
        lost: T,
        f: impl FnOnce(&mut div_canvas::CanvasRenderingContext2D) -> T,
    ) -> T {
        let element = match &self.target {
            Target::Element(canvas) => &canvas.element,
            Target::Offscreen(state) => {
                return match state.borrow_mut().context.as_mut() {
                    Some(context) => f(context),
                    None => lost,
                };
            }
        };
        let mut engine = element
            .document
            .inner
            .engine
            .try_borrow_mut()
            .expect("a canvas context call ran while divui held the document's engine");
        match engine.canvas_context_2d(element.handle, true) {
            Ok(Some(context)) => f(context),
            Ok(None) | Err(_) => lost,
        }
    }

    forward! {
        /// `save()`.
        fn save(&self);
        /// `restore()`.
        fn restore(&self);
        /// `reset()`: clears the bitmap and returns the context to its
        /// default state.
        fn reset(&self);

        /// `scale(x, y)`.
        fn scale(&self, x: f64, y: f64);
        /// `rotate(angle)`, in radians.
        fn rotate(&self, angle: f64);
        /// `translate(x, y)`.
        fn translate(&self, x: f64, y: f64);
        /// `transform(a, b, c, d, e, f)`.
        fn transform(&self, a: f64, b: f64, c: f64, d: f64, e: f64, f: f64);
        /// `setTransform(a, b, c, d, e, f)`.
        fn set_transform(&self, a: f64, b: f64, c: f64, d: f64, e: f64, f: f64);
        /// `resetTransform()`.
        fn reset_transform(&self);
        /// `getTransform()`, as `[a, b, c, d, e, f]`.
        fn get_transform(&self) -> [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

        /// `globalAlpha`.
        fn global_alpha(&self) -> f64 = 1.0;
        /// Sets `globalAlpha`; a value outside 0 to 1 is ignored.
        fn set_global_alpha(&self, alpha: f64);
        /// `globalCompositeOperation`.
        fn global_composite_operation(&self) -> &'static str = "source-over";
        /// Sets `globalCompositeOperation`; an unknown name is ignored.
        fn set_global_composite_operation(&self, operation: &str);

        /// `fillStyle`.
        fn fill_style(&self) -> CanvasStyleValue = CanvasStyleValue::Color("#000000".to_owned());
        /// Sets `fillStyle` to a gradient.
        fn set_fill_gradient(&self, gradient: &CanvasGradient);
        /// `strokeStyle`.
        fn stroke_style(&self) -> CanvasStyleValue = CanvasStyleValue::Color("#000000".to_owned());
        /// Sets `strokeStyle` to a gradient.
        fn set_stroke_gradient(&self, gradient: &CanvasGradient);
        /// `createLinearGradient(x0, y0, x1, y1)`; `None` for a non-finite
        /// argument.
        fn create_linear_gradient(&self, x0: f64, y0: f64, x1: f64, y1: f64)
            -> Option<CanvasGradient> = None;
        /// `createConicGradient(startAngle, x, y)`; `None` for a non-finite
        /// argument.
        fn create_conic_gradient(&self, start_angle: f64, x: f64, y: f64)
            -> Option<CanvasGradient> = None;

        /// `lineWidth`.
        fn line_width(&self) -> f64 = 1.0;
        /// Sets `lineWidth`; zero, negative and non-finite values are ignored.
        fn set_line_width(&self, width: f64);
        /// `lineCap`.
        fn line_cap(&self) -> &'static str = "butt";
        /// Sets `lineCap`; an unknown keyword is ignored.
        fn set_line_cap(&self, cap: &str);
        /// `lineJoin`.
        fn line_join(&self) -> &'static str = "miter";
        /// Sets `lineJoin`; an unknown keyword is ignored.
        fn set_line_join(&self, join: &str);
        /// `miterLimit`.
        fn miter_limit(&self) -> f64 = 10.0;
        /// Sets `miterLimit`; zero, negative and non-finite values are ignored.
        fn set_miter_limit(&self, limit: f64);
        /// `setLineDash(segments)`; a list with a negative or non-finite
        /// value is ignored.
        fn set_line_dash(&self, segments: &[f64]);
        /// `getLineDash()`.
        fn get_line_dash(&self) -> Vec<f64> = Vec::new();
        /// `lineDashOffset`.
        fn line_dash_offset(&self) -> f64 = 0.0;
        /// Sets `lineDashOffset`.
        fn set_line_dash_offset(&self, offset: f64);

        /// `beginPath()`.
        fn begin_path(&self);
        /// `closePath()`.
        fn close_path(&self);
        /// `moveTo(x, y)`.
        fn move_to(&self, x: f64, y: f64);
        /// `lineTo(x, y)`.
        fn line_to(&self, x: f64, y: f64);
        /// `quadraticCurveTo(cpx, cpy, x, y)`.
        fn quadratic_curve_to(&self, cpx: f64, cpy: f64, x: f64, y: f64);
        /// `bezierCurveTo(cp1x, cp1y, cp2x, cp2y, x, y)`.
        fn bezier_curve_to(&self, cp1x: f64, cp1y: f64, cp2x: f64, cp2y: f64, x: f64, y: f64);
        /// `rect(x, y, w, h)`.
        fn rect(&self, x: f64, y: f64, w: f64, h: f64);

        /// `fill(fillRule)`.
        fn fill(&self, fill_rule: CanvasFillRule);
        /// `stroke()`.
        fn stroke(&self);
        /// `clip(fillRule)`.
        fn clip(&self, fill_rule: CanvasFillRule);
        /// `isPointInPath(x, y, fillRule)`, in the canvas's coordinates.
        fn is_point_in_path(&self, x: f64, y: f64, fill_rule: CanvasFillRule) -> bool = false;
        /// `isPointInStroke(x, y)`, in the canvas's coordinates.
        fn is_point_in_stroke(&self, x: f64, y: f64) -> bool = false;
        /// `fill(path, fillRule)`.
        fn fill_path2d(&self, path: &Path2D, fill_rule: CanvasFillRule);
        /// `stroke(path)`.
        fn stroke_path2d(&self, path: &Path2D);
        /// `clip(path, fillRule)`.
        fn clip_path2d(&self, path: &Path2D, fill_rule: CanvasFillRule);
        /// `isPointInPath(path, x, y, fillRule)`.
        fn is_point_in_path_path2d(&self, path: &Path2D, x: f64, y: f64, fill_rule: CanvasFillRule)
            -> bool = false;
        /// `isPointInStroke(path, x, y)`.
        fn is_point_in_stroke_path2d(&self, path: &Path2D, x: f64, y: f64) -> bool = false;

        /// `fillRect(x, y, w, h)`.
        fn fill_rect(&self, x: f64, y: f64, w: f64, h: f64);
        /// `strokeRect(x, y, w, h)`.
        fn stroke_rect(&self, x: f64, y: f64, w: f64, h: f64);
        /// `clearRect(x, y, w, h)`.
        fn clear_rect(&self, x: f64, y: f64, w: f64, h: f64);

        /// `putImageData(data, dx, dy)`.
        fn put_image_data(&self, data: &ImageData, dx: i32, dy: i32);
        /// `putImageData(data, dx, dy, dirtyX, dirtyY, dirtyWidth,
        /// dirtyHeight)`.
        fn put_image_data_dirty(&self, data: &ImageData, dx: i32, dy: i32, dirty_x: i32,
            dirty_y: i32, dirty_width: i32, dirty_height: i32);

        /// `font`, serialized.
        fn font(&self) -> String = "10px sans-serif".to_owned();
        /// `textAlign`.
        fn text_align(&self) -> &'static str = "start";
        /// Sets `textAlign`; an unknown keyword is ignored.
        fn set_text_align(&self, value: &str);
        /// `textBaseline`.
        fn text_baseline(&self) -> &'static str = "alphabetic";
        /// Sets `textBaseline`; an unknown keyword is ignored.
        fn set_text_baseline(&self, value: &str);
        /// `direction`.
        fn direction(&self) -> &'static str = "inherit";
        /// Sets `direction`; an unknown keyword is ignored.
        fn set_direction(&self, value: &str);
        /// `letterSpacing`.
        fn letter_spacing(&self) -> String = "0px".to_owned();
        /// Sets `letterSpacing`; a string that is not a CSS length is ignored.
        fn set_letter_spacing(&self, value: &str);
        /// `wordSpacing`.
        fn word_spacing(&self) -> String = "0px".to_owned();
        /// Sets `wordSpacing`; a string that is not a CSS length is ignored.
        fn set_word_spacing(&self, value: &str);
        /// `fontKerning`.
        fn font_kerning(&self) -> &'static str = "auto";
        /// Sets `fontKerning`; an unknown keyword is ignored.
        fn set_font_kerning(&self, value: &str);
        /// `fontStretch`.
        fn font_stretch(&self) -> &'static str = "normal";
        /// Sets `fontStretch`; an unknown keyword is ignored.
        fn set_font_stretch(&self, value: &str);
        /// `fontVariantCaps`.
        fn font_variant_caps(&self) -> &'static str = "normal";
        /// Sets `fontVariantCaps`; an unknown keyword is ignored.
        fn set_font_variant_caps(&self, value: &str);
        /// `textRendering`.
        fn text_rendering(&self) -> &'static str = "auto";
        /// Sets `textRendering`; an unknown keyword is ignored.
        fn set_text_rendering(&self, value: &str);
        /// `lang`.
        fn lang(&self) -> String = "inherit".to_owned();
        /// Sets `lang`.
        fn set_lang(&self, value: &str);
        /// `fillText(text, x, y, maxWidth)`.
        fn fill_text(&self, text: &str, x: f64, y: f64, max_width: Option<f64>);
        /// `strokeText(text, x, y, maxWidth)`.
        fn stroke_text(&self, text: &str, x: f64, y: f64, max_width: Option<f64>);
        /// `shadowColor`, serialized.
        fn shadow_color(&self) -> String = "rgba(0, 0, 0, 0)".to_owned();
        /// `shadowBlur`.
        fn shadow_blur(&self) -> f64 = 0.0;
        /// Sets `shadowBlur`; negative and non-finite values are ignored.
        fn set_shadow_blur(&self, blur: f64);
        /// `shadowOffsetX`.
        fn shadow_offset_x(&self) -> f64 = 0.0;
        /// Sets `shadowOffsetX`; a non-finite value is ignored.
        fn set_shadow_offset_x(&self, offset: f64);
        /// `shadowOffsetY`.
        fn shadow_offset_y(&self) -> f64 = 0.0;
        /// Sets `shadowOffsetY`; a non-finite value is ignored.
        fn set_shadow_offset_y(&self, offset: f64);
        /// `measureText(text)`. A lost context measures nothing: every
        /// metric is zero.
        fn measure_text(&self, text: &str) -> TextMetrics = TextMetrics::default();
    }

    forward_throwing! {
        /// `arcTo(x1, y1, x2, y2, radius)`; `IndexSizeError` for a negative
        /// radius.
        fn arc_to(&self, x1: f64, y1: f64, x2: f64, y2: f64, radius: f64) -> () = ();
        /// `arc(x, y, radius, startAngle, endAngle, counterclockwise)`;
        /// `IndexSizeError` for a negative radius.
        fn arc(&self, x: f64, y: f64, radius: f64, start_angle: f64, end_angle: f64,
            counterclockwise: bool) -> () = ();
        /// `ellipse(x, y, radiusX, radiusY, rotation, startAngle, endAngle,
        /// counterclockwise)`; `IndexSizeError` for a negative radius.
        fn ellipse(&self, x: f64, y: f64, radius_x: f64, radius_y: f64, rotation: f64,
            start_angle: f64, end_angle: f64, counterclockwise: bool) -> () = ();
        /// `roundRect(x, y, w, h, radii)`; `RangeError` for more than four
        /// radii or a negative one.
        fn round_rect(&self, x: f64, y: f64, w: f64, h: f64, radii: &[RoundRectRadius])
            -> () = ();
        /// `createRadialGradient(x0, y0, r0, x1, y1, r1)`; `IndexSizeError`
        /// for a negative radius, `None` for a non-finite argument.
        fn create_radial_gradient(&self, x0: f64, y0: f64, r0: f64, x1: f64, y1: f64, r1: f64)
            -> Option<CanvasGradient> = None;
    }

    /// `createImageData(sw, sh)`: transparent black pixels.
    pub fn create_image_data(&self, sw: i32, sh: i32) -> Result<ImageData, DomException> {
        self.with(None, |context| Some(context.create_image_data(sw, sh)))
            .unwrap_or_else(|| ImageData::new(sw.unsigned_abs(), sh.unsigned_abs()))
            .map_err(DomException::from)
    }

    /// `createImageData(imagedata)`: transparent black pixels of the same
    /// size.
    pub fn create_image_data_from(&self, image: &ImageData) -> Result<ImageData, DomException> {
        self.with(None, |context| Some(context.create_image_data_from(image)))
            .unwrap_or_else(|| ImageData::new(image.width(), image.height()))
            .map_err(DomException::from)
    }

    /// `getImageData(sx, sy, sw, sh)`. A lost context reads transparent
    /// black.
    pub fn get_image_data(
        &self,
        sx: i32,
        sy: i32,
        sw: i32,
        sh: i32,
    ) -> Result<ImageData, DomException> {
        self.with(None, |context| Some(context.get_image_data(sx, sy, sw, sh)))
            .unwrap_or_else(|| ImageData::new(sw.unsigned_abs(), sh.unsigned_abs()))
            .map_err(DomException::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_relative_font_size_updates_the_document() {
        let document = Document::new(100, 100).unwrap();
        let canvas = HtmlCanvasElement::create(&document).unwrap();
        document.body().append_child(canvas.element()).unwrap();
        let context = canvas
            .get_context_2d(CanvasRenderingContext2dSettings::default())
            .unwrap()
            .unwrap();
        let layouts = || {
            document
                .with_engine(|engine| engine.stats().layouts)
                .unwrap()
        };
        let before = layouts();
        context.set_font("700 12px sans-serif");
        assert_eq!(context.font(), "bold 12px sans-serif");
        assert_eq!(layouts(), before);
        context.set_font("2em sans-serif");
        assert_eq!(context.font(), "32px sans-serif");
        assert!(layouts() > before);
    }
}
