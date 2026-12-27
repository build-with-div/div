//! Inline content: code spans, emphasis, links, images, raw HTML and line
//! breaks (CommonMark 6), with strikethrough and bare links.

use super::entity::reference;
use super::reference::{destination, label, normalized, skip_space, title, References, Target};
use super::{plain_text, Inline};

/// What inline content needs from the rest of the text.
#[derive(Default)]
pub struct Context {
    pub references: References,
    /// The labels of the footnotes that have a definition.
    pub footnotes: Vec<String>,
    /// Their uses so far: the index into `footnotes` and the count, in the
    /// order of the first use.
    pub used: Vec<(usize, usize)>,
}

enum Item {
    Node(Inline),
    /// A run of `*`, `_` or `~`.
    Run {
        mark: char,
        count: usize,
        whole: usize,
        opens: bool,
        closes: bool,
    },
    /// `[` or `![`, which starts a link's text if a `]` turns up.
    Bracket {
        image: bool,
        active: bool,
        after: usize,
    },
}

struct Parser<'a> {
    text: &'a str,
    at: usize,
    items: Vec<Item>,
    /// Where in `items` the open brackets are.
    brackets: Vec<usize>,
    /// Lengths of backtick runs that have no partner further on.
    lone_ticks: Vec<usize>,
    /// Whether the text can hold an e-mail address at all.
    has_at_sign: bool,
}

/// Parses the text of a paragraph, a heading or a table cell.
pub fn parse(text: &str, context: &mut Context) -> Vec<Inline> {
    let mut parser = Parser {
        text: text.trim_matches([' ', '\t', '\n']),
        at: 0,
        items: Vec::new(),
        brackets: Vec::new(),
        lone_ticks: Vec::new(),
        has_at_sign: text.contains('@'),
    };
    while parser.at < parser.text.len() {
        parser.step(context);
    }
    resolve(parser.items)
}

impl<'a> Parser<'a> {
    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    fn push_text(&mut self, text: &str) {
        if let Some(Item::Node(Inline::Text(last))) = self.items.last_mut() {
            last.push_str(text);
        } else {
            self.items.push(Item::Node(Inline::Text(text.to_owned())));
        }
    }

    fn push(&mut self, inline: Inline) {
        self.items.push(Item::Node(inline));
    }

    fn step(&mut self, context: &mut Context) {
        let rest = self.rest();
        let first = rest.chars().next().unwrap_or_default();
        match first {
            '\\' => self.escape(),
            '`' => self.code(),
            '*' | '_' | '~' => self.run(first),
            '[' => self.open_bracket(false, 1),
            '!' if rest.starts_with("![") => self.open_bracket(true, 2),
            ']' => self.close_bracket(context),
            '<' => self.angle(),
            '&' => match reference(rest) {
                Some((character, length)) => {
                    self.push_text(&character);
                    self.at += length;
                }
                None => self.take(1),
            },
            '\n' => self.line_ending(),
            _ => {
                if let Some((url, length)) = self.bare_link() {
                    let shown = rest[..length].to_owned();
                    self.push(Inline::Link {
                        url,
                        title: String::new(),
                        content: vec![Inline::Text(shown)],
                    });
                    self.at += length;
                    return;
                }
                // Up to the next character that can mean something.
                let mut previous = first;
                let mut end = rest.len();
                for (at, character) in rest.char_indices().skip(1) {
                    let special = matches!(
                        character,
                        '\\' | '`' | '*' | '_' | '~' | '[' | ']' | '!' | '<' | '&' | '\n'
                    );
                    if special
                        || (matches!(character, 'h' | 'w' | 'H' | 'W')
                            && !previous.is_alphanumeric())
                        || self.has_at_sign
                            && previous.is_whitespace()
                            && rest[at..]
                                .split(char::is_whitespace)
                                .next()
                                .is_some_and(|word| word.contains('@'))
                    {
                        end = at;
                        break;
                    }
                    previous = character;
                }
                self.take(end);
            }
        }
    }

    /// Takes `length` bytes as text.
    fn take(&mut self, length: usize) {
        let text = &self.rest()[..length];
        self.push_text(text);
        self.at += length;
    }

    fn escape(&mut self) {
        match self.rest()[1..].chars().next() {
            Some('\n') => {
                self.push(Inline::HardBreak);
                self.at += 2;
                self.skip_spaces();
            }
            Some(next) if next.is_ascii_punctuation() => {
                self.at += 1;
                self.take(1);
            }
            _ => self.take(1),
        }
    }

