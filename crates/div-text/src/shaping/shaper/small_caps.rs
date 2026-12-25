//! `font-variant-caps` synthesis (CSS Fonts 4, section 6.5): when the
//! primary font has no OpenType feature for the requested capitals, the
//! text is split into runs by case, lowercase runs are uppercased and drawn
//! with a smaller copy of the font, and the spacing is applied once over
//! the whole text afterwards.
//!
//! Synthesized capitals use the font at 70% of its computed size, rounded
//! to a whole pixel. A font that has the feature is shaped with it
//! unchanged.

use std::sync::Arc;

use div_style::{FontSynthesis, FontVariantCaps, TextAutospace, TextSpacingTrim};
use unicode_script::{Script, UnicodeScript};

use super::{ShapeResult, ShapeResultRun, TextDirection, TextShaper};
use crate::font::{Font, FontPlatformData};

/// The size of synthesized small capitals relative to the font's computed size.
const SMALL_CAPS_SIZE_MULTIPLIER: f32 = 0.7;

/// How a font covers the requested capitals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Support {
    /// The font has the requested feature.
    Full,
    /// The font lacks it but has small capitals to use instead.
    Fallback,
    /// The font has neither: the capitals are synthesized.
    None,
}

/// Which letters become synthesized small capitals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Synthesis {
    No,
    Lower,
    Upper,
    Both,
}

/// The case of one run of text: whether its letters change when uppercased.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RunCase {
    SameCase,
    UppercaseNeeded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CaseMap {
    Keep,
    Upper,
    Lower,
}

/// The caps decision for one font and one requested `font-variant-caps`.
struct CapsPlan {
    requested: FontVariantCaps,
    support: Support,
    synthesis: Synthesis,
    synthesis_allowed: bool,
}

impl CapsPlan {
    fn new(font_data: &FontPlatformData, requested: FontVariantCaps, script: [u8; 4]) -> Self {
        let has = |tag: &[u8; 4]| gsub_has_feature(font_data, script, *tag);
        let (support, synthesis) = match requested {
            FontVariantCaps::Normal => (Support::Full, Synthesis::No),
            FontVariantCaps::SmallCaps => {
                if has(b"smcp") {
                    (Support::Full, Synthesis::No)
                } else {
                    (Support::None, Synthesis::Lower)
                }
            }
            FontVariantCaps::AllSmallCaps => {
                if has(b"smcp") && has(b"c2sc") {
                    (Support::Full, Synthesis::No)
                } else {
                    (Support::None, Synthesis::Both)
                }
            }
            FontVariantCaps::PetiteCaps => {
                if has(b"pcap") {
                    (Support::Full, Synthesis::No)
                } else if has(b"smcp") {
                    (Support::Fallback, Synthesis::No)
                } else {
                    (Support::None, Synthesis::Lower)
                }
            }
            FontVariantCaps::AllPetiteCaps => {
                if has(b"pcap") && has(b"c2pc") {
                    (Support::Full, Synthesis::No)
                } else if has(b"smcp") && has(b"c2sc") {
                    (Support::Fallback, Synthesis::No)
                } else {
                    (Support::None, Synthesis::Both)
                }
            }
            FontVariantCaps::Unicase => {
                if has(b"unic") {
                    (Support::Full, Synthesis::No)
                } else if has(b"smcp") {
                    (Support::Fallback, Synthesis::Upper)
                } else {
                    (Support::None, Synthesis::Upper)
                }
            }
            // Titling capitals are never synthesized.
            FontVariantCaps::TitlingCaps => {
                if has(b"titl") {
                    (Support::Full, Synthesis::No)
                } else {
                    (Support::None, Synthesis::No)
                }
            }
        };
        Self {
            requested,
            support,
            synthesis,
            synthesis_allowed: true,
        }
    }

    fn needs_run_case_splitting(&self) -> bool {
        self.support != Support::Full
            && self.requested != FontVariantCaps::TitlingCaps
            && self.synthesis_allowed
    }

