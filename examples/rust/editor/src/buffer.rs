//! The text being edited, as lines, and the places in it.

use unicode_segmentation::{GraphemeCursor, UnicodeSegmentation};

/// A place between two characters: a line and a byte offset in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

impl Position {
    pub fn new(line: usize, column: usize) -> Self {
        Self { line, column }
    }

    /// The end of `text` when it starts here.
    pub fn after(self, text: &str) -> Self {
        match text.rfind('\n') {
            None => Self::new(self.line, self.column + text.len()),
            Some(newline) => Self::new(
                self.line + text.bytes().filter(|&byte| byte == b'\n').count(),
                text.len() - newline - 1,
            ),
        }
    }
}

/// Text as a list of lines without their line breaks. There is always at
/// least one line. An edit touches only its own lines, however long the text.
#[derive(Debug)]
pub struct Buffer {
    lines: Vec<String>,
}

#[derive(PartialEq, Clone, Copy)]
enum Class {
    Space,
    Word,
    Mark,
}

fn class(character: char) -> Class {
    if character.is_whitespace() {
        Class::Space
    } else if character.is_alphanumeric() || character == '_' {
        Class::Word
    } else {
        Class::Mark
    }
}

impl Buffer {
    /// `text` uses `\n` for its line breaks.
    pub fn new(text: &str) -> Self {
        Self {
            lines: text.split('\n').map(str::to_owned).collect(),
        }
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    pub fn line(&self, line: usize) -> &str {
        &self.lines[line]
    }

    pub fn end(&self) -> Position {
        let line = self.lines.len() - 1;
        Position::new(line, self.lines[line].len())
    }

    pub fn text(&self, line_break: &str) -> String {
        self.lines.join(line_break)
    }

    /// The nearest place that exists and doesn't split a character.
    pub fn clamp(&self, at: Position) -> Position {
        let line = at.line.min(self.lines.len() - 1);
        let text = &self.lines[line];
        let mut column = at.column.min(text.len());
        while !text.is_char_boundary(column) {
            column -= 1;
        }
        Position::new(line, column)
    }

    pub fn slice(&self, from: Position, to: Position) -> String {
        if from.line == to.line {
            return self.lines[from.line][from.column..to.column].to_owned();
        }
        let mut text = self.lines[from.line][from.column..].to_owned();
        for line in &self.lines[from.line + 1..to.line] {
            text.push('\n');
            text.push_str(line);
        }
        text.push('\n');
        text.push_str(&self.lines[to.line][..to.column]);
        text
    }

    /// Replace a range and return where the new text ends.
    pub fn replace(&mut self, from: Position, to: Position, text: &str) -> Position {
        let end = from.after(text);
        if from.line == to.line && end.line == from.line {
            self.lines[from.line].replace_range(from.column..to.column, text);
            return end;
        }
        let mut joined = self.lines[from.line][..from.column].to_owned();
        joined.push_str(text);
        joined.push_str(&self.lines[to.line][to.column..]);
        self.lines
            .splice(from.line..=to.line, joined.split('\n').map(str::to_owned));
        end
    }

    /// The place one user-perceived character before.
    pub fn previous(&self, at: Position) -> Position {
        if at.column == 0 {
            return match at.line.checked_sub(1) {
                Some(line) => Position::new(line, self.lines[line].len()),
                None => at,
            };
        }
        let text = &self.lines[at.line];
        let column = GraphemeCursor::new(at.column, text.len(), true)
            .prev_boundary(text, 0)
            .ok()
            .flatten()
            .unwrap_or(0);
        Position::new(at.line, column)
    }

    /// The place one user-perceived character after.
    pub fn next(&self, at: Position) -> Position {
        let text = &self.lines[at.line];
        if at.column == text.len() {
            return if at.line + 1 < self.lines.len() {
                Position::new(at.line + 1, 0)
            } else {
                at
            };
        }
        let column = GraphemeCursor::new(at.column, text.len(), true)
            .next_boundary(text, 0)
            .ok()
            .flatten()
            .unwrap_or(text.len());
        Position::new(at.line, column)
    }

    /// The start of the word before a place.
    pub fn previous_word(&self, at: Position) -> Position {
        if at.column == 0 {
            return self.previous(at);
        }
        let head = self.lines[at.line][..at.column].trim_end();
        let column = match head.chars().next_back().map(class) {
            None => 0,
            Some(last) => head.trim_end_matches(|it| class(it) == last).len(),
        };
        Position::new(at.line, column)
    }

    /// The start of the next word on Windows, the end of this one elsewhere.
    pub fn next_word(&self, at: Position) -> Position {
        let tail = &self.lines[at.line][at.column..];
        if tail.is_empty() {
            return self.next(at);
        }
        let skip = |text: &str| match text.chars().next().map(class) {
            None => 0,
            Some(first) => text.len() - text.trim_start_matches(|it| class(it) == first).len(),
        };
        let spaces = |text: &str| text.len() - text.trim_start().len();
        let length = if cfg!(target_os = "windows") {
            let word = if class(tail.chars().next().unwrap_or(' ')) == Class::Space {
                0
            } else {
                skip(tail)
            };
            word + spaces(&tail[word..])
        } else {
            let space = spaces(tail);
            space + skip(&tail[space..])
        };
        Position::new(at.line, at.column + length)
    }

    /// The word, the space or the marks around a place.
    pub fn word_at(&self, at: Position) -> (Position, Position) {
        let text = &self.lines[at.line];
        let next = text[at.column..].chars().next();
        let Some(kind) = next.or(text[..at.column].chars().next_back()).map(class) else {
            return (at, at);
        };
        let start = text[..at.column]
            .trim_end_matches(|it| class(it) == kind)
            .len();
        let tail = &text[at.column..];
        let end = text.len() - tail.trim_start_matches(|it| class(it) == kind).len();
        (Position::new(at.line, start), Position::new(at.line, end))
    }

    /// The byte offset of each user-perceived character, and the end.
    pub fn stops(&self, line: usize) -> Vec<usize> {
        let text = &self.lines[line];
        text.grapheme_indices(true)
            .map(|(at, _)| at)
            .chain([text.len()])
            .collect()
    }

    /// Every place `query` occurs, without overlaps, in either letter case.
    pub fn find(&self, query: &str) -> Vec<(Position, Position)> {
        let mut found = Vec::new();
        if query.is_empty() {
            return found;
        }
        for (line, text) in self.lines.iter().enumerate() {
            let mut at = 0;
            while let Some((start, end)) = find_from(text, query, at) {
                found.push((Position::new(line, start), Position::new(line, end)));
                at = end;
            }
        }
        found
    }
}

/// The first match of a query that isn't empty at or after a byte offset.
fn find_from(text: &str, query: &str, from: usize) -> Option<(usize, usize)> {
    if query.is_ascii() {
        let (text, query) = (text.as_bytes(), query.as_bytes());
        let last = text.len().checked_sub(query.len())?;
        let (lower, upper) = (query[0].to_ascii_lowercase(), query[0].to_ascii_uppercase());
        return (from..=last)
            .find(|&at| {
                (text[at] == lower || text[at] == upper)
                    && text[at..at + query.len()].eq_ignore_ascii_case(query)
            })
            .map(|at| (at, at + query.len()));
    }
    text[from..].char_indices().find_map(|(offset, _)| {
        let start = from + offset;
        let mut wanted = query.chars().flat_map(char::to_lowercase).peekable();
        for (at, character) in text[start..].char_indices() {
            for lower in character.to_lowercase() {
                if wanted.next() != Some(lower) {
                    return None;
                }
            }
            if wanted.peek().is_none() {
                return Some((start, start + at + character.len_utf8()));
            }
        }
        None
    })
}
