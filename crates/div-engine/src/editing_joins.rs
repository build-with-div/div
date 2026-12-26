//! What a deletion in an editing host does to its lines: which block stays
//! when the boundary between two goes, what moves into it, and which blocks
//! leave with their content.
//!
//! The recorded edits are the `join`, `range`, `mixed`, `single`, `bare`,
//! `break`, `rule`, `atom` and `all` cases of
//! `tests/fidelity/fixtures/editing-host-keys-v1/moves-linux.json`.

use super::*;

impl Engine {
    pub(super) fn host_flow(&self, root: NodeId, host: NodeHandle) -> HostFlow {
        let mut flow = HostFlow::default();
        flow.walk(self, root, host);
        if flow.lines.is_empty() {
            flow.begin_block(host);
        }
        flow
    }

    /// Whether the node is one thing to the caret: an image, a control or an
    /// element that can't be edited.
    pub(super) fn is_editing_atom(&self, node: NodeId) -> bool {
        let data = self.document.node(node);
        data.form_control.is_some()
            || data.replaced.is_some()
            || editable_attribute(&self.document, node) == Some(false)
    }

    /// The `<br>` that is all of a block's content, in inline elements or not.
    pub(super) fn only_break(&self, block: NodeId) -> Option<NodeId> {
        let mut node = block;
        loop {
            let mut children = authored_children(&self.document, node);
            let (only, None) = (children.next()?, children.next()) else {
                return None;
            };
            let data = self.document.node(only);
            if data.tag == ElementTag::Break {
                return Some(only);
            }
            if data.tag == ElementTag::Text
                || data.style.display.is_block_level()
                || self.is_editing_atom(only)
            {
                return None;
            }
            node = only;
        }
    }

    /// Whether the text is white space that the source has beside a block, and
    /// that no line shows.
    pub(super) fn is_space_between_blocks(&self, node: NodeId) -> bool {
        let data = self.document.node(node);
        let Some(text) = data.text.as_deref().filter(|text| !text.is_empty()) else {
            return false;
        };
        let is_block = |node: Option<NodeId>| {
            node.is_some_and(|node| {
                let data = self.document.node(node);
                data.tag != ElementTag::Text && data.style.display.is_block_level()
            })
        };
        if data.style.white_space_collapse != WhiteSpaceCollapse::Collapse
            || !text.bytes().all(|byte| byte.is_ascii_whitespace())
            || !is_block(Some(data.parent))
        {
            return false;
        }
        let siblings: Vec<_> = authored_children(&self.document, data.parent).collect();
        let at = siblings.iter().position(|sibling| *sibling == node);
        at.is_some_and(|at| {
            let before = at.checked_sub(1).map(|before| siblings[before]);
            let after = siblings.get(at + 1).copied();
            let edge = |node: Option<NodeId>| node.is_none() || is_block(node);
            (is_block(before) || is_block(after)) && edge(before) && edge(after)
        })
    }

    pub(super) fn is_editing_block(&self, node: NodeHandle) -> bool {
        self.resolve(node).is_ok_and(|id| {
            let data = self.document.node(id);
            data.tag != ElementTag::Text && data.style.display.is_block_level()
        })
    }

    fn is_plain_div(&self, node: NodeHandle) -> bool {
        self.resolve(node).is_ok_and(|id| {
            let data = self.document.node(id);
            data.local_name() == Some("div") && data.attributes.is_empty()
        })
    }

    fn holds_editing_node(&self, ancestor: NodeHandle, node: NodeHandle) -> bool {
        std::iter::successors(Some(node), |node| self.parent(*node).ok().flatten())
            .any(|node| node == ancestor)
    }

    /// The child of `ancestor` that is or holds `node`.
    fn editing_child_with(&self, ancestor: NodeHandle, node: NodeHandle) -> Option<NodeHandle> {
        std::iter::successors(Some(node), |node| self.parent(*node).ok().flatten())
            .find(|node| self.parent(*node).ok().flatten() == Some(ancestor))
    }

    /// Whether a point outside the host's subtree comes after it.
    fn point_is_after_host(&self, point: PagePoint, host: NodeHandle) -> bool {
        let line = |node: NodeHandle| {
            let mut line: Vec<_> =
                std::iter::successors(Some(node), |node| self.parent(*node).ok().flatten())
                    .collect();
            line.reverse();
            line
        };
        let (own, other) = (line(host), line(point.node));
        let shared = own.iter().zip(&other).take_while(|(a, b)| a == b).count();
        let index = |line: &[NodeHandle]| {
            let node = *line.get(shared)?;
            self.editing_gap_before(node).ok().map(|gap| gap.offset)
        };
        match (index(&own), index(&other)) {
            (Some(own), Some(other)) => other > own,
            // The point is a child index in an ancestor of the host.
            (Some(own), None) => point.offset > own,
            _ => false,
        }
    }