    fn needs_synthetic_font(&self, case: RunCase) -> bool {
        if self.support != Support::None
            || self.requested == FontVariantCaps::TitlingCaps
            || !self.synthesis_allowed
        {
            return false;
        }
        match case {
            RunCase::UppercaseNeeded => {
                matches!(self.synthesis, Synthesis::Lower | Synthesis::Both)
            }
            RunCase::SameCase => matches!(self.synthesis, Synthesis::Upper | Synthesis::Both),
        }
    }

    fn case_map(&self, case: RunCase) -> CaseMap {
        if self.support == Support::Full || !self.synthesis_allowed {
            return CaseMap::Keep;
        }
        match case {
            RunCase::SameCase
                if self.support == Support::Fallback
                    && matches!(self.synthesis, Synthesis::Both | Synthesis::Upper) =>
            {
                CaseMap::Lower
            }
            RunCase::UppercaseNeeded
                if self.support != Support::Fallback
                    && matches!(self.synthesis, Synthesis::Lower | Synthesis::Both) =>
            {
                CaseMap::Upper
            }
            _ => CaseMap::Keep,
        }
    }

    /// The OpenType capitals feature the run is shaped with.
    fn feature_to_use(&self, case: RunCase) -> FontVariantCaps {
        match self.support {
            Support::Full => self.requested,
            Support::Fallback => match self.requested {
                FontVariantCaps::AllPetiteCaps => FontVariantCaps::AllSmallCaps,
                FontVariantCaps::PetiteCaps => FontVariantCaps::SmallCaps,
                FontVariantCaps::Unicase if case == RunCase::SameCase => FontVariantCaps::SmallCaps,
                _ => FontVariantCaps::Normal,
            },
            Support::None => FontVariantCaps::Normal,
        }
    }
}

impl TextShaper {
    /// [`Self::shape`] (or [`Self::shape_at_text_start`] when
    /// `word_spacing_at_start` is false) that also synthesizes the
    /// capitals `font-variant-caps` asks for when the primary font has no
    /// OpenType feature for them (CSS Fonts 4, section 6.5).
    pub fn shape_with_caps(
        &self,
        text: &str,
        font: &Font,
        direction: TextDirection,
        word_spacing_at_start: bool,
    ) -> ShapeResult {
        let description = font.description();
        let plan = (description.variant_caps != FontVariantCaps::Normal && !text.is_empty())
            .then(|| font.primary_font())
            .flatten()
            .map(|primary| {
                let mut plan =
                    CapsPlan::new(primary, description.variant_caps, opentype_script(text));
                plan.synthesis_allowed =
                    description.font_synthesis_small_caps == FontSynthesis::Auto;
                plan
            });
        let Some(plan) = plan.filter(CapsPlan::needs_run_case_splitting) else {
            return self.shape_spaced(text, font, direction, word_spacing_at_start.into());
        };

        let chars: Vec<char> = text.chars().collect();
        let mut combined = ShapeResult::empty(direction);
        for (start, end, case) in case_runs(&chars) {
            let mapped: String = chars[start..end]
                .iter()
                .map(|&c| map_case(c, plan.case_map(case)))
                .collect();
            let mut run_description = description.clone();
            run_description.variant_caps = plan.feature_to_use(case);
            if plan.needs_synthetic_font(case) {
                let size = (description.size * SMALL_CAPS_SIZE_MULTIPLIER).round();
                run_description.size = size;
                run_description.specified_size = size;
            }
            // The spacing is applied once, over the whole text, below.
            run_description.letter_spacing = 0.0;
            run_description.word_spacing = 0.0;
            run_description.text_autospace = TextAutospace::NoAutospace;
            if run_description.text_spacing_trim == TextSpacingTrim::TrimStart {
                run_description.text_spacing_trim = TextSpacingTrim::Normal;
            }
            let run_font = Font::new_in_collection(run_description, Arc::clone(font.collection()));
            let part = self.shape_spaced(&mapped, &run_font, direction, true.into());
            combined
                .runs
                .extend(part.runs.into_iter().map(|run| ShapeResultRun {
                    start_index: run.start_index + start,
                    ..run
                }));
        }
        Self::sort_runs(&mut combined.runs, direction);
        Self::rebuild_character_data(&mut combined, text);
        Self::apply_spacing(&mut combined, font, text, word_spacing_at_start.into());
        combined
    }
}