    fn skip_spaces(&mut self) {
        let rest = self.rest();
        self.at += rest.len() - rest.trim_start_matches([' ', '\t']).len();
    }

    fn line_ending(&mut self) {
        let mut hard = false;
        if let Some(Item::Node(Inline::Text(last))) = self.items.last_mut() {
            hard = last.ends_with("  ");
            last.truncate(last.trim_end_matches([' ', '\t']).len());
            if last.is_empty() {
                self.items.pop();
            }
        }
        self.push(if hard {
            Inline::HardBreak
        } else {
            Inline::SoftBreak
        });
        self.at += 1;
        self.skip_spaces();
    }

    fn code(&mut self) {
        let rest = self.rest();
        let ticks = rest.len() - rest.trim_start_matches('`').len();
        if !self.lone_ticks.contains(&ticks) {
            let mut at = ticks;
            while let Some(found) = rest[at..].find('`') {
                let start = at + found;
                let run = rest[start..].len() - rest[start..].trim_start_matches('`').len();
                if run == ticks {
                    let code = rest[ticks..start].replace('\n', " ");
                    let inner = code
                        .strip_prefix(' ')
                        .and_then(|code| code.strip_suffix(' '))
                        .filter(|_| !code.trim_matches(' ').is_empty());
                    let code = inner.unwrap_or(&code).to_owned();
                    self.push(Inline::Code(code));
                    self.at += start + run;
                    return;
                }
                at = start + run;
            }
            self.lone_ticks.push(ticks);
        }
        self.take(ticks);
    }

    /// A run of emphasis marks, and what the characters around it let it do
    /// (CommonMark 6.2).
    fn run(&mut self, mark: char) {
        let rest = self.rest();
        let count = rest.len() - rest.trim_start_matches(mark).len();
        let before = self.text[..self.at].chars().next_back().unwrap_or('\n');
        let after = rest[count..].chars().next().unwrap_or('\n');
        let left = !after.is_whitespace()
            && (!is_punctuation(after) || before.is_whitespace() || is_punctuation(before));
        let right = !before.is_whitespace()
            && (!is_punctuation(before) || after.is_whitespace() || is_punctuation(after));
        let (opens, closes) = match mark {
            '_' => (
                left && (!right || is_punctuation(before)),
                right && (!left || is_punctuation(after)),
            ),
            '~' => (left && count <= 2, right && count <= 2),
            _ => (left, right),
        };
        self.items.push(Item::Run {
            mark,
            count,
            whole: count,
            opens,
            closes,
        });
        self.at += count;
    }

    fn open_bracket(&mut self, image: bool, length: usize) {
        self.at += length;
        self.brackets.push(self.items.len());
        self.items.push(Item::Bracket {
            image,
            active: true,
            after: self.at,
        });
    }

    fn close_bracket(&mut self, context: &mut Context) {
        let end = self.at;
        self.at += 1;
        let Some(opener) = self.brackets.pop() else {
            self.push_text("]");
            return;
        };
        let Item::Bracket {
            image,
            active,
            after,
        } = self.items[opener]
        else {
            unreachable!("brackets holds the indices of bracket items");
        };
        let inside = &self.text[after..end];
        if let Some(label) = inside.strip_prefix('^').filter(|_| active) {
            if let Some(footnote) = footnote(label, context) {
                self.items.truncate(opener);
                if image {
                    self.push_text("!");
                }
                self.push(footnote);
                return;
            }
        }
        let target = if active {
            self.target(inside, context)
        } else {
            None
        };
        let Some(Target { url, title }) = target else {
            self.items[opener] =
                Item::Node(Inline::Text(if image { "![" } else { "[" }.to_owned()));
            self.push_text("]");
            return;
        };
        let content = resolve(self.items.split_off(opener + 1));
        self.items.pop();
        if image {
            let alt = plain_text(&content);
            self.push(Inline::Image { url, title, alt });
        } else {
            self.push(Inline::Link {
                url,
                title,
                content,
            });
            // A link holds no other link.
            for &index in &self.brackets {
                if let Item::Bracket {
                    image: false,
                    active,
                    ..
                } = &mut self.items[index]
                {
                    *active = false;
                }
            }
        }
    }

