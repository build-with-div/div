//! A map that holds a bounded number of bytes.

use std::collections::{BTreeMap, HashMap};
use std::hash::Hash;

struct Entry<V> {
    value: V,
    bytes: usize,
    last_use: u64,
}

/// Values whose sizes sum to at most a budget. Inserting past the budget
/// drops the least recently used values. The newest value always stays, so a
/// value larger than the whole budget is still reused while it is in use.
pub(crate) struct ByteLru<K, V> {
    budget: usize,
    bytes: usize,
    clock: u64,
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
            entries: HashMap::new(),
            uses: BTreeMap::new(),
        }
    }

    /// The value for `key`, which becomes the most recently used one.
    pub(crate) fn get(&mut self, key: &K) -> Option<V> {
        let entry = self.entries.get_mut(key)?;
        self.clock += 1;
        if let Some(key) = self.uses.remove(&entry.last_use) {
            self.uses.insert(self.clock, key);
        }
        entry.last_use = self.clock;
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
            },
        );
        self.bytes = self.bytes.saturating_add(bytes);
        while self.bytes > self.budget && self.entries.len() > 1 {
            let Some((_, oldest)) = self.uses.pop_first() else {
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

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inserting_past_the_budget_drops_the_least_recently_used() {
        let mut cache = ByteLru::new(100);
        cache.insert("a", 1, 40);
        cache.insert("b", 2, 40);
        assert_eq!(cache.get(&"a"), Some(1));
        cache.insert("c", 3, 40);
        assert_eq!(cache.get(&"b"), None);
        assert_eq!(cache.get(&"a"), Some(1));
        assert_eq!(cache.get(&"c"), Some(3));
        assert_eq!((cache.bytes(), cache.len(), cache.uses.len()), (80, 2, 2));
    }

    #[test]
    fn replacing_a_value_counts_it_once() {
        let mut cache = ByteLru::new(100);
        cache.insert("a", 1, 60);
        cache.insert("a", 2, 70);
        assert_eq!(cache.get(&"a"), Some(2));
        assert_eq!((cache.bytes(), cache.len(), cache.uses.len()), (70, 1, 1));
    }

    #[test]
    fn a_value_over_the_budget_stays_until_the_next_one() {
        let mut cache = ByteLru::new(100);
        cache.insert("a", 1, 10);
        cache.insert("huge", 2, 500);
        assert_eq!(cache.get(&"a"), None);
        assert_eq!(cache.get(&"huge"), Some(2));
        cache.insert("b", 3, 10);
        assert_eq!(cache.get(&"huge"), None);
        assert_eq!((cache.bytes(), cache.len()), (10, 1));
    }
}
