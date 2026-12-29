//! The rendered text of the page, as a list that a selection walks: every
//! shown character with its place in its text node, and what stands between
//! the characters (block boundaries, table cells, `<br>`, empty blocks).
//!
//! A *gap* is a place between two items. Gap `i` is before item `i`, and the
//! last gap is after every item. Line breaks around blocks follow the
//! rendered text algorithm of `innerText` in the HTML standard; the
//! `text-selection-v1` captures record what Chromium 147 does with them in a
//! selection.

use crate::page_layout::{Collector, Found, Run};
use crate::Engine;
use div_compositor::SceneRect;
use div_dom::{Document, ElementTag, NodeId};
use div_style::{Display, UserSelect, Visibility, WhiteSpaceCollapse};
use std::collections::{HashMap, HashSet};
use unicode_segmentation::UnicodeSegmentation;

/// A place in the document: a byte offset in a text node, or a child index in
/// an element.
pub(crate) type Place = (NodeId, usize);

/// The children a child index counts: the box of a pseudo-element is none.
pub(crate) fn authored_children(
    document: &Document,
    node: NodeId,
) -> impl Iterator<Item = NodeId> + '_ {
    document
        .children(node)
        .filter(|child| document.node(*child).pseudo_kind.is_none())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ItemKind {
    /// A character of a run, or several that the source writes as one.
    Char,
    /// White space that a soft line break took.
    Space,
    /// A preserved line break.
    Newline,
    /// `<br>`; its place is before the element.
    LineBreak,
    /// Between two cells of a table row.
    Tab,
    /// Around a block, with the line breaks it writes.
    Break(u8),
    /// A block without text that has a height.
    Empty,
}

/// One thing in an editing host that its caret can stand beside.
#[derive(Debug, Clone, Copy)]
pub(crate) enum HostCell {
    /// Items `first..last`, which are one character to a user.
    Text(usize, usize),
    /// A space that a soft line break took.
    Space(usize),
    /// `<br>` or a preserved line break.
    Hard(usize),
    /// A block without text that has a height.
    Empty(usize),
    /// An image, a control or an element that can't be edited, in a line.
    Atom(NodeId),
    /// The boundary of a block or a table cell.
    Edge,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Item {
    pub kind: ItemKind,
    pub node: NodeId,
    /// The source in the text node's data, in bytes.
    pub start: usize,
    pub end: usize,
    /// The item's piece of text, and its first character there.
    pub run: usize,
    pub glyph: usize,
    /// The part of [`PageText::rendered`] it shows.
    shown: (usize, usize),
    /// The character belongs to the grapheme before it.
    joined: bool,
    pub selectable: bool,
    /// Its place in document order; see [`PageText::order`].
    order: u32,
}

impl Item {
    fn is_block_boundary(&self) -> bool {
        matches!(self.kind, ItemKind::Break(_))
    }

    /// Whether it ends the text that words are found in.
    fn ends_words(&self) -> bool {
        !matches!(self.kind, ItemKind::Char | ItemKind::Space) || !self.selectable
    }

    fn ends_paragraph(&self) -> bool {
        matches!(
            self.kind,
            ItemKind::Break(_) | ItemKind::Newline | ItemKind::LineBreak | ItemKind::Tab
        )
    }

    fn end_place(&self) -> Option<Place> {
        match self.kind {
            ItemKind::Break(_) | ItemKind::Tab => None,
            ItemKind::LineBreak => Some((self.node, self.start + 1)),
            _ => Some((self.node, self.end)),
        }
    }
}

pub(crate) struct PageText {
    pub items: Vec<Item>,
    pub runs: Vec<Run>,
    rendered: String,
    /// For each node, its place in document order and that of what follows
    /// its subtree.
    order: HashMap<NodeId, (u32, u32)>,
}

struct Builder<'a> {
    engine: &'a Engine,
    found: HashMap<NodeId, Vec<Found>>,
    page: PageText,
    next_order: u32,
    lines: usize,
}

/// Whether `shown` is how `source` can appear after `text-transform`.
fn is_uppercase_of(shown: char, source: char) -> bool {
    source != shown && source.to_uppercase().next() == Some(shown)
}

