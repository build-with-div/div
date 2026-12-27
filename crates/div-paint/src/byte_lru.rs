//! A map that holds a bounded number of bytes.

use std::collections::{BTreeMap, HashMap};
use std::hash::Hash;

/// How many paints before the current one also keep the values they used. Two,
/// so that two windows of one thread that paint in turn both keep theirs.
const KEPT_PAINTS: u64 = 2;

struct Entry<V> {
    value: V,
    bytes: usize,
    last_use: u64,
    last_paint: u64,
}

/// Values that no recent paint used, kept while everything here fits a
/// budget. Past it, the least recently used values go first.
///
/// A value used by the current paint or the [`KEPT_PAINTS`] before it stays
/// even past the budget. Every paint uses a page's images in the same order;
/// dropping one of them would drop each shortly before its next use, and
/// every paint would make all of them again.
pub(crate) struct ByteLru<K, V> {
    budget: usize,
    bytes: usize,
    clock: u64,
    paint: u64,
    entries: HashMap<K, Entry<V>>,
    /// Keys by last use, oldest first.
    uses: BTreeMap<u64, K>,
}

impl<K: Clone + Eq + Hash, V: Clone> ByteLru<K, V> {
    pub(crate) fn new(budget: usize) -> Self {
        Self {
            budget,
            bytes: 0,
            clock: 0,
            paint: 0,
            entries: HashMap::new(),
            uses: BTreeMap::new(),
        }
    }

    /// Start a paint: values that no recent paint used no longer stay past
    /// the budget.
    pub(crate) fn begin_paint(&mut self) {
        self.paint += 1;
        self.drop_unused();
    }

    /// How many paints have started.
    #[cfg(test)]
    pub(crate) fn paints(&self) -> u64 {
        self.paint
    }

    /// The value for `key`, which becomes the most recently used one.
    pub(crate) fn reuse(&mut self, key: &K) -> Option<V> {
        let entry = self.entries.get_mut(key)?;
        self.clock += 1;
        if let Some(key) = self.uses.remove(&entry.last_use) {
            self.uses.insert(self.clock, key);
        }
        entry.last_use = self.clock;
        entry.last_paint = self.paint;
        Some(entry.value.clone())
    }

    /// Store a value of `bytes` bytes, replacing any earlier one for `key`.
    pub(crate) fn insert(&mut self, key: K, value: V, bytes: usize) {
        self.remove(&key);
        self.clock += 1;
        self.uses.insert(self.clock, key.clone());
        self.entries.insert(
            key,
            Entry {
                value,
                bytes,
                last_use: self.clock,
                last_paint: self.paint,
            },
        );
        self.bytes = self.bytes.saturating_add(bytes);
        self.drop_unused();
    }

    /// Store a value of `bytes` bytes if it fits the budget next to the values
    /// that recent paints used. The values never take more than the budget.
    pub(crate) fn insert_within_budget(&mut self, key: K, value: V, bytes: usize) {
        self.remove(&key);
        if bytes > self.budget {
            return;
        }
        while self.bytes.saturating_add(bytes) > self.budget {
            let Some(oldest) = self.oldest_unused() else {
                return;
            };
            self.remove(&oldest);
        }
        self.insert(key, value, bytes);
    }

    /// The least recently used key, unless a recent paint used it.
    fn oldest_unused(&self) -> Option<K> {
        let (_, oldest) = self.uses.first_key_value()?;
        let entry = self.entries.get(oldest)?;
        (entry.last_paint + KEPT_PAINTS < self.paint).then(|| oldest.clone())
    }

    fn drop_unused(&mut self) {
        while self.bytes > self.budget {
            // Every value after one in use was used later still.
            let Some(oldest) = self.oldest_unused() else {
                break;
            };
            self.remove(&oldest);
        }
    }

    fn remove(&mut self, key: &K) {
        if let Some(entry) = self.entries.remove(key) {
            self.uses.remove(&entry.last_use);
            self.bytes = self.bytes.saturating_sub(entry.bytes);
        }
    }

