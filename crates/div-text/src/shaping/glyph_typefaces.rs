//! The custom typefaces that draw one font's glyph outlines.
//!
//! A custom typeface can't gain glyphs, and each new one has a new Skia
//! typeface id: it misses Skia's glyph cache and gives a text blob a new
//! fingerprint. [`GlyphTypefaces`] therefore builds a typeface only for a
//! glyph no earlier one draws, with every glyph drawn so far, and remembers
//! which typeface each glyph set got. The same glyphs keep the same typeface
//! object, also after other text made a larger one.
//!
//! Skia keeps a record for every glyph id up to a typeface's highest one, so
//! a typeface with one glyph of a large font is not small. The estimated
//! bytes are bounded by [`BYTE_LIMIT`].

use std::collections::{BTreeMap, HashMap};

use skia_safe::{utils::CustomTypefaceBuilder, FontMetrics, Path, Typeface};

/// Most glyph paths one font keeps before it restarts.
pub(crate) const GLYPH_CAPACITY: usize = 4096;
/// Most glyph sets one font remembers the typeface of.
const SET_CAPACITY: usize = 1024;
/// Most estimated bytes a cache of these fonts keeps.
pub(crate) const BYTE_LIMIT: usize = 32 * 1024 * 1024;
/// The size of the record a custom typeface keeps for each glyph id.
const GLYPH_RECORD_BYTES: usize = 48;

#[derive(Default)]
pub(crate) struct GlyphTypefaces {
    paths: BTreeMap<u16, Path>,
    /// Draws every glyph in `paths`.
    newest: Option<Typeface>,
    by_set: HashMap<Vec<u16>, Typeface>,
    path_bytes: usize,
    /// The typefaces `newest` and `by_set` hold, each counted once.
    typeface_bytes: usize,
}

impl GlyphTypefaces {
    /// The typeface that draws `glyphs`. `outline` returns the paths of the
    /// glyphs it is given, which are the ones not drawn before; `None` if any
    /// glyph has no outline.
    pub(crate) fn typeface(
        &mut self,
        glyphs: &[u16],
        outline: impl FnOnce(&[u16]) -> Option<Vec<(u16, Path)>>,
    ) -> Option<Typeface> {
        let mut set = glyphs.to_vec();
        set.sort_unstable();
        set.dedup();
        if let Some(typeface) = self.by_set.get(&set) {
            return Some(typeface.clone());
        }
        let mut missing = self.missing(&set);
        if self.paths.len() + missing.len() > GLYPH_CAPACITY {
            *self = Self::default();
            missing.clone_from(&set);
        }
        if self.by_set.len() >= SET_CAPACITY {
            self.keep_only_newest();
        }
        let typeface = match &self.newest {
            Some(newest) if missing.is_empty() => newest.clone(),
            _ => self.grow(outline(&missing)?)?,
        };
        self.by_set.insert(set, typeface.clone());
        Some(typeface)
    }

    fn missing(&self, set: &[u16]) -> Vec<u16> {
        set.iter()
            .copied()
            .filter(|glyph| !self.paths.contains_key(glyph))
            .collect()
    }

    fn grow(&mut self, outlines: Vec<(u16, Path)>) -> Option<Typeface> {
        for (glyph, path) in outlines {
            self.path_bytes += path.approximate_bytes_used();
            self.paths.insert(glyph, path);
        }
        // Until the new typeface exists, none draws every path.
        self.newest = None;
        let mut builder = CustomTypefaceBuilder::new();
        builder.set_metrics(&FontMetrics::default(), 1.0);
        for (glyph, path) in &self.paths {
            builder.set_glyph(*glyph, 0.0, path);
        }
        let typeface = builder.detach()?;
        self.typeface_bytes += self.newest_bytes();
        self.newest = Some(typeface.clone());
        if self.bytes() > BYTE_LIMIT {
            self.keep_only_newest();
        }
        Some(typeface)
    }

