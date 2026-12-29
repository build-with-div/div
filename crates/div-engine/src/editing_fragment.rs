//! Putting pasted or dropped elements in an editing host.
//!
//! The nodes come from outside the document and are in no tree yet. Inline
//! content goes in at the caret, beside the formatting the caret is in. Blocks
//! split the paragraph: their first line joins the text before the caret, the
//! last one the text after it, and the others stand between them. Inline
//! styles that say what the place already gives go, so that a copy of text in the
//! document comes back as plain text.

use super::*;
use crate::html_clean::split_declarations;
use crate::html_paste::is_block_name;
use div_style::ComputedStyle;

/// Where inserted nodes go.
struct Place {
    point: PagePoint,
    block: NodeHandle,
    /// There is content before or after the caret in its paragraph.
    before: bool,
    after: bool,
}

impl Place {
    fn is_empty(&self) -> bool {
        !self.before && !self.after
    }
}

/// A top-level part of what is inserted.
enum Piece {
    /// Inline nodes that stand on one line, and the `br` that ends it.
    Line(Vec<NodeHandle>, Option<NodeHandle>),
    Block(NodeHandle),
}

impl Piece {
    fn nodes(&self) -> Vec<NodeHandle> {
        match self {
            Self::Line(nodes, end) => nodes.iter().chain(end).copied().collect(),
            Self::Block(node) => vec![*node],
        }
    }
}

impl Engine {
    /// Insert detached nodes at the host's caret, replacing its selection.
    /// The caret goes after them, or with `select` they are selected. With
    /// `ends_line` they include the end of their last line, and the caret goes
    /// to the start of the next one. Returns whether they went in; if not,
    /// they are still detached.
    ///
    /// Where the nodes go is recorded from Chromium 147 in
    /// `tests/fidelity/fixtures/rich-clipboard-v1`.
    pub fn insert_in_editing_host(
        &mut self,
        host: NodeHandle,
        nodes: &[NodeHandle],
        ends_line: bool,
        select: bool,
    ) -> Result<bool, EngineError> {
        if nodes.is_empty() {
            return Ok(false);
        }
        self.update()?;
        let root = self.resolve(host)?;
        if self.editing_host_selection_text(host, false)?.is_some()
            && !self.change_editing_host(host, "", None)?
        {
            return Ok(false);
        }
        self.update()?;
        let Some(place) = self.editing_place(host, root)? else {
            return Ok(false);
        };
        let mut pieces = self.pieces(nodes)?;
        let (inserted, next_line) = if let Some(items) = self.items_for(&place, &pieces)? {
            self.insert_items(&place, items, ends_line)?
        } else {
            // A paragraph next to the caret takes the first or last line.
            let whole_lines = pieces.iter().all(|piece| matches!(piece, Piece::Line(..)));
            let inline = !ends_line
                && whole_lines
                && (pieces.len() == 1 && matches!(pieces[0], Piece::Line(_, None))
                    || place.is_empty()
                    || self.holds_lines(host, place.block)?);
            if inline {
                let nodes = pieces.iter().flat_map(Piece::nodes).collect();
                (self.insert_inline(&place, nodes)?, None)
            } else {
                self.insert_lines(host, &place, &mut pieces, ends_line)?
            }
        };
        let inserted = self.drop_redundant_styles(inserted)?;
        let (Some(&first), Some(&last)) = (inserted.first(), inserted.last()) else {
            return Ok(true);
        };
        let start = self.editing_leading_point(first)?;
        let end = match next_line {
            Some(node) => self.editing_leading_point(node)?,
            None => self.trailing_point(last)?,
        };
        let mut ends = [if select { start } else { end }, end];
        for node in [first, last] {
            if let Some(parent) = self.parent(node)? {
                self.join_texts(parent, &mut ends)?;
            }
        }
        self.set_page_selection(ends[0], ends[1])?;
        self.reveal_editing_caret()?;
        Ok(true)
    }

    /// The editing host that a node is in, or is.
    pub fn editing_host_of(&self, node: NodeHandle) -> Result<Option<NodeHandle>, EngineError> {
        let root = self.editing_root(self.resolve(node)?);
        Ok(root
            .and_then(|root| self.page_point((root, 0)))
            .map(|point| point.node))
    }

