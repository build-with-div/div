//! Read-only layout boxes over the application's retained native document.
//!
//! Anonymous formatting boxes have layout style and child membership without
//! creating, cloning or mutating semantic DOM nodes. Public algorithm entries
//! retain their Document signatures; internal algorithms share this context.
use div_dom::{Document, ElementTag, NodeData, NodeId};
use div_style::{ComputedStyle, Display, Overflow};
use div_text::{Font, FontCollection, FontDescription};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LayoutBoxRole {
    Authored,
    FieldsetContent,
}

pub(crate) struct LayoutChildren<'a> {
    document: &'a Document,
    next: NodeId,
    excluded: &'a [NodeId],
    listed: Option<std::slice::Iter<'a, NodeId>>,
}
impl Iterator for LayoutChildren<'_> {
    type Item = NodeId;
    fn next(&mut self) -> Option<NodeId> {
        if let Some(listed) = &mut self.listed {
            return listed.find(|node| !self.excluded.contains(node)).copied();
        }
        while !self.next.is_none() {
            let node = self.next;
            self.next = self.document.node(node).next_sibling;
            if !self.excluded.contains(&node) {
                return Some(node);
            }
        }
        None
    }
}

pub(crate) trait LayoutDocument {
    fn source_document(&self) -> &Document;
    /// Tells this view of the document from every other one: 0 for the
    /// document itself, and a new number for each context that overrides
    /// styles or children.
    fn context_id(&self) -> u64 {
        0
    }
    /// Whether this view and the document itself give `node` the same
    /// layout results, so that they can be kept for both.
    fn lays_out_like_document(&self, node: NodeId) -> bool;
    fn node(&self, id: NodeId) -> &NodeData {
        self.source_document().node(id)
    }
    fn excluded_children(&self) -> &[NodeId] {
        &[]
    }
    /// The children of a box whose list of children is not the document's.
    fn child_list(&self, _parent: NodeId) -> Option<&[NodeId]> {
        None
    }
    fn children(&self, parent: NodeId) -> LayoutChildren<'_> {
        let source = self.source_document();
        let listed = self.child_list(parent);
        LayoutChildren {
            document: source,
            next: match listed {
                Some(_) => NodeId::NONE,
                None => source.node(parent).first_child,
            },
            excluded: self.excluded_children(),
            listed: listed.map(|children| children.iter()),
        }
    }
    fn used_overflow_pair(&self, node: NodeId) -> (Overflow, Overflow) {
        crate::used_overflow_pair(self.source_document(), node)
    }
    fn layout_box_role(&self, _node: NodeId) -> LayoutBoxRole {
        LayoutBoxRole::Authored
    }
    fn anonymous_absolute_container(&self, node: NodeId) -> bool {
        self.layout_box_role(node) == LayoutBoxRole::FieldsetContent && {
            let style = &self.source_document().node(node).style;
            style.position.is_positioned()
                || style.has_transform_containing_block()
                || style.has_layout_containment()
        }
    }
    fn anonymous_fixed_container(&self, node: NodeId) -> bool {
        self.layout_box_role(node) == LayoutBoxRole::FieldsetContent && {
            let style = &self.source_document().node(node).style;
            style.has_transform_containing_block() || style.has_layout_containment()
        }
    }
    fn root(&self) -> NodeId {
        self.source_document().root()
    }
    fn attribute(&self, node: NodeId, name: &str) -> Option<&str> {
        self.source_document().attribute(node, name)
    }
    fn document_element(&self) -> Option<NodeId> {
        self.source_document().document_element()
    }
    fn body_element(&self) -> Option<NodeId> {
        self.source_document().body_element()
    }
    fn body_overflow_is_propagated(&self) -> bool {
        self.source_document().body_overflow_is_propagated()
    }
    fn fieldset_rendered_legend(&self, node: NodeId) -> Option<NodeId> {
        // An anonymous box is no fieldset, and no node of the document.
        if self.layout_box_role(node) == LayoutBoxRole::FieldsetContent
            || self.node(node).tag != ElementTag::Fieldset
        {
            None
        } else {
            self.source_document().fieldset_rendered_legend(node)
        }
    }
    fn font_collection(&self) -> &Arc<FontCollection> {
        self.source_document().font_collection()
    }
    fn resolve_font(&self, description: FontDescription) -> Font {
        self.source_document().resolve_font(description)
    }
    /// A size in CSS pixels that no style holds, in this layout's units.
    fn zoomed(&self, css_pixels: f32) -> f32 {
        self.source_document().zoomed(css_pixels)
    }
    fn find_anchor_named(&self, name: &str) -> Option<NodeId> {
        self.source_document().find_anchor_named(name)
    }
}
impl LayoutDocument for Document {
    fn source_document(&self) -> &Document {
        self
    }
    fn lays_out_like_document(&self, _node: NodeId) -> bool {
        true
    }
}

