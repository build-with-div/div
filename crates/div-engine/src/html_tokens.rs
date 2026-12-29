//! Splitting HTML text into tags, text and comments, after the tokenization
//! stage of the HTML Standard (section 13.2.5).
//!
//! It never fails: as the standard asks, every malformed input still gives
//! tokens. Left out: named character references outside [`NAMED`] stay as
//! they are written, and CDATA sections are comments everywhere.
//!
//! The text comes from other programs, so each step looks at a part of it
//! once: the time grows with the length of the text and not faster.

use std::collections::HashSet;

/// One start or end tag.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Tag {
    /// ASCII-lowercase.
    pub name: String,
    /// In source order, names ASCII-lowercase, the first of each name only.
    pub attributes: Vec<(String, String)>,
    pub self_closing: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Token {
    Start(Tag),
    End(Tag),
    Text(String),
    Comment(String),
}

/// How the text after a start tag is read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Content {
    /// Nothing but the end tag ends it, and `&` means itself.
    Raw,
    /// Nothing but the end tag ends it, with character references.
    Escapable,
    /// All the rest is text.
    Plain,
}

fn content_after(name: &str) -> Option<Content> {
    match name {
        "script" | "style" | "xmp" | "iframe" | "noembed" | "noframes" => Some(Content::Raw),
        "title" | "textarea" => Some(Content::Escapable),
        "plaintext" => Some(Content::Plain),
        _ => None,
    }
}

/// The white space of the standard's tokenizer.
pub(crate) fn is_space(character: char) -> bool {
    matches!(character, '\t' | '\n' | '\u{c}' | '\r' | ' ')
}

/// Read `html` into tokens. Neighbouring text is one token.
pub(crate) fn tokenize(html: &str) -> Vec<Token> {
    // "Preprocessing the input stream": line breaks are line feeds.
    let html = html.replace("\r\n", "\n").replace('\r', "\n");
    let mut reader = Reader {
        rest: &html,
        tokens: Vec::new(),
        text: String::new(),
    };
    reader.run();
    reader.tokens
}

struct Reader<'a> {
    rest: &'a str,
    tokens: Vec<Token>,
    text: String,
}

impl<'a> Reader<'a> {
    fn run(&mut self) {
        while !self.rest.is_empty() {
            let next = self.rest.find('<').unwrap_or(self.rest.len());
            let (text, rest) = self.rest.split_at(next);
            self.text.push_str(&decode_references(text, false));
            self.rest = rest;
            if !self.rest.is_empty() {
                self.markup();
            }
        }
        self.flush();
    }

    fn flush(&mut self) {
        // A NUL in text is dropped, as "in body" does.
        let text = std::mem::take(&mut self.text).replace('\0', "");
        if !text.is_empty() {
            self.tokens.push(Token::Text(text));
        }
    }

    fn push(&mut self, token: Token) {
        self.flush();
        self.tokens.push(token);
    }

    /// `rest` starts with `<`.
    fn markup(&mut self) {
        let after = &self.rest[1..];
        let mut characters = after.chars();
        match characters.next() {
            Some(first) if first.is_ascii_alphabetic() => {
                self.rest = after;
                if let Some(tag) = self.tag() {
                    let content = content_after(&tag.name);
                    let name = tag.name.clone();
                    self.push(Token::Start(tag));
                    if let Some(content) = content {
                        self.content(&name, content);
                    }
                }
            }
            Some('/') => match characters.next() {
                Some(first) if first.is_ascii_alphabetic() => {
                    self.rest = &after[1..];
                    if let Some(tag) = self.tag() {
                        self.push(Token::End(tag));
                    }
                }
                // `</>` is nothing.
                Some('>') => self.rest = &after[2..],
                Some(_) => self.bogus_comment(&after[1..]),
                None => {
                    self.text.push_str("</");
                    self.rest = "";
                }
            },
            Some('!') => {
                let after = &after[1..];
                if let Some(comment) = after.strip_prefix("--") {
                    self.comment(comment);
                } else if after
                    .get(..7)
                    .is_some_and(|word| word.eq_ignore_ascii_case("doctype"))
                {
                    let end = after.find('>').map_or(after.len(), |at| at + 1);
                    self.rest = &after[end..];
                } else {
                    self.bogus_comment(after);
                }
            }
            Some('?') => self.bogus_comment(after),
            _ => {
                self.text.push('<');
                self.rest = after;
            }
        }
    }

