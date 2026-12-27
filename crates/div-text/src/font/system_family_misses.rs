//! Bounded negative cache for installed family lookups.

use std::collections::{HashSet, VecDeque};
use std::sync::Arc;

const MAX_MISSES: usize = 256;
const MAX_NAME_BYTES: usize = 1024;

/// Owned by one collection, under the same lock as the face registry and
/// instance cache. This records only empty system style sets, not missing
/// application faces or styles. A missing family is independent of size,
/// weight, and other parts of the instance key.
#[derive(Default)]
pub(super) struct SystemFamilyMisses {
    names: HashSet<Arc<str>>,
    insertion_order: VecDeque<Arc<str>>,
}

impl SystemFamilyMisses {
    pub(super) fn lookup<T>(&mut self, name: &str, query: impl FnOnce() -> Option<T>) -> Option<T> {
        if name.len() > MAX_NAME_BYTES {
            // Don't retain arbitrarily long authored names.
            return query();
        }
        if self.names.contains(name) {
            return None;
        }
        let result = query();
        if result.is_none() {
            if self.insertion_order.len() == MAX_MISSES {
                if let Some(oldest) = self.insertion_order.pop_front() {
                    self.names.remove(&oldest);
                }
            }
            let name: Arc<str> = Arc::from(name);
            self.names.insert(Arc::clone(&name));
            self.insertion_order.push_back(name);
        }
        result
    }

    pub(super) fn clear(&mut self) {
        self.names.clear();
        self.insertion_order.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font::{FontCollection, FontDescription, FontFaceDescriptor};

    #[test]
    fn repeated_misses_skip_the_backend_but_successes_do_not() {
        let mut cache = SystemFamilyMisses::default();
        assert_eq!(cache.lookup::<()>("absent", || None), None);
        assert_eq!(
            cache.lookup::<()>("absent", || panic!("queried again")),
            None
        );
        for value in 0..2 {
            assert_eq!(cache.lookup("installed", || Some(value)), Some(value));
        }
        let oversized = "x".repeat(MAX_NAME_BYTES + 1);
        assert_eq!(cache.lookup::<()>(&oversized, || None), None);
        assert_eq!(cache.lookup(&oversized, || Some(())), Some(()));
    }

    #[test]
    fn misses_evict_in_insertion_order() {
        let mut cache = SystemFamilyMisses::default();
        for n in 0..=MAX_MISSES {
            assert_eq!(cache.lookup::<()>(&n.to_string(), || None), None);
        }
        assert_eq!(cache.names.len(), MAX_MISSES);
        assert_eq!(cache.lookup::<()>("1", || panic!("queried again")), None);
        assert_eq!(cache.lookup("0", || Some(())), Some(()));
    }

    #[test]
    fn family_misses_belong_to_one_collection_generation() {
        const NAME: &str = "Div Test Missing System Family 0863";
        let description = FontDescription::default();
        let collection = FontCollection::system();
        let has_miss = |collection: &FontCollection| {
            collection
                .state
                .lock()
                .unwrap()
                .system_family_misses
                .names
                .contains(NAME)
        };
        assert!(collection.resolve_family(NAME, &description).is_none());
        assert!(has_miss(&collection));
        assert!(!has_miss(&FontCollection::system()));
        collection.clear_instances();
        assert!(!has_miss(&collection));
        assert!(collection.resolve_family(NAME, &description).is_none());
        assert!(has_miss(&collection));

        let handle = collection
            .register(
                Arc::from(include_bytes!("../../fonts/Ahem.ttf").as_slice()),
                FontFaceDescriptor::new(NAME),
            )
            .unwrap();
        assert!(!has_miss(&collection));
        assert!(collection.resolve_family(NAME, &description).is_some());
        collection.unregister(handle).unwrap();
        assert!(collection.resolve_family(NAME, &description).is_none());
        assert!(has_miss(&collection));
    }
}
