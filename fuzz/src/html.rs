//! Elements, attributes and text from markup, and their serialization.
//!
//! Div has no HTML parser: an app builds its elements through calls. This
//! reader is the target's own, small and strict about size, and stands for
//! the app.

use crate::input::utf8;
use div_dom::ElementTag;
use div_engine::{Engine, NodeHandle, ViewportMetrics};
use divui::{Document, Element};

const NODES: usize = 96;
const DEPTH: usize = 24;
const VOID: &[&str] = &["br", "col", "hr", "img", "input", "wbr"];

enum Token<'a> {
    Open(String, Vec<(String, String)>),
    Close(String),
    Text(&'a str),
}

/// A character of a tag's name or an attribute's name.
fn is_name(character: char) -> bool {
    !character.is_ascii_whitespace() && !matches!(character, '/' | '>' | '=')
}

fn decode(text: &str) -> String {
    text.replace("&nbsp;", "\u{a0}")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
}

fn split_while(text: &str, keep: impl Fn(char) -> bool) -> (&str, &str) {
    text.split_at(
        text.find(|character| !keep(character))
            .unwrap_or(text.len()),
    )
}

fn tokens(mut text: &str) -> Vec<Token<'_>> {
    let mut tokens = Vec::new();
    while !text.is_empty() && tokens.len() < NODES {
        let starts_tag = text.strip_prefix('<').is_some_and(|rest| {
            let rest = rest.strip_prefix('/').unwrap_or(rest);
            rest.starts_with(|first: char| first.is_ascii_alphabetic())
        });
        if !starts_tag {
            let end = text
                .char_indices()
                .skip(1)
                .find(|(_, character)| *character == '<')
                .map_or(text.len(), |(index, _)| index);
            tokens.push(Token::Text(&text[..end]));
            text = &text[end..];
            continue;
        }
        text = &text[1..];
        let close = text.starts_with('/');
        let (name, mut rest) = split_while(text.trim_start_matches('/'), is_name);
        let mut attributes = Vec::new();
        loop {
            rest = rest.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '/');
            if rest.is_empty() {
                break;
            }
            if let Some(after) = rest.strip_prefix('>') {
                rest = after;
                break;
            }
            let (attribute, after) = split_while(rest, is_name);
            if attribute.is_empty() {
                rest = rest.strip_prefix('=').unwrap_or("");
                continue;
            }
            rest = after.trim_start_matches(|c: char| c.is_ascii_whitespace());
            let mut value = "";
            if let Some(after) = rest.strip_prefix('=') {
                let after = after.trim_start_matches(|c: char| c.is_ascii_whitespace());
                let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''));
                if let Some(quote) = quote {
                    (value, rest) = split_while(&after[1..], |c| c != quote);
                    rest = rest.get(1..).unwrap_or("");
                } else {
                    (value, rest) = split_while(after, |c| !c.is_ascii_whitespace() && c != '>');
                }
            }
            if attributes.len() < 12 {
                attributes.push((attribute.to_owned(), decode(value)));
            }
        }
        let name = name.to_ascii_lowercase();
        tokens.push(if close {
            Token::Close(name)
        } else {
            Token::Open(name, attributes)
        });
        text = rest;
    }
    tokens
}

/// Calls `open` for a tag, `text` for text and `close` when the current
/// element ends. `open` says whether the element was made.
trait Builder {
    fn open(&mut self, name: &str, attributes: &[(String, String)]) -> bool;
    fn text(&mut self, text: &str);
    fn close(&mut self);
}

fn build(markup: &str, builder: &mut impl Builder) {
    let mut open: Vec<String> = Vec::new();
    for token in tokens(markup) {
        match token {
            Token::Open(name, attributes) => {
                if open.len() < DEPTH && builder.open(&name, &attributes) {
                    if VOID.contains(&name.as_str()) {
                        builder.close();
                    } else {
                        open.push(name);
                    }
                }
            }
            Token::Text(text) => builder.text(&decode(text)),
            Token::Close(name) => {
                if let Some(depth) = open.iter().rposition(|candidate| *candidate == name) {
                    for _ in depth..open.len() {
                        builder.close();
                    }
                    open.truncate(depth);
                }
            }
        }
    }
}

