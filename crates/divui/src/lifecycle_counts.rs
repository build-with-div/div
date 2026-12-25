//! Object counts for long-running headless applications.

use crate::{Document, Error};
use div_engine::EngineObjectCounts;

/// Live objects and retained storage at a frame boundary. The reactive
/// and decoded-image caches are shared by documents on this thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LifecycleCounts {
    /// The engine's live objects, including its encoded image resources.
    pub engine: EngineObjectCounts,
    /// Live signals, effects and scopes on this thread, respectively.
    pub reactive: (usize, usize, usize),
    /// DOM event listener registrations in this document.
    pub listeners: usize,
    /// Document-owned image element states (including unresolved sources).
    pub image_states: usize,
    /// Thread-local decoded raster and parsed SVG cache entries, respectively.
    pub decoded_images: (usize, usize),
}

impl LifecycleCounts {
    /// Read the document's current counts without advancing the frame.
    pub fn read(document: &Document) -> Result<Self, Error> {
        Ok(Self {
            engine: document.with_engine(div_engine::Engine::object_counts)?,
            reactive: crate::runtime::live_counts(),
            listeners: document
                .inner
                .listeners
                .try_borrow()
                .map_err(|_| Error::ReentrantMutation)?
                .len(),
            image_states: document.inner.image_elements.state_count(),
            decoded_images: div_engine::decoded_image_cache_entries(),
        })
    }
}
