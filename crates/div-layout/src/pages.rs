//! Layout of a document in pages (CSS Paged Media 3, CSS Fragmentation 3).
//!
//! Pages are fragmentainers like columns, so a paged document is laid out as
//! one row of columns, each as large as a page area, by the same code that
//! breaks columns: line breaks with `orphans` and `widows`, `break-inside`,
//! repeated table headers, sliced borders and all. [`PagedStyles`] sets the
//! document up for that, and [`layout_pages`] takes the row apart into one
//! fragment tree for each page.

use std::collections::HashMap;

use div_dom::{Document, NodeId, OverriddenStyle};
use div_geometry::{Length, LayoutUnit, PhysicalOffset, PhysicalRect, PhysicalSize};
use div_style::{
    BreakInside, BreakValue, ColumnFill, ColumnWrap, ComputedStyle, Display, Float, Position,
    ScrollbarWidth, WritingMode,
};

use crate::{ConstraintSpace, Fragment, FragmentKind};

/// The space between two page areas in the row, in device pixels. A box that
/// reaches out of its page by less than half of it is still told apart from
/// one on the next page.
const GAP: i32 = 1024;

/// The largest coordinate the row may reach, below what layout can hold.
const LAST_COORDINATE: f64 = 33_000_000.0;

/// A page of the document's content.
#[derive(Debug, Clone)]
pub struct FlowPage {
    /// Its name, from the `page` property.
    pub name: Option<String>,
    /// Whether it starts where the document forces a page break, so that
    /// nothing on it depends on the size of the pages before it.
    pub starts_run: bool,
    /// How far its content goes to the right, from the page area's left edge.
    pub right_edge: LayoutUnit,
    root: Fragment,
    content: Vec<Fragment>,
}

impl FlowPage {
    /// The page's fragment tree, for a page area of `size`.
    pub fn tree(&self, size: PhysicalSize) -> Fragment {
        let mut tree = self.root.clone();
        let area = PhysicalRect::new(PhysicalOffset::zero(), size);
        tree.size = size;
        tree.overflow_rect = None;
        tree.children = self.content.clone().into();
        if let Some(port) = &mut tree.viewport_scrollport {
            port.layout_box_rect = area;
            port.client_rect = area;
            port.content_rect = area;
            port.horizontal_scrollbar = false;
            port.vertical_scrollbar = false;
        }
        tree
    }
}

/// The used styles that make a document's layout one of pages. Undo them with
/// [`PagedStyles::restore`].
pub struct PagedStyles {
    overridden: Vec<(NodeId, OverriddenStyle)>,
    names: HashMap<NodeId, Option<String>>,
    /// The boxes that force a page break before them, or with `true` after
    /// them.
    forced: Vec<(NodeId, bool)>,
}

/// Breaks between boxes whose page names differ (CSS Paged Media 3, 9.1).
#[derive(Default)]
struct NameBreaks {
    names: HashMap<NodeId, Option<String>>,
    before: Vec<NodeId>,
    after: Vec<NodeId>,
}

impl PagedStyles {
    pub fn apply(doc: &mut Document) -> Self {
        let root = doc.root();
        let mut breaks = NameBreaks::default();
        page_names(doc, root, None, &mut breaks);
        let mut paged = Self {
            overridden: Vec::new(),
            names: std::mem::take(&mut breaks.names),
            forced: Vec::new(),
        };
        paged.override_breaks(doc, root, false, &breaks);
        let scrollers = [Some(root), doc.document_element(), doc.body_element()];
        for node in scrollers.into_iter().flatten() {
            paged.change(doc, node, |style| {
                style.scrollbar_width = ScrollbarWidth::None;
            });
        }
        paged
    }

    pub fn restore(self, doc: &mut Document) {
        for (node, style) in self.overridden.into_iter().rev() {
            doc.restore_used_style(node, style);
        }
    }

    /// The name of the first page.
    pub fn first_name(&self, doc: &Document) -> Option<String> {
        let mut node = doc.root();
        while let Some(child) = doc.children(node).find(|&child| {
            let style = &doc.node(child).style;
            self.names.contains_key(&child) && style.display.is_block_level()
        }) {
            node = child;
        }
        self.name_at(doc, node)
    }

    fn change(
        &mut self,
        doc: &mut Document,
        node: NodeId,
        update: impl FnOnce(&mut div_style::ComputedStyleFields),
    ) {
        self.overridden
            .push((node, doc.override_used_style(node, update)));
    }

