//! The document's window as the page sees it: its size and scale, the
//! `resize` event, and whether it shows (`visibilitychange`).
//!
//! The order and the number of events are pinned Chromium 147's
//! (`tests/fidelity/fixtures/window-events-v1`).

use crate::document::Document;
use crate::events::Event;
use crate::style::Error;
use crate::ViewportMetrics;
use std::cell::Cell;

/// Whether the user can see a document, the web's
/// `document.visibilityState`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum VisibilityState {
    /// The window is on the screen, even if other windows cover it.
    #[default]
    Visible,
    /// The window is minimized.
    Hidden,
}

/// What the document last told its listeners about its window.
#[derive(Default)]
pub(crate) struct ViewState {
    /// A frame ran, so listeners could have read a size.
    framed: Cell<bool>,
    /// The size changed since the last frame.
    resized: Cell<bool>,
    visibility: Cell<VisibilityState>,
}

impl Document {
    /// The viewport's size in CSS pixels, its size in device pixels, and the
    /// scale between them. The web's `innerWidth`, `innerHeight` and
    /// `devicePixelRatio`.
    ///
    /// When the size changes, the next frame fires `resize` on the document,
    /// which stands for the window:
    ///
    /// ```
    /// # use div::{Document, Error};
    /// # fn main() -> Result<(), Error> {
    /// # let document = Document::new(640, 480)?;
    /// let resized = document.clone();
    /// document.on("resize", move |_| {
    ///     let viewport = resized.viewport().unwrap();
    ///     println!("{} by {}", viewport.logical_width(), viewport.logical_height());
    /// })?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn viewport(&self) -> Result<ViewportMetrics, Error> {
        self.with_engine(|engine| engine.viewport())
    }

    /// Device pixels per CSS pixel, the web's `devicePixelRatio`. It changes
    /// when the window moves to a screen with another scale. As on the web,
    /// that alone fires no `resize`; listen for it with
    /// [`match_media`](Self::match_media) and a `resolution` query.
    pub fn device_pixel_ratio(&self) -> Result<f64, Error> {
        self.viewport()
            .map(|viewport| viewport.device_scale_factor())
    }

    /// Whether the document's window is on the screen or minimized, the
    /// web's `document.visibilityState`. A `visibilitychange` event on the
    /// document reports a change: a place to stop a timer or save a draft.
    pub fn visibility_state(&self) -> VisibilityState {
        self.inner.view.visibility.get()
    }

    /// Tell the document that its window was minimized or shown again, and
    /// fire `visibilitychange` if that is new. A native window does this
    /// itself; call it in a test or for a document you show yourself.
    pub fn set_visibility_state(&self, state: VisibilityState) -> Result<(), Error> {
        if self.inner.view.visibility.replace(state) == state {
            return Ok(());
        }
        let target = self.viewport_target()?;
        self.dispatch_to(target.handle, &Event::new("visibilitychange", true, false))
    }

    /// The viewport is about to change. Only a size counts, not a scale; and
    /// a change back does not take an earlier one back.
    pub(crate) fn note_viewport_change(&self, previous: ViewportMetrics, next: ViewportMetrics) {
        let size = |metrics: ViewportMetrics| (metrics.logical_width(), metrics.logical_height());
        if self.inner.view.framed.get() && size(previous) != size(next) {
            self.inner.view.resized.set(true);
        }
    }

    /// CSSOM View's "run the resize steps", the first of a frame's events.
    pub(crate) fn run_resize_steps(&self) -> Result<(), Error> {
        self.inner.view.framed.set(true);
        if !self.inner.view.resized.replace(false) {
            return Ok(());
        }
        let target = self.viewport_target()?;
        self.dispatch_to(target.handle, &Event::new("resize", false, false))
    }
}
