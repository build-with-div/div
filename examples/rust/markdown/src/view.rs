//! The elements a Markdown text is shown as, before they are made: the
//! preview patches Div's elements to match them, and `html` writes them out.

use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::Range;

use crate::highlight::highlight;
#[path = "task_label.rs"]
mod task_label;
use crate::html::Builder;
use crate::markdown::{
    parse, plain_text, AlertKind, Align, Block, BlockKind, Document, Footnote, Inline, ListItem,
    Task,
};

#[derive(Debug, Clone, PartialEq)]
pub enum View {
    Text(String),
    Element(ViewElement),
}

#[derive(Debug, Clone, Default)]
pub struct ViewElement {
    pub tag: &'static str,
    pub attributes: Vec<(&'static str, String)>,
    pub children: Vec<View>,
    /// The source lines of a top-level element. No part of the comparison,
    /// so a line added above changes nothing below.
    pub lines: Range<usize>,
}

impl PartialEq for ViewElement {
    fn eq(&self, other: &Self) -> bool {
        self.tag == other.tag
            && self.attributes == other.attributes
            && self.children == other.children
    }
}

impl ViewElement {
    pub fn new(tag: &'static str) -> Self {
        Self {
            tag,
            ..Self::default()
        }
    }

    pub fn with(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.attributes.push((name, value.into()));
        self
    }

    pub fn containing(mut self, children: Vec<View>) -> Self {
        self.children = children;
        self
    }

    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find_map(|(known, value)| (*known == name).then_some(value.as_str()))
    }
}

impl From<ViewElement> for View {
    fn from(element: ViewElement) -> Self {
        Self::Element(element)
    }
}

fn text(text: impl Into<String>) -> View {
    View::Text(text.into())
}

/// What the preview shows of a text.
#[derive(Default)]
pub struct Page {
    pub views: Vec<View>,
    /// The boxes of its task lists. An `input`'s `data-task` is the index.
    pub tasks: Vec<Task>,
    /// Level, text and anchor of its headings.
    pub headings: Vec<(u8, String, String)>,
}

/// Inline content nests this deep; what is deeper shows as plain text.
const DEEPEST: usize = 32;

struct Maker {
    page: Page,
    anchors: HashMap<String, usize>,
}

/// Parses `source` and makes its page.
pub fn page(source: &str) -> Page {
    let Document { blocks, footnotes } = parse(source);
    let mut maker = Maker {
        page: Page::default(),
        anchors: HashMap::new(),
    };
    let mut views = maker.blocks(&blocks, true);
    if !footnotes.is_empty() {
        views.push(maker.footnotes(&footnotes));
    }
    maker.page.views = views;
    maker.page
}

impl Maker {
    /// The views of sibling blocks. An HTML block may open an element that a
    /// later one closes.
    fn blocks(&mut self, blocks: &[Block], loose: bool) -> Vec<View> {
        let mut builder = Builder::default();
        for block in blocks {
            builder.line = block.lines.clone();
            match &block.kind {
                BlockKind::Html(html) => builder.html(html),
                BlockKind::Paragraph(content) if !loose => {
                    for view in inlines(content, 0) {
                        builder.push(view);
                    }
                }
                kind => {
                    let mut element = self.block(kind);
                    element.lines = block.lines.clone();
                    builder.push(element.into());
                }
            }
        }
        builder.finish()
    }

    fn block(&mut self, block: &BlockKind) -> ViewElement {
        match block {
            BlockKind::Paragraph(content) => ViewElement::new("p").containing(inlines(content, 0)),
            BlockKind::Heading { level, content } => {
                let tag = ["h1", "h2", "h3", "h4", "h5", "h6"][usize::from(*level - 1)];
                let title = plain_text(content);
                let anchor = self.anchor(&title);
                self.page.headings.push((*level, title, anchor.clone()));
                ViewElement::new(tag)
                    .with("id", anchor)
                    .containing(inlines(content, 0))
            }
            BlockKind::ThematicBreak => ViewElement::new("hr"),
            BlockKind::Code { info, text } => code(info, text),
            BlockKind::Html(_) => unreachable!("the builder takes HTML blocks"),
            BlockKind::Quote(blocks) => {
                ViewElement::new("blockquote").containing(self.blocks(blocks, true))
            }
            BlockKind::Alert { kind, blocks } => {
                let (class, title) = match kind {
                    AlertKind::Note => ("alert note", "Note"),
                    AlertKind::Tip => ("alert tip", "Tip"),
                    AlertKind::Important => ("alert important", "Important"),
                    AlertKind::Warning => ("alert warning", "Warning"),
                    AlertKind::Caution => ("alert caution", "Caution"),
                };
                let title = ViewElement::new("p")
                    .with("class", "alert-title")
                    .containing(vec![text(title)]);
                let mut children = vec![title.into()];
                children.extend(self.blocks(blocks, true));
                ViewElement::new("div")
                    .with("class", class)
                    .containing(children)
            }
            BlockKind::List {
                start,
                loose,
                items,
            } => {
                let mut list = ViewElement::new(if start.is_some() { "ol" } else { "ul" });
                if let Some(start) = start.filter(|&start| start != 1) {
                    list = list.with("start", start.to_string());
                }
                if items.iter().any(|item| item.task.is_some()) {
                    list = list.with("class", "tasks");
                }
                let items = items.iter().map(|item| self.item(item, *loose)).collect();
                list.containing(items)
            }
            BlockKind::Table { align, head, rows } => table(align, head, rows),
        }
    }