    /// Give every box under `parent` the break values that force and avoid
    /// breaks of its fragmentation context: a page, or with `in_columns` a
    /// column of a multicol container.
    fn override_breaks(
        &mut self,
        doc: &mut Document,
        parent: NodeId,
        in_columns: bool,
        breaks: &NameBreaks,
    ) {
        let children: Vec<_> = doc.children(parent).collect();
        for node in children {
            let style = &doc.node(node).style;
            if style.display == Display::None {
                continue;
            }
            let (before, after, inside) =
                (style.break_before, style.break_after, style.break_inside);
            let below_columns = in_columns || has_columns(style);
            let new_before = used_break(before, in_columns, breaks.before.contains(&node));
            let new_after = used_break(after, in_columns, breaks.after.contains(&node));
            if !in_columns {
                for (value, is_after) in [(new_before, false), (new_after, true)] {
                    if value == BreakValue::Column {
                        self.forced.push((node, is_after));
                    }
                }
            }
            let new_inside = match inside {
                BreakInside::AvoidPage => BreakInside::Avoid,
                BreakInside::AvoidColumn if !in_columns => BreakInside::Auto,
                other => other,
            };
            if (new_before, new_after, new_inside) != (before, after, inside) {
                self.change(doc, node, |style| {
                    style.break_before = new_before;
                    style.break_after = new_after;
                    style.break_inside = new_inside;
                });
            }
            self.override_breaks(doc, node, below_columns, breaks);
        }
    }

    /// The page name of the box that holds `node`.
    fn name_at(&self, doc: &Document, mut node: NodeId) -> Option<String> {
        while !node.is_none() {
            if let Some(name) = self.names.get(&node) {
                return name.clone();
            }
            node = doc.node(node).parent;
        }
        None
    }
}

fn has_columns(style: &ComputedStyle) -> bool {
    style.column_count.is_some() || style.column_width.is_some() || style.column_height.is_some()
}

/// The value that makes column layout treat a break as a page does. Only
/// column breaks are forced there, whatever asks for them.
fn used_break(value: BreakValue, in_columns: bool, forced: bool) -> BreakValue {
    if forced {
        return BreakValue::Column;
    }
    match value {
        BreakValue::AvoidPage => BreakValue::Avoid,
        BreakValue::AvoidColumn | BreakValue::Column if !in_columns => BreakValue::Auto,
        value if value.is_forced() => BreakValue::Column,
        value => value,
    }
}

/// Record the page name of `node` and of the boxes in it, and the breaks
/// between siblings with different names. Returns the names its content
/// starts and ends with.
fn page_names(
    doc: &Document,
    node: NodeId,
    inherited: Option<&String>,
    out: &mut NameBreaks,
) -> (Option<String>, Option<String>) {
    let style = &doc.node(node).style;
    let own = style.page.as_ref().or(inherited).cloned();
    out.names.insert(node, own.clone());
    // Where a break can come between two children (CSS Fragmentation 3, 4.1).
    let flows = matches!(
        style.display,
        Display::Block
            | Display::FlowRoot
            | Display::ListItem
            | Display::Flex
            | Display::Grid
            | Display::Table
            | Display::TableRowGroup
            | Display::TableHeaderGroup
            | Display::TableFooterGroup
    ) || node == doc.root();
    let holds_items = matches!(style.display, Display::Flex | Display::Grid);
    if !flows || has_columns(style) {
        return (own.clone(), own);
    }
    let mut start = None;
    // The last box in the flow, or `None` for text, and its last name.
    let mut last: Option<(Option<NodeId>, Option<String>)> = None;
    for child in doc.children(node) {
        let data = doc.node(child);
        let is_text = data.text.is_some();
        if is_text {
            let blank = data
                .text
                .as_ref()
                .is_some_and(|text| text.trim().is_empty());
            if blank {
                continue;
            }
        } else if data.style.display == Display::None
            || data.style.is_out_of_flow()
            || data.style.float != Float::None
        {
            continue;
        }
        let is_block = !is_text
            && (holds_items
                || data.style.display.is_block_level()
                || matches!(
                    data.style.display,
                    Display::TableRowGroup
                        | Display::TableHeaderGroup
                        | Display::TableFooterGroup
                        | Display::TableRow
                ));
        let (first, end) = if is_block {
            page_names(doc, child, own.as_ref(), out)
        } else {
            (own.clone(), own.clone())
        };
        match &last {
            Some((_, name)) if *name == first => {}
            Some(_) if is_block => out.before.push(child),
            Some((Some(previous), _)) => out.after.push(*previous),
            _ => {}
        }
        start.get_or_insert(first);
        last = Some((is_block.then_some(child), end));
    }
    match (start, last) {
        (Some(start), Some((_, end))) => (start, end),
        _ => (own.clone(), own),
    }
}

