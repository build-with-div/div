//! `@supports` conditions (CSS Conditional Rules Levels 3 to 5).
//!
//! A declaration is supported when Div's own parser accepts it, a selector
//! when the selector parser does. A property that parses counts as
//! supported even where a named gap remains.

use std::ops::Range;

use crate::css_tokens::{tokenize_spans, Token};
use crate::selector_parser::parse_selector_list;

/// Evaluate an `@supports` prelude. `Err` is a condition CSS drops the
/// whole rule for.
pub fn evaluate(text: &str) -> Result<bool, String> {
    if crate::css_tokens::nests_too_deeply(text) {
        return Err("the `@supports` condition is nested too deeply".to_owned());
    }
    let mut parser = Parser {
        text,
        tokens: tokenize_spans(text),
        at: 0,
        end: 0,
    };
    parser.end = parser.tokens.len();
    let value = parser.condition();
    match value {
        Some(value) if parser.at == parser.end => Ok(value),
        _ => Err(format!("`{}` is not an `@supports` condition", text.trim())),
    }
}

struct Parser<'a> {
    text: &'a str,
    tokens: Vec<(Token, Range<usize>)>,
    at: usize,
    end: usize,
}

impl Parser<'_> {
    fn space(&mut self) -> bool {
        let start = self.at;
        while self.at < self.end && self.tokens[self.at].0 == Token::Whitespace {
            self.at += 1;
        }
        self.at != start
    }

    fn word(&mut self, word: &str) -> bool {
        let found = self.at < self.end
            && matches!(&self.tokens[self.at].0, Token::Ident(name) if name.eq_ignore_ascii_case(word));
        self.at += usize::from(found);
        found
    }

    fn condition(&mut self) -> Option<bool> {
        self.space();
        if self.word("not") {
            if !self.space() {
                return None;
            }
            let value = !self.in_parens()?;
            self.space();
            return Some(value);
        }
        let mut value = self.in_parens()?;
        self.space();
        for (word, all) in [("and", true), ("or", false)] {
            let mut found = false;
            while self.word(word) {
                if !self.space() {
                    return None;
                }
                let next = self.in_parens()?;
                value = if all { value && next } else { value || next };
                self.space();
                found = true;
            }
            if found {
                break;
            }
        }
        Some(value)
    }

    /// The token index of the bracket that closes the one before `from`.
    fn close(&self, from: usize) -> usize {
        let mut depth = 0usize;
        for index in from..self.end {
            match self.tokens[index].0 {
                Token::OpenParen | Token::OpenBracket | Token::OpenBrace | Token::Function(_) => {
                    depth += 1
                }
                Token::CloseParen | Token::CloseBracket | Token::CloseBrace => {
                    if depth == 0 {
                        return index;
                    }
                    depth -= 1;
                }
                _ => {}
            }
        }
        self.end
    }

    fn in_parens(&mut self) -> Option<bool> {
        let (token, span) = self.tokens.get(self.at).filter(|_| self.at < self.end)?;
        let start = span.end;
        let function = match token {
            Token::OpenParen => None,
            Token::Function(name) => Some(name.to_ascii_lowercase()),
            _ => return None,
        };
        let open = self.at + 1;
        let close = self.close(open);
        let inner = &self.text[start
            ..self
                .tokens
                .get(close)
                .map_or(self.text.len(), |t| t.1.start)];
        let value = match function.as_deref() {
            Some("selector") => supports_selector(inner),
            Some("font-format") => supports_font_format(inner),
            // Anything else in parentheses is `<general-enclosed>`: false.
            Some(_) => false,
            None => {
                let end = std::mem::replace(&mut self.end, close);
                self.at = open;
                let nested = self.condition().filter(|_| self.at == close);
                self.end = end;
                nested.unwrap_or_else(|| supports_declaration(inner))
            }
        };
        self.at = (close + 1).min(self.end);
        Some(value)
    }
}

/// Whether Div accepts the declaration `text`, such as `display: grid`.
pub fn supports_declaration(text: &str) -> bool {
    let parsed = crate::parse_style_attribute(text);
    let known = !parsed.declarations.is_empty() || !parsed.custom.is_empty();
    known && parsed.dropped.is_empty() && !text.contains(';')
}

fn supports_selector(text: &str) -> bool {
    parse_selector_list(text, None).is_ok_and(|list| list.len() == 1)
}

/// The formats Div's font loader reads.
fn supports_font_format(text: &str) -> bool {
    let name = text.trim().trim_matches(['"', '\'']).to_ascii_lowercase();
    matches!(
        name.as_str(),
        "opentype" | "truetype" | "collection" | "woff" | "woff2"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // css-conditional-3, section 6: the grammar and its examples.
    #[test]
    fn conditions_combine_declarations() {
        for (text, wanted) in [
            ("(display: grid)", true),
            ("(display: nothing)", false),
            ("not (display: nothing)", true),
            ("(display: grid) and (not (display: nothing))", true),
            ("(display: nothing) or (display: flex)", true),
            (
                "((display: nothing) or (display: flex)) and (color: red)",
                true,
            ),
            ("(--anything: goes)", true),
            ("(color: var(--x))", true),
            ("(width: 1px !important)", true),
            ("selector(a > b:hover)", true),
            ("selector(:no-such-thing)", false),
            // css-fonts-4, section 4.3.1: these name what the loader decodes.
            ("font-format(opentype)", true),
            ("font-format(woff)", true),
            ("font-format(woff2)", true),
            ("font-format(\"woff2\")", true),
            ("not font-format(WOFF2)", false),
            ("font-format(embedded-opentype)", false),
            ("font-format(svg)", false),
            ("no-such-function(1)", false),
            ("(some words)", false),
            // `not(` is a function, which `<general-enclosed>` takes.
            ("not(display: grid)", false),
        ] {
            assert_eq!(evaluate(text), Ok(wanted), "{text}");
        }
        // CSS Syntax 3.3: every line end is a newline.
        for text in [
            "(display: grid)\r\n",
            "(display: grid) and\r\n(color: red)",
            "(display: grid)\rand\u{c}(color:\r\nred)",
            "not\r\n(display: nothing)",
        ] {
            assert_eq!(evaluate(text), Ok(true), "{text:?}");
        }
        for text in [
            "",
            "display: grid",
            "(display: grid) and (color: red) or (color: blue)",
        ] {
            assert!(evaluate(text).is_err(), "{text}");
        }
    }
}