    fn placeholder_point(&self, flow: &HostFlow, line: usize) -> Option<PagePoint> {
        let only = *flow.placeholders.get(&flow.lines[line].block)?;
        self.editing_gap_before(only).ok()
    }

    /// The caret at a place of a line: in text, else beside its `<br>`, else
    /// between the children of its block.
    pub(super) fn host_line_caret(
        &self,
        flow: &HostFlow,
        line: usize,
        at: usize,
    ) -> Result<Option<PagePoint>, EngineError> {
        if let Some(point) = flow
            .text_point(line, at)
            .or_else(|| self.placeholder_point(flow, line))
        {
            return Ok(Some(point));
        }
        let HostLine { block, nodes, .. } = &flow.lines[line];
        let Some(place) = flow.places.get(block) else {
            return Ok(None);
        };
        let children = self.child_nodes(*block)?;
        let own = |index: Option<usize>| {
            index
                .and_then(|index| children.get(index))
                .is_some_and(|child| nodes.contains(child))
        };
        let found = place.offsets.iter().enumerate().find(|(index, offset)| {
            **offset == at && (own(Some(*index)) || own(index.checked_sub(1)))
        });
        Ok(Some(PagePoint {
            node: *block,
            offset: found.map_or(0, |(index, _)| index),
        }))
    }

    /// The selection's anchor and focus as places in the host's text. An end
    /// that a script put outside counts as the edge of the host on its side.
    /// `None` if the selection starts before the host, or is in an element of
    /// it that can't be edited.
    pub(super) fn host_ends(
        &self,
        flow: &HostFlow,
        root: NodeId,
        host: NodeHandle,
    ) -> Result<Option<[(usize, PagePoint); 2]>, EngineError> {
        let first = || {
            let point = self.first_editing_point(root).unwrap_or(PagePoint {
                node: host,
                offset: 0,
            });
            (flow.index(point).unwrap_or(0), point)
        };
        let last = || {
            let (line, at) = (flow.lines.len() - 1, flow.text.len());
            let point = self.host_line_caret(flow, line, at)?;
            Ok::<_, EngineError>((at, point.unwrap_or_else(|| first().1)))
        };
        let Some(selection) = self.page_selection() else {
            return Ok(Some([first(); 2]));
        };
        let outside = |point: PagePoint| !self.holds_editing_node(host, point.node);
        let (anchor, focus) = (selection.anchor, selection.focus);
        Ok(match (flow.index(anchor), flow.index(focus)) {
            (Some(from), Some(to)) => Some([(from, anchor), (to, focus)]),
            (Some(from), None) if outside(focus) => {
                let edge = if self.point_is_after_host(focus, host) {
                    last()?
                } else {
                    first()
                };
                Some([(from, anchor), edge])
            }
            (None, Some(_)) if outside(anchor) && self.point_is_after_host(anchor, host) => {
                Some([last()?; 2])
            }
            (None, None) if outside(focus) => Some([first(); 2]),
            _ => None,
        })
    }

    /// Delete what is selected before something is put in its place. False if
    /// the selection takes no edit.
    pub(super) fn empty_host_selection(
        &mut self,
        host: NodeHandle,
        root: NodeId,
    ) -> Result<bool, EngineError> {
        let flow = self.host_flow(root, host);
        match self.host_ends(&flow, root, host)? {
            Some([(from, _), (to, _)]) if from != to => self.change_editing_host(host, "", None),
            ends => Ok(ends.is_some()),
        }
    }

    /// Backspace in a host whose only line is blank: a list of one empty item
    /// becomes a plain line, and an empty `<div>` leaves the host.
    pub(super) fn leave_blank_block(
        &mut self,
        host: NodeHandle,
        flow: &HostFlow,
    ) -> Result<bool, EngineError> {
        let block = flow.lines[0].block;
        if flow.lines.len() > 1 || block == host || !flow.placeholders.contains_key(&block) {
            return Ok(false);
        }
        let Some(parent) = self.parent(block)? else {
            return Ok(false);
        };
        let item = self.document.node(self.resolve(block)?).style.display == Display::ListItem;
        let caret = if item && parent != host && self.child_nodes(parent)?.len() == 1 {
            let plain = self.create_native_element(ElementTag::Div)?;
            self.insert_editing_node(self.editing_gap_before(parent)?, plain)?;
            self.host_edit_remove(parent)?;
            let start = PagePoint {
                node: plain,
                offset: 0,
            };
            self.insert_editing_break(start, false)?;
            start
        } else if parent == host && self.is_plain_div(block) {
            let gap = self.editing_gap_before(block)?;
            self.host_edit_remove(block)?;
            gap
        } else {
            return Ok(false);
        };
        self.set_page_selection(caret, caret)?;
        self.reveal_editing_caret()?;
        Ok(true)
    }

