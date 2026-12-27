//! Storage for the reactive runtime: slots reused after they are freed, named
//! by keys that are never reused.

/// Names one value in an [`Arena`]. The serial number is unique in the
/// runtime and grows with every value created, so a key whose value was freed
/// never names a later one, and keys sort in creation order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub(crate) struct Key {
    serial: u64,
    index: u32,
}

impl Key {
    /// A key that never names a value: serial numbers start at 1.
    pub(super) const DEAD: Self = Self {
        serial: 0,
        index: 0,
    };
}

pub(crate) struct Arena<T> {
    slots: Vec<Option<(u64, T)>>,
    free: Vec<u32>,
}

impl<T> Arena<T> {
    pub(super) const fn new() -> Self {
        Self {
            slots: Vec::new(),
            free: Vec::new(),
        }
    }

    /// Store `value` under `serial`, which no other value may have.
    pub(super) fn insert(&mut self, serial: u64, value: T) -> Key {
        let index = self.free.pop().unwrap_or_else(|| {
            self.slots.push(None);
            u32::try_from(self.slots.len() - 1).expect("fewer than 2^32 live reactive values")
        });
        self.slots[index as usize] = Some((serial, value));
        Key { serial, index }
    }

    pub(super) fn get(&self, key: Key) -> Option<&T> {
        match self.slots.get(key.index as usize)? {
            Some((serial, value)) if *serial == key.serial => Some(value),
            _ => None,
        }
    }

    pub(super) fn get_mut(&mut self, key: Key) -> Option<&mut T> {
        match self.slots.get_mut(key.index as usize)? {
            Some((serial, value)) if *serial == key.serial => Some(value),
            _ => None,
        }
    }

    /// Free the slot and return its value, for the caller to drop.
    pub(super) fn remove(&mut self, key: Key) -> Option<T> {
        self.get(key)?;
        self.free.push(key.index);
        self.slots[key.index as usize]
            .take()
            .map(|(_, value)| value)
    }

    /// The values that are alive, with their keys, in no particular order.
    pub(super) fn iter(&self) -> impl Iterator<Item = (Key, &T)> {
        self.slots.iter().zip(0..).filter_map(|(slot, index)| {
            let (serial, value) = slot.as_ref()?;
            let serial = *serial;
            Some((Key { serial, index }, value))
        })
    }

    /// How many values are alive.
    pub(super) fn len(&self) -> usize {
        self.slots.len() - self.free.len()
    }
}
