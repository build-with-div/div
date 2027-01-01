//! Storage for the reactive runtime: slots reused after they are freed, named
//! by keys that are never reused.

use std::num::NonZeroU32;

/// Names one value in an [`Arena`]. The serial number is unique in the
/// runtime and grows with every value created, so a key whose value was freed
/// never names a later one, and keys sort in creation order.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Key {
    // Put the high word first to preserve creation order. The
    // complete serial and the index fit in three aligned words,
    // including inside lists and pairs of readers.
    high: u32,
    low: u32,
    // A one-based index leaves zero for Option<Key>::None. Keep
    // indices zero-based at the arena boundary and in diagnostics.
    position: NonZeroU32,
}

impl Ord for Key {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.serial()
            .cmp(&other.serial())
            .then_with(|| self.position.cmp(&other.position))
    }
}

impl PartialOrd for Key {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Key")
            .field("serial", &self.serial())
            .field("index", &self.index())
            .finish()
    }
}

impl std::hash::Hash for Key {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.serial().hash(state);
        self.index().hash(state);
    }
}

impl Key {
    /// A key that never names a value: serial numbers start at 1.
    pub(super) const DEAD: Self = Self {
        high: 0,
        low: 0,
        position: NonZeroU32::MIN,
    };

    fn new(serial: u64, index: u32) -> Self {
        Self {
            high: (serial >> 32) as u32,
            low: serial as u32,
            position: NonZeroU32::new(index.wrapping_add(1))
                .expect("fewer than 2^32 live reactive values"),
        }
    }

    fn serial(self) -> u64 {
        (u64::from(self.high) << 32) | u64::from(self.low)
    }

    fn index(self) -> u32 {
        self.position.get() - 1
    }
}

// Keep the original indices and the reuse order. After a large view
// goes away, a later surviving signal should only pin its own page.
// Hold one vacant page for short-lived effect runs. Even if the next
// available index is in the middle of the arena, repeating a run there
// need not allocate and free a whole page each time.
const PAGE: usize = 128;
type Slot<T> = Option<(u64, T)>;

struct Page<T> {
    slots: Vec<Slot<T>>,
    live: usize,
}

pub(crate) struct Arena<T> {
    pages: Vec<Page<T>>,
    free: Vec<u32>,
    next: u32,
    vacant: Option<usize>,
}

impl<T> Arena<T> {
    pub(super) const fn new() -> Self {
        Self {
            pages: Vec::new(),
            free: Vec::new(),
            next: 0,
            vacant: None,
        }
    }

    #[cold]
    fn new_page(&mut self, index: u32) {
        debug_assert_eq!(index as usize / PAGE, self.pages.len());
        // Grow the first page with the application. Once the arena
        // spans pages, allocate subsequent pages just once.
        let slots = if index == 0 {
            Vec::new()
        } else {
            Vec::with_capacity(PAGE)
        };
        self.pages.push(Page { slots, live: 0 });
    }

    #[cold]
    fn retire_page(&mut self, index: usize) {
        let number = index / PAGE;
        if let Some(old) = self.vacant.replace(number) {
            if old != number && self.pages[old].live == 0 {
                self.pages[old].slots = Vec::new();
            }
        }
    }

    pub(super) fn reserve_removals(&mut self, additional: usize) {
        self.free.reserve(additional);
    }

    /// Store `value` under `serial`, which no other value may have.
    pub(super) fn insert(&mut self, serial: u64, value: T) -> Key {
        let index = if let Some(index) = self.free.pop() {
            index
        } else {
            let index = self.next;
            self.next = index
                .checked_add(1)
                .expect("fewer than 2^32 live reactive values");
            if (index as usize).is_multiple_of(PAGE) {
                self.new_page(index);
            }
            index
        };
        let page = &mut self.pages[index as usize / PAGE];
        let local = index as usize % PAGE;
        if local == page.slots.len() {
            page.slots.push(Some((serial, value)));
        } else {
            if local > page.slots.len() {
                // An interior page was dropped. All its slots were free.
                page.slots.resize_with(PAGE, || None);
            }
            debug_assert!(page.slots[local].is_none());
            page.slots[local] = Some((serial, value));
        }
        page.live += 1;
        Key::new(serial, index)
    }

    pub(super) fn get(&self, key: Key) -> Option<&T> {
        let index = key.index() as usize;
        let page = self.pages.get(index / PAGE)?;
        let (serial, value) = page.slots.get(index % PAGE)?.as_ref()?;
        (*serial == key.serial()).then_some(value)
    }

    pub(super) fn get_mut(&mut self, key: Key) -> Option<&mut T> {
        let index = key.index() as usize;
        let page = self.pages.get_mut(index / PAGE)?;
        let (serial, value) = page.slots.get_mut(index % PAGE)?.as_mut()?;
        (*serial == key.serial()).then_some(value)
    }

    /// Free the slot and return its value, for the caller to drop.
    pub(super) fn remove(&mut self, key: Key) -> Option<T> {
        let index = key.index() as usize;
        let page = self.pages.get_mut(index / PAGE)?;
        let slot = page.slots.get_mut(index % PAGE)?;
        if slot.as_ref()?.0 != key.serial() {
            return None;
        }
        let (_, value) = slot.take()?;
        page.live -= 1;
        if page.live == 0 {
            self.retire_page(index);
        }
        self.free.push(index as u32);
        if self.next as usize > PAGE && self.free.len() == self.next as usize {
            *self = Self::new();
        }
        Some(value)
    }

