//! Insertion and deletion through the document selection in an HTML editing host.

use crate::page_text::authored_children;
use crate::text_entry::{next_grapheme, previous_grapheme, transposed, word_move};
use crate::{Engine, EngineError, NodeHandle, PagePoint, TextDirection, TextUnit};
use div_dom::{Document, ElementTag, Namespace, NodeId};
use div_style::{Display, WhiteSpaceCollapse};
use std::{collections::HashMap, ops::Range};

#[path = "editing_focus.rs"]
mod focus;
#[path = "editing_fragment.rs"]
mod fragment;
#[path = "editing_history.rs"]
mod history;
pub use history::HostEditKind;
pub(super) use history::HostHistory;
#[path = "editing_cells.rs"]
mod cells;
pub(super) use cells::has_own_lines;
use cells::{is_cell, CellCut};
#[path = "editing_joins.rs"]
mod joins;
#[path = "editing_moves.rs"]
mod moves;
pub use moves::{HostMove, HostMovePlan};

/// The element's explicit contenteditable state, not its inherited state.
pub(crate) fn editable_attribute(document: &Document, node: NodeId) -> Option<bool> {
    if document.node(node).namespace != Namespace::Html {
        return None;
    }
    let value = document.attribute(node, "contenteditable")?;
    if value.is_empty()
        || value.eq_ignore_ascii_case("true")
        || value.eq_ignore_ascii_case("plaintext-only")
    {
        Some(true)
    } else if value.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

impl Engine {
    /// The editing host that receives committed typing when this element is focused.
    /// Native text controls use their own editor instead.
    pub fn editing_host_for_typing(
        &self,
        focused: NodeHandle,
    ) -> Result<Option<NodeHandle>, EngineError> {
        let node = self.resolve(focused)?;
        if !self.is_focusable(focused) {
            return Ok(None);
        }
        Ok(self
            .editing_root(node)
            .and_then(|root| self.page_point((root, 0)))
            .map(|point| point.node))
    }

    pub(super) fn point_is_in_editing_host(&self, host: NodeHandle, point: PagePoint) -> bool {
        self.resolve(host).is_ok_and(|root| {
            self.resolve(point.node)
                .is_ok_and(|id| self.editing_root(id) == Some(root))
        })
    }

    /// The editing host that a node is in.
    pub(super) fn editing_root_of(&self, node: NodeId) -> Option<NodeId> {
        self.editing_root(node)
    }

    /// Whether the nearest `contenteditable` on `element` or around it makes
    /// it editable, a control in an editing host included.
    pub(crate) fn is_editable_element(&self, element: NodeHandle) -> Result<bool, EngineError> {
        let mut node = self.resolve(element)?;
        while !node.is_none() {
            if let Some(editable) = editable_attribute(&self.document, node) {
                return Ok(editable);
            }
            node = self.document.node(node).parent;
        }
        Ok(false)
    }

    fn editing_root(&self, mut node: NodeId) -> Option<NodeId> {
        let mut root = None;
        while !node.is_none() {
            let data = self.document.node(node);
            if data.form_control.is_some() || data.replaced.is_some() {
                return None;
            }
            match editable_attribute(&self.document, node) {
                Some(false) => break,
                Some(true) => root = Some(node),
                None => {}
            }
            node = data.parent;
        }
        root
    }

    fn first_editing_point(&self, root: NodeId) -> Option<PagePoint> {
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            let data = self.document.node(node);
            if data.style.display == Display::None
                || data.form_control.is_some()
                || data.replaced.is_some()
                || editable_attribute(&self.document, node) == Some(false)
            {
                continue;
            }
            if data.tag == ElementTag::Text {
                if self.is_space_between_blocks(node) {
                    continue;
                }
                return self.page_point((node, 0));
            }
            let start = pending.len();
            pending.extend(authored_children(&self.document, node));
            pending[start..].reverse();
        }
        self.page_point((root, 0))
    }

    /// Whether an edit would find a place in the host. It does not while the
    /// selection starts before the host.
    pub fn editing_host_takes_edits(&mut self, host: NodeHandle) -> Result<bool, EngineError> {
        self.update()?;
        let root = self.resolve(host)?;
        let flow = self.host_flow(root, host);
        Ok(self.host_ends(&flow, root, host)?.is_some())
    }

    /// Insert committed text at the caret, replacing the host's selection.
    pub fn type_in_editing_host(
        &mut self,
        host: NodeHandle,
        text: &str,
    ) -> Result<bool, EngineError> {
        if text.is_empty() {
            return Ok(false);
        }
        self.change_editing_host(host, text, None)
    }

    /// Delete the selection or the character or word next to the host's caret.
    pub fn delete_in_editing_host(
        &mut self,
        host: NodeHandle,
        direction: TextDirection,
        unit: TextUnit,
    ) -> Result<bool, EngineError> {
        self.change_editing_host(host, "", Some((direction, unit)))
    }

    fn change_editing_host(
        &mut self,
        host: NodeHandle,
        text: &str,
        delete: Option<(TextDirection, TextUnit)>,
    ) -> Result<bool, EngineError> {
        let root = self.resolve(host)?;
        let Some(focused) = self.focused() else {
            return Ok(false);
        };
        if self.editing_host_for_typing(focused)? != Some(host) {
            return Ok(false);
        }
        self.update()?;
        let flow = self.host_flow(root, host);
        let Some([(from, anchor), (to, focus)]) = self.host_ends(&flow, root, host)? else {
            return Ok(false);
        };
        let (mut start, mut range) = if from <= to {
            (anchor, from..to)
        } else {
            (focus, to..from)
        };
        if !self.begin_behind_atom(&flow, &mut range, &mut start)? {
            return Ok(false);
        }
        let selected = !range.is_empty();
        if let Some((direction, unit)) = delete {
            if range.is_empty() {
                if direction == TextDirection::Backward && self.leave_blank_block(host, &flow)? {
                    return Ok(true);
                }
                let at = range.start;
                let forward = direction == TextDirection::Forward;
                if !forward && self.is_before_block_atom(&flow, start, at)? {
                    return Ok(false);
                }
                let toward_break = if forward {
                    flow.text[at..].starts_with('\n')
                } else {
                    flow.text[..at].ends_with('\n')
                };
                // A hard line boundary is itself a deletion, not part of the next word.
                let to = if unit == TextUnit::Word && !toward_break {
                    word_move(&flow.text, at, forward, false)
                } else if forward {
                    next_grapheme(&flow.text, at)
                } else if self.mac_editing {
                    crate::mac_editing::backspace(&flow.text, at)
                } else {
                    previous_grapheme(&flow.text, at)
                };
                let to = self.deletion_in_cell(&flow, host, start, (at, to));
                range = at.min(to)..at.max(to);
                if range.is_empty() {
                    return Ok(!forward && self.leave_line_after_table(&flow, host, start, at)?);
                }
            }
            if range.is_empty() {
                return Ok(false);
            }
        }
        let typed = !text.is_empty();
        let cut = self.cut_cells(&flow, host, &mut range, &mut start, (selected, typed))?;
        if let [table, others @ ..] = &cut.only_tables[..] {
            let gap = self.editing_gap_before(*table)?;
            self.host_edit_remove(*table)?;
            for other in others {
                self.remove_hollow_block(*other, gap.node, host)?;
            }
            self.set_page_selection(gap, gap)?;
            let edges = Some((true, true));
            let caret = self.finish_editing_deletion(root, gap.node, gap, (false, false), edges)?;
            self.set_page_selection(caret, caret)?;
            self.reveal_editing_caret()?;
            return Ok(true);
        }
        // The lines at both ends of the range, and the one that stays.
        let (first, last) = cut.lines;
        let keep = if cut.across {
            if self.is_editing_atom(self.resolve(flow.lines[first].block)?) {
                // Nothing in that cell can take the rest.
                return Ok(false);
            }
            first
        } else {
            self.kept_host_line(&flow, &mut range, &cut)?
        };
        let join = if first < last {
            Some(self.plan_host_join(&flow, &cut, keep, range.end)?)
        } else {
            None
        };
        let covered: Vec<_> = flow
            .runs
            .iter()
            .filter(|run| run.range.start < range.end && range.start < run.range.end)
            .filter(|run| !cut.takes(run))
            .collect();
        let atoms = covered
            .iter()
            .any(|run| matches!(run.kind, HostRunKind::Atom(_)));
        let removed_boundary = covered
            .iter()
            .any(|run| matches!(run.kind, HostRunKind::Join | HostRunKind::Break(_)));
        // A table that leaves can have the start in it.
        let (mut caret, mut block) = if range.is_empty() && !cut.has_tables() {
            let place = flow.places.get(&start.node);
            (start, place.map_or(host, |place| place.block))
        } else {
            let at = if keep == first {
                range.start
            } else {
                range.end
            };
            let mut point = self.host_line_caret(&flow, keep, at)?.unwrap_or(start);
            if keep != first && self.is_editing_text(point.node) {
                // The text before it is deleted.
                point.offset = 0;
            }
            (point, flow.lines[keep].block)
        };
        let mut remove = Vec::new();
        for run in covered {
            match run.kind {
                HostRunKind::Text(node) => {
                    let mut value = self.text_data(node)?.to_owned();
                    let start = range.start.saturating_sub(run.range.start);
                    let end = range.end.min(run.range.end) - run.range.start;
                    value.replace_range(start..end, "");
                    if value.is_empty() && (node != caret.node || text.is_empty()) {
                        remove.push((node, true));
                    } else {
                        self.host_edit_set_text(node, value)?;
                    }
                }
                HostRunKind::Break(node) => remove.push((node, false)),
                HostRunKind::Atom(node) => remove.push((node, true)),
                HostRunKind::Join => {}
            }
        }
        if !text.is_empty() {
            let text = if text == " "
                && flow.placeholders.contains_key(&block)
                && !self.editing_host_is_plaintext(host)?
                && self
                    .document
                    .node(self.resolve(block)?)
                    .style
                    .white_space_collapse
                    == WhiteSpaceCollapse::Collapse
            {
                "\u{a0}"
            } else {
                text
            };
            let blank = self.blank_line_break(host, caret)?;
            caret = self.insert_at_editing_caret(caret, text)?;
            if let Some(placeholder) = flow.placeholders.get(&block).copied().or(blank) {
                remove.push((placeholder, false));
            }
        }
        self.set_page_selection(caret, caret)?;
        for (node, prune) in remove {
            let mut parent = self.parent(node)?;
            self.host_edit_remove(node)?;
            while let Some(node) = parent.filter(|node| prune && *node != host) {
                if self.first_child(node)?.is_some() || self.is_editing_block(node) {
                    break;
                }
                parent = self.parent(node)?;
                self.host_edit_remove(node)?;
            }
        }
        self.remove_covered_tables(&cut, flow.lines[keep].block, host)?;
        if let Some(join) = join {
            block = self.join_host_lines(host, &flow, &join, typed)?;
            self.finish_emptied_cells(&cut, block, host)?;
            let line = &flow.lines[first];
            if typed
                && !cut.across
                && keep == first
                && range.start == line.start
                && self
                    .next_sibling(caret.node)?
                    .is_some_and(|next| self.is_editing_block(next))
            {
                // Typed in place of lines beside a block, which keeps the
                // break that a deletion would have left.
                let gap = self.editing_gap_before(caret.node)?;
                let after = PagePoint {
                    offset: gap.offset + 1,
                    ..gap
                };
                self.insert_editing_break(after, false)?;
            }
        }
        caret = self
            .page_selection()
            .map_or(caret, |selection| selection.focus);
        if cut.across
            && !cut.ends_cell
            && self.is_editing_cell(block)
            && self.first_child(block)?.is_none()
        {
            // The rest of the row gives the emptied cell its height.
            let caret = PagePoint {
                node: block,
                offset: 0,
            };
            self.set_page_selection(caret, caret)?;
            self.reveal_editing_caret()?;
            return Ok(true);
        }
        let caret = self.finish_editing_deletion(
            root,
            block,
            caret,
            (removed_boundary, atoms),
            text.is_empty().then_some((
                range.start == 0 || flow.text[..range.start].ends_with('\n'),
                !cut.joins
                    || range.end == flow.text.len()
                    || flow.text[range.end..].starts_with('\n'),
            )),
        )?;
        self.set_page_selection(caret, caret)?;
        self.reveal_editing_caret()?;
        Ok(true)
    }

    /// Read a selection confined to this host. Collapsed and external selections do not copy.
    pub fn editing_host_selection_text(
        &mut self,
        host: NodeHandle,
        copied: bool,
    ) -> Result<Option<String>, EngineError> {
        let root = self.resolve(host)?;
        let Some(selection) = self.page_selection().filter(|s| !s.is_collapsed()) else {
            return Ok(None);
        };
        if self.editing_root(self.resolve(selection.anchor.node)?) != Some(root)
            || self.editing_root(self.resolve(selection.focus.node)?) != Some(root)
        {
            return Ok(None);
        }
        Ok(Some(self.page_selection_text(copied)?))
    }

    /// Remove a selection without deleting a neighboring character when it is collapsed.
    pub fn cut_editing_host(&mut self, host: NodeHandle) -> Result<bool, EngineError> {
        if self.editing_host_selection_text(host, true)?.is_none() {
            return Ok(false);
        }
        self.change_editing_host(host, "", None)
    }

    /// Paste plain clipboard text, assigning paragraph structure in rich hosts.
    pub fn paste_in_editing_host(
        &mut self,
        host: NodeHandle,
        text: &str,
    ) -> Result<bool, EngineError> {
        if self.editing_host_is_plaintext(host)? || !text.contains('\n') {
            return self.type_in_editing_host(host, text);
        }
        self.update()?;
        let root = self.resolve(host)?;
        if !self.empty_host_selection(host, root)? {
            return Ok(false);
        }
        let mut point = self.editing_host_caret(host, root);
        let flow = self.host_flow(root, host);
        let Some(at) = flow.index(point) else {
            return Ok(false);
        };
        let block = flow.places[&point.node].block;
        let before = flow.runs.iter().any(|run| {
            run.block == block
                && run.range.start < at
                && at <= run.range.end
                && matches!(run.kind, HostRunKind::Text(_))
        });
        let before = before || !self.leads_inline_elements(point, host)?;
        let after = flow.runs.iter().any(|run| {
            run.block == block
                && run.range.start <= at
                && at < run.range.end
                && matches!(run.kind, HostRunKind::Text(_))
        });
        let lines: Vec<_> = text.split('\n').collect();
        if before && after && lines.len() == 2 && !lines[0].is_empty() {
            self.type_in_editing_host(host, lines[0])?;
            self.break_in_editing_host(host, false)?;
            self.type_in_editing_host(host, lines[1])?;
            return Ok(true);
        }
        if self.is_editing_cell(block) || self.is_between_cells(point, host) {
            // A cell is not split, and no table.
            for (index, line) in lines.iter().enumerate() {
                if index > 0 {
                    self.break_in_editing_host(host, false)?;
                }
                self.type_in_editing_host(host, line)?;
            }
            return Ok(true);
        }
        let keep_suffix_inline = block == host && after;
        let mut block = block;
        if block == host && !before {
            let gap = self.split_editing_text(point)?;
            let mut top = gap;
            while top.node != host {
                top = self.editing_gap_before(top.node)?;
            }
            let left = self.new_editing_paragraph(host, host)?;
            let children = self.child_nodes(host)?;
            self.insert_editing_node(top, left)?;
            for &child in &children[top.offset..] {
                if self
                    .document
                    .node(self.resolve(child)?)
                    .style
                    .display
                    .is_block_level()
                {
                    break;
                }
                self.host_edit_append(left, child)?;
            }
            point = self.editing_leading_point(left)?;
            block = left;
        }
        self.set_page_selection(point, point)?;
        for (index, line) in lines.iter().enumerate() {
            let formatting = self.editing_inline_chain(point, block)?;
            if !line.is_empty() {
                self.type_in_editing_host(host, line)?;
                point = self.editing_host_caret(host, root);
            }
            if index + 1 == lines.len() {
                break;
            }
            let gap = self.split_editing_text(point)?;
            let right = self.split_editing_paragraph(host, block, gap, false)?;
            let before = self.editing_child_in_paragraph(right.node, host)?;
            if index == 0
                && line.is_empty()
                && (block == host || before != block)
                && self
                    .child_nodes(block)?
                    .iter()
                    .any(|child| self.is_editing_text(*child))
            {
                let blank = self.new_editing_paragraph(host, block)?;
                self.insert_editing_node(self.editing_gap_before(before)?, blank)?;
                self.insert_editing_break(
                    PagePoint {
                        node: blank,
                        offset: 0,
                    },
                    false,
                )?;
            }
            block = before;
            point = right;
            // A pasted paragraph at the end of inline formatting inherits it
            // unless the pasted text ended with a line feed.
            if !lines[index + 1].is_empty()
                && point.node == block
                && !formatting.is_empty()
                && self.child_nodes(block)?.len() == 1
            {
                let placeholder = self.child_nodes(block)?[0];
                if self.document.node(self.resolve(placeholder)?).tag == ElementTag::Break {
                    self.host_edit_remove(placeholder)?;
                    for wrapper in formatting {
                        let shell = self.clone_authored(wrapper, false)?;
                        self.host_edit_append(point.node, shell)?;
                        point = PagePoint {
                            node: shell,
                            offset: 0,
                        };
                    }
                }
            }
            self.set_page_selection(point, point)?;
        }
        if keep_suffix_inline && block != host {
            let gap = self.editing_gap_before(block)?;
            let children = self.child_nodes(block)?;
            let mut caret = point;
            if caret.node == block {
                caret = PagePoint {
                    offset: gap.offset + caret.offset,
                    ..gap
                };
            } else if self.is_editing_text(caret.node) {
                let mut value = self.text_data(caret.node)?.to_owned();
                if caret.offset > 0 && value[caret.offset..].starts_with('\u{a0}') {
                    value.replace_range(caret.offset..caret.offset + '\u{a0}'.len_utf8(), " ");
                    self.host_edit_set_text(caret.node, value)?;
                }
            }
            for child in children {
                self.host_edit_insert_before(gap.node, child, block)?;
            }
            self.host_edit_remove(block)?;
            self.set_page_selection(caret, caret)?;
        }
        self.reveal_editing_caret()?;
        Ok(true)
    }

    fn editing_inline_chain(
        &self,
        point: PagePoint,
        block: NodeHandle,
    ) -> Result<Vec<NodeHandle>, EngineError> {
        let mut current = if self.is_editing_text(point.node) {
            self.editing_gap_before(point.node)?.node
        } else {
            point.node
        };
        let mut chain = Vec::new();
        while current != block {
            chain.push(current);
            current = self.editing_gap_before(current)?.node;
        }
        chain.reverse();
        Ok(chain)
    }

    fn editing_child_in_paragraph(
        &self,
        mut node: NodeHandle,
        host: NodeHandle,
    ) -> Result<NodeHandle, EngineError> {
        while node != host
            && !self
                .document
                .node(self.resolve(node)?)
                .style
                .display
                .is_block_level()
        {
            node = self.editing_gap_before(node)?.node;
        }
        Ok(node)
    }

    fn editing_host_caret(&self, host: NodeHandle, root: NodeId) -> PagePoint {
        self.page_selection()
            .map(|s| self.out_of_break(s.focus))
            .filter(|p| {
                self.resolve(p.node)
                    .is_ok_and(|id| self.editing_root(id) == Some(root))
            })
            .or_else(|| self.first_editing_point(root))
            .unwrap_or(PagePoint {
                node: host,
                offset: 0,
            })
    }

    /// Whether paragraph keys insert a literal line feed instead of markup.
    pub fn editing_host_is_plaintext(&self, host: NodeHandle) -> Result<bool, EngineError> {
        Ok(self
            .document
            .attribute(self.resolve(host)?, "contenteditable")
            .is_some_and(|value| value.eq_ignore_ascii_case("plaintext-only")))
    }

    /// Split the current paragraph, or insert a hard line break at the selection.
    pub fn break_in_editing_host(
        &mut self,
        host: NodeHandle,
        paragraph: bool,
    ) -> Result<bool, EngineError> {
        self.update()?;
        let root = self.resolve(host)?;
        if !self.empty_host_selection(host, root)? {
            return Ok(false);
        }
        let point = self.editing_host_caret(host, root);
        let flow = self.host_flow(root, host);
        let Some(at) = flow.index(point) else {
            return Ok(false);
        };
        let block = flow.places[&point.node].block;
        let following = flow.runs.iter().find(|run| {
            run.block == block
                && !matches!(run.kind, HostRunKind::Join)
                && run.range.start <= at
                && at < run.range.end
        });
        let preceding = flow.runs.iter().find(|run| {
            run.block == block
                && !matches!(run.kind, HostRunKind::Join)
                && run.range.start < at
                && at <= run.range.end
        });
        let plaintext = self.editing_host_is_plaintext(host)?;
        let collapse = !plaintext
            && self
                .document
                .node(self.resolve(point.node)?)
                .style
                .white_space_collapse
                == WhiteSpaceCollapse::Collapse;
        let gap = self.split_editing_text(point)?;
        let next = if let Some(child) = self.child_nodes(gap.node)?.get(gap.offset).copied() {
            Some(self.editing_leading_point(child)?)
        } else if let Some(HostRunKind::Text(node)) = following.map(|run| run.kind) {
            Some(PagePoint { node, offset: 0 })
        } else {
            None
        };
        // Enter in a table cell breaks the line, and the cell stays one.
        let caret = if !paragraph
            || plaintext
            || self.is_editing_cell(block)
            || self.is_between_cells(point, host)
        {
            self.insert_editing_break(gap, plaintext)?;
            if collapse {
                if let Some(next) = next {
                    self.preserve_editing_space(next.node, true)?;
                }
            }
            let after = PagePoint {
                offset: gap.offset + 1,
                ..gap
            };
            if following.is_none() && !flow.placeholders.contains_key(&block) {
                let placeholder = self.insert_editing_break(after, plaintext)?;
                if plaintext {
                    PagePoint {
                        node: placeholder,
                        offset: 0,
                    }
                } else {
                    after
                }
            } else {
                next.filter(|next| self.is_editing_text(next.node))
                    .unwrap_or(after)
            }
        } else {
            if collapse {
                if let Some(HostRunKind::Text(node)) = preceding.map(|run| run.kind) {
                    self.preserve_editing_space(node, false)?;
                }
                if let Some(next) = next {
                    self.preserve_editing_space(next.node, true)?;
                }
            }
            let after_break = block == host
                && preceding.is_some_and(|run| matches!(run.kind, HostRunKind::Break(_)));
            if preceding.is_none() && following.is_some() {
                self.insert_editing_paragraph_before(host, block, gap)?
            } else {
                self.split_editing_paragraph(host, block, gap, after_break)?
            }
        };
        self.set_page_selection(caret, caret)?;
        self.reveal_editing_caret()?;
        Ok(true)
    }

    fn split_editing_text(&mut self, point: PagePoint) -> Result<PagePoint, EngineError> {
        if !self.is_editing_text(point.node) {
            return Ok(point);
        }
        let gap = self.editing_gap_before(point.node)?;
        if point.offset == 0 {
            return Ok(gap);
        }
        let after = PagePoint {
            offset: gap.offset + 1,
            ..gap
        };
        let value = self.text_data(point.node)?.to_owned();
        if point.offset < value.len() {
            let (left, right) = value.split_at(point.offset);
            self.host_edit_set_text(point.node, left)?;
            let right = self.create_text(right)?;
            self.insert_editing_node(after, right)?;
        }
        Ok(after)
    }

    fn editing_gap_before(&self, node: NodeHandle) -> Result<PagePoint, EngineError> {
        let parent = self
            .parent(node)?
            .ok_or(EngineError::InvalidInput("detached caret"))?;
        let offset = self
            .child_nodes(parent)?
            .iter()
            .position(|&child| child == node)
            .ok_or(EngineError::InvalidInput("detached caret"))?;
        Ok(PagePoint {
            node: parent,
            offset,
        })
    }

    fn insert_editing_node(&mut self, gap: PagePoint, node: NodeHandle) -> Result<(), EngineError> {
        if let Some(before) = self.child_nodes(gap.node)?.get(gap.offset).copied() {
            self.host_edit_insert_before(gap.node, node, before)
        } else {
            self.host_edit_append(gap.node, node)
        }
    }

    fn insert_editing_break(
        &mut self,
        gap: PagePoint,
        plaintext: bool,
    ) -> Result<NodeHandle, EngineError> {
        let node = if plaintext {
            self.create_text("\n")?
        } else {
            self.create_native_element(ElementTag::Break)?
        };
        self.insert_editing_node(gap, node)?;
        Ok(node)
    }

    /// The first place in a node, or before it if it takes no caret itself.
    fn editing_leading_point(&self, mut node: NodeHandle) -> Result<PagePoint, EngineError> {
        if !self.has_caret_inside(self.resolve(node)?) {
            return self.editing_gap_before(node);
        }
        loop {
            let at = PagePoint { node, offset: 0 };
            let Some(child) = self.first_child(node)? else {
                return Ok(at);
            };
            let id = self.resolve(child)?;
            if self.document.node(id).tag == ElementTag::Break || !self.has_caret_inside(id) {
                return Ok(at);
            }
            node = child;
        }
    }

    fn preserve_editing_space(
        &mut self,
        node: NodeHandle,
        leading: bool,
    ) -> Result<(), EngineError> {
        if self.is_editing_text(node) {
            let mut value = self.text_data(node)?.to_owned();
            if leading && value.starts_with(' ') {
                value.replace_range(..1, "\u{a0}");
                self.host_edit_set_text(node, value)?;
            } else if !leading && value.ends_with(' ') {
                value.pop();
                value.push('\u{a0}');
                self.host_edit_set_text(node, value)?;
            }
        }
        Ok(())
    }

    fn new_editing_paragraph(
        &mut self,
        host: NodeHandle,
        block: NodeHandle,
    ) -> Result<NodeHandle, EngineError> {
        if host == block {
            self.create_native_element(ElementTag::Div)
        } else {
            self.clone_authored(block, false)
        }
    }

    fn insert_editing_paragraph_before(
        &mut self,
        host: NodeHandle,
        block: NodeHandle,
        mut gap: PagePoint,
    ) -> Result<PagePoint, EngineError> {
        // Leave the existing nodes on the right. The new empty paragraph
        // inherits the inline wrappers at the split.
        let mut chain = Vec::new();
        while gap.node != block {
            chain.push(gap.node);
            gap = self.editing_gap_before(gap.node)?;
        }
        let original = if host == block {
            *self
                .child_nodes(host)?
                .get(gap.offset)
                .ok_or(EngineError::InvalidInput("missing paragraph start"))?
        } else {
            block
        };
        let before = self.editing_gap_before(original)?;
        let blank = self.new_editing_paragraph(host, block)?;
        self.insert_editing_node(before, blank)?;
        let mut container = blank;
        for original in chain.into_iter().rev() {
            let wrapper = self.clone_authored(original, false)?;
            self.host_edit_append(container, wrapper)?;
            container = wrapper;
        }
        self.insert_editing_break(
            PagePoint {
                node: container,
                offset: 0,
            },
            false,
        )?;
        self.editing_leading_point(original)
    }

    fn split_editing_paragraph(
        &mut self,
        host: NodeHandle,
        block: NodeHandle,
        mut gap: PagePoint,
        after_break: bool,
    ) -> Result<PagePoint, EngineError> {
        // Move the suffix up through the inline ancestors, preserving their
        // formatting without duplicating the children that remain on the left.
        let mut tail = None;
        while gap.node != block {
            let before = self.editing_gap_before(gap.node)?;
            if gap.offset == 0 && tail.is_none() {
                gap = before;
                continue;
            }
            let children = self.child_nodes(gap.node)?;
            if tail.is_some() || gap.offset < children.len() {
                let shell = self.clone_authored(gap.node, false)?;
                if let Some(child) = tail.take() {
                    self.host_edit_append(shell, child)?;
                }
                for &child in &children[gap.offset..] {
                    self.host_edit_append(shell, child)?;
                }
                tail = Some(shell);
            }
            gap = PagePoint {
                offset: before.offset + 1,
                ..before
            };
        }
        let right = self.new_editing_paragraph(host, block)?;
        if let Some(tail) = tail {
            self.host_edit_append(right, tail)?;
        }
        let children = self.child_nodes(block)?;
        for &child in &children[gap.offset..] {
            if block == host
                && self
                    .document
                    .node(self.resolve(child)?)
                    .style
                    .display
                    .is_block_level()
            {
                break;
            }
            self.host_edit_append(right, child)?;
        }
        if block == host {
            if children.is_empty() {
                let left = self.new_editing_paragraph(host, host)?;
                self.host_edit_append(host, left)?;
                self.insert_editing_break(
                    PagePoint {
                        node: left,
                        offset: 0,
                    },
                    false,
                )?;
                gap.offset += 1;
            } else if after_break {
                self.insert_editing_break(gap, false)?;
                gap.offset += 1;
            }
            self.insert_editing_node(gap, right)?;
        } else {
            let before = self.editing_gap_before(block)?;
            self.insert_editing_node(
                PagePoint {
                    offset: before.offset + 1,
                    ..before
                },
                right,
            )?;
        }
        for paragraph in [block, right] {
            if self.child_nodes(paragraph)?.is_empty() {
                self.insert_editing_break(
                    PagePoint {
                        node: paragraph,
                        offset: 0,
                    },
                    false,
                )?;
            }
        }
        self.editing_leading_point(right)
    }

    fn insert_at_editing_caret(
        &mut self,
        caret: PagePoint,
        text: &str,
    ) -> Result<PagePoint, EngineError> {
        if self.is_editing_text(caret.node) {
            let mut value = self.text_data(caret.node)?.to_owned();
            value.insert_str(caret.offset, text);
            self.host_edit_set_text(caret.node, value)?;
            Ok(PagePoint {
                offset: caret.offset + text.len(),
                ..caret
            })
        } else {
            let child = self.create_text(text)?;
            if let Some(before) = self.child_nodes(caret.node)?.get(caret.offset) {
                self.host_edit_insert_before(caret.node, child, *before)?;
            } else {
                self.host_edit_append(caret.node, child)?;
            }
            Ok(PagePoint {
                node: child,
                offset: text.len(),
            })
        }
    }

    fn is_editing_text(&self, node: NodeHandle) -> bool {
        self.resolve(node)
            .is_ok_and(|id| self.document.node(id).tag == ElementTag::Text)
    }

    fn finish_editing_deletion(
        &mut self,
        root: NodeId,
        block: NodeHandle,
        mut caret: PagePoint,
        (removed_boundary, removed_atoms): (bool, bool),
        deletion_edges: Option<(bool, bool)>,
    ) -> Result<PagePoint, EngineError> {
        if self.is_editing_atom(self.resolve(block)?) {
            return if self.holds_editing_node(block, caret.node) {
                self.editing_gap_before(block)
            } else {
                Ok(caret)
            };
        }
        if self.first_child(block)?.is_none() {
            return self.fill_emptied_block(root, block, removed_atoms);
        }
        let host = self.page_point((root, 0)).map_or(block, |point| point.node);
        if deletion_edges.is_some() && self.host_line_is_empty(host, caret)? {
            // Only the text beside a block was in the line.
            self.insert_editing_break(caret, false)?;
            return Ok(caret);
        }
        if !self.is_editing_text(caret.node) {
            let children = self.child_nodes(caret.node)?;
            let mut following = children.get(caret.offset).copied();
            while let Some(node) = following {
                let id = self.resolve(node)?;
                let hidden = self.document.node(id).style.display == Display::None;
                if self.editing_root(id) != Some(root) || hidden && !self.is_editing_text(node) {
                    break;
                }
                if self.is_editing_text(node) {
                    caret = PagePoint { node, offset: 0 };
                    break;
                }
                following = self.first_child(node)?;
            }
        }
        if !self.is_editing_text(caret.node) {
            return Ok(caret);
        }
        if removed_boundary && caret.offset == self.text_data(caret.node)?.len() {
            // Removing a break or block boundary can make two text siblings
            // adjacent. Keep the caret at their seam.
            if let Some(next) = self
                .next_sibling(caret.node)?
                .filter(|node| self.is_editing_text(*node))
            {
                let joined = format!("{}{}", self.text_data(caret.node)?, self.text_data(next)?);
                self.host_edit_set_text(caret.node, joined)?;
                self.host_edit_remove(next)?;
            }
        }
        if removed_boundary && caret.offset == 0 {
            if let Some(before) = self
                .previous_sibling(caret.node)?
                .filter(|node| self.is_editing_text(*node))
            {
                let left = self.text_data(before)?.to_owned();
                let joined = format!("{left}{}", self.text_data(caret.node)?);
                self.host_edit_set_text(before, joined)?;
                self.host_edit_remove(caret.node)?;
                caret = PagePoint {
                    node: before,
                    offset: left.len(),
                };
            }
        }
        let id = self.resolve(caret.node)?;
        if let Some((at_start, at_end)) = deletion_edges.filter(|_| {
            self.document.node(id).style.white_space_collapse == WhiteSpaceCollapse::Collapse
                && self
                    .document
                    .attribute(root, "contenteditable")
                    .is_none_or(|value| !value.eq_ignore_ascii_case("plaintext-only"))
        }) {
            // Preserve a space exposed by deletion when normal whitespace
            // collapsing would trim it or merge it with its new neighbor.
            let mut value = self.text_data(caret.node)?.to_owned();
            let (left, right) = value.split_at(caret.offset);
            if left.ends_with(' ') && (right.starts_with(' ') || (right.is_empty() && at_end)) {
                value.replace_range(caret.offset - 1..caret.offset, "\u{a0}");
                caret.offset += 1;
                self.host_edit_set_text(caret.node, value)?;
            } else if at_start && caret.offset == 0 && right.starts_with(' ') {
                value.replace_range(..1, "\u{a0}");
                self.host_edit_set_text(caret.node, value)?;
            }
        }
        Ok(caret)
    }
}

