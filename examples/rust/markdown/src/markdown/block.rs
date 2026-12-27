//! The block structure (CommonMark 4 and 5): read line by line into open
//! containers and leaves, then turned into the tree with its inline content.

use super::entity::unescape;
use super::inline::{self, tag_length, Context};
use super::line::Line;
use super::reference::{label, normalized, take_definitions};
use super::table::{cells, delimiter_row};
use super::{AlertKind, Align, Block, BlockKind, Document, Footnote, ListItem, Task};

/// Containers nest this deep; further markers are text.
const DEEPEST: usize = 48;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Marker {
    Bullet(char),
    Ordered { first: u64, end: char },
}

impl Marker {
    fn same_list(self, other: Self) -> bool {
        match (self, other) {
            (Self::Bullet(one), Self::Bullet(two)) => one == two,
            (Self::Ordered { end: one, .. }, Self::Ordered { end: two, .. }) => one == two,
            _ => false,
        }
    }
}

enum Kind {
    Document,
    Quote,
    List(Marker),
    /// `width` columns before its content.
    Item {
        width: usize,
    },
    Footnote(String),
    Paragraph,
    /// A paragraph that was only link definitions.
    Definitions,
    Heading(u8),
    ThematicBreak,
    Fenced {
        mark: char,
        length: usize,
        indent: usize,
        info: String,
    },
    Indented,
    /// The number of its start condition (CommonMark 4.6).
    Html(u8),
    Table {
        align: Vec<Align>,
        rows: Vec<Vec<String>>,
    },
}

struct Node {
    kind: Kind,
    children: Vec<usize>,
    text: String,
    /// Where `text` starts in the source, while it is known.
    source: Option<usize>,
    first: usize,
    last: usize,
    /// Of an item.
    task: Option<Task>,
    /// Of a quote.
    alert: Option<AlertKind>,
}

impl Node {
    fn new(kind: Kind, line: usize) -> Self {
        Self {
            kind,
            children: Vec::new(),
            text: String::new(),
            source: None,
            first: line,
            last: line,
            task: None,
            alert: None,
        }
    }
}

struct Parser {
    nodes: Vec<Node>,
    /// The open blocks, from the document to the innermost one.
    open: Vec<usize>,
    context: Context,
}

pub fn parse(source: &str) -> Document {
    let mut parser = Parser {
        nodes: vec![Node::new(Kind::Document, 0)],
        open: vec![0],
        context: Context::default(),
    };
    // The last line ending ends a line, it does not start one.
    let source = source.strip_suffix('\n').unwrap_or(source);
    let mut start = 0;
    for (number, line) in source.split('\n').enumerate() {
        parser.line(line.strip_suffix('\r').unwrap_or(line), number, start);
        start += line.len() + 1;
    }
    parser.close_to(0);
    parser.document()
}

impl Parser {
    fn tip(&self) -> usize {
        *self.open.last().unwrap_or(&0)
    }

    fn kind(&self, depth: usize) -> &Kind {
        &self.nodes[self.open[depth]].kind
    }

    fn tip_is_paragraph(&self) -> bool {
        matches!(self.nodes[self.tip()].kind, Kind::Paragraph)
    }

    /// Closes the open blocks below the first `depth`.
    fn close_to(&mut self, depth: usize) {
        while self.open.len() > depth {
            if let Some(id) = self.open.pop() {
                self.close(id);
            }
        }
    }

    fn close(&mut self, id: usize) {
        let node = &mut self.nodes[id];
        match node.kind {
            Kind::Paragraph => {
                let rest = take_definitions(&node.text, &mut self.context.references);
                if rest.len() < node.text.len() {
                    node.text = rest.to_owned();
                    node.source = None;
                }
                if node.text.trim().is_empty() {
                    node.kind = Kind::Definitions;
                }
            }
            Kind::Indented => {
                let mut blank = 0;
                while let Some(line) = node.text[..node.text.len() - 1].rfind('\n') {
                    if !node.text[line + 1..]
                        .trim_matches([' ', '\t', '\n'])
                        .is_empty()
                    {
                        break;
                    }
                    node.text.truncate(line + 1);
                    blank += 1;
                }
                node.last -= blank;
            }
            _ => {}
        }
    }