impl Builder<'_> {
    fn push(&mut self, kind: ItemKind, place: Place, selectable: bool) {
        self.page.items.push(Item {
            kind,
            node: place.0,
            start: place.1,
            end: place.1,
            run: usize::MAX,
            glyph: 0,
            shown: (0, 0),
            joined: false,
            selectable,
            order: self.next_order,
        });
    }

    fn push_break(&mut self, lines: u8) {
        match self.page.items.last_mut() {
            None => {}
            Some(Item {
                kind: ItemKind::Break(before),
                ..
            }) => *before = lines.max(*before),
            Some(_) => self.push(ItemKind::Break(lines), (NodeId::NONE, 0), false),
        }
    }

    fn walk(&mut self, node: NodeId, inherited: UserSelect) {
        let document = &self.engine.document;
        let data = document.node(node);
        let first = self.next_order;
        if data.tag == ElementTag::Text {
            self.text(node, inherited != UserSelect::None);
            self.next_order += 1;
            self.page.order.insert(node, (first, self.next_order));
            return;
        }
        // The text of a control is not the page's.
        let control = matches!(
            data.tag,
            ElementTag::Input | ElementTag::TextArea | ElementTag::Select
        );
        let display = data.style.display;
        if data.pseudo_kind.is_some() || display == Display::None || control {
            self.number(node);
            return;
        }
        let select = match data.style.user_select {
            // Inert content can't be selected (form-extras-v1, `inert`).
            _ if document.attribute(node, "inert").is_some() => UserSelect::None,
            UserSelect::Auto => inherited,
            own => own,
        };
        let selectable = select != UserSelect::None;
        if data.tag == ElementTag::Break {
            let index = authored_children(document, data.parent).position(|child| child == node);
            let place = (data.parent, index.unwrap_or(0));
            self.push(ItemKind::LineBreak, place, selectable);
        }
        let lines = match display {
            _ if data.tag == ElementTag::Viewport => 0,
            _ if data.local_name() == Some("p") => 2,
            Display::TableCaption
            | Display::TableRow
            | Display::TableRowGroup
            | Display::TableHeaderGroup
            | Display::TableFooterGroup => 1,
            display if display.is_block_level() => 1,
            _ => 0,
        };
        if lines > 0 {
            // The blank line of a paragraph comes after it: there is none
            // between a heading and a paragraph (`rich-clipboard-v1`).
            self.push_break(1);
        }
        self.next_order += 1;
        let before = self.page.items.len();
        let mut child = data.first_child;
        while !child.is_none() {
            self.walk(child, select);
            child = document.node(child).next_sibling;
        }
        if lines > 0 && self.page.items.len() == before {
            if let Some(bounds) = self.empty_block_bounds(node) {
                self.empty_block(node, selectable, bounds);
            }
        }
        self.page.order.insert(node, (first, self.next_order));
        if lines > 0 {
            self.push_break(lines);
        }
        if display == Display::TableCell && self.has_cell_after(node) {
            self.push(ItemKind::Tab, (NodeId::NONE, 0), false);
        }
    }

    fn has_cell_after(&self, cell: NodeId) -> bool {
        let document = &self.engine.document;
        let mut next = document.node(cell).next_sibling;
        while !next.is_none() {
            if document.node(next).style.display == Display::TableCell {
                return true;
            }
            next = document.node(next).next_sibling;
        }
        false
    }

    /// Number a subtree whose text is not selected.
    fn number(&mut self, node: NodeId) {
        let first = self.next_order;
        self.next_order += 1;
        let document = &self.engine.document;
        let mut child = document.node(node).first_child;
        while !child.is_none() {
            self.number(child);
            child = document.node(child).next_sibling;
        }
        self.page.order.insert(node, (first, self.next_order));
    }

    /// The box of a block that has a height and holds nothing.
    fn empty_block_bounds(&self, node: NodeId) -> Option<SceneRect> {
        let document = &self.engine.document;
        let data = document.node(node);
        let empty = data.form_control.is_none()
            && data.replaced.is_none()
            && data.namespace == div_dom::Namespace::Html
            && data.style.visibility == Visibility::Visible
            && document
                .children(node)
                .all(|child| document.node(child).tag == ElementTag::Text);
        self.engine
            .node_bounds(node)
            .filter(|bounds| empty && bounds.height > 0.0)
    }

    fn empty_block(&mut self, node: NodeId, selectable: bool, bounds: SceneRect) {
        let at = self.page.items.len();
        self.push(ItemKind::Empty, (node, 0), selectable);
        self.page.items[at].run = self.page.runs.len();
        self.lines += 1;
        self.page.runs.push(Run {
            node,
            text_start: 0,
            first: at,
            last: at + 1,
            line: self.lines,
            bounds,
            visible: true,
            piece: None,
        });
    }

    /// Match the text that layout shows with the node's own data: collapsed
    /// white space is gone from it, and `text-transform` changed letters.
    fn text(&mut self, node: NodeId, selectable: bool) {
        let data = self.engine.document.node(node);
        let source = data.text.as_deref().unwrap_or_default();
        let keeps_breaks = data.style.white_space_collapse != WhiteSpaceCollapse::Collapse;
        let keeps_spaces = matches!(
            data.style.white_space_collapse,
            WhiteSpaceCollapse::Preserve | WhiteSpaceCollapse::BreakSpaces
        );
        let mut found = self.found.remove(&node).unwrap_or_default();
        found.sort_by_key(|found| found.text_start);
        let mut at = 0;
        let next = |at: usize| source[at..].chars().next();
        for Found {
            text_start,
            text,
            line,
            visible,
            piece,
        } in found
        {
            let run = self.page.runs.len();
            let graphemes: HashSet<usize> =
                text.grapheme_indices(true).map(|(byte, _)| byte).collect();
            let mut shown = text.char_indices().enumerate().peekable();
            let mut first = None;
            while let Some((glyph, (byte, character))) = shown.next() {
                // Pass over what layout dropped.
                let mut dropped = None;
                while let Some(skipped) = next(at) {
                    let break_kept = keeps_breaks && skipped == '\n';
                    if skipped.is_ascii_whitespace() {
                        if character.is_whitespace() && (!break_kept || character == '\n') {
                            break;
                        }
                        if break_kept {
                            self.source_item(ItemKind::Newline, node, (at, 1), "\n", selectable);
                        } else {
                            dropped.get_or_insert(at);
                        }
                    } else if skipped == character
                        || !matches!(skipped, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{feff}')
                    {
                        break;
                    }
                    at += skipped.len_utf8();
                }
                if let Some(space) = dropped {
                    self.dropped_space(node, space, line, selectable);
                }
                let start = at;
                let mut tab = false;
                if let Some(written) = next(at) {
                    at += written.len_utf8();
                    tab = keeps_spaces && written == '\t' && character == ' ';
                    if tab {
                        // Layout shapes spaces up to the next tab stop.
                        for _ in 1..piece.tab_length(&data.style, glyph) {
                            if shown.next_if(|(_, (_, next))| *next == ' ').is_none() {
                                break;
                            }
                        }
                    }
                    if is_uppercase_of(character, written) {
                        // One letter can become several: "\u{df}" is "SS".
                        for more in written.to_uppercase().skip(1) {
                            if shown.next_if(|(_, (_, next))| *next == more).is_none() {
                                break;
                            }
                        }
                    }
                }
                let end = shown.peek().map_or(text.len(), |(_, (byte, _))| *byte);
                let kind = if character == '\n' {
                    ItemKind::Newline
                } else {
                    ItemKind::Char
                };
                first.get_or_insert(self.page.items.len());
                let source = (start, at - start);
                let text = if tab { "\t" } else { &text[byte..end] };
                self.source_item(kind, node, source, text, selectable);
                if let Some(item) = self.page.items.last_mut() {
                    item.run = run;
                    item.glyph = glyph;
                    item.joined = !graphemes.contains(&byte);
                }
            }
            let last = self.page.items.len();
            self.page.runs.push(Run {
                node,
                text_start,
                first: first.unwrap_or(last),
                last,
                line,
                bounds: piece.line_bounds(),
                visible,
                piece: Some(piece),
            });
        }
        // White space at the end can stand between this text and the next.
        let mut space = None;
        for (index, character) in source[at..].char_indices() {
            let own_text = self.page.items.last().is_some_and(|item| item.node == node);
            if character == '\n' && keeps_breaks && own_text {
                let source = (at + index, 1);
                self.source_item(ItemKind::Newline, node, source, "\n", selectable);
            } else if character.is_ascii_whitespace() {
                space.get_or_insert(at + index);
            } else {
                return;
            }
        }
        if let Some(space) = space {
            self.dropped_space(node, space, usize::MAX, selectable);
        }
    }

    /// Note a space that layout dropped after text. [`Self::finish`] takes it
    /// out again unless another line of the same block follows.
    fn dropped_space(&mut self, node: NodeId, at: usize, line: usize, selectable: bool) {
        let Some(last) = self.page.items.last() else {
            return;
        };
        let same_line = self.page.runs.get(last.run).map(|run| run.line) == Some(line);
        let after_space = self.page.rendered[last.shown.0..last.shown.1].ends_with(' ');
        if last.kind == ItemKind::Char && !same_line && !after_space {
            self.source_item(ItemKind::Space, node, (at, 1), " ", selectable);
        }
    }

    fn source_item(
        &mut self,
        kind: ItemKind,
        node: NodeId,
        (start, length): (usize, usize),
        shown: &str,
        selectable: bool,
    ) {
        let from = self.page.rendered.len();
        self.page.rendered.push_str(shown);
        self.push(kind, (node, start), selectable);
        if let Some(item) = self.page.items.last_mut() {
            item.end = start + length;
            item.shown = (from, self.page.rendered.len());
        }
    }

    /// Keep only the spaces between two lines, and drop a block boundary at
    /// the end.
    fn finish(mut self) -> PageText {
        while self.page.items.last().is_some_and(|item| {
            matches!(
                item.kind,
                ItemKind::Break(_) | ItemKind::Space | ItemKind::Tab
            )
        }) {
            self.page.items.pop();
        }
        let items = &self.page.items;
        let line_of = |item: &Item| self.page.runs.get(item.run).map(|run| run.line);
        let keep: Vec<bool> = items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                item.kind != ItemKind::Space
                    || items.get(index + 1).is_some_and(|next| {
                        next.kind == ItemKind::Char && line_of(next) != line_of(&items[index - 1])
                    })
            })
            .collect();
        let mut kept = 0;
        let mut moved = Vec::with_capacity(items.len() + 1);
        for keep in &keep {
            moved.push(kept);
            kept += usize::from(*keep);
        }
        moved.push(kept);
        let mut index = 0;
        self.page.items.retain(|_| {
            index += 1;
            keep[index - 1]
        });
        for run in &mut self.page.runs {
            run.first = moved[run.first.min(keep.len())];
            run.last = moved[run.last.min(keep.len())];
        }
        self.page
    }
}