/// The authored text of one host, with explicit and structural hard breaks.
/// An inline boundary costs nothing, and content that can't be edited or that
/// is no text is one character.
#[derive(Default)]
struct HostFlow {
    text: String,
    runs: Vec<HostRun>,
    places: HashMap<NodeHandle, HostPlace>,
    /// The `<br>` that alone gives a block its line.
    placeholders: HashMap<NodeHandle, NodeHandle>,
    /// The blocks' own lines. A hard break inside one starts no other.
    lines: Vec<HostLine>,
    /// White space of the source between two blocks, with the line before it.
    gaps: Vec<(usize, NodeHandle)>,
}

struct HostLine {
    start: usize,
    block: NodeHandle,
    /// The nodes that make the line: children of the block, or of an inline
    /// element that has other lines too.
    nodes: Vec<NodeHandle>,
}

struct HostPlace {
    block: NodeHandle,
    offsets: Vec<usize>,
    text: bool,
}

struct HostRun {
    range: Range<usize>,
    block: NodeHandle,
    kind: HostRunKind,
}

#[derive(Clone, Copy)]
enum HostRunKind {
    Text(NodeHandle),
    Break(NodeHandle),
    /// An image, a control or a noneditable element inside a line.
    Atom(NodeHandle),
    /// Between two lines.
    Join,
}