    /// Opens a block inside the first `depth` open ones.
    fn start(&mut self, depth: usize, kind: Kind, line: usize) -> usize {
        self.close_to(depth);
        loop {
            let fits = match self.nodes[self.tip()].kind {
                Kind::Document | Kind::Quote | Kind::Item { .. } | Kind::Footnote(_) => true,
                Kind::List(_) => matches!(kind, Kind::Item { .. }),
                _ => false,
            };
            if fits {
                break;
            }
            self.close_to(self.open.len() - 1);
        }
        let id = self.nodes.len();
        self.nodes.push(Node::new(kind, line));
        let parent = self.tip();
        self.nodes[parent].children.push(id);
        self.open.push(id);
        id
    }

    /// Whether the open block at `depth` goes on in this line; reads its
    /// marker if so. `None` when the line ended the block and is used up.
    fn continues(&mut self, depth: usize, line: &mut Line, number: usize) -> Option<bool> {
        let id = self.open[depth];
        let node = &mut self.nodes[id];
        let blank = line.is_blank();
        let indent = line.indent();
        Some(match &node.kind {
            Kind::Document | Kind::List(_) => true,
            Kind::Quote => {
                let goes_on = indent < 4 && line.trimmed().starts_with('>');
                if goes_on {
                    line.skip_indent();
                    line.skip_bytes(1);
                    line.skip_columns(1);
                    node.last = number;
                }
                goes_on
            }
            Kind::Item { width } => {
                if indent >= *width && !blank {
                    line.skip_columns(*width);
                    true
                } else if blank && !node.children.is_empty() {
                    line.skip_columns(*width);
                    true
                } else {
                    false
                }
            }
            Kind::Footnote(_) => {
                if indent >= 4 || blank {
                    line.skip_columns(4);
                    true
                } else {
                    false
                }
            }
            Kind::Paragraph | Kind::Table { .. } => !blank,
            Kind::Fenced {
                mark,
                length,
                indent: fence,
                ..
            } => {
                let text = line.trimmed();
                let after = text.trim_start_matches(*mark);
                if indent < 4 && text.len() - after.len() >= *length && after.trim().is_empty() {
                    node.last = number;
                    self.close_to(depth);
                    return None;
                }
                line.skip_columns(*fence);
                true
            }
            Kind::Indented => {
                if indent >= 4 || blank {
                    line.skip_columns(4);
                    true
                } else {
                    false
                }
            }
            Kind::Html(condition) => !blank || *condition < 6,
            Kind::Heading(_) | Kind::ThematicBreak | Kind::Definitions => false,
        })
    }

    fn line(&mut self, text: &str, number: usize, start: usize) {
        let mut line = Line::new(text);
        let mut depth = 1;
        while depth < self.open.len() {
            match self.continues(depth, &mut line, number) {
                None => return,
                Some(false) => break,
                Some(true) => depth += 1,
            }
        }
        let before = self.nodes.len();
        while !matches!(
            self.kind(depth - 1),
            Kind::Fenced { .. } | Kind::Indented | Kind::Html(_)
        ) {
            match self.starts(depth, &mut line, number) {
                Started::Nothing => break,
                Started::Container => depth = self.open.len(),
                Started::Leaf => {
                    depth = self.open.len();
                    break;
                }
                Started::WholeLine => return,
            }
        }
        let blank = line.is_blank();
        let started = self.nodes.len() > before;
        if !started && depth < self.open.len() && !blank && self.tip_is_paragraph() {
            // A lazy continuation: the text goes on without its markers.
            depth = self.open.len();
        }
        self.close_to(depth);
        let tip = self.tip();
        let node = &mut self.nodes[tip];
        match &mut node.kind {
            Kind::Fenced { .. } | Kind::Indented => {
                node.text.push_str(&line.content());
                node.text.push('\n');
                node.last = number;
            }
            Kind::Html(condition) => {
                let condition = *condition;
                node.text.push_str(&line.content());
                node.text.push('\n');
                node.last = number;
                if html_ends(condition, line.rest()) {
                    self.close_to(depth - 1);
                }
            }
            Kind::Table { align, rows } => {
                let mut row = cells(line.rest());
                row.resize(align.len(), String::new());
                rows.push(row);
                node.last = number;
            }
            Kind::Paragraph => {
                node.text.push('\n');
                node.text.push_str(line.trimmed());
                node.last = number;
            }
            _ if blank => {}
            _ => {
                line.skip_indent();
                let id = self.start(depth, Kind::Paragraph, number);
                self.nodes[id].text.push_str(line.rest());
                self.nodes[id].source = Some(start + line.at);
            }
        }
    }

