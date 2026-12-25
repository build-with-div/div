//! Raw HTML in a Markdown text: a small, safe part of it becomes elements.
//!
//! Tags and attributes come from fixed lists. An element that can run or
//! load something is dropped with its content; another unknown tag is
//! dropped and its content stays.

use std::ops::Range;

use crate::markdown::{html_length, unescape};
use crate::view::{View, ViewElement};

const TAGS: [&str; 57] = [
    "a",
    "abbr",
    "b",
    "blockquote",
    "br",
    "center",
    "cite",
    "code",
    "dd",
    "del",
    "details",
    "dfn",
    "div",
    "dl",
    "dt",
    "em",
    "figcaption",
    "figure",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "hr",
    "i",
    "img",
    "ins",
    "kbd",
    "li",
    "mark",
    "ol",
    "p",
    "pre",
    "q",
    "s",
    "samp",
    "section",
    "small",
    "span",
    "strike",
    "strong",
    "sub",
    "summary",
    "sup",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "tr",
    "tt",
    "u",
    "ul",
    "var",
    "wbr",
];

const DROPPED: [&str; 9] = [
    "script", "style", "iframe", "object", "embed", "template", "noscript", "title", "textarea",
];

const ATTRIBUTES: [&str; 12] = [
    "align", "alt", "colspan", "height", "href", "id", "open", "rowspan", "src", "start", "title",
    "width",
];

const VOID: [&str; 4] = ["br", "hr", "img", "wbr"];

/// Puts views and pieces of HTML into one tree.
#[derive(Default)]
pub struct Builder {
    /// The elements that are open, the outermost first.
    open: Vec<ViewElement>,
    done: Vec<View>,
    /// Inside an element whose content is dropped, its name.
    dropping: Option<&'static str>,
    /// The source lines of what is added next.
    pub line: Range<usize>,
}

impl Builder {
    pub fn push(&mut self, view: View) {
        if self.dropping.is_some() {
            return;
        }
        let siblings = match self.open.last_mut() {
            Some(parent) => {
                parent.lines.end = parent.lines.end.max(self.line.end);
                &mut parent.children
            }
            None => &mut self.done,
        };
        match (siblings.last_mut(), view) {
            (Some(View::Text(last)), View::Text(text)) => last.push_str(&text),
            (_, view) => siblings.push(view),
        }
    }

    fn close(&mut self) {
        if let Some(element) = self.open.pop() {
            self.push(element.into());
        }
    }

    pub fn html(&mut self, html: &str) {
        let mut rest = html;
        while !rest.is_empty() {
            if let Some(name) = self.dropping {
                let end = format!("</{name}");
                let Some(at) = rest.to_ascii_lowercase().find(&end) else {
                    return;
                };
                self.dropping = None;
                rest = &rest[at..];
                rest = &rest[rest.find('>').map_or(rest.len(), |end| end + 1)..];
                continue;
            }
            let at = rest.find('<').unwrap_or(rest.len());
            if at > 0 {
                self.push(View::Text(unescape(&rest[..at])));
                rest = &rest[at..];
                continue;
            }
            match html_length(rest) {
                Some(length) => {
                    self.tag(&rest[..length]);
                    rest = &rest[length..];
                }
                None => {
                    self.push(View::Text("<".to_owned()));
                    rest = &rest[1..];
                }
            }
        }
    }

    fn tag(&mut self, tag: &str) {
        let inner = tag[1..tag.len() - 1].trim_end_matches('/');
        let (closing, inner) = match inner.strip_prefix('/') {
            Some(inner) => (true, inner),
            None => (false, inner),
        };
        let end = inner
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '-')
            .unwrap_or(inner.len());
        let name = inner[..end].to_ascii_lowercase();
        let known = |list: &[&'static str]| list.iter().copied().find(|known| *known == name);
        if closing {
            if let Some(at) = self.open.iter().rposition(|open| open.tag == name) {
                while self.open.len() > at {
                    self.close();
                }
            }
            return;
        }
        if let Some(name) = known(&DROPPED) {
            self.dropping = Some(name);
            return;
        }
        let Some(name) = known(&TAGS) else { return };
        let mut element = ViewElement::new(name);
        element.attributes = attributes(&inner[end..]);
        element.lines = self.line.clone();
        // `<li>` and its relatives end the one before them.
        if matches!(name, "li" | "p" | "td" | "th" | "tr" | "dt" | "dd")
            && self.open.last().is_some_and(|open| open.tag == name)
        {
            self.close();
        }
        if VOID.contains(&name) {
            self.push(element.into());
        } else {
            self.open.push(element);
        }
    }

    pub fn finish(mut self) -> Vec<View> {
        self.dropping = None;
        while !self.open.is_empty() {
            self.close();
        }
        // The line endings around block tags show nothing.
        self.done
            .retain(|view| !matches!(view, View::Text(text) if text.trim().is_empty() && text.contains('\n') && text.len() > 1));
        self.done
    }
}

/// The attributes of a tag that are on the list, with safe addresses only.
fn attributes(mut text: &str) -> Vec<(&'static str, String)> {
    let mut attributes: Vec<(&'static str, String)> = Vec::new();
    loop {
        text = text.trim_start();
        let end = text
            .find(|c: char| c.is_whitespace() || c == '=')
            .unwrap_or(text.len());
        if end == 0 {
            return attributes;
        }
        let name = text[..end].to_ascii_lowercase();
        text = &text[end..];
        let mut value = "";
        if let Some(after) = text.trim_start().strip_prefix('=') {
            let after = after.trim_start();
            match after.chars().next() {
                Some(quote @ ('"' | '\'')) => {
                    let end = after[1..].find(quote).unwrap_or(after.len() - 1);
                    value = &after[1..=end];
                    text = after.get(end + 2..).unwrap_or("");
                }
                _ => {
                    let end = after.find(char::is_whitespace).unwrap_or(after.len());
                    value = &after[..end];
                    text = &after[end..];
                }
            }
        }
        let Some(name) = ATTRIBUTES.iter().copied().find(|known| *known == name) else {
            continue;
        };
        if attributes.iter().any(|(known, _)| *known == name) {
            continue;
        }
        attributes.push((name, unescape(value)));
    }
}