    /// What the brackets that just closed link to: `(...)`, `[label]`, `[]`
    /// or nothing after them.
    fn target(&mut self, inside: &str, context: &Context) -> Option<Target> {
        let rest = self.rest();
        if let Some((target, rest)) = inline_target(rest) {
            self.at = self.text.len() - rest.len();
            return Some(target);
        }
        if let Some((label, rest)) = label(rest) {
            let target = context.references.get(&normalized(label))?.clone();
            self.at = self.text.len() - rest.len();
            return Some(target);
        }
        let whole = format!("[{inside}]");
        let (label, _) = label(&whole).filter(|(_, rest)| rest.is_empty())?;
        let target = context.references.get(&normalized(label))?.clone();
        if rest.starts_with("[]") {
            self.at += 2;
        }
        Some(target)
    }

    /// `<https://...>`, `<name@host>` or raw HTML.
    fn angle(&mut self) {
        let rest = self.rest();
        if let Some(end) = rest.find('>') {
            let inner = &rest[1..end];
            let url = if is_absolute_uri(inner) {
                Some(inner.to_owned())
            } else if email_length(inner) == Some(inner.len()) {
                Some(format!("mailto:{inner}"))
            } else {
                None
            };
            if let Some(url) = url {
                self.push(Inline::Link {
                    url,
                    title: String::new(),
                    content: vec![Inline::Text(inner.to_owned())],
                });
                self.at += end + 1;
                return;
            }
        }
        match html_length(rest) {
            Some(length) => {
                self.push(Inline::Html(rest[..length].to_owned()));
                self.at += length;
            }
            None => self.take(1),
        }
    }

    /// A link without any marks: where it goes and how long it is.
    fn bare_link(&self) -> Option<(String, usize)> {
        let before = self.text[..self.at].chars().next_back();
        if before.is_some_and(|c| !c.is_whitespace() && !matches!(c, '*' | '_' | '~' | '(')) {
            return None;
        }
        // Link text is no place for another link.
        if self.brackets.iter().any(|&index| {
            matches!(self.items[index], Item::Bracket { active: true, image: false, after }
                if self.closes_as_link(after))
        }) {
            return None;
        }
        let rest = self.rest();
        let lower = rest.get(..8.min(rest.len())).map(str::to_ascii_lowercase);
        let lower = lower.as_deref().unwrap_or_default();
        let (prefix, scheme) = if lower.starts_with("https://") {
            ("", 8)
        } else if lower.starts_with("http://") {
            ("", 7)
        } else if lower.starts_with("www.") {
            ("http://", 0)
        } else {
            let length = email_length(rest)?;
            let next = rest[length..].chars().next();
            if !rest[..length].contains('.') || matches!(next, Some('-' | '_')) {
                return None;
            }
            let shown = &rest[..length];
            // The dot has to be in the host.
            shown.split('@').nth(1).filter(|host| host.contains('.'))?;
            return Some((format!("mailto:{shown}"), length));
        };
        let end = rest
            .find(|c: char| c.is_whitespace() || c == '<')
            .unwrap_or(rest.len());
        let host_end = rest[scheme..end]
            .find(['/', '?', '#', ':'])
            .map_or(end, |at| scheme + at);
        let host = &rest[scheme..host_end];
        let labels: Vec<_> = host.trim_end_matches(is_trailing).split('.').collect();
        let named = labels.iter().all(|label| {
            label
                .chars()
                .all(|c| c.is_alphanumeric() || "-_".contains(c))
        });
        if !named || labels.len() < 2 && scheme == 0 || labels[0].is_empty() {
            return None;
        }
        if labels.iter().rev().take(2).any(|label| label.contains('_')) {
            return None;
        }
        let length = without_trailing(&rest[..end]);
        (length > scheme).then(|| (format!("{prefix}{}", &rest[..length]), length))
    }

    /// Whether the bracket whose content starts at `after` has its `](`
    /// further on.
    fn closes_as_link(&self, after: usize) -> bool {
        let mut depth = 0usize;
        let mut escaped = false;
        for (at, character) in self.text[after..].char_indices() {
            match character {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '[' => depth += 1,
                ']' if depth == 0 => return self.text[after + at + 1..].starts_with(['(', '[']),
                ']' => depth -= 1,
                _ => {}
            }
        }
        false
    }
}

fn is_trailing(character: char) -> bool {
    matches!(
        character,
        '?' | '!' | '.' | ',' | ':' | '*' | '_' | '~' | '\'' | '"'
    )
}

