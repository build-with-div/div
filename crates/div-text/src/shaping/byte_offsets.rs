//! Map UTF-8 byte offsets to scalar indices during shaping and line breaking.

/// A bit marks a continuation byte. Subtract their count from a byte
/// offset to get a character offset, even across a block boundary.
struct Block {
    chars_before: usize,
    continuations: u64,
}

/// Shared with the inline line breaker. It rounds up inside a character,
/// while a glyph cluster belongs to the character at or before its offset.
pub struct ByteOffsets {
    bytes: usize,
    blocks: Box<[Block]>,
}

impl ByteOffsets {
    pub fn new(text: &str) -> Self {
        let bytes = text.len();
        if text.is_ascii() {
            return Self {
                bytes,
                blocks: Box::default(),
            };
        }
        // Include the terminal offset when it starts its own block.
        let mut blocks = Vec::with_capacity(bytes / 64 + 1);
        let mut chars_before = 0;
        for chunk in text.as_bytes().chunks(64) {
            let mut continuations = 0u64;
            for (i, byte) in chunk.iter().enumerate() {
                continuations |= u64::from(byte & 0xc0 == 0x80) << i;
            }
            blocks.push(Block {
                chars_before,
                continuations,
            });
            chars_before += chunk.len() - continuations.count_ones() as usize;
        }
        if bytes.is_multiple_of(64) {
            blocks.push(Block {
                chars_before,
                continuations: 0,
            });
        }
        Self {
            bytes,
            blocks: blocks.into_boxed_slice(),
        }
    }

    /// Index of the character containing this byte. The end maps to
    /// the number of characters. Ignore clusters outside the input.
    #[inline]
    pub(super) fn containing(&self, byte: usize) -> Option<usize> {
        (byte <= self.bytes).then(|| self.index(byte, true))
    }

    /// Index at the first character boundary at or after this byte.
    #[inline]
    pub fn at_or_after(&self, byte: usize) -> usize {
        debug_assert!(
            byte <= self.bytes,
            "ByteToCharMap::get: byte_offset {} out of bounds (len {})",
            byte,
            self.bytes + 1
        );
        self.index(byte.min(self.bytes), false)
    }

    #[inline]
    fn index(&self, byte: usize, include_current: bool) -> usize {
        if self.blocks.is_empty() {
            return byte;
        }
        let block = &self.blocks[byte / 64];
        let local = byte % 64;
        let bit = 1u64 << local;
        let mask = if include_current {
            bit | (bit - 1)
        } else {
            bit - 1
        };
        block.chars_before + local - (block.continuations & mask).count_ones() as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(text: &str) {
        let map = ByteOffsets::new(text);
        let mut chars = 0;
        for (byte, ch) in text.char_indices() {
            assert_eq!(map.containing(byte), Some(chars));
            assert_eq!(map.at_or_after(byte), chars);
            for i in 1..ch.len_utf8() {
                assert_eq!(map.containing(byte + i), Some(chars));
                assert_eq!(map.at_or_after(byte + i), chars + 1);
            }
            chars += 1;
        }
        assert_eq!(map.containing(text.len()), Some(chars));
        assert_eq!(map.at_or_after(text.len()), chars);
        assert_eq!(map.containing(text.len() + 1), None);
    }

    #[test]
    fn utf8_offsets_inside_and_across_blocks() {
        for n in 0..=132 {
            let prefix = "a".repeat(n);
            check(&prefix);
            for tail in ["é", "水", "🦀", "é水🦀", "क्ष\u{0301}ا\u{200d}🏳️"] {
                check(&format!("{prefix}{tail}"));
            }
        }
    }

    #[test]
    fn utf8_offsets_only_store_blocks_for_non_ascii() {
        assert!(ByteOffsets::new(&"a".repeat(8192)).blocks.is_empty());
        let input = "😀".repeat(2048);
        assert_eq!(ByteOffsets::new(&input).blocks.len(), 129);
        check(&input);
    }
}