/// Splits `chars` into runs whose letters all change, or all keep their
/// form, when uppercased. A combining mark joins the run of its base.
fn case_runs(chars: &[char]) -> Vec<(usize, usize, RunCase)> {
    let mut runs: Vec<(usize, usize, RunCase)> = Vec::new();
    let mut current: Option<RunCase> = None;
    let mut start = 0;
    for (index, &c) in chars.iter().enumerate() {
        let case = if is_combining_mark(c) {
            current
        } else if changes_when_uppercased(c) {
            Some(RunCase::UppercaseNeeded)
        } else {
            Some(RunCase::SameCase)
        };
        if let (Some(previous), Some(next)) = (current, case) {
            if previous != next {
                runs.push((start, index, previous));
                start = index;
            }
        }
        current = case;
    }
    runs.push((start, chars.len(), current.unwrap_or(RunCase::SameCase)));
    runs
}

fn changes_when_uppercased(c: char) -> bool {
    let mut upper = c.to_uppercase();
    !(upper.next() == Some(c) && upper.next().is_none())
}

/// Combining marks of the blocks that hold them for Latin, Greek and
/// Cyrillic text.
fn is_combining_mark(c: char) -> bool {
    matches!(
        c as u32,
        0x0300..=0x036F | 0x0483..=0x0489 | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF
            | 0x20D0..=0x20FF | 0xFE20..=0xFE2F
    )
}

/// The case mapping of one character, where it maps to one character; a
/// character whose mapping has another length keeps its form.
fn map_case(c: char, map: CaseMap) -> char {
    let single = |mut mapped: Box<dyn Iterator<Item = char>>| match (mapped.next(), mapped.next()) {
        (Some(m), None) => m,
        _ => c,
    };
    match map {
        CaseMap::Keep => c,
        CaseMap::Upper => single(Box::new(c.to_uppercase())),
        CaseMap::Lower => single(Box::new(c.to_lowercase())),
    }
}

/// The OpenType script tag of the text's first character with a script of
/// its own (ISO 15924 code in lower case), or `DFLT`.
fn opentype_script(text: &str) -> [u8; 4] {
    let script = text
        .chars()
        .map(|c| c.script())
        .find(|s| !matches!(s, Script::Common | Script::Inherited | Script::Unknown));
    let Some(script) = script else {
        return *b"DFLT";
    };
    let name = script.short_name().to_ascii_lowercase();
    let bytes = name.as_bytes();
    if bytes.len() != 4 {
        return *b"DFLT";
    }
    match bytes {
        b"hira" => *b"kana",
        _ => [bytes[0], bytes[1], bytes[2], bytes[3]],
    }
}

/// Whether the font's GSUB table enables `feature` for `script` (or, when
/// the font has no entry for it, the default script) in its default
/// language system.
fn gsub_has_feature(font_data: &FontPlatformData, script: [u8; 4], feature: [u8; 4]) -> bool {
    let tag = u32::from_be_bytes(*b"GSUB");
    let Some(data) = font_data.typeface().copy_table_data(tag) else {
        return false;
    };
    gsub_table_has_feature(data.as_bytes(), script, feature).unwrap_or(false)
}

fn read_u16(table: &[u8], at: usize) -> Option<usize> {
    let bytes = table.get(at..at + 2)?;
    Some(u16::from_be_bytes([bytes[0], bytes[1]]) as usize)
}

fn read_tag(table: &[u8], at: usize) -> Option<[u8; 4]> {
    table.get(at..at + 4)?.try_into().ok()
}