    fn bogus_comment(&mut self, rest: &'a str) {
        let end = rest.find('>').unwrap_or(rest.len());
        let comment = rest[..end].to_owned();
        self.rest = rest.get(end + 1..).unwrap_or_default();
        self.push(Token::Comment(comment));
    }

    fn comment(&mut self, rest: &'a str) {
        // `<!-->` and `<!--->` are empty comments.
        for empty in [">", "->"] {
            if let Some(rest) = rest.strip_prefix(empty) {
                self.rest = rest;
                self.push(Token::Comment(String::new()));
                return;
            }
        }
        let (comment, rest) = match comment_end_at(rest) {
            Some((at, length)) => (&rest[..at], &rest[at + length..]),
            None => (rest, ""),
        };
        self.rest = rest;
        self.push(Token::Comment(comment.to_owned()));
    }

    /// The text up to the end tag of `name`.
    fn content(&mut self, name: &str, content: Content) {
        let end = match content {
            Content::Plain => self.rest.len(),
            _ if name == "script" => script_end_at(self.rest),
            _ => end_tag_at(self.rest, name),
        };
        let (text, rest) = self.rest.split_at(end);
        if content == Content::Escapable {
            self.text.push_str(&decode_references(text, false));
        } else {
            self.text.push_str(text);
        }
        self.rest = rest;
    }

    /// A tag from its name on. `None` when the input ends inside it: then
    /// the whole tag is dropped.
    fn tag(&mut self) -> Option<Tag> {
        let end = self
            .rest
            .find(|character| is_space(character) || matches!(character, '/' | '>'))
            .unwrap_or(self.rest.len());
        let mut tag = Tag {
            name: replace_nul(&self.rest[..end]).to_ascii_lowercase(),
            ..Tag::default()
        };
        self.rest = &self.rest[end..];
        let mut names = HashSet::new();
        loop {
            self.rest = self.rest.trim_start_matches(is_space);
            if let Some(rest) = self.rest.strip_prefix('>') {
                self.rest = rest;
                return Some(tag);
            }
            if let Some(rest) = self.rest.strip_prefix('/') {
                self.rest = rest;
                if let Some(rest) = rest.strip_prefix('>') {
                    self.rest = rest;
                    tag.self_closing = true;
                    return Some(tag);
                }
                continue;
            }
            if self.rest.is_empty() {
                return None;
            }
            let Some((name, value)) = self.attribute() else {
                self.rest = "";
                return None;
            };
            if names.insert(name.clone()) {
                tag.attributes.push((name, value));
            }
        }
    }

    fn attribute(&mut self) -> Option<(String, String)> {
        // A name can start with `=`; after that `=` ends it.
        let first = self.rest.chars().next()?;
        let end = self.rest[first.len_utf8()..]
            .find(|character| is_space(character) || matches!(character, '/' | '>' | '='))
            .map_or(self.rest.len(), |at| at + first.len_utf8());
        let name = replace_nul(&self.rest[..end]).to_ascii_lowercase();
        self.rest = &self.rest[end..];
        let after = self.rest.trim_start_matches(is_space);
        let Some(value) = after.strip_prefix('=') else {
            return Some((name, String::new()));
        };
        let value = value.trim_start_matches(is_space);
        let (value, rest) = match value.chars().next()? {
            quote @ ('"' | '\'') => {
                let value = &value[1..];
                let end = value.find(quote)?;
                (&value[..end], &value[end + 1..])
            }
            _ => value.split_at(
                value
                    .find(|character| is_space(character) || character == '>')
                    .unwrap_or(value.len()),
            ),
        };
        self.rest = rest;
        Some((name, replace_nul(&decode_references(value, true))))
    }
}

fn replace_nul(text: &str) -> String {
    text.replace('\0', "\u{fffd}")
}

