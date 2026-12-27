//! Which characters `letter-spacing` and `word-spacing` apply to.
//!
//! CSS Text 3, section 8, leaves both to the implementation in part. What it
//! leaves open follows measurements of Chromium 147, kept in
//! `tests/fidelity/fixtures/text-spacing-v1`: letter spacing goes once behind
//! each cluster, and not at all into text of a script whose letters join;
//! word spacing goes behind a space and a no-break space only.

use std::ops::Range;

use unicode_bidi::{BidiDataSource, HardcodedBidiData};
use unicode_script::{Script, UnicodeScript};
use unicode_segmentation::UnicodeSegmentation;

use super::steps;

/// What the text around a shaped piece decides about its spacing.
#[derive(Clone, Copy)]
pub(super) struct SpacingContext<'a> {
    /// Whether a space that the piece starts with gets word spacing.
    pub word_spacing_at_start: bool,
    /// The piece's cursive ranges, or `None` to find them in the piece alone.
    pub cursive: Option<&'a [Range<usize>]>,
}

impl From<bool> for SpacingContext<'_> {
    fn from(word_spacing_at_start: bool) -> Self {
        Self {
            word_spacing_at_start,
            cursive: None,
        }
    }
}

impl SpacingContext<'_> {
    /// Whether each character of `text` gets letter spacing. `starts` says
    /// which ones begin a cluster of glyphs; the rest of a ligature doesn't.
    pub(super) fn letter_spaced(&self, text: &str, starts: &[bool]) -> Vec<bool> {
        let own;
        let cursive = match self.cursive {
            Some(ranges) => ranges,
            None => {
                own = cursive_ranges(text);
                &own
            }
        };
        let mut spaced: Vec<bool> = text
            .char_indices()
            .zip(starts)
            .map(|((byte, character), &starts)| {
                starts && !is_invisible(character) && !in_ranges(cursive, byte)
            })
            .collect();
        // A mark that the font keeps apart from its letter still belongs to
        // it. The consonants of an Indic conjunct count one by one as long as
        // the font doesn't join them.
        let mut index = 0;
        for grapheme in text.graphemes(true) {
            for (position, character) in grapheme.chars().enumerate() {
                if position > 0 && !is_letter_of_conjunct(character) {
                    spaced[index] = false;
                }
                index += 1;
            }
        }
        spaced
    }

    /// Whether word spacing goes behind the character. CSS Text lists more
    /// word separators, which Chromium leaves alone.
    pub(super) fn word_spaced(&self, character: char, index: usize) -> bool {
        character == '\u{a0}' || character == ' ' && (index > 0 || self.word_spacing_at_start)
    }
}

/// The byte ranges of `text` in a script whose letters join, which letter
/// spacing would tear apart (CSS Text 3, section 8.2.2).
///
/// Digits, punctuation and spaces belong to the script before them, at the
/// start of the text to the one after them, and a closing bracket to the
/// script of its opening one. A character that only some scripts share, such
/// as the Arabic comma, belongs to one of those (Unicode Standard Annex 24,
/// section 5).
pub fn cursive_ranges(text: &str) -> Vec<Range<usize>> {
    if text.is_ascii() {
        return Vec::new();
    }
    let mut script = text.chars().find_map(own_script).unwrap_or(Script::Common);
    let mut brackets = Vec::new();
    let mut ranges: Vec<Range<usize>> = Vec::new();
    for (byte, character) in text.char_indices() {
        if let Some(own) = own_script(character) {
            script = own;
        } else if let Some(shared) = shared_script(character, script) {
            script = shared;
        } else if let Some(bracket) = HardcodedBidiData.bidi_matched_opening_bracket(character) {
            if bracket.is_open {
                brackets.push((bracket.opening, script));
            } else if let Some(open) = brackets.iter().rposition(|b| b.0 == bracket.opening) {
                script = brackets[open].1;
                brackets.truncate(open);
            }
        }
        if is_cursive(script) {
            let end = byte + character.len_utf8();
            match ranges.last_mut() {
                Some(last) if last.end == byte => last.end = end,
                _ => ranges.push(byte..end),
            }
        }
    }
    ranges
}

/// Whether one of the ranges, which are in order, contains the byte.
fn in_ranges(ranges: &[Range<usize>], byte: usize) -> bool {
    let next = ranges.partition_point(|range| {
        steps::add(1);
        range.end <= byte
    });
    ranges.get(next).is_some_and(|range| range.contains(&byte))
}

fn own_script(character: char) -> Option<Script> {
    match character.script() {
        Script::Common | Script::Inherited | Script::Unknown => None,
        script => Some(script),
    }
}

/// The script of a character that only some scripts share, when `around`
/// isn't one of them. Arabic goes first, as most of these are Arabic marks.
fn shared_script(character: char, around: Script) -> Option<Script> {
    let scripts = character.script_extension();
    if character.script() != Script::Common || scripts.is_common() || scripts.is_inherited() {
        return None;
    }
    if around != Script::Common && scripts.contains_script(around) {
        return None;
    }
    if scripts.contains_script(Script::Arabic) {
        return Some(Script::Arabic);
    }
    scripts.iter().next()
}

fn is_cursive(script: Script) -> bool {
    matches!(
        script,
        Script::Arabic
            | Script::Hanifi_Rohingya
            | Script::Mandaic
            | Script::Mongolian
            | Script::Nko
            | Script::Phags_Pa
            | Script::Syriac
    )
}

/// Whether a character inside a grapheme is a consonant of a conjunct, not a
/// mark, a jamo or part of an emoji.
fn is_letter_of_conjunct(character: char) -> bool {
    let mark = ['a', character]
        .iter()
        .collect::<String>()
        .graphemes(true)
        .count()
        == 1;
    !mark
        && !matches!(
            character.script(),
            Script::Common | Script::Inherited | Script::Hangul
        )
}

/// Characters without a width of their own, which take none from spacing.
fn is_invisible(character: char) -> bool {
    matches!(
        character,
        '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{180b}'..='\u{180e}' | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}' | '\u{e0000}'..='\u{e0fff}'
    )
}
