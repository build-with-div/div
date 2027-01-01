//! Most bindings read a single signal. Keep that edge inline and
//! continue to order multiple subscribers by creation time.

use std::collections::BTreeSet;

/// A list in insertion order, including the order a computation read
/// its sources. A new empty vector owns no allocation.
#[derive(Clone)]
pub(super) enum Ids<T> {
    One(T),
    Many(Vec<T>),
}

impl<T> Default for Ids<T> {
    fn default() -> Self {
        Self::Many(Vec::new())
    }
}

impl<T: Copy> Ids<T> {
    pub(super) fn push(&mut self, id: T) {
        match self {
            Self::Many(ids) if ids.is_empty() => *self = Self::One(id),
            Self::One(first) => *self = Self::Many(vec![*first, id]),
            Self::Many(ids) => ids.push(id),
        }
    }
}

impl<T> std::ops::Deref for Ids<T> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        match self {
            Self::One(id) => std::slice::from_ref(id),
            Self::Many(ids) => ids,
        }
    }
}

/// The usual zero or one reader fits inside the signal. Allocate
/// room for two on the second subscription. Keep that storage until
/// the last reader leaves so that refreshing either binding is cheap.
#[derive(Default)]
pub(super) enum Ordered<T> {
    #[default]
    Empty,
    One(T),
    Shared(Box<Readers<T>>),
}

pub(super) enum Readers<T> {
    One(T),
    Two([T; 2]),
    Many(BTreeSet<T>),
}

fn pair<T: Ord>(a: T, b: T) -> [T; 2] {
    if a < b {
        [a, b]
    } else {
        [b, a]
    }
}

impl<T: Ord + Copy> Ordered<T> {
    pub(super) fn insert(&mut self, id: T) -> bool {
        match self {
            Self::Empty => *self = Self::One(id),
            Self::One(first) if *first == id => return false,
            Self::One(first) => *self = Self::Shared(Box::new(Readers::Two(pair(*first, id)))),
            Self::Shared(more) => match more.as_mut() {
                Readers::One(first) if *first == id => return false,
                Readers::One(first) => **more = Readers::Two(pair(*first, id)),
                Readers::Two(ids) if ids.contains(&id) => return false,
                Readers::Two([a, b]) => **more = Readers::Many(BTreeSet::from([*a, *b, id])),
                Readers::Many(ids) => return ids.insert(id),
            },
        }
        true
    }

    pub(super) fn remove(&mut self, id: &T) {
        match self {
            Self::One(first) if first == id => *self = Self::Empty,
            Self::Empty | Self::One(_) => (),
            Self::Shared(more) => match more.as_mut() {
                Readers::One(first) if first == id => *self = Self::Empty,
                Readers::Two([a, b]) if a == id => **more = Readers::One(*b),
                Readers::Two([a, b]) if b == id => **more = Readers::One(*a),
                Readers::Many(ids) => {
                    if ids.remove(id) && ids.is_empty() {
                        *self = Self::Empty
                    }
                }
                Readers::One(_) | Readers::Two(_) => (),
            },
        }
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = &T> {
        let (few, rest): (&[T], _) = match self {
            Self::Empty => (&[], None),
            Self::One(first) => (std::slice::from_ref(first), None),
            Self::Shared(more) => match more.as_ref() {
                Readers::One(first) => (std::slice::from_ref(first), None),
                Readers::Two(pair) => (pair, None),
                Readers::Many(ids) => (&[], Some(ids.iter())),
            },
        };
        few.iter().chain(rest.into_iter().flatten())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changing_subscriptions_match_the_ordered_set() {
        let mut seed = 11_u32;
        for range in [1, 2, 3, 13, 127] {
            let mut set = Ordered::default();
            let mut expected = BTreeSet::new();
            for _ in 0..3000 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let id = (seed >> 8) % range;
                if seed & 8 == 0 {
                    assert_eq!(set.insert(id), expected.insert(id))
                } else {
                    set.remove(&id);
                    expected.remove(&id);
                }
                assert!(set.iter().eq(expected.iter()));
            }
        }
    }

    #[test]
    fn ordinary_readers_do_not_pay_for_a_tree() {
        use super::super::EffectId;
        assert!(std::mem::size_of::<Ordered<EffectId>>() <= 16);
    }

    #[test]
    fn two_bindings_can_resubscribe_in_either_order() {
        for pair in [[5, 2], [2, 5]] {
            let mut set = Ordered::default();
            for id in pair {
                assert!(set.insert(id));
                assert!(!set.insert(id));
            }
            for id in [2, 5, 2] {
                set.remove(&8);
                assert_eq!(set.iter().copied().collect::<Vec<_>>(), [2, 5]);
                set.remove(&id);
                assert_eq!(set.iter().copied().collect::<Vec<_>>(), [7 - id]);
                assert!(!set.insert(7 - id));
                assert!(set.insert(id));
                assert_eq!(set.iter().copied().collect::<Vec<_>>(), [2, 5]);
            }
            set.remove(&2);
            set.remove(&2);
            assert_eq!(set.iter().copied().collect::<Vec<_>>(), [5]);
            set.remove(&5);
            assert!(set.iter().next().is_none());
        }
    }

    #[test]
    fn a_binding_keeps_one_source_and_subscriber_inline() {
        let mut sources = Ids::default();
        let mut watchers = Ordered::default();
        assert!(sources.is_empty() && watchers.iter().next().is_none());
        for id in [5, 5, 2, 9, 2, 4] {
            if watchers.insert(id) {
                sources.push(id);
            }
            if sources.len() == 1 {
                assert!(matches!(watchers, Ordered::One(5)));
                assert!(matches!(sources, Ids::One(5)));
            }
        }
        assert_eq!(&*sources, &[5, 2, 9, 4]);
        assert_eq!(watchers.iter().copied().collect::<Vec<_>>(), [2, 4, 5, 9]);
        for id in [4, 9, 5, 5] {
            watchers.remove(&id);
        }
        assert_eq!(watchers.iter().copied().collect::<Vec<_>>(), [2]);
        assert!(matches!(&watchers, Ordered::Shared(more) if matches!(**more,Readers::Many(_))));
        watchers.remove(&2);
        assert!(watchers.iter().next().is_none());
        assert!(watchers.insert(3));
        assert!(matches!(watchers, Ordered::One(3)));
    }
}