    /// Opens the block whose marker is next in the line, if there is one.
    fn starts(&mut self, depth: usize, line: &mut Line, number: usize) -> Started {
        if line.is_blank() {
            return Started::Nothing;
        }
        if line.indent() >= 4 {
            if self.tip_is_paragraph() {
                return Started::Nothing;
            }
            line.skip_columns(4);
            self.start(depth, Kind::Indented, number);
            return Started::Leaf;
        }
        let text = line.trimmed();
        let in_paragraph = matches!(self.kind(depth - 1), Kind::Paragraph);
        let deep = self.open.len() > DEEPEST;

        if text.starts_with('>') && !deep {
            line.skip_indent();
            line.skip_bytes(1);
            line.skip_columns(1);
            self.start(depth, Kind::Quote, number);
            return Started::Container;
        }
        if let Some((level, content)) = atx_heading(text) {
            let id = self.start(depth, Kind::Heading(level), number);
            self.nodes[id].text = content.to_owned();
            self.close_to(self.open.len() - 1);
            return Started::WholeLine;
        }
        if let Some((mark, length, info)) = fence(text) {
            let kind = Kind::Fenced {
                mark,
                length,
                indent: line.indent(),
                info: unescape(info),
            };
            self.start(depth, kind, number);
            return Started::WholeLine;
        }
        if let Some(condition) = html_starts(text) {
            if condition < 7 || !in_paragraph && !self.tip_is_paragraph() {
                self.start(depth, Kind::Html(condition), number);
                return Started::Leaf;
            }
        }
        if in_paragraph {
            if let Some(level) = setext_underline(text) {
                let id = self.open[depth - 1];
                let node = &mut self.nodes[id];
                let rest = take_definitions(&node.text, &mut self.context.references).to_owned();
                if rest.trim().is_empty() {
                    node.kind = Kind::Definitions;
                } else {
                    node.text = rest;
                    node.kind = Kind::Heading(level);
                    node.last = number;
                }
                let heading = matches!(node.kind, Kind::Heading(_));
                self.close_to(depth - 1);
                if heading {
                    return Started::WholeLine;
                }
                return Started::Container;
            }
        }
        if is_thematic_break(text) {
            self.start(depth, Kind::ThematicBreak, number);
            self.close_to(self.open.len() - 1);
            return Started::WholeLine;
        }
        if let Some((name, rest)) = text
            .starts_with("[^")
            .then(|| label(text))
            .flatten()
            .filter(|(name, _)| !name.contains(char::is_whitespace))
        {
            if rest.starts_with(':') && !deep {
                let name = normalized(&name[1..]);
                line.skip_indent();
                line.skip_bytes(text.len() - rest.len() + 1);
                line.skip_indent();
                self.start(depth, Kind::Footnote(name), number);
                return Started::Container;
            }
        }
        if let Some((marker, length)) = list_marker(text) {
            let empty = text[length..].trim().is_empty();
            let interrupts = match marker {
                Marker::Ordered { first, .. } => first == 1 && !empty,
                Marker::Bullet(_) => !empty,
            };
            if !deep && (!in_paragraph || interrupts) {
                let offset = line.indent();
                line.skip_indent();
                line.skip_bytes(length);
                let spaces = line.indent();
                let spaces = if empty || spaces > 4 { 1 } else { spaces };
                line.skip_columns(spaces);
                let goes_on = matches!(self.kind(depth - 1),
                    Kind::List(open) if open.same_list(marker));
                if !goes_on {
                    // Another kind of list ends the one that is open.
                    self.start(depth, Kind::List(marker), number);
                } else {
                    self.close_to(depth);
                }
                let width = offset + length + spaces;
                self.start(self.open.len(), Kind::Item { width }, number);
                return Started::Container;
            }
        }
        if in_paragraph {
            if let Some(align) = delimiter_row(text) {
                if self.starts_table(depth, align, number) {
                    return Started::WholeLine;
                }
            }
        }
        Started::Nothing
    }

