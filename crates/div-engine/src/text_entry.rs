//! What a user's editing does to the value of a text control: which text goes
//! in, how far a word reaches and what one undo takes back.
//!
//! Every rule here is measured in Chromium 147 and recorded in
//! `tests/fidelity/fixtures/text-entry-v1` and `text-control-v1`, by
//! `tools/qualification/capture_text_entry_oracle.py` and
//! `capture_text_control_oracle.py`. Offsets are UTF-8 bytes of the value.

use std::ops::Range;

use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};

use crate::interaction::SelectionDirection;

#[path = "word_navigation.rs"]
pub(crate) mod word_navigation;

/// Where text that a user enters comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextEntry {
    /// Keys, an input method or dictation.
    Typed,
    Pasted,
    /// The Enter key.
    LineBreak,
}

/// What entering text, or an edit, changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextEdit {
    /// Whether the value was edited. A key that a control refuses, or a
    /// deletion with nothing to delete, leaves this false.
    pub edited: bool,
    /// The text that went in after the control's rules.
    pub inserted: String,
    /// A deletion joined the undo step of a deleted word, whose input type
    /// its `input` event then reports.
    pub joined_word_deletion: bool,
}

/// How a type of `<input>`, or a text area, treats its text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextKind {
    SingleLine,
    Url,
    Email,
    Number,
    MultiLine,
}

impl TextKind {
    pub(crate) fn of_input(input_type: Option<&str>) -> Self {
        let is = |name: &str| input_type.is_some_and(|kind| kind.eq_ignore_ascii_case(name));
        if is("number") {
            Self::Number
        } else if is("email") {
            Self::Email
        } else if is("url") {
            Self::Url
        } else {
            Self::SingleLine
        }
    }

    /// HTML's value sanitization of a value that a program sets.
    pub(crate) fn sanitize(self, value: &str) -> String {
        let one_line = || value.replace(['\r', '\n'], "");
        let trim = |value: String| {
            value
                .trim_matches(|character: char| character.is_ascii_whitespace())
                .to_owned()
        };
        match self {
            Self::MultiLine => value.replace("\r\n", "\n").replace('\r', "\n"),
            Self::SingleLine => one_line(),
            Self::Url | Self::Email => trim(one_line()),
            Self::Number if is_floating_point_number(value) => value.to_owned(),
            Self::Number => String::new(),
        }
    }

    /// The value a program reads while the control shows `shown`.
    pub(crate) fn value_of(self, shown: &str) -> String {
        match self {
            Self::Email => shown
                .trim_matches(|character: char| character.is_ascii_whitespace())
                .to_owned(),
            Self::Number => {
                let number = shown.strip_prefix('+').unwrap_or(shown);
                if shown.starts_with("+-") {
                    return String::new();
                }
                let number = number.strip_suffix('.').unwrap_or(number);
                if is_number_syntax(number, true) {
                    number.to_owned()
                } else {
                    String::new()
                }
            }
            _ => shown.to_owned(),
        }
    }

    /// The part of an entered text that this kind takes between the text
    /// `left` and `right` of the selection it replaces.
    pub(crate) fn accept(self, text: &str, entry: TextEntry, left: &str, right: &str) -> String {
        match (self, entry) {
            (Self::MultiLine, TextEntry::LineBreak) => "\n".to_owned(),
            (_, TextEntry::LineBreak) => String::new(),
            (Self::MultiLine, _) => self.sanitize(text),
            (Self::Number, _) => accepted_number(text, left, right),
            // Line breaks at the end go; each of the others is one space.
            _ => text
                .trim_end_matches(['\r', '\n'])
                .replace("\r\n", " ")
                .replace(['\r', '\n'], " "),
        }
    }
}

/// HTML's "valid floating-point number".
fn is_floating_point_number(text: &str) -> bool {
    is_number_syntax(text, false)
}

