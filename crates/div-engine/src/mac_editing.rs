//! How macOS moves and deletes, where it differs from the other systems.
//!
//! Recorded from Chrome 147 in `tests/fidelity/fixtures/mac-keys-v1`, by
//! `tools/qualification/capture_mac_keys_oracle.py`. A window on macOS asks for
//! it with [`Engine::set_mac_editing`].

use crate::text_entry::previous_grapheme;
use crate::Engine;

/// What a caret key goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reach {
    Word,
    /// A line or a paragraph up or down.
    Line,
    Page,
    /// The start or the end of the line.
    LineEdge,
    /// The start or the end of the paragraph or the text.
    Edge,
}

impl Engine {
    /// Use the rules of macOS for a selection that a caret key moves, for words
    /// at the end of a line, and for the character that Backspace deletes.
    pub fn set_mac_editing(&mut self, enabled: bool) {
        self.mac_editing = enabled;
    }
}

/// Where a key starts in a selection from `anchor` to `focus`, and whether that
/// is the anchor.
///
/// On the other systems it is always the focus. With the rules of macOS a key
/// that drops the selection starts at its end on that side, but at its start
/// for the edge of a line, and at the focus for a word. A key that extends the
/// selection to an edge moves the end on that side.
pub(crate) fn moved_end<T: PartialOrd + Copy>(
    mac: bool,
    (anchor, focus): (T, T),
    forward: bool,
    (reach, extend): (Reach, bool),
) -> (T, bool) {
    let on_its_side = if forward {
        anchor > focus
    } else {
        anchor < focus
    };
    let from_anchor = match (reach, extend) {
        (Reach::Word, _) | (Reach::Line | Reach::Page, true) => false,
        (Reach::LineEdge, false) => anchor < focus,
        _ => on_its_side,
    };
    if mac && from_anchor {
        (anchor, true)
    } else {
        (focus, false)
    }
}

/// Where a selection that had its focus at `focus` ends when a key extends it
/// `to` there. With the rules of macOS it stops at its anchor, except by pages.
pub(crate) fn extended<T: PartialOrd + Copy>(
    mac: bool,
    (anchor, focus): (T, T),
    to: T,
    reach: Reach,
) -> T {
    let crosses = (focus < anchor && anchor < to) || (to < anchor && anchor < focus);
    if mac && crosses && reach != Reach::Page {
        anchor
    } else {
        to
    }
}

/// Where Backspace deletes to with the rules of macOS: only the last accent or
/// vowel sign of a character that has some, but the whole of an emoji.
pub(crate) fn backspace(value: &str, offset: usize) -> usize {
    let start = previous_grapheme(value, offset);
    let character = &value[start..offset];
    let Some((at, last)) = character.char_indices().next_back() else {
        return start;
    };
    let emoji = matches!(
        last,
        '\n' | '\u{20e3}'
            | '\u{2190}'..='\u{2bff}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{1f000}'..='\u{1faff}'
            | '\u{e0000}'..='\u{e01ef}'
    );
    if emoji {
        start
    } else {
        start + at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backspace_takes_one_sign_or_a_whole_emoji() {
        for (text, left) in [
            ("ab", "a"),
            ("ae\u{301}", "ae"),
            ("\u{928}\u{93f}", "\u{928}"),
            ("a\u{1f44d}\u{1f3fd}", "a"),
            ("a\u{1f1eb}\u{1f1f7}", "a"),
            ("a1\u{fe0f}\u{20e3}", "a"),
            ("a\u{1f469}\u{200d}\u{1f4bb}", "a"),
            ("a\u{2764}\u{fe0f}", "a"),
            ("", ""),
        ] {
            assert_eq!(&text[..backspace(text, text.len())], left, "{text:?}");
        }
    }

    #[test]
    fn a_selection_moves_as_recorded() {
        // From 5 to 21, and the other way round.
        let (down, up) = ((5, 21), (21, 5));
        for (ends, forward, reach, extend, from) in [
            (down, false, Reach::Line, false, (5, true)),
            (up, true, Reach::Page, false, (21, true)),
            (down, false, Reach::Line, true, (21, false)),
            (down, true, Reach::LineEdge, false, (5, true)),
            (up, true, Reach::LineEdge, false, (5, false)),
            (up, true, Reach::LineEdge, true, (21, true)),
            (down, false, Reach::Edge, true, (5, true)),
            (down, false, Reach::Word, false, (21, false)),
        ] {
            let moved = |mac| moved_end(mac, ends, forward, (reach, extend));
            assert_eq!(moved(true), from, "{ends:?} {forward} {reach:?} {extend}");
            assert_eq!(moved(false), (ends.1, false));
        }
        assert_eq!(extended(true, (21, 5), 23, Reach::Word), 21);
        assert_eq!(extended(true, (21, 5), 23, Reach::Page), 23);
        assert_eq!(extended(true, (21, 5), 7, Reach::Line), 7);
        assert_eq!(extended(true, (21, 21), 23, Reach::Line), 23);
        assert_eq!(extended(false, (21, 5), 23, Reach::Word), 23);
    }
}
