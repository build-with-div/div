//! Reads operations and their arguments from a fuzzer's bytes.

use std::borrow::Cow;

/// The bytes that are left. Reading past the end gives zeros, so a shortened
/// input keeps the meaning of what remains.
pub struct Input<'a> {
    bytes: &'a [u8],
}

impl<'a> Input<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    pub fn byte(&mut self) -> u8 {
        let Some((first, rest)) = self.bytes.split_first() else {
            return 0;
        };
        self.bytes = rest;
        *first
    }

    /// An index below `count`, which is at least 1.
    pub fn index(&mut self, count: usize) -> usize {
        usize::from(self.byte()) % count
    }

    pub fn pick<T: Copy>(&mut self, choices: &[T]) -> T {
        choices[self.index(choices.len())]
    }

    pub fn flag(&mut self) -> bool {
        self.byte() & 1 == 1
    }

    /// A coordinate a little outside a small viewport at most.
    pub fn coordinate(&mut self) -> f32 {
        f32::from(self.byte()) - 32.0
    }

    /// Up to `max` bytes of text, with what is not UTF-8 replaced.
    pub fn text(&mut self, max: usize) -> Cow<'a, str> {
        let length = self.index(max + 1).min(self.bytes.len());
        let (text, rest) = self.bytes.split_at(length);
        self.bytes = rest;
        String::from_utf8_lossy(text)
    }
}

/// The input as text, or nothing for an input that is not UTF-8: the parsers
/// take `&str`, so other bytes cannot reach them.
pub fn utf8(data: &[u8]) -> Option<&str> {
    std::str::from_utf8(data).ok()
}