/// How far a run is from `x`, to the left or to the right.
fn distance(run: &Run, x: f32) -> f32 {
    let right = run.bounds.x + run.bounds.width;
    (run.bounds.x - x).max(x - right).max(0.0)
}

impl PageText {
    pub fn build(engine: &Engine) -> Option<Self> {
        engine.latest_fragment.as_ref()?;
        let mut collector = Collector::new(&engine.document);
        for (layout, world) in engine.layouts() {
            collector.walk(layout, world, None, None);
        }
        let mut builder = Builder {
            engine,
            lines: collector.lines,
            found: collector.found,
            page: PageText {
                items: Vec::new(),
                runs: Vec::new(),
                rendered: String::new(),
                order: HashMap::new(),
            },
            next_order: 0,
        };
        builder.walk(engine.document.root(), UserSelect::Text);
        Some(builder.finish())
    }

    /// Whether an end of a selection can be at the item.
    fn holds(&self, index: usize) -> bool {
        self.items.get(index).is_some_and(|item| {
            item.selectable
                && matches!(
                    item.kind,
                    ItemKind::Char | ItemKind::Empty | ItemKind::Newline
                )
        })
    }

    pub fn first_gap(&self) -> Option<usize> {
        (0..self.items.len()).find(|index| self.holds(*index))
    }

