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

#[cfg(test)]
#[path = "linux_faces_tests.rs"]
mod tests;

const MAX_NAMES: usize = 256;
const MAX_NAME_BYTES: usize = 1024;

/// Whether the face comes from an sfnt file.
pub(super) fn has_tables(face: &Typeface) -> bool {
    face.count_tables() != 0
}

/// The family of the best sfnt face with a glyph for `character`.
pub(super) fn family_for_character(
    family: &str,
    style: FontStyle,
    locales: &[&str],
    character: char,
) -> Option<String> {
    fontconfig_rank::first_family(family, Some(style), locales, |font| {
        font.has_character(character)
    })
    .into_iter()
    .next()
}

/// The faces to use for a name that also stands for others.
#[derive(Debug, PartialEq)]
pub(super) struct Choice {
    /// The name to ask the font manager for: the chosen family's own, which
    /// spares it the files of the other families.
    query: String,
    /// How many faces it has for that name, usable or not.
    count: usize,
    /// The usable ones. Empty if the name has none.
    faces: Vec<usize>,
    /// The family names of the usable faces.
    families: Vec<String>,
}

/// The choice for each name asked for, `None` where every face can be used.
/// It depends on the installed fonts alone, and a font manager's don't change.
#[derive(Default)]
pub(super) struct Choices(Mutex<HashMap<Box<str>, Option<Arc<Choice>>>>);

impl Choices {
    pub(super) fn find(&self, fonts: &FontMgr, name: &str) -> Option<InstalledFamily> {
        let mut choices = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match choices.get(name) {
            Some(None) => return InstalledFamily::all(fonts, name),
            Some(Some(choice)) if choice.faces.is_empty() => return None,
            Some(Some(choice)) => {
                // Another number means that a file has gone since.
                let family = InstalledFamily::all(fonts, &choice.query)
                    .filter(|family| family.count == choice.count);
                if let Some(family) = family {
                    return Some(InstalledFamily {
                        choice: Some(Arc::clone(choice)),
                        ..family
                    });
                }
            }
            None => {}
        }
        let mut family = InstalledFamily::all(fonts, name)?;
        let choice = choose(fonts, name, &mut family).map(Arc::new);
        if name.len() <= MAX_NAME_BYTES {
            if choices.len() >= MAX_NAMES {
                choices.clear();
            }
            choices.insert(name.into(), choice.clone());
        }
        let Some(choice) = choice else {
            return Some(family);
        };
        if choice.faces.is_empty() {
            return None;
        }
        Some(InstalledFamily {
            choice: Some(Arc::clone(&choice)),
            ..InstalledFamily::all(fonts, &choice.query)?
        })
    }
}

/// `None` if every face of `family` can be used.
fn choose(fonts: &FontMgr, name: &str, family: &mut InstalledFamily) -> Option<Choice> {
    let found = families(family);
    let mut distinct: Vec<&str> = Vec::new();
    for family in found.iter().flatten() {
        if !distinct.contains(&family.as_str()) {
            distinct.push(family);
        }
    }
    let chosen = match distinct[..] {
        [] => Vec::new(),
        [only] => vec![only.to_owned()],
        [first, ..] => {
            let ranked = fontconfig_rank::first_family(name, None, &[], |font| {
                font.names().any(|name| distinct.contains(&name))
            });
            if ranked.is_empty() {
                vec![first.to_owned()]
            } else {
                ranked
            }
        }
    };
    let of_chosen = |found: &[Option<String>]| -> Vec<usize> {
        (0..found.len())
            .filter(|&index| {
                found[index]
                    .as_ref()
                    .is_some_and(|family| chosen.contains(family))
            })
            .collect()
    };
    let faces = of_chosen(&found);
    if faces.len() == found.len() {
        return None;
    }
    if distinct.len() > 1 {
        if let Some(mut own) = InstalledFamily::all(fonts, &chosen[0]) {
            let faces = of_chosen(&families(&mut own));
            if !faces.is_empty() {
                return Some(Choice {
                    query: chosen[0].clone(),
                    count: own.count,
                    faces,
                    families: chosen,
                });
            }
        }
    }
    Some(Choice {
        query: name.to_owned(),
        count: found.len(),
        faces,
        families: chosen,
    })
}

/// The family of each face, `None` for a face that text cannot use.
fn families(family: &mut InstalledFamily) -> Vec<Option<String>> {
    (0..family.count)
        .map(|index| {
            let face = family.styles.new_typeface(index)?;
            has_tables(&face).then(|| face.family_name())
        })
        .collect()
}

impl Choice {
    pub(super) fn select(&self, styles: &mut FontStyleSet, style: FontStyle) -> Option<Typeface> {
        self.faces
            .iter()
            .find(|&&index| styles.style(index).0 == style)
            .and_then(|&index| styles.new_typeface(index))
            .or_else(|| self.closest(styles, style))
    }

    pub(super) fn closest(&self, styles: &mut FontStyleSet, style: FontStyle) -> Option<Typeface> {
        if let [only] = self.faces[..] {
            return styles.new_typeface(only);
        }
        // This compares the styles of the faces left out too.
        styles
            .match_style(style)
            .filter(|face| has_tables(face) && self.families.contains(&face.family_name()))
            .or_else(|| {
                let nearest = self
                    .faces
                    .iter()
                    .min_by_key(|&&index| distance(style, styles.style(index).0))?;
                styles.new_typeface(*nearest)
            })
    }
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
