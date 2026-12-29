//! Building a tree from HTML tokens, after the tree construction stage of
//! the HTML Standard (section 13.2.6) for a fragment inside `body`.
//!
//! The insertion mode is not kept: it follows from the open elements, as
//! "reset the insertion mode appropriately" says. Left out: `template`
//! contents and foreign attributes are ordinary ones, `form` pointers, the
//! `frameset` modes and quirks mode.

use crate::html_tokens::{is_space, tokenize, Tag, Token};

/// Elements nested deeper than this go beside each other instead, so that a
/// walk over the parsed tree never runs out of stack.
pub(crate) const DEEPEST: usize = 200;

/// How many bytes the copies of one paste's elements may take. HTML can ask
/// for a copy of all its formatting in each of its paragraphs: 20 kB of it
/// would grow to 45 MB. A page with a wrapper around ten thousand paragraphs
/// stays below this.
const MOST_COPIED: usize = 8 << 20;

/// What is left for copies of elements.
pub(crate) struct Copies(usize);

impl Copies {
    pub fn new() -> Self {
        Self(MOST_COPIED)
    }

    /// Whether one more copy of this element is fine. After the first that is
    /// not, none is.
    pub fn take(&mut self, name: &str, attributes: &[(String, String)]) -> bool {
        let texts = attributes
            .iter()
            .map(|(name, value)| name.len() + value.len());
        let size = 100 + name.len() + texts.sum::<usize>();
        self.0 = self.0.saturating_sub(size);
        self.0 > 0
    }

    fn are_gone(&self) -> bool {
        self.0 == 0
    }
}

pub(crate) const ROOT: usize = 0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Kind {
    Root,
    Element {
        name: String,
        attributes: Vec<(String, String)>,
    },
    Text(String),
    Comment(String),
}

#[derive(Debug)]
pub(crate) struct TreeNode {
    pub kind: Kind,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
}

/// The parsed nodes; [`ROOT`] is the first.
#[derive(Debug)]
pub(crate) struct Tree {
    pub nodes: Vec<TreeNode>,
}

impl Tree {
    /// An element's name, empty for any other node.
    pub fn name(&self, node: usize) -> &str {
        match &self.nodes[node].kind {
            Kind::Element { name, .. } => name,
            _ => "",
        }
    }
}

/// Parse `html` as the contents of a `body`.
pub(crate) fn parse(html: &str) -> Tree {
    let mut builder = Builder {
        tree: Tree {
            nodes: vec![TreeNode {
                kind: Kind::Root,
                parent: None,
                children: Vec::new(),
            }],
        },
        open: vec![ROOT],
        formatting: Vec::new(),
        foster: false,
        skip_line_feed: false,
        form: None,
        copies: Copies::new(),
    };
    for token in tokenize(html) {
        builder.token(token);
    }
    builder.tree
}

/// An entry of the list of active formatting elements; `None` is a marker.
type Formatting = Option<usize>;

struct Builder {
    tree: Tree,
    /// The stack of open elements, the root first.
    open: Vec<usize>,
    formatting: Vec<Formatting>,
    /// Foster parenting is on.
    foster: bool,
    /// The next token's first line feed goes, after `pre` or `textarea`.
    skip_line_feed: bool,
    /// The form that is not closed yet: another one inside it is nothing.
    form: Option<usize>,
    copies: Copies,
}

