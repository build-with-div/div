//! The choice among the faces that Fontconfig has for a family name.
//!
//! Fontconfig's rules can add other families to a name, as they do for
//! `monospace`. The font manager then returns the faces of all of them in the
//! order of the font list, which says nothing about preference. It also
//! returns fonts that are no sfnt files, such as Type 1. Those have no tables
//! for shaping and metrics, and Chrome draws no text with them.
//!
//! So a name stands for one family: of those with an sfnt face, the one that
//! Fontconfig ranks first.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use skia_safe::{FontMgr, FontStyle, FontStyleSet, Typeface};

use super::InstalledFamily;

#[path = "fontconfig_rank.rs"]
mod fontconfig_rank;
use fontconfig_rank::{families_with_character, fonts_if_alone, rank};

#[cfg(test)]
#[path = "linux_faces_tests.rs"]
mod tests;

const MAX_NAMES: usize = 256;
const MAX_NAME_BYTES: usize = 1024;

/// Whether the face comes from an sfnt file.
pub(super) fn has_tables(face: &Typeface) -> bool {
    face.count_tables() != 0
}

/// The choice for each name asked for. It depends on the installed fonts
/// alone, and those of a font manager don't change.
#[derive(Default)]
pub(super) struct Choices(Mutex<HashMap<Box<str>, Choice>>);

#[derive(Debug, Clone)]
enum Choice {
    /// No face can be used.
    None,
    /// Every face that the font manager has for this name, which is the
    /// chosen family's own. That spares it the files of the other families.
    All(Arc<str>),
    /// Some of them.
    Some(Arc<str>, Arc<UsableFaces>),
}

impl Choices {
    pub(super) fn find(&self, fonts: &FontMgr, name: &str) -> Option<InstalledFamily> {
        let mut choices = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let (query, usable) = match choices.get(name) {
            None => {
                let (choice, family) = choose(fonts, name);
                if name.len() <= MAX_NAME_BYTES {
                    if choices.len() >= MAX_NAMES {
                        choices.clear();
                    }
                    choices.insert(name.into(), choice);
                }
                return family;
            }
            Some(Choice::None) => return None,
            Some(Choice::All(query)) => (Arc::clone(query), None),
            Some(Choice::Some(query, usable)) => (Arc::clone(query), Some(Arc::clone(usable))),
        };
        drop(choices);
        let mut family = InstalledFamily::all(fonts, &query)?;
        if let Some(usable) = usable {
            // Another number means that a file has gone since.
            family.usable = Some(if family.count == usable.count {
                usable
            } else {
                Arc::new(UsableFaces::of(&mut family, &query)?)
            });
        }
        Some(family)
    }
}

fn choose(fonts: &FontMgr, name: &str) -> (Choice, Option<InstalledFamily>) {
    // What Fontconfig has no font for is the font manager's to answer.
    let Some(ranking) = rank(name) else {
        return (Choice::All(name.into()), InstalledFamily::all(fonts, name));
    };
    if ranking.alone.is_some() {
        let family = InstalledFamily::all(fonts, name);
        if family.as_ref().map(|family| family.count) == ranking.alone {
            return (Choice::All(name.into()), family);
        }
    }
    // The font manager may have no face of a family, for example because its
    // files cannot be read. Then the next one has its turn.
    for own_name in &ranking.families {
        let Some(mut family) = InstalledFamily::all(fonts, own_name) else {
            continue;
        };
        let query = Arc::from(own_name.as_str());
        if fonts_if_alone(own_name) == Some(family.count) {
            return (Choice::All(query), Some(family));
        }
        if let Some(usable) = UsableFaces::of(&mut family, own_name).map(Arc::new) {
            family.usable = Some(Arc::clone(&usable));
            return (Choice::Some(query, usable), Some(family));
        }
    }
    (Choice::None, None)
}

/// The best sfnt face with a glyph for `character`.
pub(super) fn face_for_character(
    fonts: &FontMgr,
    family: &str,
    style: FontStyle,
    locales: &[&str],
    character: char,
) -> Option<Typeface> {
    families_with_character(character, family, style, locales)
        .iter()
        .find_map(|name| {
            let InstalledFamily {
                mut styles, count, ..
            } = InstalledFamily::all(fonts, name)?;
            // Not every face of the family needs to have the glyph.
            (0..count)
                .filter_map(|index| {
                    let face = styles.new_typeface(index)?;
                    let suits = has_tables(&face)
                        && has_name(&face, name)
                        && face.unichar_to_glyph(character as i32) != 0;
                    suits.then(|| (distance(style, styles.style(index).0), face))
                })
                .min_by_key(|(distance, _)| *distance)
                .map(|(_, face)| face)
        })
}

/// The faces to use where the font manager also returns others.
#[derive(Debug)]
pub(super) struct UsableFaces {
    /// How many faces the font manager returned, usable or not.
    count: usize,
    /// The usable ones.
    indices: Vec<usize>,
    /// The name that tells them from other sfnt faces.
    name: Option<String>,
}

impl UsableFaces {
    /// The faces of `family` that have this name themselves, and not only by
    /// a rule. `None` if there is none. This opens the file of each face.
    fn of(family: &mut InstalledFamily, name: &str) -> Option<Self> {
        let faces: Vec<(usize, bool)> = (0..family.count)
            .filter_map(|index| {
                let face = family.styles.new_typeface(index)?;
                has_tables(&face).then(|| (index, has_name(&face, name)))
            })
            .collect();
        // A rule can also rename a font, and then no file has the name.
        let named = faces.iter().any(|(_, named)| *named);
        let indices: Vec<usize> = faces
            .into_iter()
            .filter_map(|(index, has_name)| (has_name || !named).then_some(index))
            .collect();
        (!indices.is_empty()).then(|| Self {
            count: family.count,
            indices,
            name: named.then(|| name.to_owned()),
        })
    }

    pub(super) fn select(&self, styles: &mut FontStyleSet, style: FontStyle) -> Option<Typeface> {
        self.indices
            .iter()
            .find(|&&index| styles.style(index).0 == style)
            .and_then(|&index| styles.new_typeface(index))
            .or_else(|| self.closest(styles, style))
    }

    pub(super) fn closest(&self, styles: &mut FontStyleSet, style: FontStyle) -> Option<Typeface> {
        if let [only] = self.indices[..] {
            return styles.new_typeface(only);
        }
        // This compares the styles of the other faces too.
        styles
            .match_style(style)
            .filter(|face| {
                let name = self.name.as_deref();
                has_tables(face) && name.is_none_or(|name| has_name(face, name))
            })
            .or_else(|| {
                let nearest = self
                    .indices
                    .iter()
                    .min_by_key(|&&index| distance(style, styles.style(index).0))?;
                styles.new_typeface(*nearest)
            })
    }
}

/// Whether one of the face's family names is this one, whatever the case.
fn has_name(face: &Typeface, name: &str) -> bool {
    let name = name.to_lowercase();
    face.family_name().to_lowercase() == name
        || face
            .new_family_name_iterator()
            .any(|own| own.string.to_lowercase() == name)
}

/// How far two styles are apart: slant counts first, then weight, then width.
fn distance(wanted: FontStyle, face: FontStyle) -> (i32, i32, i32) {
    let wanted = fontconfig_rank::Style::new(wanted);
    let face = fontconfig_rank::Style::new(face);
    (
        (wanted.slant - face.slant).abs(),
        (wanted.weight - face.weight).abs(),
        (wanted.width - face.width).abs(),
    )
}
