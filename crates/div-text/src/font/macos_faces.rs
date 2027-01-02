//! Which installed face of a family a style gets on macOS.
//!
//! Chromium 147 does not follow the order of CSS Fonts 4, §5.2 here. In
//! `mac-text-v1/faces.json`, recorded by
//! `tools/qualification/capture_mac_text_oracle.py`, it takes
//!
//! 1. a condensed or an expanded face only if one is asked for, and a normal
//!    one rather than the opposite,
//! 2. an italic one for an italic or an oblique style,
//! 3. a bold one, of 600 or more, for a weight of 600 or more, and only then,
//! 4. and the nearest weight. Of two that are equally near it takes the lighter
//!    below 600 and the heavier from there.
//!
//! It has no weight of 300: a Light face counts as 200, as a Thin one. So a
//! weight of 300 gets the thin face of Helvetica Neue.

use skia_safe::{font_style::Slant, FontStyle, FontStyleSet};

/// The least weight that is bold.
const BOLD: i32 = 600;

/// The weights of Hiragino Sans, `W0` to `W9`.
const HIRAGINO_SANS: [i32; 10] = [100, 200, 200, 300, 400, 500, 600, 700, 800, 900];

/// The index in `styles` of the face for `wanted`. Of two that are equally
/// good it is the lighter by its own weight, then the first.
pub(super) fn select(
    family: &str,
    styles: &mut FontStyleSet,
    count: usize,
    wanted: FontStyle,
) -> Option<usize> {
    let wanted_weight = *wanted.weight();
    (0..count).min_by_key(|&index| {
        let (style, label) = styles.style(index);
        let (weight, bold) = weight_in(family, label.as_deref(), &style, wanted_weight);
        (
            (width_side(&style) - width_side(&wanted)).abs(),
            italic(&style) != italic(&wanted),
            bold != (wanted_weight >= BOLD),
            weight_rank(wanted_weight, weight),
            *style.weight(),
        )
    })
}

/// A face's weight as Chromium counts it, and whether it is bold.
fn weight_in(family: &str, label: Option<&str>, style: &FontStyle, wanted: i32) -> (i32, bool) {
    let weight = match (family, label) {
        ("Hiragino Sans", Some(label)) => hiragino_weight(label),
        // macOS says that it is lighter than the face named UltraLight.
        ("Apple SD Gothic Neo", Some("Thin")) => Some(200),
        _ => None,
    };
    let weight = weight.unwrap_or(match *style.weight() {
        300 => 200,
        other => other,
    });
    // Hiragino Sans W5 is bold, but a weight of exactly 500 gets it.
    let bold = weight >= BOLD || family == "Hiragino Sans" && weight == 500 && wanted != 500;
    (weight, bold)
}

fn hiragino_weight(label: &str) -> Option<i32> {
    let step: usize = label.strip_prefix('W')?.parse().ok()?;
    HIRAGINO_SANS.get(step).copied()
}

/// Condensed is less than normal, and expanded more.
fn width_side(style: &FontStyle) -> i32 {
    const NORMAL: i32 = 5;
    (*style.width() - NORMAL).signum()
}

fn italic(style: &FontStyle) -> bool {
    style.slant() != Slant::Upright
}

