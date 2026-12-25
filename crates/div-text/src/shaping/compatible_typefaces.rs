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
//! - **Value:** the hinted path of every glyph drawn so far, and one typeface
//!   per distinct glyph set, so a run always gets the same typeface object
//!   for the same glyphs; a run with other glyphs gets its own, and never
//!   changes the typeface of an earlier one.
//! - **Eviction:** least recently used, at most [`ENTRY_CAPACITY`] fonts; a
//!   font restarts when it holds [`GLYPH_CAPACITY`] paths or
//!   [`SET_CAPACITY`] glyph sets.
//! - **Lifetime:** the last font client releases every entry
//!   (`FontCacheLifetime`).

use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, OnceLock};

use skia_safe::{utils::CustomTypefaceBuilder, FontMetrics, Path, Typeface};

/// Most fonts the cache keeps.
pub(crate) const ENTRY_CAPACITY: usize = 64;
/// Most glyph paths one font keeps before it restarts.
pub(crate) const GLYPH_CAPACITY: usize = 4096;
/// Most glyph sets (typefaces) one font keeps before it restarts.
pub(crate) const SET_CAPACITY: usize = 1024;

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
struct Entry {
    paths: BTreeMap<u16, Path>,
    typefaces: HashMap<Vec<u16>, Typeface>,
}

#[derive(Default)]
struct Cache {
    // Least recently used first.
    entries: Vec<(CompatibleKey, Entry)>,
}

static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();

fn cache() -> &'static Mutex<Cache> {
    CACHE.get_or_init(Mutex::default)
}

/// The typeface drawing exactly `glyphs` of the font `key` names. `outline`
/// returns the hinted paths of the glyphs it is given, which are the ones the
/// cache does not hold yet; `None` if any glyph has no outline.
pub(crate) fn compatible_typeface(
    key: CompatibleKey,
    glyphs: &[u16],
    outline: impl FnOnce(&[u16]) -> Option<Vec<(u16, Path)>>,
) -> Option<Typeface> {
    let mut set = glyphs.to_vec();
    set.sort_unstable();
    set.dedup();
    let mut cache = cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let index = match cache.entries.iter().position(|(k, _)| *k == key) {
        Some(index) => index,
        None => {
            if cache.entries.len() >= ENTRY_CAPACITY {
                cache.entries.remove(0);
            }
            cache.entries.push((key, Entry::default()));
            cache.entries.len() - 1
        }
    };
    let item = cache.entries.remove(index);
    cache.entries.push(item);
    let entry = &mut cache.entries.last_mut()?.1;
    if let Some(typeface) = entry.typefaces.get(&set) {
        return Some(typeface.clone());
    }
    let missing: Vec<u16> = set
        .iter()
        .copied()
        .filter(|glyph| !entry.paths.contains_key(glyph))
        .collect();
    if entry.paths.len() + missing.len() > GLYPH_CAPACITY || entry.typefaces.len() >= SET_CAPACITY {
        *entry = Entry::default();
    }
    let missing: Vec<u16> = set
        .iter()
        .copied()
        .filter(|glyph| !entry.paths.contains_key(glyph))
        .collect();
    if !missing.is_empty() {
        for (glyph, path) in outline(&missing)? {
            entry.paths.insert(glyph, path);
        }
    }
    let mut builder = CustomTypefaceBuilder::new();
    builder.set_metrics(&FontMetrics::default(), 1.0);
    for glyph in &set {
        builder.set_glyph(*glyph, 0.0, entry.paths.get(glyph)?);
    }
    let typeface = builder.detach()?;
    entry.typefaces.insert(set, typeface.clone());
    Some(typeface)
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