/// `lenient` also takes a point without digits after it before an exponent,
/// as the text a user typed may have.
fn is_number_syntax(text: &str, lenient: bool) -> bool {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    let (mantissa, exponent) = match unsigned.find(['e', 'E']) {
        Some(at) => (&unsigned[..at], Some(&unsigned[at + 1..])),
        None => (unsigned, None),
    };
    let mantissa_is_valid = match mantissa.split_once('.') {
        Some((whole, "")) => lenient && exponent.is_some() && digits(whole),
        Some((whole, fraction)) => (whole.is_empty() || digits(whole)) && digits(fraction),
        None => digits(mantissa),
    };
    mantissa_is_valid
        && exponent
            .is_none_or(|exponent| digits(exponent.strip_prefix(['+', '-']).unwrap_or(exponent)))
        && text.parse::<f64>().is_ok_and(f64::is_finite)
}

/// The characters of `text` that a number field takes one after another.
fn accepted_number(text: &str, left: &str, right: &str) -> String {
    let is_exponent = |character: char| matches!(character, 'e' | 'E');
    let is_sign = |character: char| matches!(character, '+' | '-');
    let mut before = left.to_owned();
    for character in text.chars() {
        // Full-width digits are typed by some input methods.
        let character = match character {
            '\u{ff10}'..='\u{ff19}' => char::from(b'0' + (u32::from(character) - 0xff10) as u8),
            other => other,
        };
        let anywhere = |test: &dyn Fn(char) -> bool| before.contains(test) || right.contains(test);
        let signs = before.matches(is_sign).count() + right.matches(is_sign).count();
        let taken = match character {
            '0'..='9' => true,
            '.' => !anywhere(&|found| found == '.') && !before.contains(is_exponent),
            'e' | 'E' => !anywhere(&is_exponent) && !right.contains('.'),
            '+' | '-' => {
                let exponent_is_signed = before
                    .find(is_exponent)
                    .is_some_and(|at| before[at + 1..].contains(is_sign) || at + 1 < before.len());
                signs < 2 && !exponent_is_signed
            }
            _ => false,
        };
        if taken {
            before.push(character);
        }
    }
    before.split_off(left.len())
}

/// HTML's "rules for parsing non-negative integers", as `maxlength` uses
/// them: `None` is no limit.
pub(crate) fn max_length(attribute: Option<&str>) -> Option<usize> {
    let text = attribute?.trim_start_matches([' ', '\t', '\n', '\u{c}', '\r']);
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let end = digits
        .find(|character: char| !character.is_ascii_digit())
        .unwrap_or(digits.len());
    let limit = digits[..end].parse::<i32>().ok()?;
    if negative && limit != 0 {
        return None;
    }
    usize::try_from(limit).ok()
}

fn utf16_len(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

/// The start of `text` that fits a control which holds `kept` already.
pub(crate) fn fitting<'a>(text: &'a str, limit: Option<usize>, kept: [&str; 2]) -> &'a str {
    let Some(limit) = limit else {
        return text;
    };
    let mut room = limit.saturating_sub(utf16_len(kept[0]) + utf16_len(kept[1]));
    for (at, character) in text.char_indices() {
        let Some(left) = room.checked_sub(character.len_utf16()) else {
            return &text[..at];
        };
        room = left;
    }
    text
}

/// The characters around a caret, or the two before it at the end of a line,
/// and the same exchanged. `None` at the start of a line, and beside a character
/// that is more than one unit of UTF-16, which Chromium leaves alone.
pub(crate) fn transposed(value: &str, caret: usize) -> Option<(Range<usize>, String)> {
    let (start, end) = line_range(value, caret);
    let middle = if caret == end {
        previous_grapheme(value, caret)
    } else {
        caret
    };
    if middle <= start {
        return None;
    }
    let range = previous_grapheme(value, middle)..next_grapheme(value, middle);
    let (left, right) = (&value[range.start..middle], &value[middle..range.end]);
    let plain = |text: &str| text.encode_utf16().count() == 1;
    (plain(left) && plain(right)).then(|| (range, format!("{right}{left}")))
}