    /// Makes the paragraph's last line the header of a table.
    fn starts_table(&mut self, depth: usize, align: Vec<Align>, number: usize) -> bool {
        let id = self.open[depth - 1];
        let text = &self.nodes[id].text;
        let (before, header) = match text.rfind('\n') {
            Some(at) => (Some(at), &text[at + 1..]),
            None => (None, text.as_str()),
        };
        let header = cells(header);
        if header.len() != align.len() {
            return false;
        }
        let kind = Kind::Table {
            align,
            rows: vec![header],
        };
        match before {
            Some(at) => {
                self.nodes[id].text.truncate(at);
                self.nodes[id].last -= 1;
                let table = self.start(depth, kind, number - 1);
                self.nodes[table].last = number;
            }
            None => {
                let node = &mut self.nodes[id];
                node.kind = kind;
                node.text.clear();
                node.last = number;
            }
        }
        true
    }

    /// Takes the box off the text an item starts with: `[ ]` or `[x]`, then
    /// white space.
    fn take_box(&mut self, id: usize) {
        let Some(&first) = self.nodes[id].children.first() else {
            return;
        };
        let node = &self.nodes[first];
        if !matches!(self.nodes[id].kind, Kind::Item { .. })
            || !matches!(node.kind, Kind::Paragraph)
        {
            return;
        }
        let done = match node.text.get(..3) {
            Some("[ ]") => false,
            Some("[x]" | "[X]") => true,
            _ => return,
        };
        let Some(source) = node.source else { return };
        if node.text[3..].starts_with(char::is_whitespace) {
            self.nodes[first].text.drain(..3);
            self.nodes[id].task = Some(Task {
                done,
                at: source + 1,
            });
        }
    }

    /// Takes the `[!NOTE]` line off a quote.
    fn take_alert(&mut self, id: usize) {
        let Some(&first) = self.nodes[id].children.first() else {
            return;
        };
        let node = &self.nodes[first];
        if !matches!(self.nodes[id].kind, Kind::Quote) || !matches!(node.kind, Kind::Paragraph) {
            return;
        }
        let (mark, rest) = node.text.split_once('\n').unwrap_or((&node.text, ""));
        let kind = match mark.trim().to_ascii_uppercase().as_str() {
            "[!NOTE]" => AlertKind::Note,
            "[!TIP]" => AlertKind::Tip,
            "[!IMPORTANT]" => AlertKind::Important,
            "[!WARNING]" => AlertKind::Warning,
            "[!CAUTION]" => AlertKind::Caution,
            _ => return,
        };
        let rest = rest.to_owned();
        let node = &mut self.nodes[first];
        if rest.is_empty() {
            node.kind = Kind::Definitions;
        }
        node.text = rest;
        self.nodes[id].alert = Some(kind);
    }

    fn document(mut self) -> Document {
        for id in (0..self.nodes.len()).rev() {
            let last = self.nodes[id]
                .children
                .iter()
                .map(|&child| self.nodes[child].last)
                .max();
            self.nodes[id].last = self.nodes[id].last.max(last.unwrap_or(0));
            self.take_box(id);
            self.take_alert(id);
        }
        let mut definitions = Vec::new();
        for (id, node) in self.nodes.iter().enumerate() {
            if let Kind::Footnote(label) = &node.kind {
                self.context.footnotes.push(label.clone());
                definitions.push(id);
            }
        }
        let nodes = self.nodes;
        let mut context = self.context;
        let blocks = blocks(&nodes, 0, &mut context);
        let mut contents = Vec::new();
        // A footnote can refer to another one.
        while contents.len() < context.used.len() {
            let (definition, _) = context.used[contents.len()];
            contents.push(self::blocks(&nodes, definitions[definition], &mut context));
        }
        let footnotes = contents
            .into_iter()
            .zip(&context.used)
            .map(|(blocks, &(definition, uses))| Footnote {
                label: context.footnotes[definition].clone(),
                uses,
                blocks,
            })
            .collect();
        Document { blocks, footnotes }
    }
}