    #[cfg(test)]
    pub(crate) fn bytes(&self) -> usize {
        self.bytes
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Start enough paints that nothing used so far is kept for its own sake.
    fn pass_paints(cache: &mut ByteLru<&'static str, i32>) {
        for _ in 0..=KEPT_PAINTS {
            cache.begin_paint();
        }
    }

    #[test]
    fn inserting_past_the_budget_drops_the_least_recently_used() {
        let mut cache = ByteLru::new(100);
        cache.insert("a", 1, 40);
        cache.insert("b", 2, 40);
        assert_eq!(cache.reuse(&"a"), Some(1));
        pass_paints(&mut cache);
        cache.insert("c", 3, 40);
        assert_eq!(cache.reuse(&"b"), None);
        assert_eq!(cache.reuse(&"a"), Some(1));
        assert_eq!(cache.reuse(&"c"), Some(3));
        assert_eq!((cache.bytes(), cache.len(), cache.uses.len()), (80, 2, 2));
    }

    #[test]
    fn replacing_a_value_counts_it_once() {
        let mut cache = ByteLru::new(100);
        cache.insert("a", 1, 60);
        cache.insert("a", 2, 70);
        assert_eq!(cache.reuse(&"a"), Some(2));
        assert_eq!((cache.bytes(), cache.len(), cache.uses.len()), (70, 1, 1));
    }

    #[test]
    fn values_that_every_paint_uses_stay_past_the_budget() {
        let mut cache = ByteLru::new(100);
        let keys = ["a", "b", "c", "d"];
        let mut stored = 0;
        for _ in 0..5 {
            cache.begin_paint();
            for key in keys {
                if cache.reuse(&key).is_none() {
                    cache.insert(key, 1, 60);
                    stored += 1;
                }
            }
        }
        assert_eq!((stored, cache.bytes()), (4, 240));
    }

    #[test]
    fn two_windows_that_paint_in_turn_keep_their_values() {
        let mut cache = ByteLru::new(100);
        let mut stored = 0;
        for paint in 0..8 {
            cache.begin_paint();
            let key = ["first", "second"][paint % 2];
            if cache.reuse(&key).is_none() {
                cache.insert(key, 1, 500);
                stored += 1;
            }
        }
        assert_eq!(stored, 2);
    }

    #[test]
    fn unused_values_past_the_budget_go_without_another_insert() {
        let mut cache = ByteLru::new(100);
        for key in ["a", "b", "c"] {
            cache.insert(key, 1, 60);
        }
        for _ in 0..KEPT_PAINTS {
            cache.begin_paint();
            assert_eq!(cache.bytes(), 180);
        }
        cache.begin_paint();
        assert_eq!((cache.bytes(), cache.len(), cache.uses.len()), (60, 1, 1));
        assert_eq!(cache.reuse(&"c"), Some(1));
    }

    #[test]
    fn a_value_that_must_fit_never_takes_more_than_the_budget() {
        let mut cache = ByteLru::new(100);
        cache.insert_within_budget("a", 1, 60);
        cache.insert_within_budget("b", 2, 40);
        assert_eq!(cache.bytes(), 100);
        // Both are in use, so there is no room for another one.
        cache.insert_within_budget("c", 3, 1);
        assert_eq!(cache.reuse(&"c"), None);
        pass_paints(&mut cache);
        assert_eq!(cache.reuse(&"b"), Some(2));
        cache.insert_within_budget("c", 3, 60);
        assert_eq!(cache.reuse(&"a"), None);
        assert_eq!(cache.reuse(&"b"), Some(2));
        assert_eq!(cache.reuse(&"c"), Some(3));
        // A value that never fits makes no other one go.
        pass_paints(&mut cache);
        cache.insert_within_budget("d", 4, 101);
        assert_eq!(cache.reuse(&"d"), None);
        assert_eq!(cache.bytes(), 100);
    }
}
