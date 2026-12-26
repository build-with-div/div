//! What a deletion in an editing host does to its lines: which block stays
//! when the boundary between two goes, what moves into it, and which blocks
//! leave with their content.
//!
//! What moves where is decided on the tree as it was before the deletion, so
//! that nothing is half done.
//!
//! The recorded edits are the `join`, `range`, `mixed`, `single`, `bare`,
//! `break`, `rule`, `atom`, `all` and `inline` cases of
//! `tests/fidelity/fixtures/editing-host-keys-v1/moves-linux.json`.

use super::*;
use std::collections::HashSet;

/// How the lines of a deletion become one.
pub(super) struct HostJoin {
    /// The first and the last line.
    lines: (usize, usize),
    keep: usize,
    /// Where the rest of the last line goes, if it moves.
    rest: Option<LineRest>,
    /// Whether the last line's block goes if nothing is left in it.
    takes_last: bool,
    /// What comes after the last line's block, in the block that stays.
    behind: Option<NodeHandle>,
}

struct LineRest {
    /// The block that stays, or an inline element in it that holds both lines.
    parent: NodeHandle,
    /// What comes behind it there, nearest first. The deletion can take some.
    behind: Vec<NodeHandle>,
    /// Each part, and the inline elements to repeat around it.
    parts: Vec<(NodeHandle, Vec<NodeHandle>)>,
}

impl Engine {
    pub(super) fn host_flow(&self, root: NodeId, host: NodeHandle) -> HostFlow {
        let mut flow = HostFlow::default();
        flow.walk(self, root, host);
        if flow.lines.is_empty() {
            flow.begin_block(host);
        }
        flow
    }

    /// Whether the node is one thing to the caret: an image, a control, a rule
    /// or an element that can't be edited.
    pub(super) fn is_editing_atom(&self, node: NodeId) -> bool {
        let data = self.document.node(node);
        data.form_control.is_some()
            || data.replaced.is_some()
            || data.local_name() == Some("hr")
            || editable_attribute(&self.document, node) == Some(false)
    }

    /// Whether the caret can go into a node to be at its start.
    pub(super) fn has_caret_inside(&self, node: NodeId) -> bool {
        let data = self.document.node(node);
        data.tag == ElementTag::Text
            || data.style.display != Display::None
                && !self.is_editing_atom(node)
                && !self.is_table_part(node)
    }

