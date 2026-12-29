//! Where the emphasis marks of a shaped text go: one unit per mark.
//!
//! CSS Text Decoration 3, §3.1 draws one emphasis mark per typographic
//! character unit, centred over the unit. Which characters make a unit is
//! left to the user agent (CSS Text 3, §1.4). The units here are the ones
//! measured in pinned Chrome 147
//! (`tests/fidelity/fixtures/emphasis-marks-v1/chromium-linux.json` and its
//! captures 1 to 4):
//!
//! - what the shaper keeps together is one unit: the parts of a Devanagari
//!   conjunct that the font draws as one glyph, a syllable whose vowel sign
//!   moved before its consonant;
//! - so is an extended grapheme cluster (UAX #29): a letter with its marks, a
//!   keycap, a flag, an emoji sequence, Hangul jamo. Two joins of UAX #29 do
//!   not count, for shaped parts that stay apart: rule GB9c, which joins the
//!   consonants of a conjunct, and a trailing jamo after a precomposed
//!   syllable;
//! - no unit crosses a shaping run, so a mark in another script than its base
//!   is a unit of its own;
//! - a ligature of several grapheme clusters is one unit when the text has no
//!   character above U+00FF. In any other text it is one unit per cluster,
//!   each as wide as the others.

use unicode_segmentation::UnicodeSegmentation;

use crate::shaping::{ShapeResult, ShapeResultRun, TextDirection};

/// One typographic character unit of a shaped text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EmphasisUnit {
    /// The unit's first character, the one that decides whether the unit gets
    /// a mark ([`crate::should_draw_emphasis_mark`]).
    pub character: char,
    /// The unit's left edge from the start of the text, as painted.
    pub left: f32,
    /// The unit's advance.
    pub width: f32,
}

/// The units of `text`, shaped as `shape`, in the order of the characters.
///
/// Positions are where [`ShapeResult::to_text_blob`] puts the glyphs, so they
/// hold for right-to-left text too. A character without a glyph is in no unit.
pub fn emphasis_units(shape: &ShapeResult, text: &str) -> Vec<EmphasisUnit> {
    let chars: Vec<char> = text.chars().take(shape.num_characters).collect();
    let boundaries = Boundaries::new(text, &chars);
    let splits_ligatures = chars.iter().any(|&c| u32::from(c) > 0xFF);
    let mut units = Vec::new();
    let mut run_left = 0.0f32;
    for run in &shape.runs {
        let first = run.start_index.min(chars.len());
        let last = (run.start_index + run.num_characters).min(chars.len());
        let starts = unit_starts(run, first..last, &boundaries);
        // The painted extent of each unit of the run.
        let mut extents: Vec<Option<(f32, f32)>> = vec![None; starts.len()];
        for (glyph, &advance) in run.advances.iter().enumerate() {
            let right = run_left + advance;
            let character = first + glyph_character(run, glyph);
            let unit = starts.partition_point(|&start| start <= character);
            if let Some(extent) = unit.checked_sub(1).map(|unit| &mut extents[unit]) {
                let (l, r) = extent.unwrap_or((run_left, right));
                *extent = Some((l.min(run_left), r.max(right)));
            }
            run_left = right;
        }
        for (index, extent) in extents.into_iter().enumerate() {
            let Some((left, right)) = extent else {
                continue;
            };
            let start = starts[index];
            let end = starts.get(index + 1).copied().unwrap_or(last);
            let mut clusters = vec![start];
            if splits_ligatures {
                clusters.extend((start + 1..end).filter(|&i| boundaries.grapheme[i]));
            }
            let width = (right - left) / clusters.len() as f32;
            for (part, &character) in clusters.iter().enumerate() {
                let from_left = if run.direction == TextDirection::Rtl {
                    clusters.len() - 1 - part
                } else {
                    part
                };
                units.push((
                    character,
                    EmphasisUnit {
                        character: chars[character],
                        left: left + width * from_left as f32,
                        width,
                    },
                ));
            }
        }
    }
    units.sort_by_key(|&(character, _)| character);
    units.into_iter().map(|(_, unit)| unit).collect()
}

