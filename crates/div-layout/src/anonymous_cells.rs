//! The anonymous cells of a table with children that are no parts of one.

use std::collections::HashMap;

use div_dom::{Document, ElementTag, NodeData, NodeId};
use div_style::{ComputedStyle, Display, Overflow};

use crate::layout_context::{next_context_id, LayoutBoxRole, LayoutDocument};
use crate::table::{group_is_one_cell, is_space_between_parts, row_is_one_cell};
use crate::{Fragment, FragmentBoxOwnership};

/// A table in which every run of children that are no table parts is in one
/// anonymous cell (CSS 2.2, section 17.2.1, "Generate missing child
/// wrappers"): the children of the table itself, of its row groups and of its
/// rows. Table layout then sees the cell as one child.
///
/// A box on its own stands for the cell around it, and so does a row or a row
/// group without any part among its children. Table layout knows both, and
/// they get no cell here.
pub(crate) struct AnonymousCellsContext<'a> {
    source: &'a dyn LayoutDocument,
    table: NodeId,
    /// The children of the boxes that hold a cell.
    children: HashMap<NodeId, Vec<NodeId>>,
    cells: HashMap<NodeId, AnonymousCell>,
    id: u64,
}

struct AnonymousCell {
    data: NodeData,
    contents: Vec<NodeId>,
}

impl<'a> AnonymousCellsContext<'a> {
    /// The context `table` needs, or none if it has no such run.
    pub(crate) fn new(source: &'a dyn LayoutDocument, table: NodeId) -> Option<Self> {
        #[cfg(test)]
        tests::TABLES.set(tests::TABLES.get() + 1);
        let mut context = Self {
            source,
            table,
            children: HashMap::new(),
            cells: HashMap::new(),
            id: 0,
        };
        context.visit(table);
        if context.cells.is_empty() {
            return None;
        }
        context.id = next_context_id();
        Some(context)
    }

    /// Wraps the runs among the children of `parent` and of the rows, row
    /// groups and `display: contents` elements in it.
    fn visit(&mut self, parent: NodeId) {
        let source = self.source;
        let mut improper = 0;
        for child in source.children(parent) {
            improper += improper_boxes(source, child).unwrap_or(0);
            let display = source.node(child).style.display;
            let holds_parts = match display {
                Display::TableRowGroup | Display::TableHeaderGroup | Display::TableFooterGroup => {
                    !group_is_one_cell(source, child)
                }
                Display::TableRow => !row_is_one_cell(source, child),
                Display::Contents => improper_boxes(source, child).is_none(),
                _ => false,
            };
            if holds_parts {
                self.visit(child);
            }
        }
        if improper < 2 {
            return;
        }

        let mut children = Vec::new();
        let mut run = Vec::new();
        let mut boxes = 0;
        for child in source.children(parent) {
            match improper_boxes(source, child) {
                Some(count) => {
                    run.push(child);
                    boxes += count;
                }
                None => {
                    self.finish_run(parent, &mut run, &mut boxes, &mut children);
                    children.push(child);
                }
            }
        }
        self.finish_run(parent, &mut run, &mut boxes, &mut children);
        self.children.insert(parent, children);
    }

    /// Adds `run`, which makes `boxes` boxes, to `children`: in a cell, if it
    /// is more than one. White space at its ends stays outside.
    fn finish_run(
        &mut self,
        parent: NodeId,
        run: &mut Vec<NodeId>,
        boxes: &mut usize,
        children: &mut Vec<NodeId>,
    ) {
        let nodes = std::mem::take(run);
        if std::mem::take(boxes) < 2 {
            children.extend(nodes);
            return;
        }
        let makes_box = |&node: &NodeId| improper_boxes(self.source, node) != Some(0);
        let first = nodes.iter().position(makes_box).unwrap_or(0);
        let end = nodes.iter().rposition(makes_box).unwrap_or(first) + 1;
        let mut data = self.source.node(parent).clone();
        data.style = ComputedStyle::for_anonymous_box(&data.style)
            .derive(|cell| cell.display = Display::TableCell);
        data.tag = ElementTag::Div;
        data.parent = parent;
        data.pseudo_kind = None;
        data.form_control = None;
        data.replaced = None;
        data.attributes = Default::default();
        let id = nodes[first].anonymous_box();
        children.extend(&nodes[..first]);
        children.push(id);
        children.extend(&nodes[end..]);
        let contents = nodes[first..end].to_vec();
        self.cells.insert(id, AnonymousCell { data, contents });
    }

    fn cell(&self, node: NodeId) -> Option<&AnonymousCell> {
        is_anonymous(self.source, node)
            .then(|| self.cells.get(&node))
            .flatten()
    }
}