/// Whether `node`, laid out through a context that overrides `overridden`,
/// gives the result it has in the document. A box can read the box it is a
/// child of; from further up it reads only the column properties of its
/// ancestors, besides the space it is given.
fn is_below_override(
    source: &dyn LayoutDocument,
    overridden: NodeId,
    data: &NodeData,
    node: NodeId,
) -> bool {
    let columns = |style| crate::multicol::ColumnLayoutAlgorithm::from_style(style).is_some();
    node != overridden
        && source.node(node).parent != overridden
        && !columns(&data.style)
        && !columns(&source.node(overridden).style)
        && source.lays_out_like_document(node)
}

/// A number no other context made on any thread has.
pub(crate) fn next_context_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// A single layout-style substitution; semantic tree storage stays borrowed.
/// Flex measurement and anonymous content use the same read-only operation.
pub(crate) struct NodeStyleContext<'a> {
    source: &'a dyn LayoutDocument,
    node: NodeId,
    data: NodeData,
    id: u64,
}
impl<'a> NodeStyleContext<'a> {
    pub(crate) fn new(source: &'a dyn LayoutDocument, node: NodeId, style: ComputedStyle) -> Self {
        let mut data = source.node(node).clone();
        data.style = style;
        Self {
            source,
            node,
            data,
            id: next_context_id(),
        }
    }
}
impl LayoutDocument for NodeStyleContext<'_> {
    fn source_document(&self) -> &Document {
        self.source.source_document()
    }
    fn context_id(&self) -> u64 {
        self.id
    }
    fn lays_out_like_document(&self, node: NodeId) -> bool {
        is_below_override(self.source, self.node, &self.data, node)
    }
    fn node(&self, node: NodeId) -> &NodeData {
        if node == self.node {
            &self.data
        } else {
            self.source.node(node)
        }
    }
    fn excluded_children(&self) -> &[NodeId] {
        self.source.excluded_children()
    }
    fn child_list(&self, parent: NodeId) -> Option<&[NodeId]> {
        self.source.child_list(parent)
    }
    fn used_overflow_pair(&self, node: NodeId) -> (Overflow, Overflow) {
        self.source.used_overflow_pair(node)
    }
    fn attribute(&self, node: NodeId, name: &str) -> Option<&str> {
        self.source.attribute(node, name)
    }
    fn layout_box_role(&self, node: NodeId) -> LayoutBoxRole {
        self.source.layout_box_role(node)
    }
}