    pub fn last_gap(&self) -> Option<usize> {
        let last = (0..self.items.len())
            .rev()
            .find(|index| self.holds(*index))?;
        Some(if self.items[last].kind == ItemKind::Empty {
            last
        } else {
            last + 1
        })
    }

    /// The place of `gap` in the item after it.
    pub fn start_place(&self, gap: usize) -> Option<Place> {
        match self.items.get(gap) {
            Some(item) if !matches!(item.kind, ItemKind::Break(_) | ItemKind::Tab) => {
                Some((item.node, item.start))
            }
            _ => self.items.get(gap.checked_sub(1)?)?.end_place(),
        }
    }

    /// The place of `gap` in the item before it.
    pub fn end_place(&self, gap: usize) -> Option<Place> {
        gap.checked_sub(1)
            .and_then(|before| self.items.get(before)?.end_place())
            .or_else(|| self.start_place(gap))
    }

    /// The place of a gap the pointer is at: beside white space that layout
    /// dropped, it is after the character before it.
    pub fn pointed_place(&self, gap: usize) -> Option<Place> {
        let run = |index: usize| {
            let run = self.items.get(index)?.run;
            (run != usize::MAX).then_some(run)
        };
        let before = gap.checked_sub(1).and_then(run);
        if before.is_some() && before == run(gap) {
            self.end_place(gap)
        } else {
            self.start_place(gap)
        }
    }