/// Where a comment's end starts, and how long the end is: `-->` or `--!>`.
fn comment_end_at(text: &str) -> Option<(usize, usize)> {
    let mut from = 0;
    while let Some(at) = text[from..].find("--").map(|at| at + from) {
        let after = &text[at + 2..];
        if after.starts_with('>') {
            return Some((at, 3));
        }
        if after.starts_with("!>") {
            return Some((at, 4));
        }
        from = at + 1;
    }
    None
}

/// Where the end tag that closes a raw text element of `name` starts.
fn end_tag_at(text: &str, name: &str) -> usize {
    let mut from = 0;
    while let Some(at) = text[from..].find("</").map(|at| at + from) {
        if starts_with_name(&text[at + 2..], name) {
            return at;
        }
        from = at + 2;
    }
    text.len()
}

/// Whether `text` starts with a tag's `name` and what ends a name.
fn starts_with_name(text: &str, name: &str) -> bool {
    text.get(..name.len())
        .is_some_and(|found| found.eq_ignore_ascii_case(name))
        && text[name.len()..]
            .chars()
            .next()
            .is_some_and(|next| is_space(next) || matches!(next, '/' | '>'))
}

/// Where the end tag of a script starts. Between `<!--` and `-->` a script can
/// hold another one with its end tag (sections 13.2.5.18 to 13.2.5.31).
fn script_end_at(text: &str) -> usize {
    let (mut in_comment, mut in_script) = (false, false);
    for (at, character) in text.char_indices() {
        let rest = &text[at..];
        if character == '-' && in_comment && rest.starts_with("-->") {
            (in_comment, in_script) = (false, false);
        }
        if character != '<' {
            continue;
        }
        if rest[1..].starts_with('/') && starts_with_name(&rest[2..], "script") {
            if !in_script {
                return at;
            }
            in_script = false;
        } else if in_comment && starts_with_name(&rest[1..], "script") {
            in_script = true;
        } else if rest.starts_with("<!--") {
            in_comment = true;
        }
    }
    text.len()
}

/// Replace character references (section 13.2.5.72 and on).
fn decode_references(text: &str, attribute: bool) -> String {
    let mut decoded = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        decoded.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let read = match rest.strip_prefix('#') {
            Some(number) => numeric_reference(number).map(|(value, length)| (value, length + 1)),
            None => named_reference(rest, attribute),
        };
        match read {
            Some((value, length)) => {
                decoded.push(value);
                rest = &rest[length..];
            }
            None => decoded.push('&'),
        }
    }
    decoded.push_str(rest);
    decoded
}

/// The character a number after `&#` stands for, and how long the number is.
fn numeric_reference(text: &str) -> Option<(char, usize)> {
    let (radix, prefix) = match text.as_bytes().first() {
        Some(b'x' | b'X') => (16, 1),
        _ => (10, 0),
    };
    let digits = text[prefix..]
        .find(|character: char| !character.is_digit(radix))
        .unwrap_or(text.len() - prefix);
    if digits == 0 {
        return None;
    }
    // More digits than fit are outside Unicode in any case.
    let code = u32::from_str_radix(&text[prefix..prefix + digits], radix).unwrap_or(u32::MAX);
    let mut length = prefix + digits;
    if text[length..].starts_with(';') {
        length += 1;
    }
    let value = match code {
        0 => '\u{fffd}',
        0x80..=0x9f => WINDOWS_1252[(code - 0x80) as usize],
        _ => char::from_u32(code).unwrap_or('\u{fffd}'),
    };
    Some((value, length))
}

/// What the numbers 0x80 to 0x9F stand for ("Numeric character reference end
/// state"): the characters of windows-1252, and themselves where it has none.
const WINDOWS_1252: [char; 32] = [
    '\u{20ac}', '\u{81}', '\u{201a}', '\u{192}', '\u{201e}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{2c6}', '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{8d}', '\u{17d}', '\u{8f}',
    '\u{90}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{2dc}', '\u{2122}', '\u{161}', '\u{203a}', '\u{153}', '\u{9d}', '\u{17e}', '\u{178}',
];