    fn item(&mut self, item: &ListItem, loose: bool) -> View {
        let mut element = ViewElement::new("li");
        // The box is counted before the ones of the lists inside the item.
        let checkbox = item.task.map(|task| {
            self.page.tasks.push(task);
            let mut checkbox = ViewElement::new("input")
                .with("type", "checkbox")
                .with("aria-label", task_label::name(item))
                .with("data-task", (self.page.tasks.len() - 1).to_string());
            if task.done {
                checkbox = checkbox.with("checked", "");
            }
            View::from(checkbox)
        });
        let mut children = self.blocks(&item.blocks, loose);
        if let Some(checkbox) = checkbox {
            element = element.with("class", "task");
            // In a loose list the box goes into the first paragraph.
            match children.first_mut() {
                Some(View::Element(first)) if first.tag == "p" => {
                    first.children.insert(0, checkbox);
                }
                _ => children.insert(0, checkbox),
            }
        }
        element.containing(children).into()
    }

    fn footnotes(&mut self, footnotes: &[Footnote]) -> View {
        let items = footnotes
            .iter()
            .enumerate()
            .map(|(index, footnote)| {
                let number = index + 1;
                let mut children = self.blocks(&footnote.blocks, true);
                let mut back = Vec::new();
                for nth in 1..=footnote.uses {
                    let arrow = ViewElement::new("a")
                        .with("href", format!("#{}", use_anchor(number, nth)))
                        .with("class", "footnote-back")
                        .containing(vec![text("\u{21a9}\u{fe0e}")]);
                    back.push(text(" "));
                    back.push(arrow.into());
                }
                match children.last_mut() {
                    Some(View::Element(last)) if last.tag == "p" => last.children.extend(back),
                    _ => children.extend(back),
                }
                ViewElement::new("li")
                    .with("id", format!("fn-{number}"))
                    .containing(children)
                    .into()
            })
            .collect();
        let list = ViewElement::new("ol").containing(items);
        ViewElement::new("section")
            .with("class", "footnotes")
            .containing(vec![list.into()])
            .into()
    }

    /// A heading's anchor: its words in lower case with hyphens between
    /// them, and a number when an earlier heading has the same.
    fn anchor(&mut self, title: &str) -> String {
        let mut anchor = String::new();
        for character in title.trim().chars() {
            match character {
                ' ' | '-' => anchor.push('-'),
                '_' => anchor.push('_'),
                c if c.is_alphanumeric() => anchor.extend(c.to_lowercase()),
                _ => {}
            }
        }
        let uses = self.anchors.entry(anchor.clone()).or_insert(0);
        *uses += 1;
        match *uses {
            1 => anchor,
            uses => format!("{anchor}-{}", uses - 1),
        }
    }
}

fn use_anchor(number: usize, nth: usize) -> String {
    match nth {
        1 => format!("fnref-{number}"),
        nth => format!("fnref-{number}-{nth}"),
    }
}