/// Whether [`layout_pages`] can leave room at the start of the first page.
pub fn can_inset_first_page(doc: &Document) -> bool {
    doc.document_element()
        .is_some_and(|html| !doc.node(html).style.writing_mode.is_vertical())
        && !doc.node(doc.root()).style.writing_mode.is_vertical()
}

/// Lay the document out in pages whose area is `area`, in device pixels. The
/// first page's area is shorter by `first_inset`, or taller if that is below
/// zero.
pub fn layout_pages(
    doc: &mut Document,
    paged: &PagedStyles,
    area: PhysicalSize,
    first_inset: LayoutUnit,
) -> Result<Vec<FlowPage>, String> {
    let root = doc.root();
    let root_style = &doc.node(root).style;
    let direction = root_style
        .direction
        .writing_direction(root_style.writing_mode);
    let horizontal = direction.is_horizontal();
    let backwards = direction.is_rtl() != (root_style.writing_mode == WritingMode::SidewaysLr);
    let inline_size = if horizontal { area.width } else { area.height };
    // Whole pixels from one page to the next keep every page's fractions.
    let stride = LayoutUnit::from_i32(inline_size.to_f32().ceil() as i32 + GAP);
    let mut overridden = vec![(
        root,
        doc.override_used_style(root, |style| {
            style.width = Length::px(area.width.to_f32());
            style.height = Length::px(area.height.to_f32());
            style.column_count = None;
            style.column_height = None;
            style.column_width = Some(Length::px(inline_size.to_f32()));
            style.column_gap = Some(Length::px((stride - inline_size).to_f32()));
            style.column_fill = ColumnFill::Auto;
            style.column_wrap = ColumnWrap::NoWrap;
        }),
    )];
    let inset = first_inset != LayoutUnit::zero();
    if let Some(html) = doc.document_element().filter(|_| inset) {
        // The flow starts later, or before the first page's start: that moves
        // the content of page 1 only.
        overridden.push((
            html,
            doc.override_used_style(html, |style| {
                let zero = LayoutUnit::zero();
                let edge = if first_inset > zero {
                    &mut style.padding_top
                } else {
                    &mut style.margin_top
                };
                let own = crate::resolve_length(edge, inline_size, zero, zero);
                *edge = Length::px((own + first_inset).to_f32());
            }),
        ));
    }
    let space =
        ConstraintSpace::for_root_with_writing_direction(area.width, area.height, direction);
    let fragment = crate::block_layout(doc, root, &space);
    let row = Row {
        horizontal,
        backwards,
        stride,
    };
    let pages = split(doc, paged, fragment, &row, first_inset);
    for (node, style) in overridden.into_iter().rev() {
        doc.restore_used_style(node, style);
    }
    pages
}

/// How the page areas follow each other in the row.
struct Row {
    /// From left to right or right to left, rather than up or down.
    horizontal: bool,
    /// Towards smaller coordinates.
    backwards: bool,
    /// From one page's start to the next one's.
    stride: LayoutUnit,
}

