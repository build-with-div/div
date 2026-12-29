//! Object counts for long-running headless applications.

use crate::{Document, Error};
use div_engine::EngineObjectCounts;
use std::cell::Cell;

thread_local! {
    static DOCUMENTS: Cell<usize> = const { Cell::new(0) };
}

/// Counts the document it is part of while that is alive.
pub(crate) struct CountedDocument(());

impl Default for CountedDocument {
    fn default() -> Self {
        DOCUMENTS.set(DOCUMENTS.get() + 1);
        Self(())
    }
}

impl Drop for CountedDocument {
    fn drop(&mut self) {
        // A document can go after this thread's locals.
        let _ = DOCUMENTS.try_with(|count| count.set(count.get() - 1));
    }
}

/// How many documents are alive on this thread: those with a handle to them or
/// to one of their elements, also a handle that one of their own listeners
/// holds.
pub fn live_documents() -> usize {
    DOCUMENTS.get()
}

/// The entries in each table and queue a document keeps besides its nodes, by
/// name, with those this thread keeps for all of them. A page that comes and
/// goes again and again makes none of them grow. The names can change.
pub fn retained_sizes(document: &Document) -> Result<Vec<(&'static str, usize)>, Error> {
    let mut sizes = document.with_engine(div_engine::Engine::retained_sizes)?;
    let (pictures, vectors) = div_engine::decoded_image_cache_entries();
    let (signals, effects, scopes) = crate::runtime::live_counts();
    let kept = document
        .inner
        .animation_events
        .try_borrow()
        .map_err(|_| Error::ReentrantMutation)?
        .len();
    sizes.extend([
        ("listeners", LifecycleCounts::read(document)?.listeners),
        ("image states", document.inner.image_elements.state_count()),
        (
            "waiting images",
            document.inner.image_elements.waiting_count(),
        ),
        (
            "intersection observers",
            document.inner.intersection_observers.borrow().retained(),
        ),
        ("video states", document.inner.video_elements.state_count()),
        ("kept animation events", kept),
        ("detached elements", document.detached_elements()),
        ("document components", document.component_scopes()),
        ("decoded pictures", pictures),
        ("parsed vector pictures", vectors),
        ("signals", signals),
        ("effects", effects),
        ("scopes", scopes),
    ]);
    Ok(sizes)
}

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