/// The OpenType GSUB header, ScriptList, Script, LangSys and FeatureList
/// layouts (OpenType 1.9, "OpenType Layout Common Table Formats").
fn gsub_table_has_feature(table: &[u8], script: [u8; 4], feature: [u8; 4]) -> Option<bool> {
    let script_list = read_u16(table, 4)?;
    let feature_list = read_u16(table, 6)?;
    let script_count = read_u16(table, script_list)?;
    let find_script = |wanted: [u8; 4]| -> Option<usize> {
        (0..script_count).find_map(|i| {
            let record = script_list + 2 + i * 6;
            (read_tag(table, record)? == wanted)
                .then(|| read_u16(table, record + 4).map(|offset| script_list + offset))
                .flatten()
        })
    };
    let Some(script_table) = [script, *b"DFLT", *b"dflt", *b"latn"]
        .into_iter()
        .find_map(find_script)
    else {
        return Some(false);
    };
    let default_lang_sys = read_u16(table, script_table)?;
    if default_lang_sys == 0 {
        return Some(false);
    }
    let lang_sys = script_table + default_lang_sys;
    let feature_count = read_u16(table, feature_list)?;
    let feature_tag = |index: usize| -> Option<[u8; 4]> {
        if index >= feature_count {
            return None;
        }
        read_tag(table, feature_list + 2 + index * 6)
    };
    let required = read_u16(table, lang_sys + 2)?;
    if required != 0xFFFF && feature_tag(required) == Some(feature) {
        return Some(true);
    }
    let index_count = read_u16(table, lang_sys + 4)?;
    for i in 0..index_count {
        let index = read_u16(table, lang_sys + 6 + i * 2)?;
        if feature_tag(index) == Some(feature) {
            return Some(true);
        }
    }
    Some(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_split_where_uppercasing_changes() {
        let chars: Vec<char> = "Hello World".chars().collect();
        assert_eq!(
            case_runs(&chars),
            vec![
                (0, 1, RunCase::SameCase),
                (1, 5, RunCase::UppercaseNeeded),
                (5, 7, RunCase::SameCase),
                (7, 11, RunCase::UppercaseNeeded),
            ]
        );
        // A combining mark stays with its base letter.
        let chars: Vec<char> = "e\u{301}X".chars().collect();
        assert_eq!(
            case_runs(&chars),
            vec![(0, 2, RunCase::UppercaseNeeded), (2, 3, RunCase::SameCase)]
        );
    }

    #[test]
    fn gsub_feature_lookup_follows_the_script_and_default_language() {
        // GSUB 1.0: ScriptList at 10 with one `latn` script whose default
        // LangSys lists feature 1; FeatureList with `liga` and `smcp`.
        let mut t: Vec<u8> = vec![0, 1, 0, 0, 0, 10, 0, 0, 0, 0];
        // ScriptList (offset 10): one record, `latn` at +8.
        t.extend_from_slice(&[0, 1, b'l', b'a', b't', b'n', 0, 8]);
        // Script (offset 18): default LangSys at +4, no other LangSys.
        t.extend_from_slice(&[0, 4, 0, 0]);
        // LangSys (offset 22): no order, no required feature, one index: 1.
        t.extend_from_slice(&[0, 0, 0xFF, 0xFF, 0, 1, 0, 1]);
        let feature_list = t.len() as u8;
        t[6..8].copy_from_slice(&[0, feature_list]);
        t.extend_from_slice(&[
            0, 2, b'l', b'i', b'g', b'a', 0, 0, b's', b'm', b'c', b'p', 0, 0,
        ]);
        assert_eq!(gsub_table_has_feature(&t, *b"latn", *b"smcp"), Some(true));
        assert_eq!(gsub_table_has_feature(&t, *b"latn", *b"liga"), Some(false));
        assert_eq!(gsub_table_has_feature(&t, *b"cyrl", *b"smcp"), Some(true));
        assert_eq!(gsub_table_has_feature(&t, *b"latn", *b"c2sc"), Some(false));
    }
}
