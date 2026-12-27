//! The parts of a link: label, destination and title, and the definitions
//! `[label]: destination "title"` that paragraphs start with.

use std::collections::HashMap;

use super::entity::unescape;

/// What a definition names.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    pub url: String,
    pub title: String,
}

/// The definitions of a text, by [`normalized`] label.
pub type References = HashMap<String, Target>;

/// A label as it is compared: without outer white space, inner white space
/// as one space, and in one case.
pub fn normalized(label: &str) -> String {
    let words: Vec<_> = label.split_whitespace().collect();
    // Through upper case, so that `SS` and `ß` are the same letters.
    words.join(" ").to_lowercase().to_uppercase().to_lowercase()
}

/// Reads `[label]`; gives the text between the brackets and the rest.
pub fn label(text: &str) -> Option<(&str, &str)> {
    let inner = text.strip_prefix('[')?;
    let mut escaped = false;
    for (count, (at, character)) in inner.char_indices().enumerate() {
        if count > 999 {
            return None;
        }
        match character {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '[' => return None,
            ']' => {
                let label = &inner[..at];
                return (!label.trim().is_empty()).then_some((label, &inner[at + 1..]));
            }
            _ => {}
        }
    }
    None
}

/// Reads a link's destination, `<...>` or without spaces.
pub fn destination(text: &str) -> Option<(String, &str)> {
    if let Some(inner) = text.strip_prefix('<') {
        let mut escaped = false;
        for (at, character) in inner.char_indices() {
            match character {
                '\n' => return None,
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '<' => return None,
                '>' => return Some((unescape(&inner[..at]), &inner[at + 1..])),
                _ => {}
            }
        }
        return None;
    }
    let mut depth = 0usize;
    let mut escaped = false;
    let mut end = text.len();
    for (at, character) in text.char_indices() {
        if character == ' ' || character.is_ascii_control() {
            end = at;
            break;
        }
        match character {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '(' => {
                depth += 1;
                if depth > 32 {
                    return None;
                }
            }
            ')' if depth == 0 => {
                end = at;
                break;
            }
            ')' => depth -= 1,
            _ => {}
        }
    }
    (end > 0 && depth == 0).then(|| (unescape(&text[..end]), &text[end..]))
}

/// Reads a title in double quotes, single quotes or parentheses.
pub fn title(text: &str) -> Option<(String, &str)> {
    let open = text.chars().next()?;
    let close = match open {
        '"' | '\'' => open,
        '(' => ')',
        _ => return None,
    };
    let inner = &text[1..];
    let mut escaped = false;
    for (at, character) in inner.char_indices() {
        match character {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            _ if character == close => {
                return Some((unescape(&inner[..at]), &inner[at + 1..]));
            }
            '(' if open == '(' => return None,
            _ => {}
        }
    }
    None
}

/// Skips white space with at most one line ending.
pub fn skip_space(text: &str) -> &str {
    let rest = text.trim_start_matches([' ', '\t']);
    match rest.strip_prefix('\n') {
        Some(next) => next.trim_start_matches([' ', '\t']),
        None => rest,
    }
}

/// The rest after a line ending, when nothing else is before it.
fn line_end(text: &str) -> Option<&str> {
    let rest = text.trim_start_matches([' ', '\t']);
    if rest.is_empty() {
        return Some(rest);
    }
    rest.strip_prefix('\n')
}

/// Reads one definition from the start of a paragraph.
fn definition(text: &str) -> Option<(&str, Target, &str)> {
    let (name, rest) = label(text)?;
    let rest = skip_space(rest.strip_prefix(':')?);
    let (url, after_url) = destination(rest)?;
    let before_title = skip_space(after_url);
    if before_title.len() < after_url.len() {
        if let Some((title, rest)) = title(before_title) {
            if let Some(rest) = line_end(rest) {
                return Some((name, Target { url, title }, rest));
            }
        }
    }
    let rest = line_end(after_url)?;
    let title = String::new();
    Some((name, Target { url, title }, rest))
}

/// Takes the definitions a paragraph starts with into `references`, and
/// gives what is left of it. The first definition of a label counts.
pub fn take_definitions<'a>(mut text: &'a str, references: &mut References) -> &'a str {
    while let Some((name, target, rest)) = definition(text) {
        references.entry(normalized(name)).or_insert(target);
        text = rest.trim_start_matches([' ', '\t']);
    }
    text
}