/// The names HTML knows without a semicolon too, for U+00A0 to U+00FF.
const LATIN_1: [&str; 96] = [
    "nbsp", "iexcl", "cent", "pound", "curren", "yen", "brvbar", "sect", "uml", "copy", "ordf",
    "laquo", "not", "shy", "reg", "macr", "deg", "plusmn", "sup2", "sup3", "acute", "micro",
    "para", "middot", "cedil", "sup1", "ordm", "raquo", "frac14", "frac12", "frac34", "iquest",
    "Agrave", "Aacute", "Acirc", "Atilde", "Auml", "Aring", "AElig", "Ccedil", "Egrave", "Eacute",
    "Ecirc", "Euml", "Igrave", "Iacute", "Icirc", "Iuml", "ETH", "Ntilde", "Ograve", "Oacute",
    "Ocirc", "Otilde", "Ouml", "times", "Oslash", "Ugrave", "Uacute", "Ucirc", "Uuml", "Yacute",
    "THORN", "szlig", "agrave", "aacute", "acirc", "atilde", "auml", "aring", "aelig", "ccedil",
    "egrave", "eacute", "ecirc", "euml", "igrave", "iacute", "icirc", "iuml", "eth", "ntilde",
    "ograve", "oacute", "ocirc", "otilde", "ouml", "divide", "oslash", "ugrave", "uacute", "ucirc",
    "uuml", "yacute", "thorn", "yuml",
];

/// The other names that work without a semicolon.
const LEGACY: &[(&str, char)] = &[
    ("amp", '&'),
    ("AMP", '&'),
    ("lt", '<'),
    ("LT", '<'),
    ("gt", '>'),
    ("GT", '>'),
    ("quot", '"'),
    ("QUOT", '"'),
    ("COPY", '\u{a9}'),
    ("REG", '\u{ae}'),
];