pub(crate) fn line_range(value: &str, offset: usize) -> (usize, usize) {
    (
        value[..offset].rfind('\n').map_or(0, |at| at + 1),
        value[offset..]
            .find('\n')
            .map_or(value.len(), |at| offset + at),
    )
}

fn after_spaces(value: &str, from: usize, end: usize) -> usize {
    value[from..end]
        .find(|character: char| !character.is_whitespace())
        .map_or(end, |at| from + at)
}

/// Where a word move to the right from `offset` ends: after the next word.
/// It stops at the end of a line and on an empty line.
fn next_word(value: &str, offset: usize) -> usize {
    let (start, mut end) = line_range(value, offset);
    let mut from = offset;
    if offset == end {
        if end == value.len() {
            return end;
        }
        from = end + 1;
        end = line_range(value, from).1;
        if from == end {
            return from;
        }
        if start == offset {
            return after_spaces(value, from, end);
        }
    }
    let word = after_spaces(value, from, end);
    let line = line_range(value, from).0;
    value[line..end]
        .split_word_bound_indices()
        .map(|(at, segment)| line + at + segment.len())
        .find(|segment_end| *segment_end > word)
        .unwrap_or(end)
}

/// Where a word move to the left ends: before the word on this side. It does
/// not leave a line that has text.
fn previous_word(value: &str, offset: usize) -> usize {
    let (start, end) = line_range(value, offset);
    if offset == start {
        return if start == end {
            offset.saturating_sub(1)
        } else {
            offset
        };
    }
    let before = value[start..offset].trim_end_matches(char::is_whitespace);
    if before.is_empty() {
        return start;
    }
    let word = start + before.len();
    value[start..end]
        .split_word_bound_indices()
        .map(|(at, _)| start + at)
        .take_while(|at| *at < word)
        .last()
        .unwrap_or(start)
}

pub(crate) fn next_grapheme(value: &str, offset: usize) -> usize {
    GraphemeCursor::new(offset, value.len(), true)
        .next_boundary(value, 0)
        .ok()
        .flatten()
        .unwrap_or(value.len())
}

pub(crate) fn previous_grapheme(value: &str, offset: usize) -> usize {
    GraphemeCursor::new(offset, value.len(), true)
        .prev_boundary(value, 0)
        .ok()
        .flatten()
        .unwrap_or(0)
}

/// Where a word move ends. A hidden password is one word, so that its parts
/// don't show.
pub(crate) fn word_move(value: &str, offset: usize, forward: bool, hidden: bool) -> usize {
    match (hidden, forward) {
        (true, true) => value.len(),
        (true, false) => 0,
        (false, true) => next_word(value, offset),
        (false, false) => previous_word(value, offset),
    }
}

/// Where deleting a word ends. Unlike a move, it takes the newline before the
/// first word of a line.
pub(crate) fn word_deletion(value: &str, offset: usize, forward: bool, hidden: bool) -> usize {
    if !forward && !hidden && offset > 0 && value.as_bytes()[offset - 1] == b'\n' {
        return offset - 1;
    }
    word_move(value, offset, forward, hidden)
}

/// The word, run of spaces or punctuation that a double click at `offset`
/// selects; at the end of the value, the last one.
pub(crate) fn word_at(value: &str, offset: usize, hidden: bool) -> (usize, usize) {
    if hidden {
        return (0, value.len());
    }
    let mut last = (0, 0);
    for (at, segment) in value.split_word_bound_indices() {
        last = (at, at + segment.len());
        if offset < last.1 {
            break;
        }
    }
    last
}

/// The paragraph at `offset`, with the newline that ends it.
pub(crate) fn paragraph_at(value: &str, offset: usize) -> (usize, usize) {
    let (start, end) = line_range(value, offset);
    (start, (end + 1).min(value.len()))
}

/// A selection's anchor, focus and direction.
pub(crate) type SelectionState = (usize, usize, SelectionDirection);

/// What an edit is, which decides whether it joins the undo step before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EditKind {
    Insert,
    DeleteBackward {
        word: bool,
    },
    DeleteForward {
        word: bool,
    },
    /// Paste, cut and the like are steps of their own.
    Single,
}