/// The anonymous fieldset content is a layout box, not another element.
/// Its source NodeId identifies authored style/state only; ownership is retained
/// explicitly on the resulting fragment. The rendered legend is a sibling.
pub(crate) struct FieldsetContentContext<'a> {
    source: &'a dyn LayoutDocument,
    owner: NodeId,
    data: NodeData,
    excluded: Vec<NodeId>,
    id: u64,
}
impl<'a> FieldsetContentContext<'a> {
    pub(crate) fn new(
        source: &'a dyn LayoutDocument,
        owner: NodeId,
        style: ComputedStyle,
        legend: Option<NodeId>,
    ) -> Self {
        let mut data = source.node(owner).clone();
        data.style = style;
        // A generic formatting box uses the shared block/flex/grid algorithms,
        // while semantic operations continue to use source_document().
        data.tag = ElementTag::Div;
        data.form_control = None;
        data.replaced = None;
        let mut excluded = source.excluded_children().to_vec();
        if let Some(legend) = legend {
            excluded.push(legend);
        }
        Self {
            source,
            owner,
            data,
            excluded,
            id: next_context_id(),
        }
    }
}
impl LayoutDocument for FieldsetContentContext<'_> {
    fn source_document(&self) -> &Document {
        self.source.source_document()
    }
    fn context_id(&self) -> u64 {
        self.id
    }
    fn lays_out_like_document(&self, node: NodeId) -> bool {
        is_below_override(self.source, self.owner, &self.data, node)
    }
    fn node(&self, node: NodeId) -> &NodeData {
        if node == self.owner {
            &self.data
        } else {
            self.source.node(node)
        }
    }
    fn excluded_children(&self) -> &[NodeId] {
        &self.excluded
    }
    fn child_list(&self, parent: NodeId) -> Option<&[NodeId]> {
        self.source.child_list(parent)
    }
    fn used_overflow_pair(&self, node: NodeId) -> (Overflow, Overflow) {
        self.source.used_overflow_pair(node)
    }
    fn attribute(&self, node: NodeId, name: &str) -> Option<&str> {
        self.source.attribute(node, name)
    }
    fn layout_box_role(&self, node: NodeId) -> LayoutBoxRole {
        if node == self.owner {
            LayoutBoxRole::FieldsetContent
        } else {
            self.source.layout_box_role(node)
        }
    }
}

/// A block container whose children include parts of a table: each run of
/// them is in an anonymous table (CSS Tables 3, section 2.2, "Generate
/// missing parents"), which the layouts then see as one child.
pub(crate) struct AnonymousTablesContext<'a> {
    source: &'a dyn LayoutDocument,
    container: NodeId,
    children: Vec<NodeId>,
    tables: Vec<AnonymousTable>,
    id: u64,
}
struct AnonymousTable {
    id: NodeId,
    data: NodeData,
    parts: Vec<NodeId>,
}
impl<'a> AnonymousTablesContext<'a> {
    /// The context `container` needs, unless it is no block container, has
    /// no part of a table among its children, or is in its context already.
    pub(crate) fn new(source: &'a dyn LayoutDocument, container: NodeId) -> Option<Self> {
        let data = source.node(container);
        let is_part = |node: NodeId| {
            let node = source.node(node);
            node.tag != ElementTag::Text
                && node.style.display.is_table_part()
                && node.style.float == div_style::Float::None
                && !node.style.position.is_absolutely_positioned()
        };
        if !matches!(
            data.style.display,
            Display::Block
                | Display::InlineBlock
                | Display::FlowRoot
                | Display::ListItem
                | Display::TableCell
                | Display::TableCaption
        ) || data.tag == ElementTag::Text
            || crate::multicol::ColumnLayoutAlgorithm::from_style(&data.style).is_some()
            || source.child_list(container).is_some()
            || !source.children(container).any(is_part)
        {
            return None;
        }
        let mut style = None;
        let mut tables: Vec<AnonymousTable> = Vec::new();
        let mut children = Vec::new();
        // Children after a part, that go in its table if another part follows.
        let mut between = Vec::new();
        let mut in_table = false;
        for child in source.children(container) {
            let has_no_box = source.node(child).style.display == Display::None
                || crate::table::is_space_between_parts(source, child);
            if is_part(child) {
                if !in_table {
                    let style = style.get_or_insert_with(|| {
                        ComputedStyle::for_anonymous_box(&data.style).derive(|table| {
                            table.display = Display::Table;
                            table.border_spacing = data.style.border_spacing.clone();
                        })
                    });
                    let mut data = data.clone();
                    data.style = style.clone();
                    data.tag = ElementTag::Div;
                    data.parent = container;
                    data.pseudo_kind = None;
                    data.form_control = None;
                    data.replaced = None;
                    data.attributes = Default::default();
                    children.append(&mut between);
                    children.push(child.anonymous_box());
                    tables.push(AnonymousTable {
                        id: child.anonymous_box(),
                        data,
                        parts: Vec::new(),
                    });
                    in_table = true;
                }
                let table = tables.last_mut().expect("the run's table");
                table.parts.append(&mut between);
                table.parts.push(child);
            } else {
                between.push(child);
                in_table &= has_no_box;
            }
        }
        children.append(&mut between);
        Some(Self {
            source,
            container,
            children,
            tables,
            id: next_context_id(),
        })
    }