/// Take the row of page areas apart.
fn split(
    doc: &Document,
    paged: &PagedStyles,
    mut root: Fragment,
    row: &Row,
    first_inset: LayoutUnit,
) -> Result<Vec<FlowPage>, String> {
    let step = row.stride.to_f64();
    let mut content: Vec<Vec<Fragment>> = Vec::new();
    // `position: fixed` boxes are on every page (CSS Positioned Layout 3,
    // section 2.1), at their place in the order.
    let mut repeated = Vec::new();
    for mut child in std::mem::take(&mut root.children).into_vec() {
        if child.kind == FragmentKind::ColumnRule {
            continue;
        }
        let position = if row.horizontal {
            child.offset.left
        } else {
            child.offset.top
        };
        let place = ((position.to_f64() + f64::from(GAP) / 2.0) / step).floor();
        let place = if row.backwards { -place } else { place }.max(0.0);
        let index = match child.positioned_fragmentation {
            Some(positioned) if child.kind != FragmentKind::ColumnBox => {
                positioned.fragmentainer_index.map_or(place, f64::from)
            }
            _ => place,
        };
        if index * step > LAST_COORDINATE {
            return Err("the document has more pages than layout can place".into());
        }
        let shift = index * step;
        let shift = LayoutUnit::from_f64(if row.backwards { -shift } else { shift });
        if row.horizontal {
            child.offset.left = child.offset.left - shift;
        } else {
            child.offset.top = child.offset.top - shift;
        }
        let index = index as usize;
        let is_fixed = child.kind == FragmentKind::Box
            && !child.node_id.is_none()
            && doc.node(child.node_id).style.position == Position::Fixed;
        if is_fixed {
            repeated.push(child);
            continue;
        }
        if index == 0 && child.kind == FragmentKind::ColumnBox {
            child.offset.top = child.offset.top - first_inset;
        }
        if content.len() <= index {
            content.resize_with(index + 1, Vec::new);
        }
        content[index].push(child);
    }
    if content.is_empty() {
        content.push(Vec::new());
    }

    let mut starts = HashMap::new();
    let mut ends = HashMap::new();
    for (index, page) in content.iter().enumerate() {
        for fragment in page {
            note_nodes(fragment, index, &mut starts, &mut ends);
        }
    }
    let mut starts_run = vec![false; content.len()];
    for &(node, after) in &paged.forced {
        let page = if after {
            ends.get(&node).map(|page| page + 1)
        } else {
            starts.get(&node).copied()
        };
        let Some(page) = page.filter(|&page| page > 0 && page < content.len()) else {
            continue;
        };
        // Whether the break is where the page starts: the box, or the one
        // after it, is what the page begins with.
        let mut leading = content[page].iter().find(|child| in_flow(doc, child));
        while let Some(fragment) = leading {
            let id = fragment.node_id;
            let begins = !id.is_none() && starts.get(&id) == Some(&page);
            if begins && (after || id == node) {
                starts_run[page] = true;
                break;
            }
            leading = fragment.children.first();
        }
    }
    let mut name = None;
    Ok(content
        .into_iter()
        .zip(starts_run)
        .map(|(mut content, starts_run)| {
            let mut starts_run = starts_run;
            if let Some(node) = content.iter().find_map(|child| first_node(doc, child)) {
                let own = paged.name_at(doc, node);
                starts_run |= own != name;
                name = own;
            }
            let right_edge = content
                .iter()
                .map(|child| right_edge(child, child.offset.left))
                .fold(LayoutUnit::zero(), LayoutUnit::max_of);
            content.extend(repeated.iter().cloned());
            FlowPage {
                name: name.clone(),
                starts_run,
                right_edge,
                root: root.clone(),
                content,
            }
        })
        .collect())
}

/// Whether a fragment on a page is of the document's flow, rather than a box
/// that is positioned on the page.
fn in_flow(doc: &Document, fragment: &Fragment) -> bool {
    fragment.kind == FragmentKind::ColumnBox
        || fragment.node_id.is_none()
        || !doc.node(fragment.node_id).style.is_out_of_flow()
}

/// How far to the right a fragment at `left` can be seen.
fn right_edge(fragment: &Fragment, left: LayoutUnit) -> LayoutUnit {
    if fragment.kind == FragmentKind::ColumnBox {
        return fragment
            .children
            .iter()
            .map(|child| right_edge(child, left + child.offset.left))
            .fold(left, LayoutUnit::max_of);
    }
    let border_box = left + fragment.size.width;
    match fragment.overflow_rect {
        Some(overflow) if !fragment.has_overflow_clip => {
            border_box.max_of(left + overflow.offset.left + overflow.size.width)
        }
        _ => border_box,
    }
}

fn note_nodes(
    fragment: &Fragment,
    page: usize,
    starts: &mut HashMap<NodeId, usize>,
    ends: &mut HashMap<NodeId, usize>,
) {
    if !fragment.node_id.is_none() {
        starts.entry(fragment.node_id).or_insert(page);
        ends.insert(fragment.node_id, page);
    }
    for child in &fragment.children {
        note_nodes(child, page, starts, ends);
    }
}

/// The innermost box that the page's flow starts with.
fn first_node(doc: &Document, fragment: &Fragment) -> Option<NodeId> {
    let node = fragment.node_id;
    if !node.is_none() && node != doc.root() && doc.node(node).style.is_out_of_flow() {
        return None;
    }
    fragment
        .children
        .iter()
        .find_map(|child| first_node(doc, child))
        .or_else(|| (!node.is_none() && node != doc.root()).then_some(node))
}
