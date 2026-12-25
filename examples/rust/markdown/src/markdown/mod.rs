//! A Markdown parser: CommonMark, plus tables, task lists, strikethrough,
//! bare links, footnotes and alerts as on GitHub.
//!
//! [`parse`] gives a tree of [`Block`]s; `view` turns it into what the
//! preview shows. The parser knows nothing of Div.

mod block;
mod entity;
mod inline;
mod line;
mod reference;
mod table;
#[cfg(test)]
mod tests;

use std::ops::Range;

/// A parsed text.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Document {
    pub blocks: Vec<Block>,
    /// The footnotes the text refers to, in the order of their first use.
    pub footnotes: Vec<Footnote>,
}

/// `[^label]: ...`
#[derive(Debug, Clone, PartialEq)]
pub struct Footnote {
    pub label: String,
    /// How many times the text refers to it.
    pub uses: usize,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub kind: BlockKind,
    /// The source lines it covers, from 0.
    pub lines: Range<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum BlockKind {
    Paragraph(Vec<Inline>),
    Heading {
        level: u8,
        content: Vec<Inline>,
    },
    ThematicBreak,
    Code {
        /// The fence's info string; its first word names the language.
        info: String,
        text: String,
    },
    Html(String),
    Quote(Vec<Block>),
    /// `> [!NOTE]` and its relatives.
    Alert {
        kind: AlertKind,
        blocks: Vec<Block>,
    },
    List {
        /// The first number of an ordered list.
        start: Option<u64>,
        /// Whether blank lines separate its items, so that their paragraphs
        /// keep their margins.
        loose: bool,
        items: Vec<ListItem>,
    },
    Table {
        align: Vec<Align>,
        head: Vec<Vec<Inline>>,
        rows: Vec<Vec<Vec<Inline>>>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListItem {
    pub task: Option<Task>,
    pub blocks: Vec<Block>,
    pub lines: Range<usize>,
}

/// The box of a task list's item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Task {
    pub done: bool,
    /// Where the character between the brackets is in the source, in bytes.
    pub at: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertKind {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    None,
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Inline {
    Text(String),
    Code(String),
    Emphasis(Vec<Inline>),
    Strong(Vec<Inline>),
    Strikethrough(Vec<Inline>),
    Link {
        url: String,
        title: String,
        content: Vec<Inline>,
    },
    Image {
        url: String,
        title: String,
        alt: String,
    },
    /// A tag or comment of raw HTML, as written.
    Html(String),
    SoftBreak,
    HardBreak,
    /// A reference to `Document::footnotes[index]`, its `nth` use.
    Footnote {
        index: usize,
        nth: usize,
    },
}

pub use entity::unescape;
pub use inline::html_length;

/// Parses `source`.
pub fn parse(source: &str) -> Document {
    block::parse(source)
}

/// The text of inline content without its marks, as an image's `alt` and a
/// heading's anchor use it.
pub fn plain_text(content: &[Inline]) -> String {
    let mut text = String::new();
    collect_text(content, &mut text);
    text
}

fn collect_text(content: &[Inline], text: &mut String) {
    for inline in content {
        match inline {
            Inline::Text(part) | Inline::Code(part) => text.push_str(part),
            Inline::Emphasis(content)
            | Inline::Strong(content)
            | Inline::Strikethrough(content)
            | Inline::Link { content, .. } => collect_text(content, text),
            Inline::Image { alt, .. } => text.push_str(alt),
            Inline::SoftBreak | Inline::HardBreak => text.push(' '),
            Inline::Html(_) | Inline::Footnote { .. } => {}
        }
    }
}