/// One undoable edit, as the range it replaced.
#[derive(Debug, Clone, PartialEq)]
struct Step {
    at: usize,
    removed: String,
    inserted: String,
    before: SelectionState,
    after: SelectionState,
    /// A program has set the value since, so the step no longer applies.
    outdated: bool,
}

const MAX_STEPS: usize = 1000;

/// A control's undo and redo steps.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct TextHistory {
    done: Vec<Step>,
    undone: Vec<Step>,
    /// The last edit of the newest step, while more typing can join it.
    open: Option<EditKind>,
}

/// An edit that replaces `removed` bytes at `at`.
pub(crate) struct Replacement<'a> {
    pub at: usize,
    pub removed: usize,
    pub inserted: &'a str,
    pub kind: EditKind,
    /// Nothing joins the step after this edit.
    pub closes: bool,
}

impl TextHistory {
    pub(crate) fn close(&mut self) {
        self.open = None;
    }

    pub(crate) fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub(crate) fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    /// A program set the value.
    pub(crate) fn outdate(&mut self) {
        self.open = None;
        self.undone.clear();
        for step in &mut self.done {
            step.outdated = true;
        }
    }

    /// Record an edit of `value`, which still is as before it. Returns
    /// whether a deletion joined a deleted word.
    pub(crate) fn record(
        &mut self,
        value: &str,
        edit: &Replacement<'_>,
        before: SelectionState,
        after: SelectionState,
    ) -> bool {
        self.undone.clear();
        let joins = match (self.open, edit.kind) {
            (None, _) | (_, EditKind::Single) => false,
            (_, EditKind::Insert | EditKind::DeleteForward { word: false }) => true,
            (Some(open), EditKind::DeleteBackward { word: false }) => {
                matches!(open, EditKind::DeleteBackward { .. })
            }
            _ => false,
        };
        let joined_word = joins
            && matches!(edit.kind, EditKind::DeleteBackward { .. })
            && self.open == Some(EditKind::DeleteBackward { word: true });
        let end = edit.at + edit.removed;
        match self.done.last_mut().filter(|_| joins) {
            Some(step) => {
                // The step's result and this edit's range share `value`.
                let step_end = step.at + step.inserted.len();
                let from = step.at.min(edit.at);
                let to = step_end.max(end);
                step.removed =
                    [&value[from..step.at], &step.removed, &value[step_end..to]].concat();
                step.inserted = [&value[from..edit.at], edit.inserted, &value[end..to]].concat();
                step.at = from;
                step.after = after;
            }
            None => {
                if self.done.len() == MAX_STEPS {
                    self.done.remove(0);
                }
                self.done.push(Step {
                    at: edit.at,
                    removed: value[edit.at..end].to_owned(),
                    inserted: edit.inserted.to_owned(),
                    before,
                    after,
                    outdated: false,
                });
            }
        }
        self.open = match edit.kind {
            _ if edit.closes => None,
            EditKind::Single => None,
            _ if joined_word => Some(EditKind::DeleteBackward { word: true }),
            kind => Some(kind),
        };
        joined_word
    }

    /// Take back the newest step, and return the selection it leaves.
    pub(crate) fn undo(&mut self, value: &mut String) -> Option<SelectionState> {
        self.open = None;
        let step = self.done.pop()?;
        let selection = if step.outdated {
            (0, 0, SelectionDirection::Forward)
        } else {
            value.replace_range(step.at..step.at + step.inserted.len(), &step.removed);
            step.before
        };
        self.undone.push(step);
        Some(selection)
    }

    pub(crate) fn redo(&mut self, value: &mut String) -> Option<SelectionState> {
        self.open = None;
        let step = self.undone.pop()?;
        let selection = if step.outdated {
            (0, 0, SelectionDirection::Forward)
        } else {
            value.replace_range(step.at..step.at + step.removed.len(), &step.inserted);
            step.after
        };
        self.done.push(step);
        Some(selection)
    }
}