    /// The values that are alive, with their keys, in no particular order.
    pub(super) fn iter(&self) -> impl Iterator<Item = (Key, &T)> {
        self.pages.iter().enumerate().flat_map(|(p, page)| {
            page.slots.iter().enumerate().filter_map(move |(i, slot)| {
                let (serial, value) = slot.as_ref()?;
                Some((Key::new(*serial, (p * PAGE + i) as u32), value))
            })
        })
    }

    /// How many values are alive.
    pub(super) fn len(&self) -> usize {
        self.next as usize - self.free.len()
    }
}

#[test]
fn a_later_owner_allows_whole_pages_to_be_released() {
    let mut arena = Arena::new();
    let keys: Vec<_> = (1..=PAGE * 3 + 1)
        .map(|i| arena.insert(i as u64, i))
        .collect();
    for &key in keys[..3 * PAGE].iter().rev() {
        assert!(arena.remove(key).is_some());
        assert!(arena.get_mut(key).is_none());
    }
    assert_eq!(
        arena.pages[..3]
            .iter()
            .filter(|p| p.slots.capacity() == 0)
            .count(),
        2
    );
    // The most recently vacated slot can serve transient runs again.
    let capacity = arena.pages[0].slots.capacity();
    assert!(capacity > 0);
    for i in 0..128 {
        let temporary = arena.insert(9000 + i, 0);
        assert_eq!(arena.remove(temporary), Some(0));
        assert_eq!(arena.pages[0].slots.capacity(), capacity);
    }
    assert_eq!(arena.len(), 1);
    let last = keys[3 * PAGE];
    assert_eq!(arena.get(last), Some(&(3 * PAGE + 1)));
    let new: Vec<_> = (1..=PAGE * 3)
        .map(|i| arena.insert(10000 + i as u64, i * 2))
        .collect();
    for (&old, &current) in keys.iter().zip(&new) {
        assert_eq!(old.index(), current.index());
        assert!(arena.remove(old).is_none());
        assert!(arena.get(old).is_none());
        *arena.get_mut(current).unwrap() += 1;
    }
    assert_eq!(arena.iter().count(), keys.len());
    for (i, &key) in new.iter().enumerate() {
        assert_eq!(arena.remove(key), Some((i + 1) * 2 + 1));
    }
    assert_eq!(arena.remove(last), Some(3 * PAGE + 1));
    assert_eq!(arena.pages.capacity(), 0);
    assert_eq!(arena.free.capacity(), 0);
    let first = arena.insert(30000, 4);
    assert!(arena.get(keys[0]).is_none());
    assert_eq!(arena.get(first), Some(&4));
}
#[test]
fn the_empty_key_needs_no_extra_word() {
    assert_eq!(size_of::<Option<Key>>(), size_of::<Key>());
    for index in [0, 1, u32::MAX - 1] {
        let key = Key::new(42, index);
        assert_eq!(key.index(), index);
        assert!(key > Key::DEAD);
        assert_eq!(
            format!("{key:?}"),
            format!("Key {{ serial: 42, index: {index} }}")
        );
    }
}

#[test]
fn released_pages_can_be_reused_out_of_order() {
    // Keep one owner in the middle and free both sides, including
    // a partially used final page. Mix removals from all five pages.
    let mut arena = Arena::new();
    let n = PAGE * 5 - 7;
    let retained = 2 * PAGE + 1;
    let keys: Vec<_> = (0..n).map(|i| arena.insert(1 + i as u64, i)).collect();
    let mut order: Vec<_> = (0..n).filter(|i| *i != retained).collect();
    order.sort_by_key(|&i| ((i * 37) % (PAGE * 5), i));
    for &i in &order {
        assert_eq!(arena.remove(keys[i]), Some(i));
        assert_eq!(arena.remove(keys[i]), None);
    }
    assert_eq!(arena.len(), 1);
    assert_eq!(
        arena.iter().collect::<Vec<_>>(),
        [(keys[retained], &retained)]
    );
    for &i in order.iter().rev() {
        let fresh = arena.insert((n + 1 + i) as u64, 2 * i);
        assert_eq!(fresh.index(), keys[i].index());
        assert!(arena.get_mut(keys[i]).is_none());
        assert!(arena.remove(keys[i]).is_none());
        assert_eq!(arena.get(fresh), Some(&(2 * i)));
    }
    assert_eq!(arena.len(), n);
    for (key, value) in arena.iter() {
        let i = key.index() as usize;
        assert_eq!(*value, if i == retained { i } else { i * 2 });
    }
}

#[test]
fn keys_keep_the_whole_serial_and_its_sort_order() {
    use std::hash::{DefaultHasher, Hash, Hasher};
    assert_eq!(size_of::<Key>(), 3 * size_of::<u32>());
    let serials = [
        1,
        u64::from(u32::MAX),
        1 << 32,
        (1 << 32) + 1,
        1 << 63,
        u64::MAX,
    ];
    let mut previous = Key::DEAD;
    for serial in serials {
        let key = Key::new(serial, 9);
        assert_eq!(key.serial(), serial);
        assert!(key > previous);
        let mut actual = DefaultHasher::new();
        key.hash(&mut actual);
        let mut expected = DefaultHasher::new();
        serial.hash(&mut expected);
        9u32.hash(&mut expected);
        assert_eq!(actual.finish(), expected.finish());
        previous = key;
    }
    let mut arena = Arena::new();
    let old = arena.insert(1, 3);
    assert_eq!(arena.remove(old), Some(3));
    let next = arena.insert((1 << 32) + 1, 7);
    assert_eq!(old.index(), next.index());
    assert!(arena.get(old).is_none());
    assert!(arena.remove(old).is_none());
    assert_eq!(arena.get(next), Some(&7));
}