/// Names that need the semicolon: the punctuation, signs, arrows and Greek
/// letters word processors and web pages write.
const NAMED: &[(&str, char)] = &[
    ("apos", '\''),
    ("Tab", '\t'),
    ("NewLine", '\n'),
    ("excl", '!'),
    ("num", '#'),
    ("dollar", '$'),
    ("percnt", '%'),
    ("lpar", '('),
    ("rpar", ')'),
    ("ast", '*'),
    ("plus", '+'),
    ("comma", ','),
    ("period", '.'),
    ("sol", '/'),
    ("colon", ':'),
    ("semi", ';'),
    ("equals", '='),
    ("quest", '?'),
    ("commat", '@'),
    ("lbrack", '['),
    ("bsol", '\\'),
    ("rbrack", ']'),
    ("Hat", '^'),
    ("lowbar", '_'),
    ("grave", '`'),
    ("lbrace", '{'),
    ("vert", '|'),
    ("rbrace", '}'),
    ("OElig", '\u{152}'),
    ("oelig", '\u{153}'),
    ("Scaron", '\u{160}'),
    ("scaron", '\u{161}'),
    ("Yuml", '\u{178}'),
    ("fnof", '\u{192}'),
    ("circ", '\u{2c6}'),
    ("tilde", '\u{2dc}'),
    ("Alpha", '\u{391}'),
    ("Beta", '\u{392}'),
    ("Gamma", '\u{393}'),
    ("Delta", '\u{394}'),
    ("Epsilon", '\u{395}'),
    ("Zeta", '\u{396}'),
    ("Eta", '\u{397}'),
    ("Theta", '\u{398}'),
    ("Iota", '\u{399}'),
    ("Kappa", '\u{39a}'),
    ("Lambda", '\u{39b}'),
    ("Mu", '\u{39c}'),
    ("Nu", '\u{39d}'),
    ("Xi", '\u{39e}'),
    ("Omicron", '\u{39f}'),
    ("Pi", '\u{3a0}'),
    ("Rho", '\u{3a1}'),
    ("Sigma", '\u{3a3}'),
    ("Tau", '\u{3a4}'),
    ("Upsilon", '\u{3a5}'),
    ("Phi", '\u{3a6}'),
    ("Chi", '\u{3a7}'),
    ("Psi", '\u{3a8}'),
    ("Omega", '\u{3a9}'),
    ("alpha", '\u{3b1}'),
    ("beta", '\u{3b2}'),
    ("gamma", '\u{3b3}'),
    ("delta", '\u{3b4}'),
    ("epsilon", '\u{3b5}'),
    ("zeta", '\u{3b6}'),
    ("eta", '\u{3b7}'),
    ("theta", '\u{3b8}'),
    ("iota", '\u{3b9}'),
    ("kappa", '\u{3ba}'),
    ("lambda", '\u{3bb}'),
    ("mu", '\u{3bc}'),
    ("nu", '\u{3bd}'),
    ("xi", '\u{3be}'),
    ("omicron", '\u{3bf}'),
    ("pi", '\u{3c0}'),
    ("rho", '\u{3c1}'),
    ("sigmaf", '\u{3c2}'),
    ("sigma", '\u{3c3}'),
    ("tau", '\u{3c4}'),
    ("upsilon", '\u{3c5}'),
    ("phi", '\u{3c6}'),
    ("chi", '\u{3c7}'),
    ("psi", '\u{3c8}'),
    ("omega", '\u{3c9}'),
    ("ensp", '\u{2002}'),
    ("emsp", '\u{2003}'),
    ("thinsp", '\u{2009}'),
    ("zwnj", '\u{200c}'),
    ("zwj", '\u{200d}'),
    ("lrm", '\u{200e}'),
    ("rlm", '\u{200f}'),
    ("ndash", '\u{2013}'),
    ("mdash", '\u{2014}'),
    ("lsquo", '\u{2018}'),
    ("rsquo", '\u{2019}'),
    ("sbquo", '\u{201a}'),
    ("ldquo", '\u{201c}'),
    ("rdquo", '\u{201d}'),
    ("bdquo", '\u{201e}'),
    ("dagger", '\u{2020}'),
    ("Dagger", '\u{2021}'),
    ("bull", '\u{2022}'),
    ("hellip", '\u{2026}'),
    ("permil", '\u{2030}'),
    ("prime", '\u{2032}'),
    ("Prime", '\u{2033}'),
    ("lsaquo", '\u{2039}'),
    ("rsaquo", '\u{203a}'),
    ("oline", '\u{203e}'),
    ("frasl", '\u{2044}'),
    ("euro", '\u{20ac}'),
    ("trade", '\u{2122}'),
    ("larr", '\u{2190}'),
    ("uarr", '\u{2191}'),
    ("rarr", '\u{2192}'),
    ("darr", '\u{2193}'),
    ("harr", '\u{2194}'),
    ("part", '\u{2202}'),
    ("sum", '\u{2211}'),
    ("minus", '\u{2212}'),
    ("radic", '\u{221a}'),
    ("infin", '\u{221e}'),
    ("cap", '\u{2229}'),
    ("int", '\u{222b}'),
    ("asymp", '\u{2248}'),
    ("ne", '\u{2260}'),
    ("equiv", '\u{2261}'),
    ("le", '\u{2264}'),
    ("ge", '\u{2265}'),
    ("loz", '\u{25ca}'),
    ("Tab", '\t'),
    ("NewLine", '\n'),
    ("lowbar", '_'),
];