/// How many boxes `node` makes in a table, a row group or a row that have to
/// be in a cell, or none if it is a part of the table or holds one.
fn improper_boxes(doc: &dyn LayoutDocument, node: NodeId) -> Option<usize> {
    let display = doc.node(node).style.display;
    if display == Display::None || is_space_between_parts(doc, node) {
        return Some(0);
    }
    if display == Display::Contents {
        return doc
            .children(node)
            .try_fold(0, |boxes, child| Some(boxes + improper_boxes(doc, child)?));
    }
    (!display.is_table_part()).then_some(1)
}

/// Whether `node` is a box that only one layout knows, and no document.
fn is_anonymous(doc: &dyn LayoutDocument, node: NodeId) -> bool {
    !node.is_none() && node.index() >= doc.source_document().node_count()
}

/// Makes the fragment of an anonymous cell a helper of the table's: outside
/// this layout nothing knows the cell.
pub(crate) fn forget_anonymous_cell(
    doc: &dyn LayoutDocument,
    cell: NodeId,
    fragment: &mut Fragment,
) {
    if !is_anonymous(doc, cell) || !(fragment.node_id == cell || fragment.node_id.is_none()) {
        return;
    }
    if fragment.node_id == cell {
        fragment.node_id = NodeId::NONE;
        fragment.box_ownership = FragmentBoxOwnership::LayoutHelper;
        fragment.skip_box_decoration = true;
    }
    for child in &mut fragment.children {
        forget_anonymous_cell(doc, cell, child);
    }
}

impl LayoutDocument for AnonymousCellsContext<'_> {
    fn source_document(&self) -> &Document {
        self.source.source_document()
    }
    fn context_id(&self) -> u64 {
        self.id
    }
    fn lays_out_like_document(&self, node: NodeId) -> bool {
        // Only lists of children differ here, and a box reads its own list and
        // the style of its parent. Without the results of the document, each
        // table inside another one would double the work.
        node != self.table
            && self.cell(node).is_none()
            && !self.children.contains_key(&node)
            && self.source.lays_out_like_document(node)
    }
    fn node(&self, node: NodeId) -> &NodeData {
        match self.cell(node) {
            Some(cell) => &cell.data,
            None => self.source.node(node),
        }
    }
    fn excluded_children(&self) -> &[NodeId] {
        self.source.excluded_children()
    }
    fn child_list(&self, parent: NodeId) -> Option<&[NodeId]> {
        if let Some(cell) = self.cell(parent) {
            return Some(&cell.contents);
        }
        match self.children.get(&parent) {
            Some(children) => Some(children),
            None => self.source.child_list(parent),
        }
    }
    fn used_overflow_pair(&self, node: NodeId) -> (Overflow, Overflow) {
        match self.cell(node) {
            Some(_) => (Overflow::Visible, Overflow::Visible),
            None => self.source.used_overflow_pair(node),
        }
    }
    fn attribute(&self, node: NodeId, name: &str) -> Option<&str> {
        match self.cell(node) {
            Some(_) => None,
            None => self.source.attribute(node, name),
        }
    }
    fn layout_box_role(&self, node: NodeId) -> LayoutBoxRole {
        match self.cell(node) {
            Some(_) => LayoutBoxRole::Authored,
            None => self.source.layout_box_role(node),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ConstraintSpace;
    use div_geometry::LayoutUnit;
    use div_style::Length;

    thread_local! {
        /// How often a table was looked over for children without a cell.
        pub(super) static TABLES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    #[test]
    fn tables_inside_each_other_cost_linear_work() {
        let looked_at = |depth: usize| {
            let mut doc = Document::new();
            let mut parent = doc.root();
            for _ in 0..depth {
                let table = doc.create_node(ElementTag::Div);
                doc.append_child(parent, table);
                doc.update_resolved_style(table, |style| style.display = Display::Table);
                let block = doc.create_node(ElementTag::Div);
                doc.append_child(table, block);
                doc.update_resolved_style(block, |style| {
                    style.display = Display::Block;
                    style.width = Length::px(10.0);
                    style.height = Length::px(3.0);
                });
                parent = table;
            }
            let last = doc.create_node(ElementTag::Div);
            doc.append_child(parent, last);
            doc.update_resolved_style(last, |style| style.display = Display::Block);
            let size = LayoutUnit::from_i32(400);
            let space = ConstraintSpace::for_root(size, size);
            TABLES.set(0);
            crate::block::block_layout(&doc, doc.root(), &space);
            TABLES.get()
        };
        let (four, twelve) = (looked_at(4), looked_at(12));
        assert!(
            four > 0 && twelve <= 4 * four,
            "{four} for 4, {twelve} for 12"
        );
    }
}
