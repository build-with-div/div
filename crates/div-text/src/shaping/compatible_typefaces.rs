//! A process cache of the custom typefaces that draw hinted outlines for
//! system faces on Linux (native controls, author LCD and aliased strikes,
//! embedded documents; see `fontations_compatible_font`).
//!
//! Building a custom typeface gives it a new Skia typeface id. Without a
//! cache every run of every recording got a new typeface, so the same text
//! drawn the same way had a new identity in each frame: its text blob's
//! fingerprint changed, which damaged it and made recording reuse (RFC 0006
//! A4) see a difference where there was none. It also read the whole font
//! file and set up hinting again for every run.
//!
//! - **Key:** the resolved typeface's Skia id, its variation design
//!   coordinates, the text size and the hinting kind.
//! - **Value:** the [`GlyphTypefaces`] of the font, so a run always gets the
//!   same typeface object for the same glyphs, and never changes the typeface
//!   of an earlier one.
//! - **Eviction:** least recently used, at most [`ENTRY_CAPACITY`] fonts and
//!   [`BYTE_LIMIT`](super::glyph_typefaces::BYTE_LIMIT) estimated bytes.
//! - **Lifetime:** the last font client releases every entry
//!   (`FontCacheLifetime`).

use std::sync::{Mutex, OnceLock};

use skia_safe::{Path, Typeface};

use super::glyph_typefaces::{trim, GlyphTypefaces};

/// Most fonts the cache keeps.
pub(crate) const ENTRY_CAPACITY: usize = 64;

/// How the outlines of a font are hinted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum HintingKind {
    /// Light auto-hinting (native controls, author LCD, embedded documents).
    Light,
    /// Strong hinting (aliased strikes).
    Strong,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct CompatibleKey {
    pub(crate) typeface: u32,
    pub(crate) coordinates: Vec<(u32, u32)>,
    pub(crate) size_bits: u32,
    pub(crate) hinting: HintingKind,
}

#[derive(Default)]
struct Cache {
    // Least recently used first.
    entries: Vec<(CompatibleKey, GlyphTypefaces)>,
}

static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();

fn cache() -> &'static Mutex<Cache> {
    CACHE.get_or_init(Mutex::default)
}

/// The typeface drawing `glyphs` of the font `key` names. `outline`
/// returns the hinted paths of the glyphs it is given, which are the ones the
/// cache does not hold yet; `None` if any glyph has no outline.
pub(crate) fn compatible_typeface(
    key: CompatibleKey,
    glyphs: &[u16],
    outline: impl FnOnce(&[u16]) -> Option<Vec<(u16, Path)>>,
) -> Option<Typeface> {
    let mut cache = cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let index = match cache.entries.iter().position(|(k, _)| *k == key) {
        Some(index) => index,
        None => {
            if cache.entries.len() >= ENTRY_CAPACITY {
                cache.entries.remove(0);
            }
            cache.entries.push((key, GlyphTypefaces::default()));
            cache.entries.len() - 1
        }
    };
    let item = cache.entries.remove(index);
    cache.entries.push(item);
    let typeface = cache.entries.last_mut()?.1.typeface(glyphs, outline);
    trim(&mut cache.entries, |(_, font)| font.bytes());
    typeface
}

/// Releases every entry. Fonts and text blobs already built keep their own
/// reference to their typeface.
pub(crate) fn release_compatible_typefaces() {
    let Some(cache) = CACHE.get() else {
        return;
    };
    let retired = std::mem::take(
        &mut *cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()),
    );
    // Destroyed after the cache's lock is released.
    drop(retired);
}