/// The character of a run's glyph, from the run's first character.
fn glyph_character(run: &ShapeResultRun, glyph: usize) -> usize {
    run.clusters.get(glyph).copied().unwrap_or(glyph)
}

/// The characters of `range` that start a unit, in order: the run's first
/// character, and every character that has a glyph of its own and does not
/// continue the one before it.
fn unit_starts(
    run: &ShapeResultRun,
    range: std::ops::Range<usize>,
    boundaries: &Boundaries,
) -> Vec<usize> {
    let mut starts: Vec<usize> = (0..run.num_glyphs)
        .map(|glyph| range.start + glyph_character(run, glyph))
        .filter(|character| range.contains(character) && boundaries.unit[*character])
        .collect();
    if !range.is_empty() {
        starts.push(range.start);
    }
    starts.sort_unstable();
    starts.dedup();
    starts
}

/// For each character, whether a grapheme cluster and whether a unit may
/// start there.
struct Boundaries {
    /// Extended grapheme clusters, UAX #29.
    grapheme: Vec<bool>,
    /// The same without the two joins that Chrome's marks do not know.
    unit: Vec<bool>,
}

impl Boundaries {
    fn new(text: &str, chars: &[char]) -> Self {
        let grapheme = starts_of(text, true, chars.len());
        let legacy = starts_of(text, false, chars.len());
        let unit = (0..chars.len())
            .map(|i| {
                grapheme[i]
                    || is_conjunct_join(chars, &legacy, i)
                    || is_trailing_jamo_after_syllable(chars, i)
            })
            .collect();
        Self { grapheme, unit }
    }
}

/// Which of the first `count` characters start a grapheme cluster.
fn starts_of(text: &str, extended: bool, count: usize) -> Vec<bool> {
    let mut starts = vec![false; count];
    let mut character = 0;
    for cluster in text.graphemes(extended) {
        if character >= count {
            break;
        }
        starts[character] = true;
        character += cluster.chars().count();
    }
    starts
}

/// Whether only rule GB9c of UAX #29 joins character `i` to the one before.
///
/// Legacy clusters differ from extended ones in three rules. GB9a joins a
/// spacing mark to any base, GB9b joins any character to a prepended one, and
/// GB9c joins a consonant to a virama, which itself starts no cluster.
fn is_conjunct_join(chars: &[char], legacy: &[bool], i: usize) -> bool {
    i > 0 && legacy[i] && !legacy[i - 1] && !joins_any_base(chars[i])
}

/// Whether `character` continues a cluster after any letter.
fn joins_any_base(character: char) -> bool {
    let mut probe = String::from("a");
    probe.push(character);
    probe.graphemes(true).count() == 1
}