    fn newest_bytes(&self) -> usize {
        self.paths
            .last_key_value()
            .map_or(0, |(highest, _)| usize::from(*highest) + 1)
            * GLYPH_RECORD_BYTES
    }

    /// Drops the older typefaces. The newest draws their glyphs too, so their
    /// glyph sets move to it once and then stay.
    fn keep_only_newest(&mut self) {
        self.by_set.clear();
        self.typeface_bytes = if self.newest.is_some() {
            self.newest_bytes()
        } else {
            0
        };
    }

    /// The estimated bytes of the paths and typefaces kept.
    pub(crate) fn bytes(&self) -> usize {
        self.path_bytes + self.typeface_bytes
    }

    /// How many glyphs the newest typeface draws.
    #[cfg(test)]
    pub(crate) fn glyph_count(&self) -> usize {
        self.paths.len()
    }
}

/// Drops the least recently used of `entries`, which come first, until the
/// rest are within [`BYTE_LIMIT`]. The last one always stays.
pub(crate) fn trim<T>(entries: &mut Vec<T>, bytes: impl Fn(&T) -> usize) {
    let mut total: usize = entries.iter().map(&bytes).sum();
    let mut dropped = 0;
    while total > BYTE_LIMIT && dropped + 1 < entries.len() {
        total -= bytes(&entries[dropped]);
        dropped += 1;
    }
    entries.drain(..dropped);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxes(glyphs: &[u16]) -> Option<Vec<(u16, Path)>> {
        let path = Path::rect(skia_safe::Rect::from_wh(0.5, 0.5), None);
        Some(glyphs.iter().map(|glyph| (*glyph, path.clone())).collect())
    }

    #[test]
    fn a_glyph_set_keeps_its_typeface_while_the_font_grows() {
        let mut font = GlyphTypefaces::default();
        let abc = font.typeface(&[1, 2, 3], boxes).unwrap().unique_id();
        let xyz = font.typeface(&[7, 8, 9], boxes).unwrap().unique_id();
        assert_ne!(abc, xyz);
        let again = font.typeface(&[3, 1, 2, 1], |_| panic!("already drawn"));
        assert_eq!(again.unwrap().unique_id(), abc);
        // New sets of known glyphs share the newest typeface.
        let mixed = font.typeface(&[1, 9], |_| panic!("already drawn"));
        assert_eq!(mixed.unwrap().unique_id(), xyz);
    }

    #[test]
    fn a_glyph_without_an_outline_leaves_nothing_behind() {
        let mut font = GlyphTypefaces::default();
        assert!(font.typeface(&[1, 2], |_| None).is_none());
        let typeface = font.typeface(&[1], boxes).unwrap();
        assert_eq!(font.glyph_count(), 1);
        assert!(skia_safe::Font::from_typeface(typeface, 1.0)
            .get_path(1)
            .is_some_and(|path| !path.is_empty()));
    }

    #[test]
    fn high_glyph_ids_stay_within_the_byte_limit_and_settle() {
        let mut font = GlyphTypefaces::default();
        let mut frame = || -> Vec<_> {
            (0..200)
                .map(|line| {
                    let id = font.typeface(&[20_000 + line], boxes).unwrap().unique_id();
                    assert!(font.bytes() <= BYTE_LIMIT, "line {line}: {}", font.bytes());
                    id
                })
                .collect()
        };
        frame();
        // Lines whose typeface was dropped move to the newest one once.
        let second = frame();
        assert_eq!(second, frame());
    }

    #[test]
    fn trimming_drops_the_least_recently_used_and_keeps_the_last() {
        let mut entries = vec![BYTE_LIMIT / 2, BYTE_LIMIT / 2, 1];
        trim(&mut entries, |bytes| *bytes);
        assert_eq!(entries, [BYTE_LIMIT / 2, 1]);
        let mut entries = vec![1, BYTE_LIMIT + 1];
        trim(&mut entries, |bytes| *bytes);
        assert_eq!(entries, [BYTE_LIMIT + 1]);
    }
}