fn inlines(content: &[Inline], depth: usize) -> Vec<View> {
    if depth > DEEPEST {
        return vec![text(plain_text(content))];
    }
    let element = |tag, content: &[Inline]| {
        View::from(ViewElement::new(tag).containing(inlines(content, depth + 1)))
    };
    let mut builder = Builder::default();
    for inline in content {
        let view = match inline {
            Inline::Text(part) => text(part.as_str()),
            Inline::Code(code) => ViewElement::new("code")
                .containing(vec![text(code.as_str())])
                .into(),
            Inline::Emphasis(content) => element("em", content),
            Inline::Strong(content) => element("strong", content),
            Inline::Strikethrough(content) => element("del", content),
            Inline::Link {
                url,
                title,
                content,
            } => {
                let mut link = ViewElement::new("a").with("href", url.as_str());
                if !title.is_empty() {
                    link = link.with("title", title.as_str());
                }
                link.containing(inlines(content, depth + 1)).into()
            }
            Inline::Image { url, title, alt } => {
                let mut image = ViewElement::new("img")
                    .with("src", url.as_str())
                    .with("alt", alt.as_str());
                if !title.is_empty() {
                    image = image.with("title", title.as_str());
                }
                image.into()
            }
            Inline::Html(html) => {
                builder.html(html);
                continue;
            }
            Inline::SoftBreak => text("\n"),
            Inline::HardBreak => ViewElement::new("br").into(),
            Inline::Footnote { index, nth } => {
                let number = index + 1;
                let link = ViewElement::new("a")
                    .with("href", format!("#fn-{number}"))
                    .with("id", use_anchor(number, *nth))
                    .containing(vec![text(number.to_string())]);
                ViewElement::new("sup")
                    .with("class", "footnote")
                    .containing(vec![link.into()])
                    .into()
            }
        };
        builder.push(view);
    }
    builder.finish()
}

fn code(info: &str, source: &str) -> ViewElement {
    let language = info.split_whitespace().next().unwrap_or_default();
    let mut code = ViewElement::new("code");
    if !language.is_empty() {
        code = code.with("class", format!("language-{language}"));
    }
    let parts = highlight(language, source)
        .into_iter()
        .map(|(class, part)| match class {
            None => text(part),
            Some(class) => ViewElement::new("span")
                .with("class", class)
                .containing(vec![text(part)])
                .into(),
        })
        .collect();
    ViewElement::new("pre").containing(vec![code.containing(parts).into()])
}

fn table(align: &[Align], head: &[Vec<Inline>], rows: &[Vec<Vec<Inline>>]) -> ViewElement {
    let row = |tag, cells: &[Vec<Inline>]| {
        let cells = cells
            .iter()
            .zip(align)
            .map(|(content, align)| {
                let mut cell = ViewElement::new(tag);
                match align {
                    Align::None => {}
                    Align::Left => cell = cell.with("align", "left"),
                    Align::Center => cell = cell.with("align", "center"),
                    Align::Right => cell = cell.with("align", "right"),
                }
                cell.containing(inlines(content, 0)).into()
            })
            .collect();
        View::from(ViewElement::new("tr").containing(cells))
    };
    let mut parts = vec![ViewElement::new("thead")
        .containing(vec![row("th", head)])
        .into()];
    if !rows.is_empty() {
        let rows = rows.iter().map(|cells| row("td", cells)).collect();
        parts.push(ViewElement::new("tbody").containing(rows).into());
    }
    ViewElement::new("table").containing(parts)
}

/// Writes views as HTML.
pub fn to_html(views: &[View]) -> String {
    let mut html = String::new();
    write_views(views, &mut html, true);
    html
}

fn escaped(text: &str) -> Cow<'_, str> {
    if !text.contains(['&', '<', '>', '"']) {
        return Cow::Borrowed(text);
    }
    Cow::Owned(
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;"),
    )
}

const BLOCKS: &str = " p h1 h2 h3 h4 h5 h6 hr pre blockquote div ul ol li table thead tbody tr \
    section details summary dl dt dd ";

fn write_views(views: &[View], html: &mut String, top: bool) {
    for view in views {
        let element = match view {
            View::Text(text) => {
                html.push_str(&escaped(text));
                continue;
            }
            View::Element(element) => element,
        };
        let ViewElement { tag, .. } = element;
        html.push('<');
        html.push_str(tag);
        for (name, value) in &element.attributes {
            // The static export keeps the disabled marker and adjacent text.
            if *name == "aria-label" && element.attribute("data-task").is_some() {
                continue;
            }
            if *name == "data-task" {
                // The box belongs to the preview; the page only shows it.
                html.push_str(" disabled=\"\"");
                continue;
            }
            html.push_str(&format!(" {name}=\"{}\"", escaped(value)));
        }
        html.push('>');
        if !matches!(*tag, "br" | "hr" | "img" | "input") {
            let nested = matches!(
                *tag,
                "ul" | "ol" | "blockquote" | "table" | "thead" | "tbody" | "tr" | "div" | "section"
            );
            if nested {
                html.push('\n');
            }
            write_views(&element.children, html, nested);
            html.push_str(&format!("</{tag}>"));
        }
        let block = BLOCKS.contains(&format!(" {tag} ")) || matches!(*tag, "th" | "td");
        if block && top || *tag == "br" {
            html.push('\n');
        }
    }
}
