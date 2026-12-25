//! `drawImage`, image smoothing and `createPattern` on
//! [`CanvasRenderingContext2d`]: an `<img>` element, a `<canvas>` element or
//! an image decoded from bytes as the source.

use div_canvas::{CanvasImage, CanvasPattern};
use div_engine::CanvasSource;

use super::{CanvasRenderingContext2d, HtmlCanvasElement};
use crate::{DomException, Element};

/// A `CanvasImageSource`.
#[derive(Clone, Copy)]
pub enum CanvasImageSource<'a> {
    /// An image from [`CanvasImage::decode`] or [`CanvasImage::from_rgba`].
    Image(&'a CanvasImage),
    /// An `<img>` element (its picture, an SVG image as vectors) or a
    /// `<canvas>` element (its bitmap now).
    Element(&'a Element),
}

impl<'a> From<&'a CanvasImage> for CanvasImageSource<'a> {
    fn from(image: &'a CanvasImage) -> Self {
        Self::Image(image)
    }
}

impl<'a> From<&'a Element> for CanvasImageSource<'a> {
    fn from(element: &'a Element) -> Self {
        Self::Element(element)
    }
}

impl<'a> From<&'a HtmlCanvasElement> for CanvasImageSource<'a> {
    fn from(canvas: &'a HtmlCanvasElement) -> Self {
        Self::Element(&canvas.element)
    }
}

impl CanvasRenderingContext2d {
    /// The source's image: `Ok(None)` when it has nothing to draw (an `<img>`
    /// without a `src` or still loading, a lost context). An `<img>` whose `src` names no
    /// picture that decodes, or a `<canvas>` with a zero width or height, is
    /// an `InvalidStateError`, and a node that is neither an image nor a
    /// canvas a `TypeError`.
    fn source_image(
        &self,
        source: CanvasImageSource<'_>,
    ) -> Result<Option<CanvasImage>, DomException> {
        let element = match source {
            CanvasImageSource::Image(image) => return Ok(Some(image.clone())),
            CanvasImageSource::Element(element) => element,
        };
        if let Some(canvas) = HtmlCanvasElement::from_element(element) {
            let (width, height) = (canvas.width(), canvas.height());
            if matches!(width, Ok(0)) || matches!(height, Ok(0)) {
                return Err(DomException::INVALID_STATE);
            }
        }
        match element
            .document
            .with_engine_mut(|engine| engine.canvas_image_source(element.handle))
        {
            Ok(CanvasSource::Image(image)) => Ok(Some(image)),
            Ok(CanvasSource::Empty) => Ok(None),
            Ok(CanvasSource::Broken) => Err(DomException::INVALID_STATE),
            Err(_) => Err(DomException::TYPE),
        }
    }

    /// `drawImage(image, dx, dy)`.
    pub fn draw_image<'a>(
        &self,
        source: impl Into<CanvasImageSource<'a>>,
        dx: f64,
        dy: f64,
    ) -> Result<(), DomException> {
        if let Some(image) = self.source_image(source.into())? {
            self.with((), |context| context.draw_image(&image, dx, dy));
        }
        Ok(())
    }

    /// `drawImage(image, dx, dy, dw, dh)`.
    pub fn draw_image_scaled<'a>(
        &self,
        source: impl Into<CanvasImageSource<'a>>,
        dx: f64,
        dy: f64,
        dw: f64,
        dh: f64,
    ) -> Result<(), DomException> {
        if let Some(image) = self.source_image(source.into())? {
            self.with((), |context| {
                context.draw_image_scaled(&image, dx, dy, dw, dh)
            });
        }
        Ok(())
    }

    /// `drawImage(image, sx, sy, sw, sh, dx, dy, dw, dh)`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_image_sub<'a>(
        &self,
        source: impl Into<CanvasImageSource<'a>>,
        sx: f64,
        sy: f64,
        sw: f64,
        sh: f64,
        dx: f64,
        dy: f64,
        dw: f64,
        dh: f64,
    ) -> Result<(), DomException> {
        if let Some(image) = self.source_image(source.into())? {
            self.with((), |context| {
                context.draw_image_sub(&image, sx, sy, sw, sh, dx, dy, dw, dh)
            });
        }
        Ok(())
    }

    /// `createPattern(image, repetition)`: `None` when the source has nothing
    /// to draw; a `SyntaxError` for an unknown repetition.
    pub fn create_pattern<'a>(
        &self,
        source: impl Into<CanvasImageSource<'a>>,
        repetition: &str,
    ) -> Result<Option<CanvasPattern>, DomException> {
        div_canvas::PatternRepetition::parse(repetition).map_err(DomException::from)?;
        let Some(image) = self.source_image(source.into())? else {
            return Ok(None);
        };
        let lost = Ok(None);
        self.with(lost, |context| {
            context
                .create_pattern(&image, repetition)
                .map(Some)
                .map_err(DomException::from)
        })
    }

    /// Sets `fillStyle` to a pattern.
    pub fn set_fill_pattern(&self, pattern: &CanvasPattern) {
        self.with((), |context| context.set_fill_pattern(pattern));
    }

    /// Sets `strokeStyle` to a pattern.
    pub fn set_stroke_pattern(&self, pattern: &CanvasPattern) {
        self.with((), |context| context.set_stroke_pattern(pattern));
    }

    /// `imageSmoothingEnabled`.
    pub fn image_smoothing_enabled(&self) -> bool {
        self.with(true, |context| context.image_smoothing_enabled())
    }

    /// Sets `imageSmoothingEnabled`.
    pub fn set_image_smoothing_enabled(&self, enabled: bool) {
        self.with((), |context| context.set_image_smoothing_enabled(enabled));
    }

    /// `imageSmoothingQuality`: `"low"`, `"medium"` or `"high"`.
    pub fn image_smoothing_quality(&self) -> &'static str {
        self.with("low", |context| context.image_smoothing_quality())
    }

    /// Sets `imageSmoothingQuality`; an unknown keyword is ignored.
    pub fn set_image_smoothing_quality(&self, quality: &str) {
        self.with((), |context| context.set_image_smoothing_quality(quality));
    }
}