/// The length of a bare link without the punctuation of the sentence around
/// it: closing marks, a `)` without its `(`, and a character reference.
fn without_trailing(link: &str) -> usize {
    let mut link = link;
    loop {
        let trimmed = link.trim_end_matches(is_trailing);
        let trimmed = if trimmed.ends_with(')')
            && trimmed.matches(')').count() > trimmed.matches('(').count()
        {
            &trimmed[..trimmed.len() - 1]
        } else if trimmed.ends_with(';') {
            match trimmed.rfind('&') {
                Some(at)
                    if at + 2 < trimmed.len()
                        && trimmed[at + 1..trimmed.len() - 1]
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric()) =>
                {
                    &trimmed[..at]
                }
                _ => trimmed,
            }
        } else {
            trimmed
        };
        if trimmed.len() == link.len() {
            return link.len();
        }
        link = trimmed;
    }
}

/// `(destination "title")`.
fn inline_target(text: &str) -> Option<(Target, &str)> {
    let start = skip_space(text.strip_prefix('(')?);
    if let Some(rest) = start.strip_prefix(')') {
        let (url, title) = Default::default();
        return Some((Target { url, title }, rest));
    }
    let (url, after_url) = destination(start)?;
    let next = skip_space(after_url);
    let (title, rest) = match title(next) {
        Some((title, rest)) if next.len() < after_url.len() => (title, skip_space(rest)),
        _ => (String::new(), next),
    };
    Some((Target { url, title }, rest.strip_prefix(')')?))
}

fn footnote(label: &str, context: &mut Context) -> Option<Inline> {
    let label = normalized(label);
    let defined = context.footnotes.iter().position(|known| *known == label)?;
    let index = context.used.iter().position(|(known, _)| *known == defined);
    let index = index.unwrap_or_else(|| {
        context.used.push((defined, 0));
        context.used.len() - 1
    });
    context.used[index].1 += 1;
    let nth = context.used[index].1;
    Some(Inline::Footnote { index, nth })
}

/// Pairs the emphasis runs in `items`; what stays alone is text.
///
/// Runs are taken from the left. One that can close looks back for the
/// nearest one that can open, and everything between becomes its content.
fn resolve(items: Vec<Item>) -> Vec<Inline> {
    let mut done: Vec<Item> = Vec::new();
    // Below these there is no opener for a mark, by what else decides it.
    let mut floors: Vec<((char, bool, usize), usize)> = Vec::new();
    for item in items {
        let Item::Run {
            mark,
            mut count,
            whole,
            opens,
            closes,
        } = item
        else {
            done.push(item);
            continue;
        };
        while closes && count > 0 {
            let key = (mark, opens, whole % 3);
            let floor = floors
                .iter()
                .find(|(known, _)| *known == key)
                .map_or(0, |(_, floor)| *floor);
            let pairs = |other: &Item| match *other {
                Item::Run {
                    mark: other,
                    whole: length,
                    opens: true,
                    closes: also,
                    ..
                } if other == mark => {
                    if mark == '~' {
                        return length == whole;
                    }
                    // The rule of three.
                    !((opens || also)
                        && (length + whole) % 3 == 0
                        && !(length % 3 == 0 && whole % 3 == 0))
                }
                _ => false,
            };
            let Some(opener) = done
                .iter()
                .skip(floor)
                .rposition(pairs)
                .map(|at| at + floor)
            else {
                match floors.iter_mut().find(|(known, _)| *known == key) {
                    Some((_, floor)) => *floor = done.len(),
                    None => floors.push((key, done.len())),
                }
                break;
            };
            let content = finish(done.split_off(opener + 1));
            for (_, floor) in &mut floors {
                *floor = (*floor).min(opener);
            }
            let Item::Run { count: open, .. } = &mut done[opener] else {
                unreachable!("only runs pair");
            };
            let used = if mark == '~' {
                whole
            } else if *open >= 2 && count >= 2 {
                2
            } else {
                1
            };
            *open -= used;
            count -= used;
            if *open == 0 {
                done.pop();
            }
            done.push(Item::Node(match (mark, used) {
                ('~', _) => Inline::Strikethrough(content),
                (_, 2) => Inline::Strong(content),
                _ => Inline::Emphasis(content),
            }));
        }
        if count > 0 {
            done.push(Item::Run {
                mark,
                count,
                whole,
                opens,
                closes,
            });
        }
    }
    finish(done)
}