    /// At the start of a block, the end of a selection is in the block and
    /// not in its text.
    pub fn block_place(&self, document: &Document, gap: usize) -> Option<Place> {
        if !self.items.get(gap.checked_sub(1)?)?.is_block_boundary() {
            return None;
        }
        let item = self.items.get(gap)?;
        if item.kind == ItemKind::Empty {
            return Some((item.node, 0));
        }
        let mut child = item.node;
        loop {
            let parent = document.node(child).parent;
            if parent.is_none() {
                return None;
            }
            if !matches!(
                document.node(parent).style.display,
                Display::Inline | Display::Contents
            ) {
                let index = authored_children(document, parent).position(|node| node == child)?;
                return Some((parent, index));
            }
            child = parent;
        }
    }

    /// The gap of a place, if the node is in the page.
    pub fn gap_of(&self, document: &Document, (node, offset): Place) -> Option<usize> {
        let &(first, after) = self.order.get(&node)?;
        let before = |order: u32| self.items.partition_point(|item| item.order < order);
        if document.node(node).tag == ElementTag::Text {
            let from = before(first);
            // The boundary of a block just before the text has its order too.
            let own = (from..before(after)).find(|index| self.items[*index].node == node);
            let mut gap = own.unwrap_or(from);
            while let Some(item) = self.items.get(gap).filter(|item| item.node == node) {
                if offset < item.end {
                    break;
                }
                gap += 1;
            }
            return Some(gap);
        }
        let child = authored_children(document, node).nth(offset);
        let child = child.and_then(|child| self.order.get(&child));
        let Some(&(order, _)) = child else {
            return Some(before(after));
        };
        let mut gap = before(order);
        // The start of a node is after the boundary that comes before it.
        while self
            .items
            .get(gap)
            .is_some_and(|item| item.is_block_boundary() && item.order <= order)
        {
            gap += 1;
        }
        Some(gap)
    }

    /// What an editing host shows, in order. `atoms` are its elements that the
    /// caret passes in one step, and whether each is a block.
    pub fn host_cells(&self, root: NodeId, atoms: &[(NodeId, bool)]) -> Vec<HostCell> {
        let Some(&(first, after)) = self.order.get(&root) else {
            return Vec::new();
        };
        let mut atoms = atoms
            .iter()
            .filter_map(|&(node, block)| Some((node, block, *self.order.get(&node)?)))
            .peekable();
        let mut cells = Vec::new();
        let mut inside = 0;
        let from = self.items.partition_point(|item| item.order < first);
        for index in from..=self.items.len() {
            let item = self.items.get(index).filter(|item| item.order < after);
            let order = item.map_or(after, |item| item.order);
            while let Some((node, block, (_, end))) =
                atoms.next_if(|(_, _, (start, _))| *start <= order)
            {
                cells.push(if block {
                    HostCell::Edge
                } else {
                    HostCell::Atom(node)
                });
                inside = end;
            }
            let Some(item) = item else {
                break;
            };
            if item.order < inside {
                continue;
            }
            let cell = match item.kind {
                ItemKind::Char => {
                    if let Some(HostCell::Text(_, last)) = cells.last_mut().filter(|_| item.joined)
                    {
                        *last = index + 1;
                        continue;
                    }
                    HostCell::Text(index, index + 1)
                }
                ItemKind::Space => HostCell::Space(index),
                ItemKind::Newline | ItemKind::LineBreak => HostCell::Hard(index),
                ItemKind::Empty => HostCell::Empty(index),
                ItemKind::Break(_) | ItemKind::Tab => HostCell::Edge,
            };
            cells.push(cell);
        }
        cells
    }