    /// Which line of a deletion over several stays: the first, unless it has
    /// nothing of its own to stay for.
    pub(super) fn kept_host_line(
        &self,
        flow: &HostFlow,
        range: &mut Range<usize>,
        (first, last): (usize, usize),
    ) -> Result<usize, EngineError> {
        if first == last {
            return Ok(first);
        }
        // The `<br>` that ends the first line shows nothing, and goes with
        // the boundary.
        let trailing = flow.runs.iter().find(|run| {
            matches!(run.kind, HostRunKind::Break(_))
                && run.range.end == range.start
                && run.range.end + 1 == flow.lines[first + 1].start
        });
        if let Some(run) = trailing.filter(|run| run.range.start >= flow.lines[first].start) {
            range.start = run.range.start;
        }
        if range.start != flow.lines[first].start {
            return Ok(first);
        }
        let blank = |line: usize| flow.placeholders.contains_key(&flow.lines[line].block);
        let is_item = |line: usize| {
            self.resolve(flow.lines[line].block)
                .is_ok_and(|id| self.document.node(id).style.display == Display::ListItem)
        };
        // A rule, or a block with nothing in it, only goes away.
        let empty = |line: &usize| flow.lines[*line].nodes.is_empty() && !blank(*line);
        let keep = first + (first..last).take_while(empty).count();
        if keep == last {
            return Ok(last);
        }
        let joined = range.len() == 1 && keep == first;
        let into_list = joined && blank(keep) && is_item(last) && !is_item(keep);
        // Text beside a block has no block of its own to keep, so what is
        // left of the last line stays where it is.
        let end = flow
            .lines
            .get(last + 1)
            .map_or(flow.text.len(), |next| next.start - 1);
        let text_beside = !blank(keep)
            && (blank(last) || range.end < end)
            && self.holds_editing_node(flow.lines[keep].block, flow.lines[last].block);
        Ok(if into_list || text_beside { last } else { keep })
    }

    /// Take the boundaries between lines `first` and `last` away, when their
    /// deleted text is gone. What the last line still has moves to the end of
    /// line `keep`. Returns the block that has the joined line.
    pub(super) fn join_host_lines(
        &mut self,
        host: NodeHandle,
        flow: &HostFlow,
        (first, last): (usize, usize),
        keep: usize,
        typed: bool,
    ) -> Result<NodeHandle, EngineError> {
        let left = flow.lines[keep].block;
        let right = flow.lines[last].block;
        let mut behind = None;
        if keep < last {
            let next = self.editing_child_with(left, flow.lines[keep + 1].block);
            if let Some(child) = self.editing_child_with(left, right) {
                behind = self.next_sibling(child)?;
            }
            let mut moved = Vec::new();
            if !flow.placeholders.contains_key(&right) {
                for &node in &flow.lines[last].nodes {
                    if self.parent(node).ok().flatten() != Some(right) {
                        continue;
                    }
                    if self.document.node(self.resolve(node)?).tag == ElementTag::Break {
                        // The rest of the block stays a line of its own.
                        self.host_edit_remove(node)?;
                        break;
                    }
                    moved.push(node);
                }
            }
            if let Some(&only) = flow.placeholders.get(&left).filter(|_| !typed) {
                let wrapped = self.parent(only)? != Some(left);
                if !moved.is_empty() || wrapped {
                    self.remove_with_emptied_parents(only, left)?;
                }
            }
            for node in moved {
                match next {
                    Some(next) => self.host_edit_insert_before(left, node, next)?,
                    None => self.host_edit_append(left, node)?,
                }
            }
        }
        for &(line, space) in &flow.gaps {
            if (first..last).contains(&line) && self.parent(space)?.is_some() {
                self.host_edit_remove(space)?;
            }
        }
        for line in (first..=last).filter(|line| *line != keep) {
            let block = flow.lines[line].block;
            let gone = block != host
                && !self.holds_editing_node(block, left)
                && self.holds_editing_node(host, block)
                && (flow.placeholders.contains_key(&block)
                    || self.is_editing_atom(self.resolve(block)?)
                    || self.is_hollow(block)?);
            if gone {
                self.remove_hollow_block(block, left, host)?;
            }
        }
        self.part_from_following_text(behind)?;
        // A `<div>` whose only content is another needs one of them.
        let outer = self.parent(left)?.filter(|outer| {
            *outer == right
                && *outer != host
                && self.is_plain_div(*outer)
                && self.is_plain_div(left)
        });
        if let Some(outer) = outer.filter(|outer| {
            self.child_nodes(*outer)
                .is_ok_and(|children| children == [left])
        }) {
            let caret = self.page_selection().map(|selection| selection.focus);
            for child in self.child_nodes(left)? {
                self.host_edit_insert_before(outer, child, left)?;
            }
            self.host_edit_remove(left)?;
            if let Some(mut caret) = caret {
                if caret.node == left {
                    caret.node = outer;
                }
                self.set_page_selection(caret, caret)?;
            }
            return Ok(outer);
        }
        Ok(left)
    }