/// The elements that serialize as ordinary elements, whatever they hold.
fn kind(name: &str) -> Option<ElementTag> {
    Some(match name {
        "div" | "p" | "ul" | "li" | "h1" | "pre" | "hr" => ElementTag::Div,
        "span" | "a" | "b" | "i" | "em" | "label" | "q" => ElementTag::Span,
        "br" => ElementTag::Break,
        "table" => ElementTag::Table,
        "tr" => ElementTag::TableRow,
        "td" => ElementTag::TableCell,
        "button" => ElementTag::Button,
        "input" => ElementTag::Input,
        "select" => ElementTag::Select,
        "option" => ElementTag::Option,
        "details" => ElementTag::Details,
        "summary" => ElementTag::Summary,
        _ => return None,
    })
}

struct Tree {
    engine: Engine,
    open: Vec<NodeHandle>,
}

impl Builder for Tree {
    fn open(&mut self, name: &str, attributes: &[(String, String)]) -> bool {
        let parent = self.open[self.open.len() - 1];
        let Some(tag) = kind(name) else { return false };
        let element = self.engine.create_native_element_named(tag, name).unwrap();
        for (name, value) in attributes {
            let _ = self.engine.set_attribute(element, name, value);
        }
        if self.engine.append_child(parent, element).is_err() {
            return false;
        }
        self.open.push(element);
        true
    }

    fn text(&mut self, text: &str) {
        let node = self.engine.create_text(text).unwrap();
        let _ = self
            .engine
            .append_child(self.open[self.open.len() - 1], node);
    }

    fn close(&mut self) {
        self.open.pop();
    }
}

/// The markup built in an engine and written out again.
fn serialized(markup: &str) -> String {
    let mut engine =
        Engine::new(ViewportMetrics::from_logical_size(96.0, 64.0, 1.0).unwrap()).unwrap();
    let root = engine
        .create_native_element_named(ElementTag::Div, "section")
        .unwrap();
    engine.append_child(engine.root(), root).unwrap();
    let mut tree = Tree {
        engine,
        open: vec![root],
    };
    build(markup, &mut tree);
    let html = tree.engine.outer_html(root).unwrap();
    html.strip_prefix("<section>")
        .and_then(|html| html.strip_suffix("</section>"))
        .unwrap_or_else(|| panic!("the element is not the whole of {html:?}"))
        .to_owned()
}

struct Page {
    document: Document,
    open: Vec<Element>,
}

impl Builder for Page {
    fn open(&mut self, name: &str, attributes: &[(String, String)]) -> bool {
        // Media elements can start work outside the document.
        if matches!(name, "audio" | "video" | "iframe" | "object" | "embed") {
            return false;
        }
        let Ok(element) = Element::create(&self.document, name) else {
            return false;
        };
        for (name, value) in attributes {
            // A path would be read from the disk.
            if !name.to_ascii_lowercase().starts_with("src") {
                let _ = element.set_attribute(name, value);
            }
        }
        if self.open[self.open.len() - 1]
            .append_child(&element)
            .is_err()
        {
            return false;
        }
        self.open.push(element);
        true
    }

    fn text(&mut self, text: &str) {
        let _ = self.open[self.open.len() - 1].append_text_node(text);
    }

    fn close(&mut self) {
        self.open.pop();
    }
}

/// Build the elements of some markup, lay them out, and check that what the
/// serializer writes reads as the same elements again.
pub fn html_elements(data: &[u8]) {
    let Some(markup) = utf8(data) else { return };
    let document = Document::new(96, 64).unwrap();
    let body = document.body();
    let mut page = Page {
        document: document.clone(),
        open: vec![body.clone()],
    };
    build(markup, &mut page);
    let _ = document.begin_frame(16.0);
    let _ = body.bounding_rect();
    let _ = document.render_to_bitmap();
    let _ = body.remove_all_children();
    let _ = document.begin_frame(32.0);

    let first = serialized(markup);
    if tokens(&first).len() < NODES {
        assert_eq!(first, serialized(&first), "from {markup:?}");
    }
}