    /// The gaps around all the text of an element.
    pub fn range_of(&self, element: NodeId) -> Option<(usize, usize)> {
        let &(first, after) = self.order.get(&element)?;
        let own = |index: &usize| {
            let item = &self.items[*index];
            (first..after).contains(&item.order) && item.kind == ItemKind::Char
        };
        let from = (0..self.items.len()).find(own)?;
        let last = (from..self.items.len()).rev().find(own)?;
        Some((from, last + 1))
    }

    /// Whether a point is on an item's line, between the ends of its run.
    pub fn is_on_line(&self, item: usize, x: f32, y: f32) -> bool {
        let run = self
            .items
            .get(item)
            .and_then(|item| self.runs.get(item.run));
        run.is_some_and(|run| {
            distance(run, x) == 0.0 && (run.bounds.y..run.bounds.y + run.bounds.height).contains(&y)
        })
    }

    /// The nearest gap to a point of the viewport in device pixels, looking
    /// first inside `target`, and the item the point is on.
    pub fn gap_at(&self, target: Option<NodeId>, x: f32, y: f32) -> Option<(usize, usize)> {
        let scope = target.and_then(|target| self.order.get(&target).copied());
        let shown = || {
            self.runs
                .iter()
                .filter(|run| run.visible && run.first < run.last)
        };
        let mut runs: Vec<&Run> = shown()
            .filter(|run| {
                scope.is_none_or(|(first, after)| {
                    (first..after).contains(&self.items[run.first].order)
                })
            })
            .collect();
        if runs.is_empty() {
            runs = shown().collect();
        }
        let on_line = runs
            .iter()
            .filter(|run| (run.bounds.y..run.bounds.y + run.bounds.height).contains(&y))
            .min_by(|a, b| distance(a, x).total_cmp(&distance(b, x)));
        if let Some(run) = on_line {
            return Some(self.gap_in(run, x, y));
        }
        // Between two lines is the start of the next one, and below them all
        // is the end of the last one.
        let below = |run: &&&Run| run.bounds.y + run.bounds.height > y;
        if let Some(run) = runs.iter().find(below) {
            let first = self.line_edges(run.line)?.0;
            return Some((first, first));
        }
        let end = self.line_edges(runs.last()?.line)?.1;
        Some((end, end.saturating_sub(1)))
    }

    fn gap_in(&self, run: &Run, x: f32, y: f32) -> (usize, usize) {
        let Some(piece) = &run.piece else {
            return (run.first, run.first);
        };
        let mut glyph = piece.glyph_at(x, y);
        // A tab is shaped as several spaces, and only its two edges count.
        let items = &self.items[run.first..run.last];
        let after = items.partition_point(|item| item.glyph <= glyph);
        if let Some(item) = after.checked_sub(1).and_then(|at| items.get(at)) {
            let end = items.get(after).map_or(piece.characters, |next| next.glyph);
            if &self.rendered[item.shown.0..item.shown.1] == "\t"
                && item.glyph < glyph
                && glyph < end
            {
                glyph = piece.nearer_edge(x, y, (item.glyph, end));
            }
        }
        // The last item that starts at or before the edge, or the end.
        let mut gap = run.last;
        if glyph < piece.characters {
            gap = run.first
                + self.items[run.first..run.last]
                    .partition_point(|item| item.glyph <= glyph)
                    .saturating_sub(1);
            while gap > run.first && self.items[gap].joined {
                gap -= 1;
            }
        }
        if let Some((_, end)) = self
            .line_edges(run.line)
            .filter(|edges| edges.1 >= run.first)
        {
            gap = gap.min(end);
        }
        (gap, gap.min(run.last - 1))
    }

    /// The first and the last gap of a line. The space a soft break took is
    /// after the last one.
    pub fn line_edges(&self, line: usize) -> Option<(usize, usize)> {
        let runs = || {
            self.runs
                .iter()
                .filter(|run| run.line == line && run.first < run.last)
        };
        let first = runs().map(|run| run.first).min()?;
        let mut end = runs().map(|run| run.last).max()?;
        if self.items[end - 1].kind == ItemKind::Empty {
            return Some((first, end - 1));
        }
        let wraps = self.items.get(end).is_some_and(|item| {
            item.kind == ItemKind::Char && self.runs.get(item.run).map(|run| run.line) != Some(line)
        });
        let is_space = |item: &Item| self.rendered[item.shown.0..item.shown.1] == *" ";
        while wraps && end > first && is_space(&self.items[end - 1]) {
            end -= 1;
        }
        if end > first && self.items[end - 1].kind == ItemKind::Newline {
            end -= 1;
        }
        Some((first, end))
    }