    /// Whether the caret is before a block that takes none itself, with
    /// nothing else on the line. What a key would join there is that block, so
    /// it does nothing.
    pub(super) fn is_before_block_atom(
        &self,
        flow: &HostFlow,
        caret: PagePoint,
        at: usize,
    ) -> Result<bool, EngineError> {
        let block = flow.lines[flow.line_at(at)].block;
        Ok(self.is_editing_atom(self.resolve(block)?) && !self.point_is_after(caret, block))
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
                || has_own_lines(data.style.display)
                || self.is_editing_atom(only)
            {
                return None;
            }
            node = only;
        }
    }

    /// Whether the text is white space that the source has beside a block or
    /// between the parts of a table, and that no line shows.
    pub(super) fn is_space_between_blocks(&self, node: NodeId) -> bool {
        let data = self.document.node(node);
        let Some(text) = data.text.as_deref().filter(|text| !text.is_empty()) else {
            return false;
        };
        if data.parent.is_none() || !text.bytes().all(|byte| byte.is_ascii_whitespace()) {
            return false;
        }
        let parent = self.document.node(data.parent).style.display;
        if matches!(parent, Display::Table | Display::InlineTable)
            || parent.is_table_internal() && !is_cell(parent)
        {
            // CSS 2, section 17.2.1: whatever `white-space` is.
            return true;
        }
        if data.style.white_space_collapse != WhiteSpaceCollapse::Collapse {
            return false;
        }
        let is_block = |node: NodeId| {
            let data = self.document.node(node);
            data.tag != ElementTag::Text && has_own_lines(data.style.display)
        };
        // The nearest one on each side is enough, however many there are.
        let sibling = |step: fn(&Document, NodeId) -> NodeId| {
            std::iter::successors(Some(step(&self.document, node)), |node| {
                (!node.is_none()).then(|| step(&self.document, *node))
            })
            .take_while(|node| !node.is_none())
            .find(|node| self.document.node(*node).pseudo_kind.is_none())
        };
        let before = sibling(|document, node| document.node(node).prev_sibling).map(is_block);
        let after = sibling(|document, node| document.node(node).next_sibling).map(is_block);
        (before == Some(true) || after == Some(true))
            && before != Some(false)
            && after != Some(false)
    }

    pub(super) fn is_editing_block(&self, node: NodeHandle) -> bool {
        self.resolve(node).is_ok_and(|id| {
            let data = self.document.node(id);
            !matches!(data.tag, ElementTag::Text | ElementTag::Break)
                && has_own_lines(data.style.display)
        })
    }

    fn is_plain_div(&self, node: NodeHandle) -> bool {
        self.resolve(node).is_ok_and(|id| {
            let data = self.document.node(id);
            data.local_name() == Some("div") && data.attributes.is_empty()
        })
    }

    pub(super) fn holds_editing_node(&self, ancestor: NodeHandle, node: NodeHandle) -> bool {
        std::iter::successors(Some(node), |node| self.parent(*node).ok().flatten())
            .any(|node| node == ancestor)
    }

    /// The child of `ancestor` that is or holds `node`.
    fn editing_child_with(&self, ancestor: NodeHandle, node: NodeHandle) -> Option<NodeHandle> {
        std::iter::successors(Some(node), |node| self.parent(*node).ok().flatten())
            .find(|node| self.parent(*node).ok().flatten() == Some(ancestor))
    }

    /// Whether a point outside an element's subtree comes after it.
    fn point_is_after(&self, point: PagePoint, element: NodeHandle) -> bool {
        let line = |node: NodeHandle| {
            let mut line: Vec<_> =
                std::iter::successors(Some(node), |node| self.parent(*node).ok().flatten())
                    .collect();
            line.reverse();
            line
        };
        let (own, other) = (line(element), line(point.node));
        let shared = own.iter().zip(&other).take_while(|(a, b)| a == b).count();
        let index = |line: &[NodeHandle]| {
            let node = *line.get(shared)?;
            self.editing_gap_before(node).ok().map(|gap| gap.offset)
        };
        match (index(&own), index(&other)) {
            (Some(own), Some(other)) => other > own,
            // The point is a child index in an ancestor of the element.
            (Some(own), None) => point.offset > own,
            _ => false,
        }
    }

    /// A place just behind a rule or a block that can't be edited is the start
    /// of the next line, so an edit from there leaves that element alone
    /// (`behind-*`). False if the range has only another such element.
    pub(super) fn begin_behind_atom(
        &self,
        flow: &HostFlow,
        range: &mut Range<usize>,
        start: &mut PagePoint,
    ) -> Result<bool, EngineError> {
        let line = flow.line_at(range.start);
        let HostLine {
            block, start: at, ..
        } = flow.lines[line];
        let Some(next) = flow.lines.get(line + 1).filter(|_| range.start == at) else {
            return Ok(true);
        };
        if !self.is_editing_atom(self.resolve(block)?) || !self.point_is_after(*start, block) {
            return Ok(true);
        }
        let selected = !range.is_empty();
        *range = next.start..range.end.max(next.start);
        if let Some(point) = self.host_line_caret(flow, line + 1, next.start)? {
            *start = point;
            return Ok(true);
        }
        Ok(!selected || !range.is_empty())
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
        let HostLine {
            block,
            nodes,
            start,
        } = &flow.lines[line];
        if let Some(&first) = nodes.first().filter(|_| at == *start) {
            if self.parent(first)? != Some(*block) {
                // The inline element around it can have the line before, too.
                return Ok(Some(self.editing_gap_before(first)?));
            }
        }
        let Some(place) = flow.places.get(block) else {
            return Ok(None);
        };
        let children = self.child_nodes(*block)?;
        let shown: HashSet<_> = nodes
            .iter()
            .filter_map(|node| self.editing_child_with(*block, *node))
            .collect();
        let own = |index: Option<usize>| {
            index
                .and_then(|index| children.get(index))
                .is_some_and(|child| shown.contains(child))
        };
        let found = place.offsets.iter().enumerate().find(|(index, offset)| {
            **offset == at && (own(Some(*index)) || own(index.checked_sub(1)))
        });
        let offset = match found {
            Some((index, _)) => index,
            // The line begins between two lines of other blocks.
            None => children
                .iter()
                .position(|child| shown.contains(child))
                .unwrap_or(0),
        };
        Ok(Some(PagePoint {
            node: *block,
            offset,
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
        // An end in an element that can't be edited, after the other end, is
        // before that element.
        let before_atom = |point: PagePoint, start: usize| {
            let (at, atom) = flow.runs.iter().find_map(|run| match run.kind {
                HostRunKind::Atom(node) if self.holds_editing_node(node, point.node) => {
                    Some((run.range.start, node))
                }
                _ => None,
            })?;
            let gap = self.editing_gap_before(atom).ok()?;
            (start <= at).then_some((at, gap))
        };
        let anchor = self.out_of_break(selection.anchor);
        let focus = self.out_of_break(selection.focus);
        Ok(match (flow.index(anchor), flow.index(focus)) {
            (Some(from), Some(to)) => Some([(from, anchor), (to, focus)]),
            (Some(from), None) if outside(focus) => {
                let edge = if self.point_is_after(focus, host) {
                    last()?
                } else {
                    first()
                };
                Some([(from, anchor), edge])
            }
            (None, Some(_)) if outside(anchor) && self.point_is_after(anchor, host) => {
                Some([last()?; 2])
            }
            (None, None) if outside(focus) => Some([first(); 2]),
            (Some(from), None) => before_atom(focus, from).map(|end| [(from, anchor), end]),
            (None, Some(to)) if !outside(anchor) => {
                before_atom(anchor, to).map(|end| [end, (to, focus)])
            }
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
        cut: &CellCut,
    ) -> Result<usize, EngineError> {
        let (first, last) = cut.lines;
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
        // A rule, or a block with nothing in it, only goes away, and so does
        // what is in a table that leaves.
        let empty = |line: &usize| {
            cut.takes_line(flow.lines[*line].start)
                || flow.lines[*line].nodes.is_empty() && !blank(*line)
        };
        let keep = first + (first..last).take_while(empty).count();
        if keep == last {
            return Ok(last);
        }
        let joined = range.len() == 1 && keep == first;
        let into_list = joined && blank(keep) && is_item(last) && !is_item(keep);
        // Text beside a block has no block of its own to keep, so what is
        // left of the last line stays where it is.
        let end = flow.line_end(last);
        let text_beside = !blank(keep)
            && (blank(last) || range.end < end)
            && self.holds_editing_node(flow.lines[keep].block, flow.lines[last].block);
        Ok(if into_list || text_beside { last } else { keep })
    }

    /// Decide how the lines of a deletion become one, before anything changes.
    /// `end` is where the deletion ends in the host's text.
    pub(super) fn plan_host_join(
        &self,
        flow: &HostFlow,
        cut: &CellCut,
        keep: usize,
        end: usize,
    ) -> Result<HostJoin, EngineError> {
        let (first, last) = cut.lines;
        let (left, right) = (flow.lines[keep].block, flow.lines[last].block);
        let mut join = HostJoin {
            lines: cut.lines,
            keep,
            rest: None,
            takes_last: cut.joins || end > flow.lines[last].start,
            behind: None,
        };
        if keep == last || !cut.joins {
            return Ok(join);
        }
        debug_assert!(first <= keep);
        let (mut parent, mut before) = (left, None);
        let holds_right = left != right && self.holds_editing_node(left, right);
        let next = (keep + 1..last)
            .find(|line| !cut.takes_line(flow.lines[*line].start))
            .unwrap_or(last);
        let next = match (&flow.lines[next], flow.lines[next].nodes.first()) {
            // More of the same block, behind what the deletion takes.
            (line, Some(&first)) if line.block == left => first,
            (line, _) => line.block,
        };
        if left != next && self.holds_editing_node(left, next) {
            // The line ends where the next one begins, inside the inline
            // elements that hold both.
            let end = flow.lines[keep].nodes.last().copied();
            let around: HashSet<_> =
                std::iter::successors(end, |node| self.parent(*node).ok().flatten())
                    .take_while(|node| *node != left)
                    .collect();
            let mut node = next;
            while let Some(up) = self.parent(node)? {
                if up == left || around.contains(&up) {
                    (parent, before) = (up, Some(node));
                    break;
                }
                node = up;
            }
        }
        if holds_right {
            let mut node = right;
            while node != left {
                join.behind = self.next_sibling(node)?;
                match self.parent(node)? {
                    Some(up) if join.behind.is_none() => node = up,
                    _ => break,
                }
            }
        }
        let mut parts = Vec::new();
        if !flow.placeholders.contains_key(&right) {
            for node in self.without_bare_spans(&flow.lines[last].nodes)? {
                let mut around = Vec::new();
                let mut up = self.parent(node)?;
                while let Some(element) = up.filter(|element| *element != right) {
                    if self.repeats_around(element, parent)? {
                        around.push(element);
                    }
                    up = self.parent(element)?;
                }
                around.reverse();
                parts.push((node, around));
            }
        }
        let mut behind = Vec::new();
        let mut from = before;
        while let Some(node) = from {
            let mut next = Some(node);
            while let Some(node) = next {
                behind.push(node);
                next = self.next_sibling(node)?;
            }
            // Behind the element around them, up to the end of the block.
            let mut up = self.parent(node)?;
            from = None;
            while let Some(element) = up.filter(|element| *element != left && from.is_none()) {
                from = self.next_sibling(element)?;
                up = self.parent(element)?;
            }
        }
        join.rest = Some(LineRest {
            parent,
            behind,
            parts,
        });
        Ok(join)
    }

    /// The parts of a line that moves: of a `<span>` without attributes, which
    /// says nothing about its text, only what is in it.
    fn without_bare_spans(&self, nodes: &[NodeHandle]) -> Result<Vec<NodeHandle>, EngineError> {
        let mut parts = Vec::new();
        let mut pending: Vec<_> = nodes.iter().rev().copied().collect();
        while let Some(node) = pending.pop() {
            let data = self.document.node(self.resolve(node)?);
            if data.local_name() == Some("span") && data.attributes.is_empty() {
                let from = pending.len();
                pending.extend(self.child_nodes(node)?);
                pending[from..].reverse();
            } else {
                parts.push(node);
            }
        }
        Ok(parts)
    }

    /// Whether text that leaves an inline element for `target` takes a copy of
    /// it along. Chrome repeats these six even inside themselves.
    fn repeats_around(&self, element: NodeHandle, target: NodeHandle) -> Result<bool, EngineError> {
        let data = self.document.node(self.resolve(element)?);
        let name = data.local_name();
        Ok(if self.holds_editing_node(element, target) {
            matches!(name, Some("b" | "strong" | "i" | "em" | "u" | "s"))
        } else {
            name != Some("span") || !data.attributes.is_empty()
        })
    }

    /// Move the rest of the last line to the end of the kept one.
    fn move_line_rest(
        &mut self,
        flow: &HostFlow,
        (left, right): (NodeHandle, NodeHandle),
        rest: &LineRest,
        typed: bool,
    ) -> Result<(), EngineError> {
        let mut moved = Vec::new();
        for (node, around) in &rest.parts {
            if self.parent(*node)?.is_none() {
                // The deletion took it.
                continue;
            }
            if self.document.node(self.resolve(*node)?).tag == ElementTag::Break {
                // The rest of the block stays a line of its own.
                self.host_edit_remove(*node)?;
                break;
            }
            moved.push((*node, around));
        }
        if let Some(&only) = flow.placeholders.get(&left).filter(|_| !typed) {
            let wrapped = self.parent(only)? != Some(left);
            if !moved.is_empty() || wrapped {
                self.remove_with_emptied_parents(only, left)?;
            }
        }
        // The place that is left for the rest, if the deletion took its own.
        let parts: HashSet<_> = moved.iter().map(|(node, _)| *node).collect();
        let place = rest
            .behind
            .iter()
            .find(|node| !parts.contains(node) && self.holds_editing_node(left, **node));
        let place = match place {
            Some(&before) => (self.parent(before)?.unwrap_or(left), Some(before)),
            None if self.holds_editing_node(left, rest.parent) => (rest.parent, None),
            None => (left, None),
        };
        // The copies that are open, each with the element that it repeats.
        let mut open: Vec<(NodeHandle, NodeHandle)> = Vec::new();
        for (node, around) in moved {
            let same = open
                .iter()
                .zip(around)
                .take_while(|((element, _), other)| element == *other)
                .count();
            open.truncate(same);
            for &element in &around[same..] {
                let copy = self.clone_authored(element, false)?;
                self.place_line_part(place, open.last().map(|(_, copy)| *copy), copy)?;
                open.push((element, copy));
            }
            let mut emptied = self.parent(node)?;
            self.place_line_part(place, open.last().map(|(_, copy)| *copy), node)?;
            while let Some(element) = emptied.filter(|element| *element != right) {
                if self.first_child(element)?.is_some() {
                    break;
                }
                emptied = self.parent(element)?;
                self.host_edit_remove(element)?;
            }
        }
        Ok(())
    }

    fn place_line_part(
        &mut self,
        (parent, before): (NodeHandle, Option<NodeHandle>),
        copy: Option<NodeHandle>,
        node: NodeHandle,
    ) -> Result<(), EngineError> {
        match (copy, before) {
            (Some(copy), _) => self.host_edit_append(copy, node),
            (None, Some(before)) => self.host_edit_insert_before(parent, node, before),
            (None, None) => self.host_edit_append(parent, node),
        }
    }

    /// Take the boundaries between the lines of a deletion away, when their
    /// deleted text is gone. Returns the block that has the joined line.
    pub(super) fn join_host_lines(
        &mut self,
        host: NodeHandle,
        flow: &HostFlow,
        join: &HostJoin,
        typed: bool,
    ) -> Result<NodeHandle, EngineError> {
        let (first, last) = join.lines;
        let left = flow.lines[join.keep].block;
        if let Some(rest) = &join.rest {
            self.move_line_rest(flow, (left, flow.lines[last].block), rest, typed)?;
        }
        for &(line, space) in &flow.gaps {
            // What was typed can be in it now.
            if (first..last).contains(&line)
                && self.parent(space)?.is_some()
                && self.text_data(space)?.trim_ascii().is_empty()
            {
                self.host_edit_remove(space)?;
            }
        }
        for line in (first..=last).filter(|line| *line != join.keep) {
            let block = flow.lines[line].block;
            let gone = block != host
                && (line != last || join.takes_last)
                && !self.is_editing_cell(block)
                && !self.holds_editing_node(block, left)
                && self.holds_editing_node(host, block)
                && (flow.placeholders.contains_key(&block)
                    || self.is_editing_atom(self.resolve(block)?)
                    || self.is_hollow(block)?);
            if gone {
                self.remove_hollow_block(block, left, host)?;
            }
        }
        self.part_from_following_text(host, join.behind)?;
        if join.keep < last && join.rest.is_none() {
            return Ok(left);
        }
        // A `<div>` whose only content is another needs one of them.
        let right = flow.lines[last].block;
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
    fn part_from_following_text(
        &mut self,
        host: NodeHandle,
        behind: Option<NodeHandle>,
    ) -> Result<(), EngineError> {
        let Some(behind) = behind.filter(|node| self.holds_editing_node(host, *node)) else {
            return Ok(());
        };
        if self.has_block_at(behind, false)
            || self.is_space_between_blocks(self.resolve(behind)?)
            || self.is_at_line_edge(host, behind, false)
        {
            return Ok(());
        }
        self.insert_editing_break(self.editing_gap_before(behind)?, false)?;
        Ok(())
    }

    /// Whether a node is a block, or an inline element that begins or `ends`
    /// with one.
    fn has_block_at(&self, mut node: NodeHandle, ends: bool) -> bool {
        loop {
            if self.is_editing_block(node) {
                return true;
            }
            let atom = |id| self.is_editing_atom(id);
            let child = if self.resolve(node).map_or(true, atom) {
                None
            } else if ends {
                self.last_child(node).ok().flatten()
            } else {
                self.first_child(node).ok().flatten()
            };
            let Some(child) = child else {
                return false;
            };
            node = child;
        }
    }

    /// Whether a node begins or `ends` its line: beside it is a block, or
    /// nothing more in the block that it is in.
    fn is_at_line_edge(&self, host: NodeHandle, mut node: NodeHandle, ends: bool) -> bool {
        loop {
            let sibling = if ends {
                self.next_sibling(node)
            } else {
                self.previous_sibling(node)
            };
            if let Some(sibling) = sibling.ok().flatten() {
                return self.has_block_at(sibling, !ends);
            }
            match self.parent(node).ok().flatten() {
                Some(parent) if parent != host && !self.is_editing_block(parent) => node = parent,
                _ => return true,
            }
        }
    }

    /// Whether nothing comes before a point in the inline elements around it
    /// that are children of the host.
    pub(super) fn leads_inline_elements(
        &self,
        mut point: PagePoint,
        host: NodeHandle,
    ) -> Result<bool, EngineError> {
        while point.node != host {
            if point.offset != 0 {
                return Ok(false);
            }
            point = self.editing_gap_before(point.node)?;
        }
        Ok(true)
    }

    /// Whether a block has nothing in it but the white space of the source.
    pub(super) fn is_hollow(&self, block: NodeHandle) -> Result<bool, EngineError> {
        let mut children = authored_children(&self.document, self.resolve(block)?);
        Ok(children.all(|child| {
            let data = self.document.node(child);
            data.text.as_deref().is_some_and(|text| {
                text.bytes().all(|byte| byte.is_ascii_whitespace())
                    && data.style.white_space_collapse == WhiteSpaceCollapse::Collapse
            })
        }))
    }

    /// Remove a block, and the elements around it that it leaves empty. A
    /// table cell stays.
    pub(super) fn remove_hollow_block(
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
                        && !self.is_editing_cell(node)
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
    pub(super) fn host_line_is_empty(
        &self,
        host: NodeHandle,
        point: PagePoint,
    ) -> Result<bool, EngineError> {
        if self.is_editing_text(point.node) {
            return Ok(false);
        }
        let children = self.child_nodes(point.node)?;
        if let Some(before) = point.offset.checked_sub(1).and_then(|at| children.get(at)) {
            if self.is_editing_break(*before) && self.ends_block(host, *before) {
                // A `<br>` at the end of a block begins no line by itself.
                return Ok(true);
            }
        }
        let edge = |child: Option<&NodeHandle>, ends: bool| match child {
            Some(child) => self.has_block_at(*child, !ends),
            None => {
                point.node == host
                    || self.is_editing_block(point.node)
                    || self.is_at_line_edge(host, point.node, ends)
            }
        };
        let before = point.offset.checked_sub(1);
        Ok(edge(before.and_then(|before| children.get(before)), false)
            && edge(children.get(point.offset), true))
    }

    /// The `<br>` at a point that only gives a blank line its height. It ends
    /// its block, so it goes when the line gets text.
    pub(super) fn blank_line_break(
        &self,
        host: NodeHandle,
        point: PagePoint,
    ) -> Result<Option<NodeHandle>, EngineError> {
        if self.is_editing_text(point.node) {
            return Ok(None);
        }
        let children = self.child_nodes(point.node)?;
        let Some(&only) = children
            .get(point.offset)
            .filter(|node| self.is_editing_break(**node))
        else {
            return Ok(None);
        };
        let begins = match point.offset.checked_sub(1).and_then(|at| children.get(at)) {
            Some(before) => self.is_editing_break(*before) || self.has_block_at(*before, true),
            None => self.is_at_line_edge(host, only, false),
        };
        Ok((begins && self.ends_block(host, only)).then_some(only))
    }

    /// A script can put an end of the selection into a `<br>`. It counts as
    /// before it, in the text there if there is one (`in-break-*`).
    pub(super) fn out_of_break(&self, point: PagePoint) -> PagePoint {
        if !self.is_editing_break(point.node) {
            return point;
        }
        let before = self.previous_sibling(point.node).ok().flatten();
        let text = before.and_then(|node| Some((node, self.text_data(node).ok()?.len())));
        match text {
            Some((node, offset)) if self.is_editing_text(node) => PagePoint { node, offset },
            _ => self.editing_gap_before(point.node).unwrap_or(point),
        }
    }

    fn is_editing_break(&self, node: NodeHandle) -> bool {
        self.resolve(node)
            .is_ok_and(|id| self.document.node(id).tag == ElementTag::Break)
    }

    /// Whether nothing comes after a node in the block that it is in.
    fn ends_block(&self, host: NodeHandle, mut node: NodeHandle) -> bool {
        while self.next_sibling(node).is_ok_and(|next| next.is_none()) {
            match self.parent(node).ok().flatten() {
                Some(parent) if parent != host && !self.is_editing_block(parent) => node = parent,
                _ => return true,
            }
        }
        false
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
            // Inline elements around it change nothing.
            let gap = self.editing_gap_before(block)?;
            let mut around = gap.node;
            let mut alone = self.child_nodes(around)?.len() == 1;
            while alone && self.resolve(around)? != root {
                alone = !self.is_editing_block(around);
                if let Some(outer) = self.parent(around)?.filter(|_| alone) {
                    around = outer;
                    alone = self.child_nodes(around)?.len() == 1;
                }
            }
            if alone {
                self.host_edit_remove(block)?;
                line = gap;
            }
        }
        self.insert_editing_break(line, false)?;
        Ok(line)
    }
}