/// Start tags of HTML that end an `svg` or `math` they are in (HTML, section
/// 13.2.6.5).
fn ends_foreign(tag: &Tag) -> bool {
    match tag.name.as_str() {
        "b" | "big" | "blockquote" | "body" | "br" | "center" | "code" | "dd" | "div" | "dl"
        | "dt" | "em" | "embed" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "head" | "hr" | "i"
        | "img" | "li" | "listing" | "menu" | "meta" | "nobr" | "ol" | "p" | "pre" | "ruby"
        | "s" | "small" | "span" | "strong" | "strike" | "sub" | "sup" | "table" | "tt" | "u"
        | "ul" | "var" => true,
        "font" => tag
            .attributes
            .iter()
            .any(|(name, _)| matches!(name.as_str(), "color" | "face" | "size")),
        _ => false,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Body,
    Table,
    Caption,
    Columns,
    TableBody,
    Row,
    Cell,
}

const HEADINGS: [&str; 6] = ["h1", "h2", "h3", "h4", "h5", "h6"];
const TABLE_PARTS: [&str; 9] = [
    "caption", "col", "colgroup", "tbody", "td", "tfoot", "th", "thead", "tr",
];

fn is_void(name: &str) -> bool {
    matches!(
        name,
        "area"
            | "base"
            | "basefont"
            | "bgsound"
            | "br"
            | "col"
            | "embed"
            | "frame"
            | "hr"
            | "img"
            | "input"
            | "keygen"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

/// Elements that keep the format of what they hold open past their end.
fn is_formatting(name: &str) -> bool {
    matches!(
        name,
        "a" | "b"
            | "big"
            | "code"
            | "em"
            | "font"
            | "i"
            | "nobr"
            | "s"
            | "small"
            | "strike"
            | "strong"
            | "tt"
            | "u"
    )
}

/// Blocks whose start tag ends an open paragraph and whose end tag needs an
/// open element of the name.
fn is_plain_block(name: &str) -> bool {
    matches!(
        name,
        "address"
            | "article"
            | "aside"
            | "blockquote"
            | "center"
            | "details"
            | "dialog"
            | "dir"
            | "div"
            | "dl"
            | "fieldset"
            | "figcaption"
            | "figure"
            | "footer"
            | "form"
            | "header"
            | "hgroup"
            | "listing"
            | "main"
            | "menu"
            | "nav"
            | "ol"
            | "pre"
            | "search"
            | "section"
            | "summary"
            | "ul"
    )
}

/// The standard's special category, as far as it is not formatting.
fn is_special(name: &str) -> bool {
    is_plain_block(name)
        || is_void(name)
        || HEADINGS.contains(&name)
        || TABLE_PARTS.contains(&name)
        || matches!(
            name,
            "applet"
                | "button"
                | "dd"
                | "dt"
                | "iframe"
                | "li"
                | "marquee"
                | "noembed"
                | "noframes"
                | "noscript"
                | "object"
                | "p"
                | "plaintext"
                | "script"
                | "select"
                | "style"
                | "table"
                | "template"
                | "textarea"
                | "title"
                | "xmp"
        )
}

fn implies_end(name: &str) -> bool {
    matches!(
        name,
        "dd" | "dt" | "li" | "optgroup" | "option" | "p" | "rb" | "rp" | "rt" | "rtc"
    )
}

/// What stops the search for an open element.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Default,
    List,
    Button,
    Table,
}

impl Scope {
    fn ends(self, name: &str) -> bool {
        match name {
            "table" | "template" => true,
            "applet" | "caption" | "td" | "th" | "marquee" | "object" | "select" | "svg"
            | "math" => self != Self::Table,
            "ol" | "ul" => self == Self::List,
            "button" => self == Self::Button,
            _ => false,
        }
    }
}

impl Builder {
    fn current(&self) -> usize {
        *self.open.last().unwrap_or(&ROOT)
    }

    fn current_name(&self) -> &str {
        self.tree.name(self.current())
    }

    fn mode(&self) -> Mode {
        for &node in self.open.iter().rev() {
            match self.tree.name(node) {
                "td" | "th" => return Mode::Cell,
                "tr" => return Mode::Row,
                "tbody" | "thead" | "tfoot" => return Mode::TableBody,
                "caption" => return Mode::Caption,
                "colgroup" => return Mode::Columns,
                "table" => return Mode::Table,
                _ => {}
            }
        }
        Mode::Body
    }

    // ---- the tree ----

    fn create(&mut self, kind: Kind) -> usize {
        self.tree.nodes.push(TreeNode {
            kind,
            parent: None,
            children: Vec::new(),
        });
        self.tree.nodes.len() - 1
    }

    fn detach(&mut self, node: usize) {
        if let Some(parent) = self.tree.nodes[node].parent.take() {
            self.tree.nodes[parent]
                .children
                .retain(|child| *child != node);
        }
    }

    fn insert(&mut self, node: usize, parent: usize, before: Option<usize>) {
        self.detach(node);
        let siblings = &mut self.tree.nodes[parent].children;
        let at = before
            .and_then(|before| siblings.iter().rposition(|child| *child == before))
            .unwrap_or(siblings.len());
        siblings.insert(at, node);
        self.tree.nodes[node].parent = Some(parent);
    }

    /// The appropriate place for inserting a node: a parent, and the child
    /// to go before.
    fn place(&self, target: usize) -> (usize, Option<usize>) {
        if !self.foster
            || !matches!(
                self.tree.name(target),
                "table" | "tbody" | "tfoot" | "thead" | "tr"
            )
        {
            return (target, None);
        }
        let Some(at) = self
            .open
            .iter()
            .rposition(|node| self.tree.name(*node) == "table")
        else {
            return (ROOT, None);
        };
        match self.tree.nodes[self.open[at]].parent {
            Some(parent) => (parent, Some(self.open[at])),
            None => (self.open[at - 1], None),
        }
    }

    fn insert_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let (parent, before) = self.place(self.current());
        let siblings = &self.tree.nodes[parent].children;
        let previous = match before {
            Some(before) => siblings
                .iter()
                .rposition(|child| *child == before)
                .and_then(|at| at.checked_sub(1))
                .map(|at| siblings[at]),
            None => siblings.last().copied(),
        };
        if let Some(previous) = previous {
            if let Kind::Text(data) = &mut self.tree.nodes[previous].kind {
                data.push_str(text);
                return;
            }
        }
        let node = self.create(Kind::Text(text.to_owned()));
        self.insert(node, parent, before);
    }

    /// Insert an element for a start tag, and open it.
    fn open_element(&mut self, tag: Tag) -> usize {
        while self.open.len() > DEEPEST {
            self.open.pop();
        }
        let node = self.create(Kind::Element {
            name: tag.name,
            attributes: tag.attributes,
        });
        let (parent, before) = self.place(self.current());
        self.insert(node, parent, before);
        self.open.push(node);
        node
    }

    fn void_element(&mut self, tag: Tag) {
        self.open_element(tag);
        self.open.pop();
    }

    fn open_named(&mut self, name: &str) {
        self.open_element(Tag {
            name: name.to_owned(),
            ..Tag::default()
        });
    }

    /// A new element with the name and attributes of `node`; without the
    /// attributes when there were too many copies.
    fn copy_of(&mut self, node: usize) -> usize {
        let kind = match &self.tree.nodes[node].kind {
            Kind::Element { name, attributes } if !self.copies.take(name, attributes) => {
                Kind::Element {
                    name: name.clone(),
                    attributes: Vec::new(),
                }
            }
            kind => kind.clone(),
        };
        self.create(kind)
    }

    // ---- the open elements ----

    fn in_scope(&self, wanted: impl Fn(&str) -> bool, scope: Scope) -> bool {
        for &node in self.open.iter().rev() {
            let name = self.tree.name(node);
            if wanted(name) {
                return true;
            }
            if scope.ends(name) {
                return false;
            }
        }
        false
    }

    fn has(&self, name: &str, scope: Scope) -> bool {
        self.in_scope(|open| open == name, scope)
    }

    /// Close elements up to and with the first that is `wanted`.
    fn pop_until(&mut self, wanted: impl Fn(&str) -> bool) {
        while self.open.len() > 1 {
            let node = self.open.pop().unwrap_or(ROOT);
            if wanted(self.tree.name(node)) {
                break;
            }
        }
    }

    fn imply_ends(&mut self, except: &str) {
        while implies_end(self.current_name()) && self.current_name() != except {
            self.open.pop();
        }
    }

    fn close_paragraph(&mut self) {
        if self.has("p", Scope::Button) {
            self.imply_ends("p");
            self.pop_until(|name| name == "p");
        }
    }

    /// Close elements until the current one is a table part of `context`.
    fn clear_to(&mut self, context: &[&str]) {
        while self.open.len() > 1 && !context.contains(&self.current_name()) {
            self.open.pop();
        }
    }

    // ---- the active formatting elements ----

    fn add_formatting(&mut self, node: usize) {
        let from = self.after_marker();
        let same: Vec<usize> = (from..self.formatting.len())
            .filter(|at| self.formatting[*at].is_some_and(|entry| self.is_same_tag(entry, node)))
            .collect();
        if same.len() >= 3 {
            self.formatting.remove(same[0]);
        } else if self.formatting.len() - from >= DEEPEST {
            // More than can be open at a time are never opened again.
            self.formatting.remove(from);
        }
        self.formatting.push(Some(node));
    }

    fn is_same_tag(&self, left: usize, right: usize) -> bool {
        let parts = |node: usize| match &self.tree.nodes[node].kind {
            Kind::Element { name, attributes } => Some((name, attributes)),
            _ => None,
        };
        let (Some((name, left)), Some((other, right))) = (parts(left), parts(right)) else {
            return false;
        };
        let sorted = |attributes: &[(String, String)]| {
            let mut attributes = attributes.to_vec();
            attributes.sort();
            attributes
        };
        name == other && left.len() == right.len() && {
            // Most have none or one, or the same in the same order.
            left == right || left.len() > 1 && sorted(left) == sorted(right)
        }
    }

    /// Where the entries after the last marker start.
    fn after_marker(&self) -> usize {
        self.formatting
            .iter()
            .rposition(Option::is_none)
            .map_or(0, |at| at + 1)
    }

    fn clear_to_marker(&mut self) {
        while let Some(entry) = self.formatting.pop() {
            if entry.is_none() {
                break;
            }
        }
    }

    /// Open again the formatting elements that something else closed.
    fn reconstruct(&mut self) {
        if self.copies.are_gone() {
            return;
        }
        let from = self.after_marker();
        let first = (from..self.formatting.len())
            .rev()
            .take_while(|at| self.formatting[*at].is_some_and(|entry| !self.open.contains(&entry)))
            .last();
        for at in first.unwrap_or(self.formatting.len())..self.formatting.len() {
            let Some(Kind::Element { name, attributes }) =
                self.formatting[at].map(|entry| self.tree.nodes[entry].kind.clone())
            else {
                continue;
            };
            if !self.copies.take(&name, &attributes) {
                return;
            }
            let node = self.open_element(Tag {
                name,
                attributes,
                self_closing: false,
            });
            self.formatting[at] = Some(node);
        }
    }

    /// The adoption agency algorithm (13.2.6.4.7): the end tag of a
    /// formatting element that may enclose blocks.
    fn adopt(&mut self, subject: &str) {
        let current = self.current();
        let listed = |entry: &Formatting| *entry == Some(current);
        if self.current_name() == subject && !self.formatting.iter().rev().any(listed) {
            self.open.pop();
            return;
        }
        for _ in 0..8 {
            let from = self.after_marker();
            let entry = (from..self.formatting.len()).rev().find(|at| {
                self.formatting[*at].is_some_and(|node| self.tree.name(node) == subject)
            });
            let Some((entry, element)) =
                entry.and_then(|at| self.formatting[at].map(|node| (at, node)))
            else {
                return self.any_other_end(subject);
            };
            let Some(depth) = self.open.iter().position(|node| *node == element) else {
                self.formatting.remove(entry);
                return;
            };
            let in_scope = !self.open[depth + 1..]
                .iter()
                .any(|node| Scope::Default.ends(self.tree.name(*node)));
            if !in_scope {
                return;
            }
            let block =
                (depth + 1..self.open.len()).find(|at| is_special(self.tree.name(self.open[*at])));
            let Some(block_at) = block else {
                self.open.truncate(depth);
                self.formatting.remove(entry);
                return;
            };
            self.adopt_block(entry, element, depth, block_at);
        }
    }

    fn adopt_block(&mut self, entry: usize, element: usize, depth: usize, block_at: usize) {
        let block = self.open[block_at];
        let ancestor = self.open[depth - 1];
        // The place in the formatting list the new element takes.
        let mut bookmark = entry;
        let mut last = block;
        let mut at = block_at;
        let mut count = 0;
        loop {
            count += 1;
            at -= 1;
            let node = self.open[at];
            if node == element {
                break;
            }
            let mut listed = self
                .formatting
                .iter()
                .rposition(|known| *known == Some(node));
            if let Some(position) = listed.filter(|_| count > 3) {
                self.formatting.remove(position);
                if position < bookmark {
                    bookmark -= 1;
                }
                listed = None;
            }
            let Some(position) = listed else {
                self.open.remove(at);
                continue;
            };
            let copy = self.copy_of(node);
            self.formatting[position] = Some(copy);
            self.open[at] = copy;
            if last == block {
                bookmark = position + 1;
            }
            self.insert(last, copy, None);
            last = copy;
        }
        // The element's place in the stack counts as a target of its own.
        let (parent, before) = self.fostered(ancestor);
        self.insert(last, parent, before);
        let copy = self.copy_of(element);
        for child in std::mem::take(&mut self.tree.nodes[block].children) {
            self.tree.nodes[child].parent = Some(copy);
            self.tree.nodes[copy].children.push(child);
        }
        self.insert(copy, block, None);
        if let Some(position) = self
            .formatting
            .iter()
            .rposition(|known| *known == Some(element))
        {
            self.formatting.remove(position);
            if position < bookmark {
                bookmark -= 1;
            }
        }
        self.formatting
            .insert(bookmark.min(self.formatting.len()), Some(copy));
        self.open.retain(|node| *node != element);
        let below = self
            .open
            .iter()
            .position(|node| *node == block)
            .map_or(self.open.len(), |at| at + 1);
        self.open.insert(below, copy);
    }

    /// The place for the adopted nodes in `ancestor`, foster parented from a
    /// table part even when that is off.
    fn fostered(&mut self, ancestor: usize) -> (usize, Option<usize>) {
        let foster = std::mem::replace(&mut self.foster, true);
        let place = self.place(ancestor);
        self.foster = foster;
        place
    }

    fn any_other_end(&mut self, name: &str) {
        for at in (1..self.open.len()).rev() {
            let open = self.tree.name(self.open[at]);
            if open == name {
                self.imply_ends(name);
                self.open.truncate(at.min(self.open.len()));
                return;
            }
            if is_special(open) {
                return;
            }
        }
    }

    // ---- tokens ----

    fn token(&mut self, token: Token) {
        let skip = std::mem::take(&mut self.skip_line_feed);
        match token {
            Token::Text(text) => {
                let text = match text.strip_prefix('\n') {
                    Some(rest) if skip => rest,
                    _ => &text,
                };
                self.text(text);
            }
            Token::Comment(text) => {
                let node = self.create(Kind::Comment(text));
                self.insert(node, self.current(), None);
            }
            Token::Start(tag) => self.start(tag),
            Token::End(tag) => self.end(&tag.name),
        }
    }

    fn text(&mut self, text: &str) {
        if matches!(
            self.current_name(),
            "script" | "style" | "xmp" | "iframe" | "noembed" | "noframes" | "title" | "textarea"
        ) {
            return self.insert_text(text);
        }
        if self.mode() == Mode::Columns {
            let rest = text.trim_start_matches(is_space);
            self.insert_text(&text[..text.len() - rest.len()]);
            if rest.is_empty() {
                return;
            }
            self.clear_to(&["table"]);
            return self.text(rest);
        }
        let in_table = matches!(
            self.current_name(),
            "table" | "tbody" | "tfoot" | "thead" | "tr"
        );
        if in_table && text.chars().all(is_space) {
            return self.insert_text(text);
        }
        self.fostering(in_table, |builder| {
            builder.reconstruct();
            builder.insert_text(text);
        });
    }

    fn fostering(&mut self, on: bool, run: impl FnOnce(&mut Self)) {
        let before = std::mem::replace(&mut self.foster, on);
        run(self);
        self.foster = before;
    }

    /// Whether the current element is part of an `svg` or a `math`, and not
    /// HTML inside it.
    fn in_foreign(&self) -> bool {
        for &node in self.open.iter().rev() {
            match self.tree.name(node) {
                "svg" | "math" => return true,
                "foreignobject" | "desc" | "mi" | "mo" | "mn" | "ms" | "mtext"
                | "annotation-xml" => return false,
                _ => {}
            }
        }
        false
    }

    fn start(&mut self, tag: Tag) {
        if ends_foreign(&tag) {
            while self.in_foreign() {
                self.open.pop();
            }
        }
        if tag.name == "form" {
            if self.form.is_none() {
                let in_table = matches!(self.mode(), Mode::Row | Mode::TableBody | Mode::Table);
                if !in_table {
                    self.start_in_body(tag);
                    self.form = Some(self.current());
                }
            }
            return;
        }
        let name = tag.name.as_str();
        let part = TABLE_PARTS.contains(&name);
        match self.mode() {
            Mode::Cell if part => {
                self.close_cell();
                self.start(tag);
            }
            Mode::Caption if part => {
                self.close_caption();
                self.start(tag);
            }
            Mode::Columns => match name {
                "col" => self.void_element(tag),
                "template" => self.start_in_body(tag),
                _ => {
                    self.clear_to(&["table"]);
                    self.start(tag);
                }
            },
            Mode::Row => match name {
                "td" | "th" => {
                    self.clear_to(&["tr"]);
                    self.open_element(tag);
                    self.formatting.push(None);
                }
                "caption" | "col" | "colgroup" | "tbody" | "tfoot" | "thead" | "tr" => {
                    self.clear_to(&["tr"]);
                    self.open.pop();
                    self.start(tag);
                }
                _ => self.start_in_table(tag),
            },
            Mode::TableBody => match name {
                "tr" => {
                    self.clear_to(&["tbody", "tfoot", "thead"]);
                    self.open_element(tag);
                }
                "td" | "th" => {
                    self.clear_to(&["tbody", "tfoot", "thead"]);
                    self.open_named("tr");
                    self.start(tag);
                }
                "caption" | "col" | "colgroup" | "tbody" | "tfoot" | "thead" => {
                    self.clear_to(&["tbody", "tfoot", "thead"]);
                    self.open.pop();
                    self.start(tag);
                }
                _ => self.start_in_table(tag),
            },
            Mode::Table => self.start_in_table(tag),
            Mode::Body | Mode::Cell | Mode::Caption => self.start_in_body(tag),
        }
    }

    fn start_in_table(&mut self, tag: Tag) {
        match tag.name.as_str() {
            "caption" => {
                self.clear_to(&["table"]);
                self.formatting.push(None);
                self.open_element(tag);
            }
            "colgroup" | "tbody" | "tfoot" | "thead" => {
                self.clear_to(&["table"]);
                self.open_element(tag);
            }
            "col" => {
                self.clear_to(&["table"]);
                self.open_named("colgroup");
                self.start(tag);
            }
            "td" | "th" | "tr" => {
                self.clear_to(&["table"]);
                self.open_named("tbody");
                self.start(tag);
            }
            "table" => {
                self.pop_until(|name| name == "table");
                self.start(tag);
            }
            "style" | "script" | "template" => {
                self.open_element(tag);
            }
            "input"
                if tag.attributes.iter().any(|(name, value)| {
                    name == "type" && value.eq_ignore_ascii_case("hidden")
                }) =>
            {
                self.void_element(tag);
            }
            _ => self.fostering(true, |builder| builder.start_in_body(tag)),
        }
    }

    fn start_in_body(&mut self, mut tag: Tag) {
        let name = tag.name.clone();
        let name = name.as_str();
        let foreign = self
            .open
            .iter()
            .any(|node| matches!(self.tree.name(*node), "svg" | "math"));
        if foreign && tag.self_closing {
            return self.void_element(tag);
        }
        match name {
            "html" | "head" | "body" | "frame" | "frameset" => {}
            _ if TABLE_PARTS.contains(&name) => {}
            "base" | "basefont" | "bgsound" | "link" | "meta" | "param" | "source" | "track" => {
                self.void_element(tag);
            }
            "script" | "style" | "title" | "noframes" | "noembed" | "iframe" | "template" => {
                self.open_element(tag);
            }
            "textarea" => {
                self.open_element(tag);
                self.skip_line_feed = true;
            }
            "xmp" => {
                self.close_paragraph();
                self.reconstruct();
                self.open_element(tag);
            }
            "p" | "plaintext" | "table" => {
                self.close_paragraph();
                self.open_element(tag);
            }
            _ if HEADINGS.contains(&name) => {
                self.close_paragraph();
                if HEADINGS.contains(&self.current_name()) {
                    self.open.pop();
                }
                self.open_element(tag);
            }
            _ if is_plain_block(name) => {
                self.close_paragraph();
                self.open_element(tag);
                self.skip_line_feed = matches!(name, "pre" | "listing");
            }
            "li" => self.start_item(tag, &["li"]),
            "dd" | "dt" => self.start_item(tag, &["dd", "dt"]),
            "hr" => {
                self.close_paragraph();
                self.void_element(tag);
            }
            "button" => {
                if self.has("button", Scope::Default) {
                    self.imply_ends("");
                    self.pop_until(|name| name == "button");
                }
                self.reconstruct();
                self.open_element(tag);
            }
            "a" => {
                let from = self.after_marker();
                let known = self.formatting[from..]
                    .iter()
                    .rev()
                    .flatten()
                    .copied()
                    .find(|node| self.tree.name(*node) == "a");
                if let Some(known) = known {
                    self.adopt("a");
                    self.formatting.retain(|entry| *entry != Some(known));
                    self.open.retain(|node| *node != known);
                }
                self.start_formatting(tag);
            }
            "nobr" => {
                self.reconstruct();
                if self.has("nobr", Scope::Default) {
                    self.adopt("nobr");
                }
                self.start_formatting(tag);
            }
            _ if is_formatting(name) => self.start_formatting(tag),
            "applet" | "marquee" | "object" => {
                self.reconstruct();
                self.open_element(tag);
                self.formatting.push(None);
            }
            "image" => {
                tag.name = "img".to_owned();
                self.start_in_body(tag);
            }
            _ if is_void(name) => {
                self.reconstruct();
                self.void_element(tag);
            }
            "option" | "optgroup" => {
                if self.current_name() == "option" {
                    self.open.pop();
                }
                self.reconstruct();
                self.open_element(tag);
            }
            "rb" | "rtc" => {
                if self.has("ruby", Scope::Default) {
                    self.imply_ends("");
                }
                self.open_element(tag);
            }
            "rp" | "rt" => {
                if self.has("ruby", Scope::Default) {
                    self.imply_ends("rtc");
                }
                self.open_element(tag);
            }
            _ => {
                self.reconstruct();
                self.open_element(tag);
            }
        }
    }

    fn start_formatting(&mut self, tag: Tag) {
        self.reconstruct();
        let node = self.open_element(tag);
        self.add_formatting(node);
    }

    /// A list item, term or description ends the open one of its kind.
    fn start_item(&mut self, tag: Tag, kinds: &[&str]) {
        for &node in self.open.iter().rev() {
            let name = self.tree.name(node);
            if kinds.contains(&name) {
                let name = name.to_owned();
                self.imply_ends(&name);
                self.pop_until(|open| open == name);
                break;
            }
            if is_special(name) && !matches!(name, "address" | "div" | "p") {
                break;
            }
        }
        self.close_paragraph();
        self.open_element(tag);
    }

    fn close_cell(&mut self) {
        self.imply_ends("");
        self.pop_until(|name| matches!(name, "td" | "th"));
        self.clear_to_marker();
    }

    fn close_caption(&mut self) {
        self.imply_ends("");
        self.pop_until(|name| name == "caption");
        self.clear_to_marker();
    }

    fn end(&mut self, name: &str) {
        if name == "form" {
            if let Some(form) = self.form.take() {
                if self.has("form", Scope::Default) {
                    self.imply_ends("");
                    self.open.retain(|node| *node != form);
                }
            }
            return;
        }
        let section = matches!(name, "tbody" | "tfoot" | "thead");
        match self.mode() {
            Mode::Cell => match name {
                "td" | "th" => {
                    if self.has(name, Scope::Table) {
                        self.imply_ends("");
                        self.pop_until(|open| open == name);
                        self.clear_to_marker();
                    }
                }
                "body" | "caption" | "col" | "colgroup" | "html" => {}
                "table" | "tr" | "tbody" | "tfoot" | "thead" => {
                    if self.has(name, Scope::Table) {
                        self.close_cell();
                        self.end(name);
                    }
                }
                _ => self.end_in_body(name),
            },
            Mode::Caption => match name {
                "caption" => self.close_caption(),
                "table" => {
                    self.close_caption();
                    self.end(name);
                }
                "body" | "html" => {}
                _ if TABLE_PARTS.contains(&name) => {}
                _ => self.end_in_body(name),
            },
            Mode::Columns => match name {
                "colgroup" => {
                    self.open.pop();
                }
                "col" => {}
                _ => {
                    self.clear_to(&["table"]);
                    self.end(name);
                }
            },
            Mode::Row => match name {
                "tr" => {
                    self.clear_to(&["tr"]);
                    self.open.pop();
                }
                "table" => {
                    self.clear_to(&["tr"]);
                    self.open.pop();
                    self.end(name);
                }
                _ if section => {
                    if self.has(name, Scope::Table) {
                        self.clear_to(&["tr"]);
                        self.open.pop();
                        self.end(name);
                    }
                }
                _ => self.end_in_table(name),
            },
            Mode::TableBody => match name {
                _ if section => {
                    if self.has(name, Scope::Table) {
                        self.clear_to(&["tbody", "tfoot", "thead"]);
                        self.open.pop();
                    }
                }
                "table" => {
                    self.clear_to(&["tbody", "tfoot", "thead"]);
                    self.open.pop();
                    self.end(name);
                }
                _ => self.end_in_table(name),
            },
            Mode::Table => self.end_in_table(name),
            Mode::Body => self.end_in_body(name),
        }
    }

    fn end_in_table(&mut self, name: &str) {
        match name {
            "table" => self.pop_until(|open| open == "table"),
            "body" | "html" => {}
            _ if TABLE_PARTS.contains(&name) => {}
            _ => self.fostering(true, |builder| builder.end_in_body(name)),
        }
    }

    fn end_in_body(&mut self, name: &str) {
        match name {
            // The start tags are dropped too: the fragment is their content.
            "html" | "head" | "body" => {}
            "p" => {
                if !self.has("p", Scope::Button) {
                    self.open_named("p");
                }
                self.close_paragraph();
            }
            "br" => {
                self.reconstruct();
                self.void_element(Tag {
                    name: "br".to_owned(),
                    ..Tag::default()
                });
            }
            _ if is_plain_block(name) || name == "button" => {
                if self.has(name, Scope::Default) {
                    self.imply_ends("");
                    self.pop_until(|open| open == name);
                }
            }
            "li" | "dd" | "dt" => {
                let scope = if name == "li" {
                    Scope::List
                } else {
                    Scope::Default
                };
                if self.has(name, scope) {
                    self.imply_ends(name);
                    self.pop_until(|open| open == name);
                }
            }
            _ if HEADINGS.contains(&name) => {
                if self.in_scope(|open| HEADINGS.contains(&open), Scope::Default) {
                    self.imply_ends("");
                    self.pop_until(|open| HEADINGS.contains(&open));
                }
            }
            _ if is_formatting(name) => self.adopt(name),
            "applet" | "marquee" | "object" => {
                if self.has(name, Scope::Default) {
                    self.imply_ends("");
                    self.pop_until(|open| open == name);
                    self.clear_to_marker();
                }
            }
            "script" | "style" | "title" | "textarea" | "xmp" | "iframe" | "noembed"
            | "noframes" | "template" => {
                if self.open.iter().any(|node| self.tree.name(*node) == name) {
                    self.pop_until(|open| open == name);
                }
            }
            _ => self.any_other_end(name),
        }
    }
}