    /// The line a gap is on.
    pub fn line_of(&self, gap: usize) -> Option<usize> {
        let run = |index: usize| Some(self.runs.get(self.items.get(index)?.run)?.line);
        run(gap).or_else(|| run(gap.checked_sub(1)?))
    }

    /// Move a gap out of text that can't be selected: within its block, to
    /// what follows and else to what precedes; without either, on to the next
    /// block. The place is the one Chromium reports.
    pub fn selectable_gap(&self, gap: usize, item: usize) -> Option<(usize, Place)> {
        if self.items.get(item).is_none_or(|item| item.selectable) {
            return Some((gap, self.pointed_place(gap)?));
        }
        let count = self.items.len();
        let in_block = |index: &usize| !self.items[*index].is_block_boundary();
        let mut following = (item..count).take_while(in_block);
        if let Some(next) = following.find(|index| self.holds(*index)) {
            return Some((next, self.end_place(next)?));
        }
        let mut preceding = (0..item).rev().take_while(in_block);
        if let Some(before) = preceding.find(|index| self.holds(*index)) {
            return Some((before + 1, self.end_place(before + 1)?));
        }
        if let Some(next) = (item..count).find(|index| self.holds(*index)) {
            return Some((next, self.start_place(next)?));
        }
        let last = self.last_gap()?;
        Some((last, self.end_place(last)?))
    }

    /// The text around a gap up to the next boundary, as items `first..last`.
    fn segment(&self, gap: usize) -> (usize, usize) {
        let ends = |index: &usize| self.items[*index].ends_words();
        let first = (0..gap).rev().find(ends).map_or(0, |index| index + 1);
        let last = (gap..self.items.len()).find(ends);
        (first, last.unwrap_or(self.items.len()))
    }

    /// The text of items `first..last` and where each starts in it.
    fn segment_text(&self, first: usize, last: usize) -> (String, Vec<usize>) {
        let mut text = String::new();
        let mut starts = Vec::with_capacity(last - first + 1);
        for item in &self.items[first..last] {
            starts.push(text.len());
            text.push_str(&self.rendered[item.shown.0..item.shown.1]);
        }
        starts.push(text.len());
        (text, starts)
    }

    /// The word, the spaces or the punctuation at a gap; at the end of a
    /// block, the way to the next one.
    pub fn word_at(&self, gap: usize) -> (usize, usize) {
        let (first, last) = self.segment(gap);
        if let Some(end) = self.items.get(last).filter(|_| gap == last) {
            return match end.kind {
                ItemKind::Char | ItemKind::Space => (gap, gap),
                // An empty block has one place, before it.
                ItemKind::Empty => (gap, (gap + 2).min(self.items.len())),
                _ => (gap, gap + 1),
            };
        }
        let (text, starts) = self.segment_text(first, last);
        let (from, to) = crate::text_entry::word_at(&text, starts[gap - first], false);
        let index = |at: usize| first + starts.partition_point(|start| *start < at);
        (index(from), index(to))
    }

    /// The text of the block at a gap, with the way to the next one.
    pub fn paragraph_at(&self, gap: usize) -> (usize, usize) {
        let ends = |index: &usize| self.items[*index].ends_paragraph();
        let mut first = (0..gap).rev().find(ends).map_or(0, |index| index + 1);
        let last = (gap..self.items.len()).find(ends);
        while first < gap && !self.items[first].selectable {
            first += 1;
        }
        (first, last.map_or(self.items.len(), |index| index + 1))
    }

    /// The gap a character or a word from `gap`.
    pub fn step(&self, gap: usize, forward: bool, word: bool) -> usize {
        if !word {
            return self.step_character(gap, forward);
        }
        let (first, last) = self.segment(gap);
        if gap != if forward { last } else { first } {
            let (text, starts) = self.segment_text(first, last);
            let to = crate::text_entry::word_move(&text, starts[gap - first], forward, false);
            return first + starts.partition_point(|start| *start < to);
        }
        let text = |index: &usize| self.items[*index].kind == ItemKind::Char && self.holds(*index);
        if forward {
            (gap..self.items.len()).find(text).unwrap_or(gap)
        } else {
            (0..gap).rev().find(text).map_or(gap, |index| index + 1)
        }
    }