    fn table(&self, id: NodeId) -> Option<&AnonymousTable> {
        self.tables.iter().find(|table| table.id == id)
    }

    /// Give the tables' fragments the container's identity, as helpers that
    /// draw no box: outside this layout nothing knows the tables.
    pub(crate) fn name_fragments(&self, fragment: &mut crate::Fragment) {
        let known = |node: &mut NodeId| {
            if self.table(*node).is_some() {
                *node = self.container;
            }
        };
        for candidate in &mut fragment.oof_candidates {
            known(&mut candidate.containing_block_node);
        }
        for child in &mut fragment.children {
            let is_table = self.table(child.node_id).is_some();
            if is_table {
                child.node_id = self.container;
                child.box_ownership = crate::FragmentBoxOwnership::LayoutHelper;
                child.skip_box_decoration = true;
            }
            if is_table || child.node_id.is_none() || child.node_id == self.container {
                self.name_fragments(child);
            }
        }
    }
}
impl LayoutDocument for AnonymousTablesContext<'_> {
    fn source_document(&self) -> &Document {
        self.source.source_document()
    }
    fn context_id(&self) -> u64 {
        self.id
    }
    fn lays_out_like_document(&self, node: NodeId) -> bool {
        // Only lists of children differ here, and a box reads its own list and
        // the style of its parent. Without the results of the document, each
        // cell inside another one would double the work.
        node != self.container
            && self.table(node).is_none()
            && self.source.lays_out_like_document(node)
    }
    fn node(&self, node: NodeId) -> &NodeData {
        match self.table(node) {
            Some(table) => &table.data,
            None => self.source.node(node),
        }
    }
    fn excluded_children(&self) -> &[NodeId] {
        self.source.excluded_children()
    }
    fn child_list(&self, parent: NodeId) -> Option<&[NodeId]> {
        if parent == self.container {
            return Some(&self.children);
        }
        match self.table(parent) {
            Some(table) => Some(&table.parts),
            None => self.source.child_list(parent),
        }
    }
    fn used_overflow_pair(&self, node: NodeId) -> (Overflow, Overflow) {
        match self.table(node) {
            Some(_) => (Overflow::Visible, Overflow::Visible),
            None => self.source.used_overflow_pair(node),
        }
    }
    fn attribute(&self, node: NodeId, name: &str) -> Option<&str> {
        match self.table(node) {
            Some(_) => None,
            None => self.source.attribute(node, name),
        }
    }
    fn layout_box_role(&self, node: NodeId) -> LayoutBoxRole {
        match self.table(node) {
            Some(_) => LayoutBoxRole::Authored,
            None => self.source.layout_box_role(node),
        }
    }
}

/// Record the context's anonymous box identity before scrollbar measurement or
/// final root geometry collection, preserving authored descendants unchanged.
pub(crate) fn retain_layout_box(
    doc: &dyn LayoutDocument,
    node: NodeId,
    fragment: &mut crate::Fragment,
) {
    if doc.layout_box_role(node) == LayoutBoxRole::FieldsetContent {
        fragment.box_ownership = crate::FragmentBoxOwnership::LayoutHelper;
        fragment.anonymous_layout_box =
            Some(crate::AnonymousLayoutBox::FieldsetContent { owner: node });
        fragment.inherited_style = Some(Arc::new(doc.node(node).style.clone()));
        fragment.skip_box_decoration = true;
        if fragment.box_geometry.is_none() {
            let rect = fragment.border_box_rect();
            let direction = doc
                .node(node)
                .style
                .direction
                .writing_direction(doc.node(node).style.writing_mode);
            let logical = div_geometry::WritingModeConverter::new(
                direction,
                div_geometry::PhysicalSize::zero(),
            )
            .to_logical_size(rect.size);
            fragment.box_geometry = Some(crate::FragmentBoxGeometry {
                source_size: rect.size,
                source_fragment_size: fragment.size,
                source_border_box_rect: rect,
                source_border: fragment.border,
                source_padding: fragment.padding,
                stitched_size: rect.size,
                writing_direction: direction,
                inline_size: logical.inline_size,
                block_size: logical.block_size,
                consumed_block_size: div_geometry::LayoutUnit::zero(),
                has_next: false,
                is_repeated: false,
                continuation_record: false,
            });
        }
    }
}