    /// Text after a block that left stays on a line of its own.
    fn part_from_following_text(&mut self, behind: Option<NodeHandle>) -> Result<(), EngineError> {
        let Some(behind) = behind.filter(|node| self.parent(*node).is_ok_and(|p| p.is_some()))
        else {
            return Ok(());
        };
        if self.is_editing_block(behind) || self.is_space_between_blocks(self.resolve(behind)?) {
            return Ok(());
        }
        if self
            .previous_sibling(behind)?
            .is_some_and(|before| !self.is_editing_block(before))
        {
            self.insert_editing_break(self.editing_gap_before(behind)?, false)?;
        }
        Ok(())
    }

    /// Whether a block has nothing in it but the white space of the source.
    fn is_hollow(&self, block: NodeHandle) -> Result<bool, EngineError> {
        for child in self.child_nodes(block)? {
            let data = self.document.node(self.resolve(child)?);
            let space = data.text.as_deref().is_some_and(|text| {
                text.bytes().all(|byte| byte.is_ascii_whitespace())
                    && data.style.white_space_collapse == WhiteSpaceCollapse::Collapse
            });
            if !space {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Remove a block, and the blocks around it that it leaves empty.
    fn remove_hollow_block(
        &mut self,
        block: NodeHandle,
        kept: NodeHandle,
        host: NodeHandle,
    ) -> Result<(), EngineError> {
        let mut next = Some(block);
        while let Some(node) = next {
            next = self.parent(node)?;
            self.host_edit_remove(node)?;
            next = match next {
                Some(node)
                    if node != host
                        && !self.holds_editing_node(node, kept)
                        && self.is_hollow(node)? =>
                {
                    Some(node)
                }
                _ => None,
            };
        }
        Ok(())
    }

    fn remove_with_emptied_parents(
        &mut self,
        node: NodeHandle,
        stop: NodeHandle,
    ) -> Result<(), EngineError> {
        let mut next = Some(node);
        while let Some(node) = next {
            next = self.parent(node)?.filter(|parent| *parent != stop);
            self.host_edit_remove(node)?;
            if let Some(parent) = next {
                if !self.child_nodes(parent)?.is_empty() {
                    next = None;
                }
            }
        }
        Ok(())
    }

    /// Whether a point between nodes has a block, or nothing, on both sides.
    pub(super) fn host_line_is_empty(&self, point: PagePoint) -> Result<bool, EngineError> {
        if self.is_editing_text(point.node) || !self.is_editing_block(point.node) {
            return Ok(false);
        }
        let children = self.child_nodes(point.node)?;
        let edge =
            |child: Option<&NodeHandle>| child.is_none_or(|node| self.is_editing_block(*node));
        let before = point.offset.checked_sub(1);
        Ok(
            edge(before.and_then(|before| children.get(before)))
                && edge(children.get(point.offset)),
        )
    }

    /// Give a block that a deletion emptied its line. A plain `<div>` that was
    /// all of the host goes, and the host keeps the line.
    pub(super) fn fill_emptied_block(
        &mut self,
        root: NodeId,
        block: NodeHandle,
        removed_atoms: bool,
    ) -> Result<PagePoint, EngineError> {
        let is_host = self.resolve(block)? == root;
        let mut line = PagePoint {
            node: block,
            offset: 0,
        };
        if is_host && removed_atoms {
            return Ok(line);
        }
        if !is_host && self.is_plain_div(block) {
            let gap = self.editing_gap_before(block)?;
            if self.resolve(gap.node)? == root && self.child_nodes(gap.node)?.len() == 1 {
                self.host_edit_remove(block)?;
                line = gap;
            }
        }
        self.insert_editing_break(line, false)?;
        Ok(line)
    }
}