enum Started {
    Nothing,
    /// More markers can follow in the line.
    Container,
    /// The rest of the line is its text.
    Leaf,
    WholeLine,
}

fn blocks(nodes: &[Node], parent: usize, context: &mut Context) -> Vec<Block> {
    let children = &nodes[parent].children;
    children
        .iter()
        .filter_map(|&id| {
            let node = &nodes[id];
            let kind = match &node.kind {
                Kind::Paragraph => BlockKind::Paragraph(inline::parse(&node.text, context)),
                Kind::Heading(level) => BlockKind::Heading {
                    level: *level,
                    content: inline::parse(&node.text, context),
                },
                Kind::ThematicBreak => BlockKind::ThematicBreak,
                Kind::Fenced { info, .. } => BlockKind::Code {
                    info: info.clone(),
                    text: node.text.clone(),
                },
                Kind::Indented => BlockKind::Code {
                    info: String::new(),
                    text: node.text.clone(),
                },
                Kind::Html(_) => BlockKind::Html(node.text.clone()),
                Kind::Quote => {
                    let blocks = blocks(nodes, id, context);
                    match node.alert {
                        Some(kind) => BlockKind::Alert { kind, blocks },
                        None => BlockKind::Quote(blocks),
                    }
                }
                Kind::List(marker) => list(nodes, id, *marker, context),
                Kind::Table { align, rows } => {
                    let mut rows = rows.iter().map(|row| {
                        row.iter()
                            .map(|cell| inline::parse(cell, context))
                            .collect::<Vec<_>>()
                    });
                    BlockKind::Table {
                        align: align.clone(),
                        head: rows.next().unwrap_or_default(),
                        rows: rows.collect(),
                    }
                }
                Kind::Document | Kind::Item { .. } | Kind::Footnote(_) | Kind::Definitions => {
                    return None
                }
            };
            Some(Block {
                kind,
                lines: node.first..node.last + 1,
            })
        })
        .collect()
}

fn list(nodes: &[Node], id: usize, marker: Marker, context: &mut Context) -> BlockKind {
    let children = &nodes[id].children;
    let apart = |ids: &[usize]| {
        ids.windows(2)
            .any(|pair| nodes[pair[1]].first > nodes[pair[0]].last + 1)
    };
    let loose = apart(children) || children.iter().any(|&item| apart(&nodes[item].children));
    let items = children
        .iter()
        .map(|&item| ListItem {
            task: nodes[item].task,
            blocks: blocks(nodes, item, context),
            lines: nodes[item].first..nodes[item].last + 1,
        })
        .collect();
    BlockKind::List {
        start: match marker {
            Marker::Bullet(_) => None,
            Marker::Ordered { first, .. } => Some(first),
        },
        loose,
        items,
    }
}

fn atx_heading(text: &str) -> Option<(u8, &str)> {
    let content = text.trim_start_matches('#');
    let level = text.len() - content.len();
    if !(1..=6).contains(&level) || !(content.is_empty() || content.starts_with([' ', '\t'])) {
        return None;
    }
    let content = content.trim_matches([' ', '\t']);
    // The closing marks count only after a space.
    let open = content.trim_end_matches('#');
    let content = if open.is_empty() || open.ends_with([' ', '\t']) {
        open.trim_end_matches([' ', '\t'])
    } else {
        content
    };
    Some((level as u8, content))
}