/// The character a name after `&` stands for, and how much text it takes.
fn named_reference(text: &str, attribute: bool) -> Option<(char, usize)> {
    let end = text
        .find(|character: char| !character.is_ascii_alphanumeric())
        .unwrap_or(text.len());
    let name = &text[..end];
    let legacy = |name: &str| {
        LATIN_1
            .iter()
            .position(|known| *known == name)
            .and_then(|at| char::from_u32(0xa0 + at as u32))
            .or_else(|| {
                LEGACY
                    .iter()
                    .find(|(known, _)| *known == name)
                    .map(|(_, value)| *value)
            })
    };
    if text[end..].starts_with(';') {
        let known = legacy(name).or_else(|| {
            NAMED
                .iter()
                .find(|(known, _)| *known == name)
                .map(|(_, value)| *value)
        });
        if let Some(value) = known {
            return Some((value, end + 1));
        }
    }
    // Without a semicolon the longest name that fits counts, but in an
    // attribute only when no letter, digit or `=` follows it.
    let length = (2..=end.min(6))
        .rev()
        .find(|length| legacy(&name[..*length]).is_some())?;
    let follows = text[length..].chars().next();
    if attribute && follows.is_some_and(|next| next == '=' || next.is_ascii_alphanumeric()) {
        return None;
    }
    Some((legacy(&name[..length])?, length))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(html: &str) -> String {
        match tokenize(html).as_slice() {
            [] => String::new(),
            [Token::Text(text)] => text.clone(),
            other => panic!("not one text: {other:?}"),
        }
    }

    fn start(html: &str) -> Tag {
        match tokenize(html).into_iter().next() {
            Some(Token::Start(tag)) => tag,
            other => panic!("not a start tag: {other:?}"),
        }
    }

    #[test]
    fn character_references_follow_the_standard() {
        assert_eq!(text("a &amp; b &lt;c&gt; &quot;"), "a & b <c> \"");
        assert_eq!(text("&#65;&#x42;&#X43 &#128;&#0;"), "ABC \u{20ac}\u{fffd}");
        assert_eq!(
            text("&nbsp;&copy &notit; &yuml;"),
            "\u{a0}\u{a9} \u{ac}it; \u{ff}"
        );
        assert_eq!(text("&;&#;&#x;&unknown; &"), "&;&#;&#x;&unknown; &");
        assert_eq!(text("&#99999999999999;"), "\u{fffd}");
        assert_eq!(text("&hellip;&hellip"), "\u{2026}&hellip");
    }

    #[test]
    fn a_name_in_an_attribute_needs_an_end() {
        let tag = start("<a href='?a=1&copy=2&amp;b=3&lt'>");
        assert_eq!(tag.attributes[0].1, "?a=1&copy=2&b=3<");
    }

    #[test]
    fn attributes_are_read_in_every_quoting() {
        let tag = start("<IMG a=1 B = \"2 3\" c='4>5' d /e a=9 =f=g/>");
        assert_eq!(tag.name, "img");
        let pairs: Vec<_> = tag
            .attributes
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        assert_eq!(
            pairs,
            [
                ("a", "1"),
                ("b", "2 3"),
                ("c", "4>5"),
                ("d", ""),
                ("e", ""),
                ("=f", "g/"),
            ]
        );
        assert!(start("<br/>").self_closing);
    }

    #[test]
    fn raw_text_ends_at_its_own_end_tag_only() {
        let tokens = tokenize("<script>if (a</b) '</scripts>' &amp;</SCRIPT >x");
        assert_eq!(tokens.len(), 4, "{tokens:?}");
        assert_eq!(
            tokens[1],
            Token::Text("if (a</b) '</scripts>' &amp;".into())
        );
        assert_eq!(tokens[3], Token::Text("x".into()));
        for script in [
            "<!--<script></script>x()",
            "<!-- </b> <script >a</script > <SCRIPT/>b</script> ",
            "<!--> <script>",
            "<!--<script>--><script>",
            "<!--a<scripts>",
        ] {
            let tokens = tokenize(&format!("<script>{script}</script>x"));
            assert_eq!(tokens[1], Token::Text(script.into()));
            assert_eq!(tokens[3], Token::Text("x".into()));
        }
    }

    #[test]
    fn comments_doctypes_and_broken_markup() {
        assert_eq!(text("<!DOCTYPE html>a"), "a");
        assert_eq!(text("a < b"), "a < b");
        assert_eq!(text("a</>b"), "ab");
        assert_eq!(text("a<b"), "a");
        assert_eq!(text("a<b title='x>"), "a");
        assert_eq!(text("a</"), "a</");
        assert_eq!(
            tokenize("<!--a--><!--><?xml?><!--b--!></ c><!--d--!e--->"),
            ["a", "", "?xml?", "b", " c", "d--!e-"].map(|comment| Token::Comment(comment.into()))
        );
        assert_eq!(text("a\r\nb\rc\0d"), "a\nb\ncd");
    }
}
