//! Table cells in an editing host. A key never joins two of them: a deletion
//! over several takes what is in them, the rows after the first one that it
//! empties, and the tables that it covers from one end to the other.
//!
//! The recorded edits are the `table`, `cells` and `rows` cases of
//! `tests/fidelity/fixtures/editing-host-keys-v1/moves-linux.json`.

use super::*;

/// What a deletion does to the tables that it reaches.
#[derive(Default)]
pub(super) struct CellCut {
    /// Tables that leave whole, with their part of the host's text, in order.
    tables: Vec<(NodeHandle, Range<usize>)>,
    /// The first and the last line of the rest.
    pub lines: (usize, usize),
    /// The ends are in two cells, or only one of them is in a cell.
    pub across: bool,
    /// The last line can join the first one: it is not in a cell that the
    /// first one is outside of.
    pub joins: bool,
    /// Nothing is left of the last line and its cell.
    pub ends_cell: bool,
    /// The deletion begins where its cell does.
    starts_cell: bool,
    /// The cells after the first line's.
    cells: Vec<NodeHandle>,
    /// The deletion is of all of these tables and nothing else, and leaves a
    /// blank line.
    pub only_tables: Vec<NodeHandle>,
}

impl CellCut {
    /// Whether a table that leaves has the run, so that it needs no edit.
    pub fn takes(&self, run: &HostRun) -> bool {
        let after = self
            .tables
            .partition_point(|(_, text)| text.start <= run.range.start);
        after
            .checked_sub(1)
            .is_some_and(|at| run.range.start < self.tables[at].1.end)
    }

    pub fn has_tables(&self) -> bool {
        !self.tables.is_empty()
    }

    /// Whether a line that begins at a place is in a table that leaves. The
    /// last cell of one can be empty.
    pub fn takes_line(&self, start: usize) -> bool {
        self.tables
            .iter()
            .any(|(_, text)| text.start <= start && start <= text.end)
    }
}

pub(super) fn is_cell(display: Display) -> bool {
    matches!(display, Display::TableCell | Display::TableCaption)
}

/// Whether a box has lines of its own in the host: a block, a table cell or
/// a caption.
pub(in crate::page_selection) fn has_own_lines(display: Display) -> bool {
    display.is_block_level() || is_cell(display)
}

impl Engine {
    fn editing_display(&self, node: NodeHandle) -> Option<Display> {
        let id = self.resolve(node).ok()?;
        let data = self.document.node(id);
        (data.tag != ElementTag::Text).then_some(data.style.display)
    }

    pub(super) fn is_editing_cell(&self, node: NodeHandle) -> bool {
        self.editing_display(node).is_some_and(is_cell)
    }

    pub(super) fn is_table_part(&self, node: NodeId) -> bool {
        let data = self.document.node(node);
        let display = data.style.display;
        data.tag != ElementTag::Text
            && (matches!(display, Display::Table | Display::InlineTable)
                || display.is_table_internal())
    }

    /// Whether a point is in a table and in none of its cells. Only a script
    /// puts the caret there.
    pub(super) fn is_between_cells(&self, point: PagePoint, host: NodeHandle) -> bool {
        self.editing_ancestors(point.node, host)
            .take_while(|node| !self.is_editing_cell(*node))
            .any(|node| self.resolve(node).is_ok_and(|id| self.is_table_part(id)))
    }