    /// Whether lines in the block are apart by `br` and not by a block each.
    fn holds_lines(&self, host: NodeHandle, block: NodeHandle) -> Result<bool, EngineError> {
        if block == host
            || matches!(
                self.local_name(block)?,
                Some("li" | "td" | "th" | "caption" | "dt" | "dd" | "pre" | "body")
            )
        {
            return Ok(true);
        }
        for child in self.child_nodes(block)? {
            if self.is_block(child)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn editing_place(&self, host: NodeHandle, root: NodeId) -> Result<Option<Place>, EngineError> {
        let mut point = self.editing_host_caret(host, root);
        let flow = self.host_flow(root, host);
        if flow.index(point).is_none() {
            return Ok(None);
        }
        // A caret between two blocks is at the start of the second one.
        if !self.is_editing_text(point.node) {
            let next = self.child_nodes(point.node)?.get(point.offset).copied();
            if let Some(next) = next {
                if self.is_block(next)? {
                    let start = self.editing_leading_point(next)?;
                    if flow.index(start).is_some() {
                        point = start;
                    }
                }
            }
        }
        let mut block = flow.places[&point.node].block;
        // A table cell holds paragraphs of its own.
        let mut node = Some(point.node);
        while let Some(current) = node.filter(|node| *node != block) {
            if matches!(self.local_name(current)?, Some("td" | "th" | "caption")) {
                block = current;
                break;
            }
            node = self.parent(current)?;
        }
        Ok(Some(Place {
            point,
            block,
            before: self.has_content_beside(point, block, false)?,
            after: self.has_content_beside(point, block, true)?,
        }))
    }

    /// Whether the line at `point` goes on in `block` on one side. The break
    /// that only keeps an empty line open is no content.
    fn has_content_beside(
        &self,
        point: PagePoint,
        block: NodeHandle,
        forward: bool,
    ) -> Result<bool, EngineError> {
        let mut at = point;
        if self.is_editing_text(at.node) {
            let (left, right) = self.text_data(at.node)?.split_at(at.offset);
            if is_shown(if forward { right } else { left }) {
                return Ok(true);
            }
            at = self.editing_gap_before(at.node)?;
            at.offset += usize::from(forward);
        }
        let mut last_break = false;
        loop {
            let children = self.child_nodes(at.node)?;
            let (left, right) = children.split_at(at.offset.min(children.len()));
            let mut side: Vec<NodeHandle> = if forward { right } else { left }.to_vec();
            if !forward {
                side.reverse();
            }
            for child in side {
                if self.is_block(child)? {
                    return Ok(false);
                }
                if forward && !last_break && self.is_only_break(child)? {
                    last_break = true;
                } else if self.shows_something(child)? {
                    return Ok(true);
                }
            }
            if at.node == block {
                return Ok(false);
            }
            at = self.editing_gap_before(at.node)?;
            at.offset += usize::from(forward);
        }
    }

    fn is_break(&self, node: NodeHandle) -> bool {
        self.resolve(node)
            .is_ok_and(|id| self.document.node(id).tag == ElementTag::Break)
    }

    /// Whether a node is a `br`, or inline elements around one.
    fn is_only_break(&self, mut node: NodeHandle) -> Result<bool, EngineError> {
        loop {
            if self.is_editing_text(node) {
                return Ok(false);
            }
            if self.is_break(node) {
                return Ok(true);
            }
            match self.child_nodes(node)?.as_slice() {
                [only] => node = *only,
                _ => return Ok(false),
            }
        }
    }

    fn shows_something(&self, node: NodeHandle) -> Result<bool, EngineError> {
        if self.is_editing_text(node) {
            return Ok(is_shown(self.text_data(node)?));
        }
        let data = self.document.node(self.resolve(node)?);
        if data.tag == ElementTag::Break || data.replaced.is_some() || data.form_control.is_some() {
            return Ok(true);
        }
        for child in self.child_nodes(node)? {
            if self.shows_something(child)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn is_block(&self, node: NodeHandle) -> Result<bool, EngineError> {
        if self.is_editing_text(node) {
            return Ok(false);
        }
        if !self.is_connected(node)? {
            // It has no style yet.
            return Ok(self.local_name(node)?.is_some_and(is_block_name));
        }
        let data = self.document.node(self.resolve(node)?);
        Ok(data.style.display.is_block_level())
    }

    /// Whether a block's own content can join the text of the block `target`.
    fn can_join(&self, node: NodeHandle, target: NodeHandle) -> Result<bool, EngineError> {
        let name = self.local_name(node)?;
        let plain = matches!(
            name,
            Some(
                "address"
                    | "article"
                    | "aside"
                    | "center"
                    | "div"
                    | "figcaption"
                    | "footer"
                    | "header"
                    | "main"
                    | "nav"
                    | "p"
                    | "pre"
                    | "section"
            )
        );
        let heading = matches!(name, Some("h1" | "h2" | "h3" | "h4" | "h5" | "h6"));
        let same_heading = heading && name == self.local_name(target)?;
        let locked = self
            .attribute(node, "contenteditable")?
            .is_some_and(|value| value.eq_ignore_ascii_case("false"));
        Ok((plain || same_heading) && !locked)
    }

    /// Split what is inserted into lines and blocks.
    fn pieces(&self, nodes: &[NodeHandle]) -> Result<Vec<Piece>, EngineError> {
        let mut pieces = Vec::new();
        let mut line = Vec::new();
        for &node in nodes {
            if self.is_block(node)? {
                if !line.is_empty() {
                    pieces.push(Piece::Line(std::mem::take(&mut line), None));
                }
                pieces.push(Piece::Block(node));
            } else if self.is_break(node) {
                pieces.push(Piece::Line(std::mem::take(&mut line), Some(node)));
            } else {
                line.push(node);
            }
        }
        if !line.is_empty() {
            pieces.push(Piece::Line(line, None));
        }
        Ok(pieces)
    }

    /// Take the children out of a node that is in no document, and forget it.
    fn unpack(&mut self, shell: NodeHandle) -> Result<Vec<NodeHandle>, EngineError> {
        let children = self.child_nodes(shell)?;
        for child in &children {
            self.detach(*child)?;
        }
        self.remove(shell)?;
        Ok(children)
    }

    /// Inline nodes with the style a block gave them, if it gave any.
    fn with_style_of(
        &mut self,
        block: NodeHandle,
        nodes: Vec<NodeHandle>,
    ) -> Result<Vec<NodeHandle>, EngineError> {
        let style = self.attribute(block, "style")?.unwrap_or_default();
        let passed: Vec<&str> = split_declarations(style)
            .into_iter()
            .map(str::trim)
            .filter(|declaration| {
                let name = declaration.split(':').next().unwrap_or_default();
                is_passed_on(&name.trim().to_ascii_lowercase())
            })
            .collect();
        if passed.is_empty() || nodes.is_empty() {
            return Ok(nodes);
        }
        let style = format!("{};", passed.join("; "));
        let span = self.create_native_element(ElementTag::Span)?;
        self.set_attribute(span, "style", style)?;
        for node in nodes {
            self.append_child(span, node)?;
        }
        Ok(vec![span])
    }

    /// Take the first or the last line out of the pieces, if it can join the
    /// text of `target`. What it leaves empty goes.
    fn take_line(
        &mut self,
        pieces: &mut Vec<Piece>,
        first: bool,
        target: NodeHandle,
    ) -> Result<Option<Vec<NodeHandle>>, EngineError> {
        let at = if first {
            0
        } else {
            match pieces.len().checked_sub(1) {
                Some(last) => last,
                None => return Ok(None),
            }
        };
        match pieces.get_mut(at) {
            None => Ok(None),
            // The break of a last line starts an empty one after it.
            Some(Piece::Line(_, Some(_))) if !first => Ok(None),
            Some(Piece::Line(nodes, end)) => {
                let nodes = std::mem::take(nodes);
                let end = end.take();
                pieces.remove(at);
                if let Some(end) = end {
                    if pieces.is_empty() {
                        pieces.push(Piece::Line(Vec::new(), Some(end)));
                    } else {
                        self.remove(end)?;
                    }
                }
                Ok(Some(nodes))
            }
            Some(&mut Piece::Block(block)) => {
                let Some((nodes, emptied)) = self.take_line_of(block, first, target)? else {
                    return Ok(None);
                };
                if emptied {
                    pieces.remove(at);
                }
                Ok(Some(nodes))
            }
        }
    }

    /// The first or the last line of a block, and whether that was all of it.
    fn take_line_of(
        &mut self,
        block: NodeHandle,
        first: bool,
        target: NodeHandle,
    ) -> Result<Option<(Vec<NodeHandle>, bool)>, EngineError> {
        if !self.can_join(block, target)? {
            return Ok(None);
        }
        let children = self.child_nodes(block)?;
        let mut blocks = Vec::new();
        for child in &children {
            blocks.push(self.is_block(*child)?);
        }
        let edge = if first { 0 } else { children.len().max(1) - 1 };
        let nodes = if blocks.get(edge) == Some(&true) {
            let inner = children[edge];
            let Some((nodes, emptied)) = self.take_line_of(inner, first, target)? else {
                return Ok(None);
            };
            if emptied && children.len() == 1 {
                let nodes = self.with_style_of(block, nodes)?;
                self.remove(block)?;
                return Ok(Some((nodes, true)));
            }
            nodes
        } else {
            if self.local_name(block)? == Some("pre") {
                if let Some(line) = self.take_preformatted_line(&children, first)? {
                    return Ok(Some((vec![line], false)));
                }
            }
            let run: Vec<NodeHandle> = if first {
                let end = blocks.iter().position(|block| *block);
                children[..end.unwrap_or(children.len())].to_vec()
            } else {
                let start = blocks.iter().rposition(|block| *block);
                children[start.map_or(0, |at| at + 1)..].to_vec()
            };
            let all = run.len() == children.len();
            for node in &run {
                self.detach(*node)?;
            }
            let mut run = run;
            if let Some(end) = run.last().copied().filter(|last| self.is_break(*last)) {
                // It only ended the line in its block.
                run.pop();
                self.remove(end)?;
            }
            let nodes = self.with_style_of(block, run)?;
            if all {
                self.remove(block)?;
            }
            return Ok(Some((nodes, all)));
        };
        Ok(Some((self.with_style_of(block, nodes)?, false)))
    }

    /// The first or last line of preformatted text, when the text at that end
    /// holds a line end.
    fn take_preformatted_line(
        &mut self,
        children: &[NodeHandle],
        first: bool,
    ) -> Result<Option<NodeHandle>, EngineError> {
        let edge = if first {
            children.first()
        } else {
            children.last()
        };
        let Some(&edge) = edge.filter(|node| self.is_editing_text(**node)) else {
            return Ok(None);
        };
        let text = self.text_data(edge)?.to_owned();
        let split = if first {
            text.split_once('\n')
        } else {
            text.rsplit_once('\n').map(|(rest, line)| (line, rest))
        };
        let Some((line, rest)) = split else {
            return Ok(None);
        };
        self.set_text(edge, rest)?;
        self.create_text(line).map(Some)
    }

    /// The items to put in the list at the caret, when only lists or items
    /// are pasted into an item.
    fn items_for(
        &mut self,
        place: &Place,
        pieces: &[Piece],
    ) -> Result<Option<Vec<NodeHandle>>, EngineError> {
        if self.local_name(place.block)? != Some("li") {
            return Ok(None);
        }
        for piece in pieces {
            let Piece::Block(node) = piece else {
                return Ok(None);
            };
            let whole = match self.local_name(*node)? {
                Some("li") => true,
                Some("ul" | "ol" | "menu") => {
                    let mut whole = true;
                    for item in self.child_nodes(*node)? {
                        whole &= self.local_name(item)? == Some("li");
                    }
                    whole
                }
                _ => false,
            };
            if !whole {
                return Ok(None);
            }
        }
        let mut items = Vec::new();
        for piece in pieces {
            let Piece::Block(node) = piece else {
                continue;
            };
            if self.local_name(*node)? == Some("li") {
                items.push(*node);
            } else {
                items.extend(self.unpack(*node)?);
            }
        }
        Ok((!items.is_empty()).then_some(items))
    }

    /// Put items beside the item at the caret, or in its place if it is empty.
    /// The second result is the item with the line after them.
    fn insert_items(
        &mut self,
        place: &Place,
        items: Vec<NodeHandle>,
        ends_line: bool,
    ) -> Result<(Vec<NodeHandle>, Option<NodeHandle>), EngineError> {
        let block = place.block;
        let mut at = self.editing_gap_before(block)?;
        let mut next = None;
        if place.before {
            if place.after {
                next = Some(self.split_paragraph(place)?);
            }
            at.offset += 1;
        } else if place.after {
            next = Some(block);
        }
        self.insert_nodes(at, &items)?;
        if place.is_empty() {
            self.host_edit_remove(block)?;
        }
        if ends_line && next.is_none() {
            next = items
                .last()
                .map(|last| self.new_line_after(*last))
                .transpose()?;
        }
        Ok((items, next.filter(|_| ends_line)))
    }

    fn insert_nodes(
        &mut self,
        gap: PagePoint,
        nodes: &[NodeHandle],
    ) -> Result<PagePoint, EngineError> {
        let next = self.child_nodes(gap.node)?.get(gap.offset).copied();
        self.insert_nodes_before(gap, next, nodes)
    }

    /// Insert nodes in front of `next`, the child after the gap. A caller
    /// that puts many parts in one place looks it up once.
    fn insert_nodes_before(
        &mut self,
        gap: PagePoint,
        next: Option<NodeHandle>,
        nodes: &[NodeHandle],
    ) -> Result<PagePoint, EngineError> {
        for &node in nodes {
            match next {
                Some(next) => self.host_edit_insert_before(gap.node, node, next)?,
                None => self.host_edit_append(gap.node, node)?,
            }
        }
        Ok(PagePoint {
            offset: gap.offset + nodes.len(),
            ..gap
        })
    }

    /// The gap in `block` itself at `point`, with the inline elements around
    /// the point split in two.
    fn split_inline(
        &mut self,
        point: PagePoint,
        block: NodeHandle,
    ) -> Result<PagePoint, EngineError> {
        let mut gap = self.split_editing_text(point)?;
        while gap.node != block {
            let around = self.editing_gap_before(gap.node)?;
            let after = PagePoint {
                offset: around.offset + 1,
                ..around
            };
            let children = self.child_nodes(gap.node)?;
            gap = if gap.offset == 0 {
                around
            } else if gap.offset >= children.len() {
                after
            } else {
                let shell = self.clone_authored(gap.node, false)?;
                for &child in &children[gap.offset..] {
                    self.host_edit_append(shell, child)?;
                }
                self.insert_editing_node(after, shell)?;
                after
            };
        }
        Ok(gap)
    }

    /// Split the paragraph at the caret. Returns the part after it.
    fn split_paragraph(&mut self, place: &Place) -> Result<NodeHandle, EngineError> {
        let gap = self.split_inline(place.point, place.block)?;
        let right = self.clone_authored(place.block, false)?;
        for &child in &self.child_nodes(place.block)?[gap.offset..] {
            self.host_edit_append(right, child)?;
        }
        let mut after = self.editing_gap_before(place.block)?;
        after.offset += 1;
        self.insert_editing_node(after, right)?;
        Ok(right)
    }

    /// Put an empty line after a block and return it.
    fn new_line_after(&mut self, node: NodeHandle) -> Result<NodeHandle, EngineError> {
        let line = if self.local_name(node)? == Some("li") {
            self.clone_authored(node, false)?
        } else {
            self.create_native_element(ElementTag::Div)?
        };
        let mut after = self.editing_gap_before(node)?;
        after.offset += 1;
        self.insert_editing_node(after, line)?;
        self.insert_editing_break(
            PagePoint {
                node: line,
                offset: 0,
            },
            false,
        )?;
        Ok(line)
    }

    /// Remove what an empty paragraph holds: a break, or white space.
    fn clear_paragraph(&mut self, block: NodeHandle) -> Result<(), EngineError> {
        for child in self.child_nodes(block)? {
            self.host_edit_remove(child)?;
        }
        Ok(())
    }

    /// Whether an empty paragraph has nothing else in it either.
    fn is_vacant(&self, block: NodeHandle) -> Result<bool, EngineError> {
        for child in self.child_nodes(block)? {
            if self.is_block(child)?
                || self.shows_something(child)? && !self.is_only_break(child)?
            {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn insert_inline(
        &mut self,
        place: &Place,
        nodes: Vec<NodeHandle>,
    ) -> Result<Vec<NodeHandle>, EngineError> {
        let vacant = place.is_empty() && self.is_vacant(place.block)?;
        let gap = if vacant {
            self.clear_paragraph(place.block)?;
            PagePoint {
                node: place.block,
                offset: 0,
            }
        } else {
            self.split_inline(place.point, place.block)?
        };
        self.insert_nodes(gap, &nodes)?;
        if vacant && self.collapses_spaces(place.block)? {
            // A space alone at a paragraph's edge shows only as a no-break
            // space.
            if let (Some(&first), Some(&last)) = (nodes.first(), nodes.last()) {
                let leading = self.editing_leading_point(first)?;
                self.preserve_editing_space(leading.node, true)?;
                let trailing = self.trailing_point(last)?;
                self.preserve_editing_space(trailing.node, false)?;
            }
        } else if let Some(&last) = nodes.last() {
            // The space that now starts a text of its own.
            if self.collapses_spaces(place.block)? {
                if let Some(next) = self.next_sibling(last)? {
                    self.preserve_editing_space(next, true)?;
                }
            }
        }
        Ok(nodes)
    }

    /// Keep the space a pasted line starts with where one would collapse.
    fn keep_leading_space(
        &mut self,
        block: NodeHandle,
        line: &[NodeHandle],
    ) -> Result<(), EngineError> {
        if let Some(&first) = line.first() {
            if self.collapses_spaces(block)? {
                let leading = self.editing_leading_point(first)?;
                self.preserve_editing_space(leading.node, true)?;
            }
        }
        Ok(())
    }

    fn collapses_spaces(&self, block: NodeHandle) -> Result<bool, EngineError> {
        Ok(self
            .document
            .node(self.resolve(block)?)
            .style
            .white_space_collapse
            == WhiteSpaceCollapse::Collapse)
    }

    /// Insert lines and blocks. Returns them, and the node that the caret goes
    /// to the start of when the pasted content ended its last line.
    fn insert_lines(
        &mut self,
        host: NodeHandle,
        place: &Place,
        pieces: &mut Vec<Piece>,
        ends_line: bool,
    ) -> Result<(Vec<NodeHandle>, Option<NodeHandle>), EngineError> {
        let block = place.block;
        // A break at the very end only ends the line.
        let ends_line =
            ends_line || place.after && matches!(pieces.last(), Some(Piece::Line(_, Some(_))));
        let head = if place.before {
            self.take_line(pieces, true, block)?
        } else {
            None
        };
        if place.after && matches!(pieces.as_slice(), [Piece::Line(nodes, _)] if nodes.is_empty()) {
            if let Some(Piece::Line(_, Some(end))) = pieces.pop() {
                self.remove(end)?;
            }
        }
        let tail = if place.after && !ends_line {
            self.take_line(pieces, false, block)?
        } else {
            None
        };
        if pieces.is_empty() && !ends_line {
            match (head, tail) {
                (Some(line), None) | (None, Some(line)) => {
                    return Ok((self.insert_inline(place, line)?, None));
                }
                (None, None) => return Ok((Vec::new(), None)),
                (head, tail) => return self.insert_between(host, place, head, pieces, tail, false),
            }
        }
        self.insert_between(host, place, head, pieces, tail, ends_line)
    }

    fn insert_between(
        &mut self,
        host: NodeHandle,
        place: &Place,
        head: Option<Vec<NodeHandle>>,
        pieces: &[Piece],
        tail: Option<Vec<NodeHandle>>,
        ends_line: bool,
    ) -> Result<(Vec<NodeHandle>, Option<NodeHandle>), EngineError> {
        let block = place.block;
        let mut inserted = Vec::new();
        let mut next_line = None;
        if self.holds_lines(host, block)? {
            // One after the other in the block, with a break between two
            // lines that no block keeps apart.
            let mut parts: Vec<(Vec<NodeHandle>, bool)> = Vec::new();
            parts.extend(head.map(|line| (line, false)));
            for piece in pieces {
                parts.push(match piece {
                    Piece::Line(nodes, end) => {
                        if let Some(end) = end {
                            self.remove(*end)?;
                        }
                        (nodes.clone(), false)
                    }
                    Piece::Block(node) => (vec![*node], true),
                });
            }
            parts.extend(tail.map(|line| (line, false)));
            let mut gap = if place.is_empty() && self.is_vacant(block)? {
                self.clear_paragraph(block)?;
                PagePoint {
                    node: block,
                    offset: 0,
                }
            } else {
                self.split_inline(place.point, block)?
            };
            let count = parts.len();
            let next = self.child_nodes(gap.node)?.get(gap.offset).copied();
            for (index, (nodes, is_block)) in parts.iter().enumerate() {
                gap = self.insert_nodes_before(gap, next, nodes)?;
                inserted.extend(nodes);
                if index > 0 && !is_block {
                    self.keep_leading_space(block, nodes)?;
                }
                let apart = match parts.get(index + 1) {
                    Some((_, next_is_block)) => !next_is_block,
                    None => ends_line && place.after,
                };
                if !is_block && apart {
                    let line_end = self.create_native_element(ElementTag::Break)?;
                    gap = self.insert_nodes_before(gap, next, &[line_end])?;
                } else if index + 1 == count && !place.after && ends_line {
                    let beside = nodes
                        .last()
                        .copied()
                        .filter(|_| *is_block)
                        .map(|last| self.last_item(last))
                        .transpose()?;
                    let own_item = self.local_name(block)? == Some("li");
                    let after = match beside {
                        _ if own_item => Some(block),
                        Some(node) => Some(node),
                        None => inserted.last().copied(),
                    };
                    next_line = after.map(|node| self.new_line_after(node)).transpose()?;
                }
            }
            if ends_line && place.after {
                next_line = self.child_nodes(block)?.get(gap.offset).copied();
            }
            return Ok((inserted, next_line));
        }

        let outer = self.editing_gap_before(block)?;
        let right = match (place.before, place.after) {
            (true, true) => Some(self.split_paragraph(place)?),
            (false, true) => Some(block),
            _ => None,
        };
        let mut gap = outer;
        if place.before {
            if let Some(line) = head {
                let end = self.child_nodes(block)?.len();
                self.insert_nodes(
                    PagePoint {
                        node: block,
                        offset: end,
                    },
                    &line,
                )?;
                inserted.extend(line);
            }
            gap.offset += 1;
        }
        let mut between = Vec::new();
        for piece in pieces {
            between.extend(match piece {
                Piece::Line(nodes, end) if place.is_empty() => {
                    // Lines in an empty paragraph's place are paragraphs too.
                    if let Some(end) = end {
                        self.remove(*end)?;
                    }
                    let paragraph = self.clone_authored(block, false)?;
                    for node in nodes {
                        self.append_child(paragraph, *node)?;
                    }
                    vec![paragraph]
                }
                piece => piece.nodes(),
            });
        }
        self.insert_nodes(gap, &between)?;
        inserted.extend(between);
        if place.is_empty() {
            self.host_edit_remove(block)?;
        }
        if let (Some(line), Some(right)) = (tail, right) {
            self.insert_nodes(
                PagePoint {
                    node: right,
                    offset: 0,
                },
                &line,
            )?;
            self.keep_leading_space(right, &line)?;
            inserted.extend(line);
        }
        if ends_line {
            next_line = match (right, pieces.last()) {
                (Some(right), _) => Some(right),
                (None, Some(Piece::Block(last))) => {
                    let last = self.last_item(*last)?;
                    Some(self.new_line_after(last)?)
                }
                (None, _) if place.before => Some(self.new_line_after(block)?),
                (None, _) => inserted
                    .last()
                    .map(|last| self.new_line_after(*last))
                    .transpose()?,
            };
        }
        Ok((inserted, next_line))
    }

    /// The last item of a list, or the node itself.
    fn last_item(&self, node: NodeHandle) -> Result<NodeHandle, EngineError> {
        if matches!(self.local_name(node)?, Some("ul" | "ol" | "menu")) {
            if let Some(&item) = self.child_nodes(node)?.last() {
                if self.local_name(item)? == Some("li") {
                    return Ok(item);
                }
            }
        }
        Ok(node)
    }

    /// Make one text of the texts beside each other in an element, and move
    /// the points to where they are then.
    fn join_texts(
        &mut self,
        parent: NodeHandle,
        points: &mut [PagePoint],
    ) -> Result<(), EngineError> {
        let children = self.child_nodes(parent)?;
        let before = points.to_vec();
        let mut end = 0;
        while end < children.len() {
            let start = end;
            end += 1;
            if !self.is_editing_text(children[start]) {
                continue;
            }
            while children
                .get(end)
                .is_some_and(|next| self.is_editing_text(*next))
            {
                end += 1;
            }
            let (first, others) = (children[start], &children[start + 1..end]);
            if others.is_empty() {
                continue;
            }
            let mut text = self.text_data(first)?.to_owned();
            for (index, &other) in others.iter().enumerate() {
                for (point, old) in points.iter_mut().zip(&before) {
                    let within = if old.node == other {
                        old.offset
                    } else if old.node == parent && old.offset == start + 1 + index {
                        0
                    } else {
                        continue;
                    };
                    *point = PagePoint {
                        node: first,
                        offset: text.len() + within,
                    };
                }
                text.push_str(self.text_data(other)?);
            }
            for (point, old) in points.iter_mut().zip(&before) {
                if old.node == parent && old.offset >= end {
                    point.offset -= others.len();
                }
            }
            self.host_edit_set_text(first, text)?;
            for &other in others {
                self.host_edit_remove(other)?;
            }
        }
        Ok(())
    }

    /// The caret's place at the end of an inserted node.
    fn trailing_point(&self, node: NodeHandle) -> Result<PagePoint, EngineError> {
        let mut node = node;
        loop {
            if self.is_editing_text(node) {
                return Ok(PagePoint {
                    node,
                    offset: self.text_data(node)?.len(),
                });
            }
            let data = self.document.node(self.resolve(node)?);
            let whole = data.replaced.is_some() || data.form_control.is_some();
            match self.child_nodes(node)?.last() {
                Some(&child) if !whole => node = child,
                _ => {
                    let gap = self.editing_gap_before(node)?;
                    return Ok(PagePoint {
                        offset: gap.offset + 1,
                        ..gap
                    });
                }
            }
        }
    }

    /// Remove the inline declarations that change nothing where the nodes
    /// are now, and the `span` elements that are left without a purpose.
    /// Returns the nodes that stand in the given ones' place.
    fn drop_redundant_styles(
        &mut self,
        nodes: Vec<NodeHandle>,
    ) -> Result<Vec<NodeHandle>, EngineError> {
        let mut styled = Vec::new();
        for node in &nodes {
            self.find_styled(*node, None, &mut styled)?;
        }
        if styled.is_empty() {
            return Ok(nodes);
        }
        self.update()?;
        let mut with = Vec::new();
        for element in &styled {
            with.push(self.computed_style(element.node)?.clone());
        }
        for element in &styled {
            self.remove_attribute(element.node, "style")?;
        }
        self.update()?;
        let mut without = Vec::new();
        for element in &styled {
            without.push(self.computed_style(element.node)?.clone());
        }
        let unchanged = |property: &str, at: usize| {
            let mut element = Some(at);
            while let Some(index) = element {
                // A pasted ancestor that changes the value makes this one
                // needed even where it says what the host says.
                if same_value(property, &with[index], &without[index]) != Some(true) {
                    return false;
                }
                element = styled[index].outer;
            }
            true
        };
        let mut kept = Vec::new();
        for (index, element) in styled.iter().enumerate() {
            let declarations: Vec<&str> = split_declarations(&element.style)
                .into_iter()
                .map(str::trim)
                .filter(|declaration| {
                    let name = declaration.split(':').next().unwrap_or_default();
                    !declaration.is_empty() && !unchanged(&name.trim().to_ascii_lowercase(), index)
                })
                .collect();
            kept.push(declarations.join("; "));
        }
        for (element, style) in styled.iter().zip(kept) {
            if !style.is_empty() {
                self.set_attribute(element.node, "style", format!("{style};"))?;
            }
        }
        self.unwrap_spans(nodes)
    }

    fn find_styled(
        &self,
        node: NodeHandle,
        outer: Option<usize>,
        styled: &mut Vec<Styled>,
    ) -> Result<(), EngineError> {
        if self.is_editing_text(node) {
            return Ok(());
        }
        let mut outer = outer;
        if let Some(style) = self.attribute(node, "style")? {
            styled.push(Styled {
                node,
                style: style.to_owned(),
                outer,
            });
            outer = Some(styled.len() - 1);
        }
        for child in self.child_nodes(node)? {
            self.find_styled(child, outer, styled)?;
        }
        Ok(())
    }

    fn unwrap_spans(&mut self, nodes: Vec<NodeHandle>) -> Result<Vec<NodeHandle>, EngineError> {
        let mut standing = Vec::new();
        for node in nodes {
            if self.is_editing_text(node) {
                standing.push(node);
                continue;
            }
            let children = self.child_nodes(node)?;
            let children = self.unwrap_spans(children)?;
            let bare = self.local_name(node)? == Some("span") && self.attributes(node)?.is_empty();
            if !bare {
                standing.push(node);
                continue;
            }
            if let Some(parent) = self.parent(node)? {
                for child in &children {
                    self.host_edit_insert_before(parent, *child, node)?;
                }
            }
            self.host_edit_remove(node)?;
            standing.extend(children);
        }
        Ok(standing)
    }
}

/// Whether a declaration of a block goes on to its lines when they leave it:
/// the inherited ones, and the background.
fn is_passed_on(property: &str) -> bool {
    property.starts_with("font")
        || matches!(
            property,
            "background"
                | "background-color"
                | "color"
                | "letter-spacing"
                | "line-height"
                | "text-align"
                | "text-decoration"
                | "text-decoration-color"
                | "text-decoration-line"
                | "text-decoration-style"
                | "text-shadow"
                | "text-transform"
                | "white-space"
                | "white-space-collapse"
                | "word-spacing"
        )
}

/// Whether text is more than white space that collapses.
fn is_shown(text: &str) -> bool {
    !text.chars().all(crate::html_tokens::is_space)
}

/// A pasted element with a `style` attribute, and the index of the nearest
/// pasted one around it.
struct Styled {
    node: NodeHandle,
    style: String,
    outer: Option<usize>,
}

/// Whether a property has one computed value in both styles. `None` for a
/// property that isn't compared, whose declaration always stays.
fn same_value(property: &str, a: &ComputedStyle, b: &ComputedStyle) -> Option<bool> {
    Some(match property {
        "color" => a.color == b.color,
        "background-color" => a.background_color == b.background_color,
        "display" => a.display == b.display,
        "float" => a.float == b.float,
        "font-family" => a.font_family == b.font_family,
        "font-size" => a.font_size == b.font_size,
        "font-style" => a.font_style == b.font_style,
        "font-weight" => a.font_weight == b.font_weight,
        "font-stretch" => a.font_stretch == b.font_stretch,
        "font-kerning" => a.font_kerning == b.font_kerning,
        "font-feature-settings" => a.font_feature_settings == b.font_feature_settings,
        "font-variation-settings" => a.font_variation_settings == b.font_variation_settings,
        "font-optical-sizing" => a.font_optical_sizing == b.font_optical_sizing,
        "font-size-adjust" => a.font_size_adjust == b.font_size_adjust,
        "font-variant-caps" => a.font_variant_caps == b.font_variant_caps,
        "font-variant-ligatures" => a.font_variant_ligatures == b.font_variant_ligatures,
        "font-variant-numeric" => a.font_variant_numeric == b.font_variant_numeric,
        "font-variant-east-asian" => a.font_variant_east_asian == b.font_variant_east_asian,
        "font-variant-position" => a.font_variant_position == b.font_variant_position,
        "font-variant-alternates" => a.font_variant_alternates == b.font_variant_alternates,
        "font-variant-emoji" => a.font_variant_emoji == b.font_variant_emoji,
        "line-height" => a.line_height == b.line_height,
        "letter-spacing" => a.letter_spacing == b.letter_spacing,
        "word-spacing" => a.word_spacing == b.word_spacing,
        "text-align" => a.text_align == b.text_align,
        "text-indent" => a.text_indent == b.text_indent,
        "text-transform" => a.text_transform == b.text_transform,
        "white-space" => {
            a.white_space_collapse == b.white_space_collapse && a.text_wrap_mode == b.text_wrap_mode
        }
        "white-space-collapse" => a.white_space_collapse == b.white_space_collapse,
        "text-wrap-mode" => a.text_wrap_mode == b.text_wrap_mode,
        "text-decoration" => {
            a.text_decoration_line == b.text_decoration_line
                && a.text_decoration_style == b.text_decoration_style
                && a.text_decoration_color == b.text_decoration_color
                && a.text_decoration_thickness == b.text_decoration_thickness
        }
        "text-decoration-line" => a.text_decoration_line == b.text_decoration_line,
        "text-decoration-style" => a.text_decoration_style == b.text_decoration_style,
        "text-decoration-color" => a.text_decoration_color == b.text_decoration_color,
        "text-decoration-thickness" => a.text_decoration_thickness == b.text_decoration_thickness,
        "vertical-align" => a.vertical_align == b.vertical_align,
        "orphans" => a.orphans == b.orphans,
        "widows" => a.widows == b.widows,
        "-webkit-text-stroke-width" => a.text_stroke_width == b.text_stroke_width,
        _ => return None,
    })
}