/// Whether character `i` is a conjoining jamo after a precomposed Hangul
/// syllable (UAX #29, rules GB7 and GB8).
fn is_trailing_jamo_after_syllable(chars: &[char], i: usize) -> bool {
    i > 0
        && matches!(chars[i - 1], '\u{AC00}'..='\u{D7A3}')
        && matches!(chars[i], '\u{1160}'..='\u{11FF}' | '\u{D7B0}'..='\u{D7FB}')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font::{FontDescription, FontPlatformData};
    use crate::{should_draw_emphasis_mark, TextShaper};
    use std::path::Path;
    use std::sync::Arc;

    /// A cell of a capture: its text, and the first and last pixel column of
    /// each mark in the 40px wide cell.
    struct Cell {
        kind: String,
        text: String,
        marks: Vec<(f32, f32)>,
    }

    fn cells(capture: u32) -> Vec<Cell> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fidelity/fixtures/emphasis-marks-v1")
            .join(format!("chromium-linux-capture-{capture}.json"));
        let json = std::fs::read_to_string(path).expect("read the capture");
        let results = &json[json.find("\"results\"").expect("results")..];
        results
            .split('{')
            .skip(1)
            .map(|cell| Cell {
                kind: list(cell, "\"kind\":", "\"input\"").remove(0),
                text: list(cell, "\"input\":", "\"mark\"")
                    .iter()
                    .map(|hex| char::from_u32(u32::from_str_radix(hex, 16).unwrap()).unwrap())
                    .collect(),
                marks: list(cell, "\"groups_x\":", "}")
                    .chunks(2)
                    .map(|columns| (columns[0].parse().unwrap(), columns[1].parse().unwrap()))
                    .collect(),
            })
            .collect()
    }

    /// The words and numbers between `from` and `to` in a cell's JSON.
    fn list(cell: &str, from: &str, to: &str) -> Vec<String> {
        let start = cell.find(from).expect("the key") + from.len();
        let end = start + cell[start..].find(to).expect("the end");
        cell[start..end]
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect()
    }

    /// 20px text in one font, without fallback, as in the captures: a
    /// character that the font lacks is drawn as its missing glyph.
    fn shape(text: &str, devanagari: bool) -> ShapeResult {
        let bytes: &[u8] = if devanagari {
            include_bytes!("../fonts/NotoSansDevanagari-Regular.ttf")
        } else {
            include_bytes!("../fonts/DejaVuSans.ttf")
        };
        let typeface = skia_safe::FontMgr::default()
            .new_from_data(bytes, None)
            .expect("load the font");
        let direction = if text.chars().any(|c| ('\u{590}'..'\u{700}').contains(&c)) {
            TextDirection::Rtl
        } else {
            TextDirection::Ltr
        };
        TextShaper::new().shape_with_font_data(
            text,
            Arc::new(FontPlatformData::new(typeface, 20.0)),
            &FontDescription::default(),
            direction,
        )
    }

    /// The marks of `text`, as the centres of their units in a 40px wide cell
    /// that centres the text.
    fn mark_centres(text: &str, devanagari: bool) -> Vec<f32> {
        let shape = shape(text, devanagari);
        let origin = 20.0 - shape.width / 2.0;
        let mut centres: Vec<f32> = emphasis_units(&shape, text)
            .iter()
            .filter(|unit| should_draw_emphasis_mark(unit.character))
            .map(|unit| origin + unit.left + unit.width / 2.0)
            .collect();
        centres.sort_by(f32::total_cmp);
        centres
    }

    /// Every sequence of the captures gets Chrome's marks, each centred in the
    /// columns that Chrome painted.
    #[test]
    fn captured_sequences_get_chromes_marks() {
        // A nonspacing mark alone in its run: Chrome marks it, the table of
        // `should_draw_emphasis_mark` does not (its documented gap).
        let lone_mark = "a\u{94D}";
        let mut checked = 0;
        let mut wrong = Vec::new();
        for capture in 1..=4 {
            for cell in cells(capture) {
                // Line breaks are laid out, not shaped with their lines.
                if cell.text.chars().count() < 2
                    || cell.text.contains('\n')
                    || cell.text == lone_mark
                {
                    continue;
                }
                checked += 1;
                let centres = mark_centres(&cell.text, cell.kind == "devanagari");
                let matches = centres.len() == cell.marks.len()
                    && centres
                        .iter()
                        .zip(&cell.marks)
                        .all(|(&x, &(first, last))| first <= x && x <= last + 1.0);
                if !matches {
                    wrong.push(format!(
                        "{:X?}: {centres:?}, Chrome {:?}",
                        cell.text, cell.marks
                    ));
                }
            }
        }
        assert_eq!(checked, 57);
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn a_ligature_splits_only_beside_characters_above_latin_1() {
        let widths = |text: &str| -> Vec<f32> {
            emphasis_units(&shape(text, false), text)
                .iter()
                .map(|unit| unit.width)
                .collect()
        };
        assert_eq!(widths("fi\u{FF}").len(), 2);
        let split = widths("fi\u{153}");
        assert_eq!(split.len(), 3);
        assert_eq!(split[0], split[1]);
    }

    #[test]
    fn no_text_has_no_units() {
        assert!(emphasis_units(&ShapeResult::empty(TextDirection::Ltr), "").is_empty());
    }
}
