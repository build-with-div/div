//! What tells one document from another.

use std::sync::atomic::{AtomicU64, Ordering};

/// The number of one document. A clone of a document is another document, so
/// cloning an identity makes a new one.
pub(crate) struct Identity(u64);

impl Identity {
    pub(crate) fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }

    pub(crate) fn get(&self) -> u64 {
        self.0
    }
}

impl Clone for Identity {
    fn clone(&self) -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use crate::Document;

    #[test]
    fn every_document_has_its_own_identity() {
        let first = Document::new();
        let copy = first.clone();
        let identities = [
            first.identity(),
            copy.identity(),
            Document::new().identity(),
        ];
        assert_ne!(identities[0], identities[1]);
        assert_ne!(identities[0], identities[2]);
        assert_ne!(identities[1], identities[2]);
        // It stays the same while the document moves.
        let moved = Box::new(first);
        assert_eq!(moved.identity(), identities[0]);
    }
}