/// Lower is better.
fn weight_rank(wanted: i32, weight: i32) -> (i32, i32) {
    let lighter_first = if wanted < BOLD { weight } else { -weight };
    ((weight - wanted).abs(), lighter_first)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The recording, if its fonts are those of this Mac.
    fn recording() -> Option<serde_json::Value> {
        let path = "../../tests/fidelity/fixtures/mac-text-v1/faces.json";
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
        let record: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let here = std::process::Command::new("/usr/bin/sw_vers")
            .arg("-productVersion")
            .output()
            .unwrap();
        let here = String::from_utf8(here.stdout).unwrap();
        let major = |version: &str| version.trim().split('.').next().unwrap().to_owned();
        let same = major(&here) == major(record["macos"].as_str().unwrap());
        if !same {
            eprintln!("nothing compared: the recording is from another macOS");
        }
        same.then_some(record)
    }

    /// Every face that Chromium took, by family, style and width, for each
    /// weight at which another one begins and for the last before it.
    #[test]
    fn families_take_the_faces_of_chromium() {
        let Some(record) = recording() else { return };
        let fonts = skia_safe::FontMgr::default();
        let (mut checked, mut wrong) = (0, Vec::new());
        for (family, kinds) in record["faces"].as_object().unwrap() {
            let mut styles = fonts.match_family(family);
            let count = styles.count();
            let names: Vec<_> = (0..count)
                .map(|index| {
                    styles
                        .new_typeface(index)
                        .and_then(|face| face.post_script_name())
                })
                .collect();
            for (kind, steps) in kinds.as_object().unwrap() {
                let (slant, width) = kind.split_once(' ').unwrap();
                let slant = match slant {
                    "italic" => Slant::Italic,
                    "oblique" => Slant::Oblique,
                    _ => Slant::Upright,
                };
                let width = match width {
                    "ultra-condensed" => 1,
                    "semi-condensed" => 4,
                    "semi-expanded" => 6,
                    "ultra-expanded" => 9,
                    _ => 5,
                };
                let mut steps: Vec<(i32, &str)> = (steps.as_object().unwrap().iter())
                    .map(|(weight, name)| (weight.parse().unwrap(), name.as_str().unwrap()))
                    .collect();
                steps.sort_unstable();
                let ends = (steps.iter().skip(1)).map(|step| step.0 - 1).chain([1000]);
                for ((first, name), last) in steps.iter().zip(ends) {
                    // A face of another family: this Mac has fewer fonts.
                    if !names.iter().flatten().any(|one| one == name) {
                        continue;
                    }
                    for weight in [*first, last] {
                        let wanted = FontStyle::new(weight.into(), width.into(), slant);
                        let index = select(family, &mut styles, count, wanted).unwrap();
                        checked += 1;
                        if names[index].as_deref() != Some(*name) {
                            wrong.push(format!(
                                "{family} {kind} {weight}: {name}, not {:?}",
                                names[index]
                            ));
                        }
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{} of {checked}: {wrong:#?}", wrong.len());
        // Every Mac has Helvetica Neue, Times New Roman and some others.
        assert!(checked > 200, "{checked}");
    }

    /// The face of each character for families of which most lack it, and for
    /// a family that is not installed.
    #[test]
    fn missing_characters_take_the_faces_of_chromium() {
        use crate::font::{Font, FontCollection, FontDescription};
        use div_style::{FontFamily, FontFamilyList, FontStyleEnum, FontWeight, GenericFontFamily};

        let Some(record) = recording() else { return };
        let collection = FontCollection::system();
        let (mut checked, mut wrong) = (0, Vec::new());
        for (families, styles) in record["fallback"].as_object().unwrap() {
            let families = families.split(", ").map(|name| match name {
                "system-ui" => FontFamily::Generic(GenericFontFamily::SystemUi),
                "monospace" => FontFamily::Generic(GenericFontFamily::Monospace),
                name => FontFamily::Named(name.trim_matches('\'').into()),
            });
            let list = FontFamilyList {
                families: families.collect(),
            };
            for (style, characters) in styles.as_object().unwrap() {
                let (slant, weight) = style.split_once(' ').unwrap();
                let mut description = FontDescription::new();
                description.family = list.clone();
                description.size = 16.0;
                description.weight = FontWeight(weight.parse().unwrap());
                if slant == "italic" {
                    description.style = FontStyleEnum::Italic;
                }
                let font = Font::new_in_collection(description, collection.clone());
                for (character, name) in characters.as_object().unwrap() {
                    let listed = font.fallback_index_for_text(character);
                    let listed = listed.and_then(|index| font.fallback_list().get(index).cloned());
                    let found = listed
                        .or_else(|| collection.fallback_for_text(character, font.description()));
                    let found = found.and_then(|face| face.typeface().post_script_name());
                    checked += 1;
                    // The interface's fonts are one file for every weight, and
                    // their names here say with which settings.
                    let name = name.as_str().unwrap();
                    let same = match name.split_once('-') {
                        Some((file, _)) if file.starts_with(".SF") => (found.as_deref())
                            .and_then(|found| found.split_once('-'))
                            .is_some_and(|found| found.0 == file),
                        _ => found.as_deref() == Some(name),
                    };
                    if !same {
                        wrong.push(format!(
                            "{list:?} {style} {character}: {name}, not {found:?}"
                        ));
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{} of {checked}: {wrong:#?}", wrong.len());
    }

    #[test]
    fn a_light_face_counts_as_thin() {
        let light = FontStyle::new(300.into(), 5.into(), Slant::Upright);
        let weight = |family, label, wanted| weight_in(family, Some(label), &light, wanted);
        assert_eq!(weight("Helvetica Neue", "Light", 300), (200, false));
        assert_eq!(weight("Hiragino Sans", "W3", 300), (300, false));
        assert_eq!(weight("Hiragino Sans", "W5", 500), (500, false));
        assert_eq!(weight("Hiragino Sans", "W5", 550), (500, true));
        assert_eq!(weight("Hiragino Sans", "Regular", 400), (200, false));
        assert_eq!(hiragino_weight("W12"), None);
        // As near as the other, it is the lighter below 600.
        assert!(weight_rank(500, 400) < weight_rank(500, 600));
        assert!(weight_rank(800, 900) < weight_rank(800, 700));
    }
}