fn setext_underline(text: &str) -> Option<u8> {
    let text = text.trim_end_matches([' ', '\t']);
    let mark = text.chars().next()?;
    let level = match mark {
        '=' => 1,
        '-' => 2,
        _ => return None,
    };
    text.chars().all(|c| c == mark).then_some(level)
}

fn is_thematic_break(text: &str) -> bool {
    let Some(mark @ ('*' | '-' | '_')) = text.chars().next() else {
        return false;
    };
    text.chars().all(|c| c == mark || c == ' ' || c == '\t') && text.matches(mark).count() >= 3
}

fn fence(text: &str) -> Option<(char, usize, &str)> {
    let mark @ ('`' | '~') = text.chars().next()? else {
        return None;
    };
    let info = text.trim_start_matches(mark);
    let length = text.len() - info.len();
    (length >= 3 && !(mark == '`' && info.contains('`'))).then(|| (mark, length, info.trim()))
}

/// The marker and its length in bytes.
fn list_marker(text: &str) -> Option<(Marker, usize)> {
    let first = text.chars().next()?;
    let (marker, length) = if matches!(first, '-' | '+' | '*') {
        (Marker::Bullet(first), 1)
    } else {
        let digits = text.bytes().take_while(u8::is_ascii_digit).count();
        if !(1..=9).contains(&digits) {
            return None;
        }
        let end = text[digits..].chars().next()?;
        if !matches!(end, '.' | ')') {
            return None;
        }
        let first = text[..digits].parse().ok()?;
        (Marker::Ordered { first, end }, digits + 1)
    };
    let rest = &text[length..];
    (rest.is_empty() || rest.starts_with([' ', '\t'])).then_some((marker, length))
}

/// The elements whose text is taken as it is until their end tag.
const LITERAL: [&str; 4] = ["pre", "script", "style", "textarea"];

/// The elements that start an HTML block on their own (start condition 6).
const HTML_BLOCKS: &str = " address article aside base basefont blockquote body caption center \
    col colgroup dd details dialog dir div dl dt fieldset figcaption figure footer form frame \
    frameset h1 h2 h3 h4 h5 h6 head header hr html iframe legend li link main menu menuitem nav \
    noframes ol optgroup option p param search section summary table tbody td tfoot th thead \
    title tr track ul ";

/// The start condition of CommonMark 4.6 that `text` meets.
fn html_starts(text: &str) -> Option<u8> {
    let inner = text.strip_prefix('<')?;
    let name_length = |text: &str| {
        text.bytes()
            .take_while(|b| b.is_ascii_alphanumeric())
            .count()
    };
    let name = inner[..name_length(inner)].to_ascii_lowercase();
    let after = &inner[name.len()..];
    let ends = |after: &str| after.is_empty() || after.starts_with([' ', '\t', '>']);
    if LITERAL.contains(&name.as_str()) && ends(after) {
        return Some(1);
    }
    if inner.starts_with("!--") {
        return Some(2);
    }
    if inner.starts_with('?') {
        return Some(3);
    }
    if inner.starts_with("![CDATA[") {
        return Some(5);
    }
    if let Some(declaration) = inner.strip_prefix('!') {
        return declaration
            .starts_with(|c: char| c.is_ascii_alphabetic())
            .then_some(4);
    }
    let named = inner.strip_prefix('/').unwrap_or(inner);
    let name = named[..name_length(named)].to_ascii_lowercase();
    let after = &named[name.len()..];
    if !name.is_empty()
        && HTML_BLOCKS.contains(&format!(" {name} "))
        && (ends(after) || after.starts_with("/>"))
    {
        return Some(6);
    }
    let length = tag_length(text)?;
    (text[length..].trim().is_empty() && !LITERAL.contains(&name.as_str())).then_some(7)
}

fn html_ends(condition: u8, line: &str) -> bool {
    match condition {
        1 => {
            let line = line.to_ascii_lowercase();
            LITERAL
                .iter()
                .any(|name| line.contains(&format!("</{name}>")))
        }
        2 => line.contains("-->"),
        3 => line.contains("?>"),
        4 => line.contains('>'),
        5 => line.contains("]]>"),
        _ => false,
    }
}