    /// The nodes from one up to the host, without the host.
    fn editing_ancestors(
        &self,
        node: NodeHandle,
        host: NodeHandle,
    ) -> impl Iterator<Item = NodeHandle> + '_ {
        std::iter::successors(Some(node), |node| self.parent(*node).ok().flatten())
            .take_while(move |node| *node != host)
    }

    /// The cell of the host that a node is in.
    fn editing_cell(&self, node: NodeHandle, host: NodeHandle) -> Option<NodeHandle> {
        self.editing_ancestors(node, host)
            .find(|node| self.is_editing_cell(*node))
    }

    /// Where a deletion from the caret ends: at the edge of its cell, or of a
    /// table beside it.
    pub(super) fn deletion_in_cell(
        &self,
        flow: &HostFlow,
        host: NodeHandle,
        caret: PagePoint,
        (at, to): (usize, usize),
    ) -> usize {
        let cell = self.editing_cell(caret.node, host);
        let (own, other) = (flow.line_at(at), flow.line_at(to));
        let leaves = |line: &usize| self.editing_cell(flow.lines[*line].block, host) != cell;
        if to < at {
            match (other..=own).rev().find(leaves) {
                Some(line) if line == own => at,
                Some(line) => flow.lines[line + 1].start,
                None => to,
            }
        } else {
            match (own..=other).find(leaves) {
                Some(line) if line == own => at,
                Some(line) => flow.lines[line].start - 1,
                None => to,
            }
        }
    }

    /// Backspace on a blank line after a table: the line goes, and the caret
    /// is behind the table.
    pub(super) fn leave_line_after_table(
        &mut self,
        flow: &HostFlow,
        host: NodeHandle,
        caret: PagePoint,
        at: usize,
    ) -> Result<bool, EngineError> {
        let line = flow.line_at(at);
        let block = flow.lines[line].block;
        let after_table = line > 0
            && block != host
            && !self.is_editing_cell(block)
            && flow.placeholders.contains_key(&block)
            && flow.places.get(&caret.node).map(|place| place.block) == Some(block)
            && self
                .editing_cell(flow.lines[line - 1].block, host)
                .is_some_and(|cell| !self.holds_editing_node(cell, block));
        if !after_table {
            return Ok(false);
        }
        let mut gap = self.editing_gap_before(block)?;
        self.host_edit_remove(block)?;
        while gap.node != host && !self.is_editing_cell(gap.node) && self.is_hollow(gap.node)? {
            let node = gap.node;
            gap = self.editing_gap_before(node)?;
            self.host_edit_remove(node)?;
        }
        self.set_page_selection(gap, gap)?;
        self.reveal_editing_caret()?;
        Ok(true)
    }

    /// Decide what a deletion does to the tables that it reaches. A table that
    /// leaves whole takes its part out of the range. `start` is the point of
    /// the range's start. A table with one cell leaves only if it was
    /// `selected`, and any table that begins the range only if nothing is
    /// `typed` in its place.
    pub(super) fn cut_cells(
        &self,
        flow: &HostFlow,
        host: NodeHandle,
        range: &mut Range<usize>,
        start: &mut PagePoint,
        (selected, typed): (bool, bool),
    ) -> Result<CellCut, EngineError> {
        let (mut first, mut last) = (flow.line_at(range.start), flow.line_at(range.end));
        let mut cut = CellCut {
            lines: (first, last),
            joins: true,
            ..CellCut::default()
        };
        let cell = |line: usize| self.editing_cell(flow.lines[line].block, host);
        let own = cell(first);
        let one_cell = (first..=last).all(|line| cell(line) == own);
        if one_cell && (own.is_none() || typed || !selected) {
            return Ok(cut);
        }
        for (table, from, to) in self.covered_tables(flow, host, range, (first, last)) {
            let text = flow.lines[from].start..flow.line_end(to);
            if from == first {
                // What is typed over a table goes into its first cell.
                if typed {
                    continue;
                }
                if to == cut.lines.1 {
                    cut.only_tables = cut.tables.iter().map(|(table, _)| *table).collect();
                    cut.only_tables.push(table);
                    return Ok(cut);
                }
                first = to + 1;
                range.start = flow.lines[first].start;
                *start = self
                    .host_line_caret(flow, first, range.start)?
                    .unwrap_or(*start);
            } else if to == cut.lines.1 {
                let next = to + 1;
                let joins_next = !typed
                    && self.is_editing_text(start.node)
                    && next < flow.lines.len()
                    && !flow.lines[to].nodes.is_empty()
                    && !self.is_editing_atom(self.resolve(flow.lines[next].block)?)
                    && self
                        .parent(table)?
                        .is_some_and(|parent| self.editing_cell(parent, host) == cell(next));
                if joins_next {
                    last = next;
                    range.end = flow.lines[next].start;
                } else {
                    last = from - 1;
                    range.end = flow.line_end(last);
                }
            }
            cut.tables.push((table, text));
        }
        cut.lines = (first, last);
        let (own, other) = (cell(first), cell(last));
        cut.across = own != other;
        cut.joins =
            other.is_none_or(|other| self.holds_editing_node(other, flow.lines[first].block));
        let inside = |cell: NodeHandle, line: usize| {
            let line = flow.lines.get(line);
            line.is_some_and(|line| self.holds_editing_node(cell, line.block))
        };
        cut.starts_cell = own.is_some_and(|own| {
            range.start == flow.lines[first].start && (first == 0 || !inside(own, first - 1))
        });
        cut.ends_cell =
            other.is_some_and(|other| range.end == flow.line_end(last) && !inside(other, last + 1));
        cut.cells = (first + 1..=last)
            .filter_map(cell)
            .filter(|cell| !inside(*cell, first))
            .collect();
        cut.cells.dedup();
        Ok(cut)
    }

    /// The outermost tables that a range covers from their first cell to the
    /// end of their last one, each with its first and last line.
    fn covered_tables(
        &self,
        flow: &HostFlow,
        host: NodeHandle,
        range: &Range<usize>,
        (first, last): (usize, usize),
    ) -> Vec<(NodeHandle, usize, usize)> {
        let mut tables = Vec::new();
        let mut line = first;
        while line <= last {
            let mut covered = None;
            let block = flow.lines[line].block;
            for table in self.editing_ancestors(block, host).filter(|node| {
                matches!(
                    self.editing_display(*node),
                    Some(Display::Table | Display::InlineTable)
                )
            }) {
                let inside = |line: usize| {
                    flow.lines.get(line).is_some_and(|line| {
                        std::iter::once(&line.block)
                            .chain(&line.nodes)
                            .any(|node| self.holds_editing_node(table, *node))
                    })
                };
                if line > 0 && inside(line - 1)
                    || line == first && range.start != flow.lines[first].start
                {
                    break;
                }
                let to = (line..last).find(|line| !inside(line + 1)).unwrap_or(last);
                if to == last && (range.end != flow.line_end(last) || inside(last + 1)) {
                    break;
                }
                covered = Some((table, line, to));
            }
            line = covered.map_or(line, |(.., to)| to) + 1;
            tables.extend(covered);
        }
        tables
    }

    /// Take the tables out that leave whole, and the blocks that they leave
    /// empty.
    pub(super) fn remove_covered_tables(
        &mut self,
        cut: &CellCut,
        kept: NodeHandle,
        host: NodeHandle,
    ) -> Result<(), EngineError> {
        for (table, _) in &cut.tables {
            self.remove_hollow_block(*table, kept, host)?;
        }
        Ok(())
    }

    /// Take the rows out that a deletion emptied, but not the one that it
    /// began in. The cells that it emptied there get a line, if it began at
    /// the start of its own.
    pub(super) fn finish_emptied_cells(
        &mut self,
        cut: &CellCut,
        kept: NodeHandle,
        host: NodeHandle,
    ) -> Result<(), EngineError> {
        for &cell in &cut.cells {
            if !self.holds_editing_node(host, cell) {
                continue;
            }
            let row = self
                .parent(cell)?
                .filter(|row| self.editing_display(*row) == Some(Display::TableRow));
            let Some(row) = row else {
                continue;
            };
            if self.holds_editing_node(row, kept) {
                if cut.starts_cell && self.is_hollow(cell)? {
                    let line = PagePoint {
                        node: cell,
                        offset: 0,
                    };
                    self.insert_editing_break(line, false)?;
                }
                continue;
            }
            let mut empty = true;
            for child in self.child_nodes(row)? {
                let id = self.resolve(child)?;
                empty &= self.is_space_between_blocks(id)
                    || self.is_editing_cell(child)
                        && (self.is_hollow(child)?
                            || cut.cells.contains(&child) && self.only_break(id).is_some());
            }
            if empty {
                self.remove_hollow_block(row, kept, host)?;
            }
        }
        Ok(())
    }
}