impl HostFlow {
    fn push(&mut self, block: NodeHandle, kind: HostRunKind, text: &str) {
        let start = self.text.len();
        self.text.push_str(text);
        self.runs.push(HostRun {
            range: start..self.text.len(),
            block,
            kind,
        });
    }

    fn begin_block(&mut self, block: NodeHandle) {
        match self.lines.last().map(|line| line.block) {
            Some(previous) if previous == block => return,
            Some(previous) => self.push(previous, HostRunKind::Join, "\n"),
            None => {}
        }
        self.lines.push(HostLine {
            start: self.text.len(),
            block,
            nodes: Vec::new(),
        });
    }

    /// The place where a line's text ends.
    fn line_end(&self, line: usize) -> usize {
        let next = self.lines.get(line + 1);
        next.map_or(self.text.len(), |next| next.start - 1)
    }

    /// Whether the subtree has a line of its own.
    fn walk(&mut self, engine: &Engine, id: NodeId, block: NodeHandle) -> bool {
        let Some(PagePoint { node, .. }) = engine.page_point((id, 0)) else {
            return false;
        };
        let data = engine.document.node(id);
        if data.tag != ElementTag::Text && data.style.display == Display::None {
            return false;
        }
        let own_line = !matches!(data.tag, ElementTag::Text | ElementTag::Break)
            && has_own_lines(data.style.display);
        if engine.is_editing_atom(id) {
            if own_line {
                self.begin_block(node);
            } else {
                self.begin_block(block);
                self.push(block, HostRunKind::Atom(node), "\u{fffc}");
            }
            return own_line;
        }
        if data.tag == ElementTag::Text {
            let source = data.text.as_deref().unwrap_or_default();
            let start = self.text.len();
            if engine.is_space_between_blocks(id) {
                if let Some(before) = self.lines.len().checked_sub(1) {
                    self.gaps.push((before, node));
                }
                self.places.insert(
                    node,
                    HostPlace {
                        block,
                        offsets: vec![start; source.len() + 1],
                        text: false,
                    },
                );
                return false;
            }
            self.begin_block(block);
            self.places.insert(
                node,
                HostPlace {
                    block,
                    offsets: vec![self.text.len()],
                    text: true,
                },
            );
            self.push(block, HostRunKind::Text(node), source);
            return false;
        }
        let block = if own_line { node } else { block };
        let entered = self.lines.len();
        let children: Vec<_> = authored_children(&engine.document, id).collect();
        if data.tag == ElementTag::Break {
            if self.placeholders.get(&block) == Some(&node) {
                return false;
            }
            self.begin_block(block);
            self.push(block, HostRunKind::Break(node), "\n");
        }
        if own_line {
            let placeholder = engine
                .only_break(id)
                .and_then(|only| engine.page_point((only, 0)));
            if let Some(point) = placeholder {
                self.placeholders.insert(block, point.node);
            }
            if placeholder.is_some() || children.is_empty() {
                self.begin_block(block);
            }
        }
        let mut offsets = vec![self.text.len()];
        let mut has_lines = own_line;
        for child in children {
            let lines = self.lines.len();
            let parts = self.lines.last().map_or(0, |line| line.nodes.len());
            if self.walk(engine, child, block) {
                has_lines = true;
            } else if !engine.is_space_between_blocks(child) {
                // The child is one part of the line, with what is in it.
                let same_line = self.lines.len() == lines;
                if let Some(line) = self.lines.last_mut().filter(|line| line.block == block) {
                    line.nodes.truncate(if same_line { parts } else { 0 });
                    line.nodes
                        .extend(engine.page_point((child, 0)).map(|point| point.node));
                }
            }
            offsets.push(self.text.len());
        }
        // A point at the start of a block is after the incoming separator.
        if let Some(line) = self.lines.get(entered).filter(|_| own_line) {
            offsets[0] = offsets[0].max(line.start);
        }
        self.places.insert(
            node,
            HostPlace {
                block,
                offsets,
                text: false,
            },
        );
        has_lines
    }

    fn index(&self, point: PagePoint) -> Option<usize> {
        let place = self.places.get(&point.node)?;
        if place.text {
            Some(place.offsets[0] + point.offset)
        } else {
            place.offsets.get(point.offset).copied()
        }
    }

    /// The line that holds a place in the text.
    fn line_at(&self, at: usize) -> usize {
        self.lines
            .partition_point(|line| line.start <= at)
            .saturating_sub(1)
    }

    /// The place in a line's text nodes, after the one that ends there.
    fn text_point(&self, line: usize, at: usize) -> Option<PagePoint> {
        let from = self.lines.get(line)?.start;
        let to = self
            .lines
            .get(line + 1)
            .map_or(usize::MAX, |next| next.start);
        self.runs.iter().find_map(|run| match run.kind {
            HostRunKind::Text(node)
                if (from..to).contains(&run.range.start)
                    && run.range.start <= at
                    && at <= run.range.end =>
            {
                Some(PagePoint {
                    node,
                    offset: at - run.range.start,
                })
            }
            _ => None,
        })
    }
}