/// Turns what never found a partner into text and joins neighbours.
fn finish(items: Vec<Item>) -> Vec<Inline> {
    let mut content: Vec<Inline> = Vec::with_capacity(items.len());
    for item in items {
        let inline = match item {
            Item::Node(inline) => inline,
            Item::Run { mark, count, .. } => Inline::Text(String::from(mark).repeat(count)),
            Item::Bracket { image: true, .. } => Inline::Text("![".to_owned()),
            Item::Bracket { .. } => Inline::Text("[".to_owned()),
        };
        match (content.last_mut(), inline) {
            (Some(Inline::Text(last)), Inline::Text(text)) => last.push_str(&text),
            (_, inline) => content.push(inline),
        }
    }
    content
}

fn is_punctuation(character: char) -> bool {
    if character.is_ascii() {
        return character.is_ascii_punctuation();
    }
    // Punctuation and symbols: what is no letter, number, space or control.
    !character.is_alphanumeric() && !character.is_whitespace() && !character.is_control()
}

fn is_absolute_uri(text: &str) -> bool {
    let Some((scheme, rest)) = text.split_once(':') else {
        return false;
    };
    (2..=32).contains(&scheme.len())
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"+.-".contains(&b))
        && !rest.contains(|c: char| c == ' ' || c == '<' || c.is_ascii_control())
}

/// The length of the e-mail address `text` starts with, by the HTML
/// Standard's rule.
fn email_length(text: &str) -> Option<usize> {
    let name = text
        .bytes()
        .position(|b| !(b.is_ascii_alphanumeric() || b".!#$%&'*+/=?^_`{|}~-".contains(&b)))?;
    if name == 0 || text.as_bytes()[name] != b'@' {
        return None;
    }
    let host = &text[name + 1..];
    let end = host
        .bytes()
        .position(|b| !(b.is_ascii_alphanumeric() || b == b'-' || b == b'.'))
        .unwrap_or(host.len());
    let host = host[..end].trim_end_matches(['.', '-']);
    let valid = !host.is_empty()
        && host.split('.').all(|label| {
            (1..=63).contains(&label.len()) && !label.starts_with('-') && !label.ends_with('-')
        });
    valid.then(|| name + 1 + host.len())
}

/// The length of the tag, comment, instruction, declaration or CDATA section
/// `text` starts with.
pub fn html_length(text: &str) -> Option<usize> {
    let ending = |start: usize, end: &str| Some(start + text.get(start..)?.find(end)? + end.len());
    if text.starts_with("<!-->") {
        return Some(5);
    }
    if text.starts_with("<!--->") {
        return Some(6);
    }
    if text.starts_with("<!--") {
        return ending(4, "-->");
    }
    if text.starts_with("<?") {
        return ending(2, "?>");
    }
    if text.starts_with("<![CDATA[") {
        return ending(9, "]]>");
    }
    if text.starts_with("<!") {
        return text[2..]
            .starts_with(|c: char| c.is_ascii_alphabetic())
            .then(|| ending(2, ">"))?;
    }
    tag_length(text)
}

/// The length of a complete opening or closing tag.
pub fn tag_length(text: &str) -> Option<usize> {
    let inner = text.strip_prefix('<')?;
    let (closing, inner) = match inner.strip_prefix('/') {
        Some(inner) => (true, inner),
        None => (false, inner),
    };
    if !inner.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let mut rest = inner.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '-');
    loop {
        let next = rest.trim_start_matches(|c: char| c.is_ascii_whitespace());
        let spaced = next.len() < rest.len();
        if let Some(after) = next.strip_prefix('>') {
            return Some(text.len() - after.len());
        }
        if closing {
            return None;
        }
        if let Some(after) = next.strip_prefix("/>") {
            return Some(text.len() - after.len());
        }
        if !spaced || !next.starts_with(|c: char| c.is_ascii_alphabetic() || "_:".contains(c)) {
            return None;
        }
        rest = next.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || "_.:-".contains(c));
        let value = rest.trim_start_matches(|c: char| c.is_ascii_whitespace());
        if let Some(value) = value.strip_prefix('=') {
            let value = value.trim_start_matches(|c: char| c.is_ascii_whitespace());
            rest = match value.chars().next()? {
                quote @ ('"' | '\'') => {
                    let value = &value[1..];
                    &value[value.find(quote)? + 1..]
                }
                _ => {
                    let after = value.trim_start_matches(|c: char| {
                        !c.is_ascii_whitespace() && !"\"'=<>`".contains(c)
                    });
                    if after.len() == value.len() {
                        return None;
                    }
                    after
                }
            };
        }
    }
}