    fn step_character(&self, gap: usize, forward: bool) -> usize {
        let count = self.items.len();
        // Not inside a grapheme, nor in text that can't be selected.
        let passes = |index: usize| {
            let item = &self.items[index];
            item.joined || !(item.selectable || item.is_block_boundary())
        };
        if forward {
            let empty = self.items.get(gap).map(|item| item.kind) == Some(ItemKind::Empty);
            let mut next = gap + if empty { 2 } else { 1 };
            while next < count && passes(next) {
                next += 1;
            }
            return if next > count { gap } else { next };
        }
        let mut before = gap.saturating_sub(1);
        while before > 0 && passes(before) {
            before -= 1;
        }
        let after_empty = before > 0 && self.items[before - 1].kind == ItemKind::Empty;
        if after_empty && self.items[before].is_block_boundary() {
            before -= 1;
        }
        before
    }

    /// The gap a line up or down, at `x` in device pixels.
    pub fn line_step(&self, gap: usize, forward: bool, x: f32) -> usize {
        let Some(line) = self.line_of(gap) else {
            return gap;
        };
        let mut lines: Vec<usize> = Vec::new();
        for run in self.runs.iter().filter(|run| run.first < run.last) {
            let selectable = self.items[run.first].selectable;
            if (selectable || run.line == line) && lines.last() != Some(&run.line) {
                lines.push(run.line);
            }
        }
        let at = lines.iter().position(|other| *other == line);
        let next = at.and_then(|at| at.checked_add_signed(if forward { 1 } else { -1 }));
        let Some(next) = next.and_then(|next| lines.get(next)) else {
            // There is no other line: go to the end or the start of this one.
            let edges = self.line_edges(line);
            return edges.map_or(gap, |(start, end)| if forward { end } else { start });
        };
        self.runs
            .iter()
            .filter(|run| run.line == *next && run.first < run.last)
            .min_by(|a, b| distance(a, x).total_cmp(&distance(b, x)))
            .map_or(gap, |run| {
                let middle = run.bounds.y + run.bounds.height / 2.0;
                self.gap_in(run, x, middle).0
            })
    }

    /// Where a gap is across the page, in device pixels.
    pub fn x_of(&self, gap: usize) -> f32 {
        let at = |index: usize| {
            let item = self.items.get(index)?;
            Some((self.runs.get(item.run)?, item.glyph))
        };
        if let Some((run, glyph)) = at(gap) {
            return run.glyph_x(glyph);
        }
        gap.checked_sub(1)
            .and_then(at)
            .map_or(0.0, |(run, _)| run.glyph_x(usize::MAX))
    }

    /// What item `index` shows.
    pub fn shown(&self, index: usize) -> &str {
        let item = &self.items[index];
        &self.rendered[item.shown.0..item.shown.1]
    }

    /// The text between two gaps: as shown, or with `source` as a copy takes
    /// it, without `text-transform` and with plain spaces.
    pub fn text(&self, document: &Document, from: usize, to: usize, source: bool) -> String {
        let mut text = String::new();
        let mut breaks = 0;
        for item in &self.items[from..to.min(self.items.len())] {
            let shown = &self.rendered[item.shown.0..item.shown.1];
            match item.kind {
                ItemKind::Break(lines) => breaks = lines.max(breaks),
                ItemKind::Tab => text.push('\t'),
                ItemKind::Empty => {}
                _ if !item.selectable => {}
                ItemKind::LineBreak => text.push('\n'),
                ItemKind::Char | ItemKind::Space | ItemKind::Newline => {
                    for _ in 0..std::mem::take(&mut breaks) {
                        text.push('\n');
                    }
                    let data = document.node(item.node).text.as_deref();
                    let written = data
                        .and_then(|data| data.get(item.start..item.end))
                        .filter(|written| source && !written.trim().is_empty());
                    match written {
                        Some(written) => text.push_str(written),
                        None if source && shown == "\u{a0}" => text.push(' '),
                        None => text.push_str(shown),
                    }
                }
            }
        }
        for _ in 0..breaks {
            text.push('\n');
        }
        text
    }
}
