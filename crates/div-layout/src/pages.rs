//! Breaking a document into pages (CSS Paged Media 3, CSS Fragmentation 3).
//!
//! The document is laid out once, as long as it gets, and [`paginate`] then
//! goes over the finished fragment tree: whatever may not be cut by the end
//! of a page moves to the start of the next one, and what follows moves with
//! it. The pages lie one after the other in the tree, so a box that goes on
//! over a break is one box still, cut by the pages' edges as
//! `box-decoration-break: slice` asks for. [`PagedFlow::tree`] takes out what
//! one page shows.

use std::collections::{HashMap, HashSet};

use div_dom::{Document, FormControlRole, NodeId, OverriddenStyle};
use div_geometry::{LayoutUnit, Length, PhysicalOffset, PhysicalRect, PhysicalSize};
use div_style::{
    BreakInside, BreakValue, Clear, ComputedStyle, Display, Float, Position, ScrollbarWidth,
};

use crate::{ConstraintSpace, Fragment, FragmentKind, FragmentTablePart};

/// More pages than anyone prints, and less than layout has coordinates for.
const MOST_PAGES: usize = 20_000;

/// The document's boxes between which a page has to end, or should not.
#[derive(Default)]
pub struct PageBreaks {
    /// The name of the first page, from the `page` property.
    pub first_name: Option<String>,
    /// The name of the page that a box starts on, and of the one after a box
    /// that text follows.
    names: HashMap<NodeId, Option<String>>,
    names_after: HashMap<NodeId, Option<String>>,
    /// The boxes with a forced break before and after them, whether it is
    /// their own or that of the first or last box in them.
    forced_before: HashSet<NodeId>,
    forced_after: HashSet<NodeId>,
    avoid_before: HashSet<NodeId>,
    avoid_after: HashSet<NodeId>,
    /// The boxes with a forced break in them.
    forced_inside: HashSet<NodeId>,
}

/// What a box passes on to the one that holds it (CSS Fragmentation 3,
/// section 3.1, and CSS Paged Media 3, section 9.1).
#[derive(Default)]
struct Edges {
    first_name: Option<String>,
    last_name: Option<String>,
    forced: (bool, bool),
    avoid: (bool, bool),
    forced_inside: bool,
}

impl PageBreaks {
    pub fn of(doc: &Document) -> Self {
        let mut breaks = Self::default();
        let edges = breaks.scan(doc, doc.root(), None);
        breaks.first_name = edges.first_name;
        breaks
    }

    fn scan(&mut self, doc: &Document, node: NodeId, inherited: Option<&String>) -> Edges {
        let style = &doc.node(node).style;
        let own = style.page.as_ref().or(inherited).cloned();
        let forces = |value| {
            matches!(
                value,
                BreakValue::Page
                    | BreakValue::Left
                    | BreakValue::Right
                    | BreakValue::Recto
                    | BreakValue::Verso
            )
        };
        let avoids = |value| matches!(value, BreakValue::Avoid | BreakValue::AvoidPage);
        let mut edges = Edges {
            first_name: own.clone(),
            last_name: own.clone(),
            forced: (forces(style.break_before), forces(style.break_after)),
            avoid: (avoids(style.break_before), avoids(style.break_after)),
            forced_inside: false,
        };
        let holds_items = matches!(style.display, Display::Flex | Display::Grid);
        let holds_boxes = holds_items
            || node == doc.root()
            || matches!(
                style.display,
                Display::Block
                    | Display::FlowRoot
                    | Display::ListItem
                    | Display::Table
                    | Display::TableRowGroup
                    | Display::TableHeaderGroup
                    | Display::TableFooterGroup
            );
        if holds_boxes && !has_columns(style) {
            let mut last: Option<(Option<NodeId>, Edges)> = None;
            for child in doc.children(node) {
                let data = doc.node(child);
                let is_text = data.text.is_some();
                let blank = data.text.as_ref().is_some_and(|text| {
                    let mut characters = text.chars();
                    characters.all(|character| character.is_ascii_whitespace())
                });
                if blank || (!is_text && (data.style.display == Display::None || !in_flow(&data.style)))
                {
                    continue;
                }
                let is_box = !is_text
                    && (holds_items
                        || data.style.display.is_block_level()
                        || matches!(
                            data.style.display,
                            Display::TableRowGroup
                                | Display::TableHeaderGroup
                                | Display::TableFooterGroup
                                | Display::TableRow
                        ));
                let next = if is_box {
                    self.scan(doc, child, own.as_ref())
                } else {
                    Edges {
                        first_name: own.clone(),
                        last_name: own.clone(),
                        ..Edges::default()
                    }
                };
                match &last {
                    None => {
                        edges.first_name.clone_from(&next.first_name);
                        edges.forced.0 |= next.forced.0;
                        edges.avoid.0 |= next.avoid.0;
                    }
                    Some((previous, before)) => {
                        if before.last_name != next.first_name {
                            match previous {
                                _ if is_box => {
                                    self.forced_before.insert(child);
                                }
                                Some(previous) => {
                                    self.forced_after.insert(*previous);
                                    let name = next.first_name.clone();
                                    self.names_after.insert(*previous, name);
                                }
                                None => {}
                            }
                            edges.forced_inside = true;
                        }
                        edges.forced_inside |= before.forced.1 || next.forced.0;
                    }
                }
                edges.forced_inside |= next.forced_inside;
                last = Some((is_box.then_some(child), next));
            }
            if let Some((_, last)) = last {
                edges.last_name = last.last_name;
                edges.forced.1 |= last.forced.1;
                edges.avoid.1 |= last.avoid.1;
            }
        }
        let marks = [
            (edges.forced.0, &mut self.forced_before),
            (edges.forced.1, &mut self.forced_after),
            (edges.avoid.0, &mut self.avoid_before),
            (edges.avoid.1, &mut self.avoid_after),
            (edges.forced_inside, &mut self.forced_inside),
        ];
        for (is_marked, set) in marks {
            if is_marked {
                set.insert(node);
            }
        }
        self.names.insert(node, edges.first_name.clone());
        edges
    }
}

fn has_columns(style: &ComputedStyle) -> bool {
    style.column_count.is_some() || style.column_width.is_some() || style.column_height.is_some()
}

fn in_flow(style: &ComputedStyle) -> bool {
    !style.is_out_of_flow() && style.float == Float::None
}

/// The used styles for paper: no scrollbars at the edge of the page. Undo
/// them with [`PaperStyles::restore`].
pub struct PaperStyles(Vec<(NodeId, OverriddenStyle)>);

impl PaperStyles {
    pub fn apply(doc: &mut Document) -> Self {
        let scrollers = [Some(doc.root()), doc.document_element(), doc.body_element()];
        let mut overridden = Vec::new();
        for node in scrollers.into_iter().flatten() {
            let style = doc.override_used_style(node, |style| {
                style.scrollbar_width = ScrollbarWidth::None;
            });
            overridden.push((node, style));
        }
        Self(overridden)
    }

    pub fn restore(self, doc: &mut Document) {
        for (node, style) in self.0.into_iter().rev() {
            doc.restore_used_style(node, style);
        }
    }
}

/// Lay the document out in one piece. `area` is the first page's, which is
/// the initial containing block.
pub fn lay_out(doc: &Document, area: PhysicalSize) -> Fragment {
    let root = doc.root();
    let style = &doc.node(root).style;
    let direction = style.direction.writing_direction(style.writing_mode);
    let space =
        ConstraintSpace::for_root_with_writing_direction(area.width, area.height, direction);
    crate::block_layout(doc, root, &space)
}

/// How far the document goes to the right, from the page area's left edge.
pub fn right_edge(root: &Fragment) -> LayoutUnit {
    root.viewport_scrollport
        .as_ref()
        .map_or(root.size.width, |port| port.content_rect.right())
}

/// One page of a [`PagedFlow`].
#[derive(Debug, Clone, PartialEq)]
pub struct FlowPage {
    /// Its name, from the `page` property.
    pub name: Option<String>,
    /// Whether the document forces the break before it, so that what is on it
    /// does not depend on the width of the pages before it.
    pub starts_run: bool,
    /// Where it starts in the flow, and how much of the flow it holds.
    top: LayoutUnit,
    height: LayoutUnit,
}

impl FlowPage {
    fn bottom(&self) -> LayoutUnit {
        self.top + self.height
    }
}

/// The document's flow with its page breaks.
#[derive(Debug, Clone)]
pub struct PagedFlow {
    pub pages: Vec<FlowPage>,
    root: Fragment,
    /// `position: fixed` boxes, which are on every page (CSS Positioned
    /// Layout 3, section 2.1), with their place among the root's children.
    fixed: Vec<Fragment>,
}

impl PagedFlow {
    /// What the page shows, for a page area of `size`.
    pub fn tree(&self, doc: &Document, page: usize, size: PhysicalSize) -> Fragment {
        let page = &self.pages[page];
        let window = (page.top, page.bottom());
        let mut tree = window_of(doc, &self.root, LayoutUnit::zero(), window);
        for child in tree.children.iter_mut() {
            child.offset.top = child.offset.top - page.top;
        }
        tree.children.extend(self.fixed.iter().cloned());
        tree.size = size;
        tree.overflow_rect = None;
        // Paper does not scroll.
        tree.viewport_scrollport = None;
        tree
    }
}

/// A copy of `fragment` at `top` without the blocks that are out of `window`.
fn window_of(
    doc: &Document,
    fragment: &Fragment,
    top: LayoutUnit,
    window: (LayoutUnit, LayoutUnit),
) -> Fragment {
    let is_flow = fragment.kind == FragmentKind::Viewport
        || (fragment.kind == FragmentKind::Box
            && !fragment.node_id.is_none()
            && matches!(
                doc.node(fragment.node_id).style.display,
                Display::Block | Display::FlowRoot | Display::ListItem
            ));
    if !is_flow || fragment.children.len() < 2 {
        return fragment.clone();
    }
    let mut kept = Vec::new();
    for child in &fragment.children {
        let at = top + child.offset.top;
        let (start, end) = extent(child);
        if at + end > window.0 && at + start < window.1 || start == end {
            kept.push(window_of(doc, child, at, window));
        }
    }
    let mut copy = fragment.clone();
    copy.children = kept.into();
    copy
}

/// The upper and lower end of what a fragment shows, from its top.
fn extent(fragment: &Fragment) -> (LayoutUnit, LayoutUnit) {
    let zero = LayoutUnit::zero();
    match fragment.overflow_rect {
        Some(rect) if !fragment.has_overflow_clip => (
            rect.offset.top.min_of(zero),
            rect.bottom().max_of(fragment.size.height),
        ),
        _ => (zero, fragment.size.height),
    }
}

/// Break the flow `root`, from [`lay_out`], into pages. `height` gives the
/// height of the page area for a page by its index and its name.
pub fn paginate(
    doc: &Document,
    breaks: &PageBreaks,
    mut root: Fragment,
    height: &mut dyn FnMut(usize, Option<&String>) -> Result<LayoutUnit, String>,
) -> Result<PagedFlow, String> {
    let (fixed, flow): (Vec<_>, Vec<_>) = std::mem::take(&mut root.children)
        .into_vec()
        .into_iter()
        .partition(|child| {
            child.kind == FragmentKind::Box
                && !child.node_id.is_none()
                && doc.node(child.node_id).style.position == Position::Fixed
        });
    root.children = flow.into();
    let mut paginator = Paginator {
        doc,
        breaks,
        height,
        pages: Vec::new(),
        failure: None,
    };
    paginator.add_page(breaks.first_name.clone(), false);
    let area = Area {
        outer: None,
        head: LayoutUnit::zero(),
        foot: LayoutUnit::zero(),
        first: 0,
    };
    paginator.fit_children(&mut root, LayoutUnit::zero(), 0, &area, true);
    let bottom = lowest(&root, LayoutUnit::zero());
    let last = paginator.page_before(bottom, 0);
    let mut pages = paginator.pages;
    if let Some(failure) = paginator.failure {
        return Err(failure);
    }
    pages.truncate(last + 1);
    Ok(PagedFlow { pages, root, fixed })
}

/// The lower edge of the lowest box or text that can be seen.
fn lowest(fragment: &Fragment, top: LayoutUnit) -> LayoutUnit {
    let own = if fragment.kind == FragmentKind::Viewport {
        LayoutUnit::zero()
    } else {
        top + fragment.size.height
    };
    if fragment.has_overflow_clip && fragment.kind != FragmentKind::Viewport {
        return own;
    }
    fragment
        .children
        .iter()
        .map(|child| lowest(child, top + child.offset.top))
        .fold(own, LayoutUnit::max_of)
}

/// The room on each page for the content of a box: all of it, or for the rows
/// of a table what its repeated header and footer leave.
struct Area<'a> {
    outer: Option<&'a Area<'a>>,
    /// The repeated header's height, on the pages after `first`.
    head: LayoutUnit,
    first: usize,
    foot: LayoutUnit,
}

#[derive(PartialEq)]
enum Fit {
    Done,
    /// It should start on the next page. Nothing is changed.
    Later,
}

/// Boxes that move together: a block, a line, or the items of a flex line, a
/// grid row or a table row.
struct Unit {
    items: Vec<usize>,
    top: LayoutUnit,
    bottom: LayoutUnit,
}

/// Where a unit went.
#[derive(Clone, Copy)]
struct Placed {
    top: LayoutUnit,
    end: LayoutUnit,
    end_page: usize,
    /// How much further down the next one starts.
    shift: LayoutUnit,
}

struct Paginator<'a> {
    doc: &'a Document,
    breaks: &'a PageBreaks,
    height: &'a mut dyn FnMut(usize, Option<&String>) -> Result<LayoutUnit, String>,
    pages: Vec<FlowPage>,
    failure: Option<String>,
}

impl Paginator<'_> {
    fn add_page(&mut self, name: Option<String>, starts_run: bool) {
        let index = self.pages.len();
        let top = self.pages.last().map_or(LayoutUnit::zero(), FlowPage::bottom);
        let mut height = LayoutUnit::from_i32(1);
        if self.failure.is_none() {
            match (self.height)(index, name.as_ref()) {
                Ok(found) => height = found.max_of(height),
                Err(failure) => self.failure = Some(failure),
            }
            if index >= MOST_PAGES {
                self.failure = Some(format!("the document has more than {MOST_PAGES} pages"));
            }
        }
        if self.failure.is_some() {
            // One page without an end: nothing more is broken.
            height = LayoutUnit::max() - top;
        }
        self.pages.push(FlowPage {
            name,
            starts_run,
            top,
            height,
        });
    }

    fn page(&mut self, index: usize) -> &FlowPage {
        while self.pages.len() <= index {
            let name = self.pages.last().and_then(|page| page.name.clone());
            self.add_page(name, false);
        }
        &self.pages[index]
    }

    /// Where the content of `area` starts and ends on a page.
    fn start(&mut self, page: usize, area: &Area<'_>) -> LayoutUnit {
        let mut start = self.page(page).top;
        let mut area = Some(area);
        while let Some(one) = area {
            if page > one.first {
                start = start + one.head;
            }
            area = one.outer;
        }
        start
    }

    fn end(&mut self, page: usize, area: &Area<'_>) -> LayoutUnit {
        let mut end = self.page(page).bottom();
        let mut area = Some(area);
        while let Some(one) = area {
            end = end - one.foot;
            area = one.outer;
        }
        end
    }

    /// The page that something which ends at `end` ends on.
    fn page_before(&mut self, end: LayoutUnit, from: usize) -> usize {
        let mut page = from;
        while self.failure.is_none() && self.page(page).bottom() < end {
            page += 1;
        }
        page
    }

    /// Where a box that starts at `top` ends if `length` of it is on the
    /// pages, without what is between them.
    fn end_of(
        &mut self,
        top: LayoutUnit,
        length: LayoutUnit,
        mut page: usize,
        area: &Area<'_>,
    ) -> LayoutUnit {
        let (mut at, mut left) = (top, length);
        loop {
            let room = (self.end(page, area) - at).max_of(LayoutUnit::zero());
            if left <= room || self.failure.is_some() {
                return at + left;
            }
            left = left - room;
            page += 1;
            at = self.start(page, area);
        }
    }

    fn style(&self, fragment: &Fragment) -> Option<&ComputedStyle> {
        (!fragment.node_id.is_none()).then(|| &self.doc.node(fragment.node_id).style)
    }

    fn marked(set: &HashSet<NodeId>, fragment: &Fragment) -> bool {
        !fragment.node_id.is_none() && set.contains(&fragment.node_id)
    }

    /// Whether nothing in the box may be cut. A scroll container may, on
    /// paper.
    fn is_whole(&self, fragment: &Fragment) -> bool {
        if fragment.kind == FragmentKind::Text || is_line(fragment) {
            return true;
        }
        let holds_columns = |child: &Fragment| child.kind == FragmentKind::ColumnBox;
        if fragment.children.iter().any(holds_columns) {
            return true;
        }
        let Some(style) = self.style(fragment) else {
            return false;
        };
        let node = self.doc.node(fragment.node_id);
        let is_control = node.form_control.is_some_and(|role| {
            !matches!(role, FormControlRole::Fieldset | FormControlRole::Legend)
        });
        is_control
            || style.has_block_size_containment()
            || crate::scroll_area::is_replaced_layout_box(self.doc, fragment.node_id)
            || style.writing_mode.is_vertical()
            || matches!(
                style.display,
                Display::Inline
                    | Display::InlineBlock
                    | Display::InlineFlex
                    | Display::InlineGrid
                    | Display::InlineTable
            )
    }

    /// Place a box whose top is at `top` on `page`: move what is in it and
    /// make it longer. With `must` it is at the page's start and can't move to
    /// the next one.
    fn fit(
        &mut self,
        fragment: &mut Fragment,
        top: LayoutUnit,
        page: usize,
        area: &Area<'_>,
        must: bool,
    ) -> Fit {
        let end = self.end(page, area);
        let crosses = top + fragment.size.height > end;
        let forced = Self::marked(&self.breaks.forced_inside, fragment);
        if !crosses && !forced && top + extent(fragment).1 <= end {
            return Fit::Done;
        }
        let whole = self.is_whole(fragment);
        let avoids = self.style(fragment).is_some_and(|style| {
            matches!(
                style.break_inside,
                BreakInside::Avoid | BreakInside::AvoidPage
            )
        });
        if crosses && !must && (whole || avoids) {
            return Fit::Later;
        }
        if whole {
            return Fit::Done;
        }
        self.fit_children(fragment, top, page, area, must)
    }

    /// The units of a box in the order they are placed.
    fn units(&self, fragment: &Fragment) -> Vec<Unit> {
        let parallel = fragment.table_part == Some(FragmentTablePart::Row)
            || self.style(fragment).is_some_and(|style| {
                matches!(
                    style.display,
                    Display::Flex | Display::Grid | Display::TableRow
                )
            });
        let mut units: Vec<Unit> = Vec::new();
        let mut order: Vec<usize> = (0..fragment.children.len())
            .filter(|&index| self.moves_with_flow(&fragment.children[index]))
            .collect();
        let is_table = fragment.children.iter().any(|child| {
            matches!(child.table_part, Some(FragmentTablePart::Section))
        });
        if parallel || is_table {
            order.sort_by_key(|&index| flow_top(&fragment.children[index]).raw());
        }
        for index in order {
            let child = &fragment.children[index];
            let top = flow_top(child);
            let bottom = top + child.size.height;
            match units.last_mut() {
                Some(unit) if parallel && (top < unit.bottom || top == unit.top) => {
                    unit.items.push(index);
                    unit.bottom = unit.bottom.max_of(bottom);
                }
                _ => units.push(Unit {
                    items: vec![index],
                    top,
                    bottom,
                }),
            }
        }
        units
    }

    /// Whether the child is one of the boxes that follow each other, and not
    /// a float, a positioned box or a table's backdrop.
    fn moves_with_flow(&self, child: &Fragment) -> bool {
        !is_backdrop(child)
            && child.kind != FragmentKind::ColumnRule
            && (child.kind == FragmentKind::Text || self.style(child).is_none_or(in_flow))
    }

    fn fit_children(
        &mut self,
        fragment: &mut Fragment,
        top: LayoutUnit,
        page: usize,
        area: &Area<'_>,
        must: bool,
    ) -> Fit {
        let zero = LayoutUnit::zero();
        let originals = fragment.children.clone();
        let units = self.units(fragment);
        let height = fragment.size.height;
        let repeated = self.repeated_sections(&originals, page, area);
        let mut rows = Area {
            outer: Some(area),
            head: repeated.head(&originals),
            foot: repeated.foot(&originals),
            first: page,
        };
        let floats: Vec<usize> = (0..originals.len())
            .filter(|&index| {
                self.style(&originals[index])
                    .is_some_and(|style| !style.is_out_of_flow() && style.float != Float::None)
            })
            .collect();

        let mut placed: Vec<Placed> = Vec::with_capacity(units.len());
        // The floats so far, and how much further down each one ends.
        let mut beside: Vec<(usize, LayoutUnit)> = Vec::new();
        // The first unit that a break on the page being filled can move, and
        // the unit that starts the next page because it did not fit.
        let mut first = 0;
        let mut moved: Option<usize> = None;
        let mut index = 0;
        while index < units.len() && self.failure.is_none() {
            let unit = &units[index];
            let is_repeated = unit.items.iter().any(|&item| repeated.has(item));
            let area = if is_repeated { area } else { &rows };
            let previous = placed.last().copied();
            let mut shift = previous.map_or(zero, |previous| previous.shift);
            let mut on = previous.map_or(page, |previous| previous.end_page);
            for &float in &floats[beside.len()..] {
                if float > unit.items[0] {
                    break;
                }
                let more = self.fit_float(fragment, &originals[float], float, top, shift, on, area);
                beside.push((float, more));
            }
            let clears = |&item: &usize| {
                self.style(&originals[item])
                    .is_some_and(|style| style.clear != Clear::None)
            };
            if unit.items.iter().any(clears) {
                let longest = beside.iter().map(|(_, more)| *more);
                shift = longest.fold(shift, LayoutUnit::max_of);
            }
            let mut at = top + unit.top + shift;
            if previous.is_some() && self.is_forced(&originals, &units, index) {
                // The margin after a forced break stays (CSS Fragmentation 3,
                // section 5.2).
                let margins = unit.items.iter().map(|&item| originals[item].margin.top);
                let margin = margins.fold(zero, LayoutUnit::max_of);
                let gap = previous.map_or(zero, |previous| at - previous.end);
                on += 1;
                if self.pages.len() == on {
                    let name = self.name_after(&originals, &units, index);
                    self.add_page(name, true);
                }
                self.pages[on].starts_run = true;
                at = self.start(on, area) + margin.min_of(gap.max_of(zero));
                first = index;
            } else if moved.take() == Some(index) {
                on += 1;
                at = self.start(on, area);
                first = index;
            } else if at > self.end(on, area)
                || (at == self.end(on, area) && unit.bottom > unit.top)
            {
                // The page ends between the two. The margin there is cut off.
                let before = self.break_before(
                    fragment, &originals, &units, &repeated, index, first, must,
                );
                if index == 0 && must {
                    on += 1;
                    at = self.start(on, area);
                } else if let Some(before) = before {
                    placed.truncate(before);
                    beside.retain(|(float, _)| *float < units[before].items[0]);
                    moved = Some(before);
                    index = before;
                    continue;
                } else {
                    return Fit::Later;
                }
            } else if index > 0 && placed[index - 1].goes_on(&self.pages, on) {
                first = index;
            }
            let at_start = at <= self.start(on, area) || (previous.is_none() && must);
            match self.fit_unit(fragment, &originals, unit, top, at, on, area, at_start) {
                Some(done) => {
                    placed.push(done);
                    if is_repeated && index == 0 {
                        rows.first = done.end_page;
                    }
                    index += 1;
                }
                None => {
                    let before = self.break_before(
                        fragment, &originals, &units, &repeated, index, first, must,
                    );
                    let Some(before) = before else {
                        return Fit::Later;
                    };
                    placed.truncate(before);
                    beside.retain(|(float, _)| *float < units[before].items[0]);
                    moved = Some(before);
                    index = before;
                }
            }
        }
        let (end, last_page) = placed
            .last()
            .map_or((top, page), |last| (last.end, last.end_page));
        let shift = placed.last().map_or(zero, |last| last.shift);
        for &float in &floats[beside.len()..] {
            let original = &originals[float];
            let more = self.fit_float(fragment, original, float, top, shift, last_page, &rows);
            beside.push((float, more));
        }

        // How long the box is now.
        let whole = self.end_of(top, height, page, area);
        let mut bottom = match units.last() {
            Some(unit) if self.grows(fragment) => {
                let after = (height - unit.bottom).max_of(zero);
                if self.may_have_room(fragment) {
                    let own = fragment.padding.bottom + fragment.border.bottom;
                    whole.max_of(self.end_of(end, own.min_of(after), last_page, area))
                } else {
                    self.end_of(end, after, last_page, area)
                }
            }
            _ => whole,
        };
        if self.grows(fragment) {
            for &(float, more) in &beside {
                let original = &originals[float];
                let from = flow_top(original) + original.size.height;
                if from <= height {
                    bottom = bottom.max_of(top + height + more);
                }
            }
        }
        let grown = bottom - top - height;
        self.move_positioned(fragment, &originals, &units, &placed, top, page, area, grown);
        for child in fragment.children.iter_mut().filter(|child| is_backdrop(child)) {
            lengthen(child, grown);
        }
        let header = placed.first().map_or(page, |header| header.end_page);
        self.repeat_sections(fragment, &originals, &repeated, top, (page, header, last_page), area);
        lengthen(fragment, grown);
        self.cut_decorations(fragment, top, page, area);
        Fit::Done
    }

    /// Whether the box is as long as what is in it.
    fn grows(&self, fragment: &Fragment) -> bool {
        fragment.table_part.is_some()
            || self.style(fragment).is_none_or(|style| {
                style.height.is_auto() || style.display == Display::TableCell
            })
    }

    /// Whether the box can be longer than what is in it, which leaves room
    /// for that to move.
    fn may_have_room(&self, fragment: &Fragment) -> bool {
        fragment.table_part.is_some()
            || self.style(fragment).is_some_and(|style| {
                !(style.min_height.is_auto() || style.min_height == Length::px(0.0))
                    || !style.display.is_block_level()
                    || self.is_item(fragment)
            })
    }

    fn is_item(&self, fragment: &Fragment) -> bool {
        let parent = self.doc.node(fragment.node_id).parent;
        !parent.is_none()
            && matches!(
                self.doc.node(parent).style.display,
                Display::Flex | Display::Grid
            )
    }

    /// Place the items of a unit at `at`, or none of them if one has to start
    /// on the next page. `origin` is where the top of `fragment` is.
    #[allow(clippy::too_many_arguments)]
    fn fit_unit(
        &mut self,
        fragment: &mut Fragment,
        originals: &[Fragment],
        unit: &Unit,
        origin: LayoutUnit,
        at: LayoutUnit,
        page: usize,
        area: &Area<'_>,
        at_start: bool,
    ) -> Option<Placed> {
        let mut items = Vec::with_capacity(unit.items.len());
        let mut end = at;
        for &index in &unit.items {
            let original = &originals[index];
            let mut item = original.clone();
            let mut top = at + (flow_top(original) - unit.top);
            let mut on = page;
            while top > self.end(on, area) && self.failure.is_none() {
                on += 1;
            }
            let must = at_start && (top <= self.start(on, area) || unit.items.len() == 1);
            if self.fit(&mut item, top, on, area, must) == Fit::Later {
                if !at_start {
                    return None;
                }
                on += 1;
                top = self.start(on, area);
                self.fit(&mut item, top, on, area, true);
            }
            end = end.max_of(top + item.size.height);
            items.push((index, item, top));
        }
        for (index, mut item, top) in items {
            let original = &originals[index];
            // What was stretched to the end of the row still is.
            let reached = flow_top(original) + original.size.height == unit.bottom;
            let bottom = top + item.size.height;
            if unit.items.len() > 1 && reached && bottom < end && self.grows(&item) {
                lengthen(&mut item, end - bottom);
            }
            item.offset.top = original.offset.top + (top - origin - flow_top(original));
            fragment.children[index] = item;
        }
        Some(Placed {
            top: at,
            end,
            end_page: self.page_before(end, page),
            shift: end - origin - unit.bottom,
        })
    }

    /// Place a float, which moves nothing but what is cleared after it.
    /// Returns how much further down it ends.
    #[allow(clippy::too_many_arguments)]
    fn fit_float(
        &mut self,
        fragment: &mut Fragment,
        original: &Fragment,
        index: usize,
        origin: LayoutUnit,
        shift: LayoutUnit,
        page: usize,
        area: &Area<'_>,
    ) -> LayoutUnit {
        let mut float = original.clone();
        let mut top = origin + flow_top(original) + shift;
        let mut on = page;
        while top > self.end(on, area) && self.failure.is_none() {
            on += 1;
        }
        let at_start = top <= self.start(on, area);
        if self.fit(&mut float, top, on, area, at_start) == Fit::Later {
            on += 1;
            top = self.start(on, area);
            self.fit(&mut float, top, on, area, true);
        }
        let moved = top - origin - flow_top(original);
        let more = moved + float.size.height - original.size.height;
        float.offset.top = original.offset.top + moved;
        fragment.children[index] = float;
        more
    }

    /// Move the positioned boxes whose containing block is this box. One
    /// without `top` and `bottom` stays where it was among the others, and
    /// one with `bottom` alone at the lower edge.
    #[allow(clippy::too_many_arguments)]
    fn move_positioned(
        &mut self,
        fragment: &mut Fragment,
        originals: &[Fragment],
        units: &[Unit],
        placed: &[Placed],
        origin: LayoutUnit,
        page: usize,
        area: &Area<'_>,
        grown: LayoutUnit,
    ) {
        for (index, original) in originals.iter().enumerate() {
            let Some(style) = self.style(original).filter(|style| style.is_out_of_flow()) else {
                continue;
            };
            let from = original.offset.top;
            let moved = match (style.top.is_auto(), style.bottom.is_auto()) {
                (true, true) => {
                    let above = units.iter().zip(placed).rev().find(|(unit, _)| unit.top <= from);
                    above.map_or(LayoutUnit::zero(), |(unit, placed)| {
                        placed.top - origin - unit.top
                    })
                }
                // The first page is what the document's own are placed in.
                (true, false) if fragment.kind != FragmentKind::Viewport => grown,
                _ => LayoutUnit::zero(),
            };
            let mut positioned = original.clone();
            let top = origin + from + moved;
            let mut on = page;
            while top > self.end(on, area) && self.failure.is_none() {
                on += 1;
            }
            self.fit(&mut positioned, top, on, area, true);
            positioned.offset.top = from + moved;
            fragment.children[index] = positioned;
        }
    }

    /// Whether a page has to end between a unit and the one before it.
    fn is_forced(&self, children: &[Fragment], units: &[Unit], index: usize) -> bool {
        let is_in = |set: &HashSet<NodeId>, unit: &Unit| {
            unit.items.iter().any(|&item| Self::marked(set, &children[item]))
        };
        is_in(&self.breaks.forced_after, &units[index - 1])
            || is_in(&self.breaks.forced_before, &units[index])
    }

    /// The name of the page that a forced break before a unit starts.
    fn name_after(&self, children: &[Fragment], units: &[Unit], index: usize) -> Option<String> {
        let name = |names: &HashMap<NodeId, Option<String>>, unit: &Unit| {
            let nodes = unit.items.iter().map(|&item| children[item].node_id);
            nodes.filter(|node| !node.is_none()).find_map(|node| names.get(&node).cloned())
        };
        name(&self.breaks.names, &units[index])
            .or_else(|| name(&self.breaks.names_after, &units[index - 1]))
            .unwrap_or_else(|| self.pages.last().and_then(|page| page.name.clone()))
    }

    /// The unit that starts the next page when the one at `index` does not
    /// fit: itself, or an earlier one if the page should not end there. The
    /// units before `first` are on the pages before, or go over the break to
    /// this one. `None` moves the whole box.
    #[allow(clippy::too_many_arguments)]
    fn break_before(
        &self,
        fragment: &Fragment,
        children: &[Fragment],
        units: &[Unit],
        repeated: &Repeated,
        index: usize,
        first: usize,
        must: bool,
    ) -> Option<usize> {
        let is_in = |set: &HashSet<NodeId>, unit: &Unit| {
            unit.items.iter().any(|&item| Self::marked(set, &children[item]))
        };
        let line = |index: usize| {
            let unit = units.get(index);
            unit.is_some_and(|unit| is_line(&children[unit.items[0]]))
        };
        let (orphans, widows) = self
            .style(fragment)
            .map_or((2, 2), |style| (style.orphans as usize, style.widows as usize));
        let is_good = |at: usize| {
            if is_in(&self.breaks.avoid_after, &units[at - 1])
                || is_in(&self.breaks.avoid_before, &units[at])
                || units[at - 1].items.iter().any(|&item| repeated.header == Some(item))
            {
                return false;
            }
            if !(line(at - 1) && line(at)) {
                return true;
            }
            let mut start = at;
            while start > 0 && line(start - 1) {
                start -= 1;
            }
            let after = (at..units.len()).take_while(|&one| line(one)).count();
            // Lines that go on from the page before are no orphans.
            after >= widows && (start < first || at - start >= orphans)
        };
        let earliest = first.max(1);
        // Where units before `first` end on this page, the break can be there.
        let good = (earliest..=index)
            .rev()
            .filter(|&at| at > first || at == index)
            .find(|&at| is_good(at));
        match good {
            Some(at) => Some(at),
            None if first == 0 && !must => None,
            None => (index > 0).then_some(index),
        }
    }

    /// The header and the footer of a table that goes on over a page, if there
    /// is room for them on each one.
    fn repeated_sections(
        &mut self,
        children: &[Fragment],
        page: usize,
        area: &Area<'_>,
    ) -> Repeated {
        let section = |display: Display| {
            children.iter().position(|child| {
                child.table_part == Some(FragmentTablePart::Section)
                    && self.style(child).is_some_and(|style| style.display == display)
            })
        };
        let repeated = Repeated {
            header: section(Display::TableHeaderGroup),
            footer: section(Display::TableFooterGroup),
        };
        if repeated.header.is_none() && repeated.footer.is_none() {
            return repeated;
        }
        let room = self.end(page, area) - self.page(page).top;
        let fits = |height: LayoutUnit| height.to_f64() * MOST_REPEATED <= room.to_f64();
        Repeated {
            header: repeated.header.filter(|_| fits(repeated.head(children))),
            footer: repeated.footer.filter(|_| fits(repeated.foot(children))),
        }
    }

    /// Put copies of the header and footer on the pages that a table goes on
    /// to: `pages` are the table's first one, that of its header and the last.
    fn repeat_sections(
        &mut self,
        fragment: &mut Fragment,
        originals: &[Fragment],
        repeated: &Repeated,
        origin: LayoutUnit,
        (_, header_page, last): (usize, usize, usize),
        area: &Area<'_>,
    ) {
        if let Some(header) = repeated.header {
            for page in header_page + 1..=last {
                let mut copy = originals[header].clone();
                copy.offset.top = self.start(page, area) - origin;
                fragment.children.push(copy);
            }
        }
        if let Some(footer) = repeated.footer {
            for page in header_page..last {
                let mut copy = originals[footer].clone();
                copy.offset.top = self.end(page, area) - copy.size.height - origin;
                fragment.children.push(copy);
            }
        }
    }

    /// Leave out of a row, a cell and what is in it the places of the
    /// repeated header and footer.
    fn cut_decorations(
        &mut self,
        fragment: &mut Fragment,
        top: LayoutUnit,
        mut page: usize,
        area: &Area<'_>,
    ) {
        let zero = LayoutUnit::zero();
        let mut is_cut = false;
        let mut outer = Some(area);
        while let Some(one) = outer {
            is_cut |= one.head > zero || one.foot > zero;
            outer = one.outer;
        }
        let bottom = top + fragment.size.height;
        if !is_cut || bottom <= self.end(page, area) {
            return;
        }
        let mut parts = Vec::new();
        while self.failure.is_none() {
            let start = self.start(page, area).max_of(top);
            let end = self.end(page, area).min_of(bottom);
            if end > start {
                parts.push(PhysicalRect::new(
                    PhysicalOffset::new(zero, start - top),
                    PhysicalSize::new(fragment.size.width, end - start),
                ));
            }
            if self.page(page).bottom() >= bottom {
                break;
            }
            page += 1;
        }
        fragment.decoration_clip_rects = parts;
    }
}

/// How much of a page a table's header or footer may take, at most, to be
/// repeated: a quarter.
const MOST_REPEATED: f64 = 4.0;

/// The sections of a table that are repeated, by their place among its
/// children.
struct Repeated {
    header: Option<usize>,
    footer: Option<usize>,
}

impl Repeated {
    fn has(&self, child: usize) -> bool {
        self.header == Some(child) || self.footer == Some(child)
    }

    fn head(&self, children: &[Fragment]) -> LayoutUnit {
        self.header
            .map_or(LayoutUnit::zero(), |header| children[header].size.height)
    }

    fn foot(&self, children: &[Fragment]) -> LayoutUnit {
        self.footer
            .map_or(LayoutUnit::zero(), |footer| children[footer].size.height)
    }
}

impl Placed {
    /// Whether it started on a page before `page`, where it ends.
    fn goes_on(&self, pages: &[FlowPage], page: usize) -> bool {
        self.top < pages[page].top
    }
}

/// A line of text.
fn is_line(fragment: &Fragment) -> bool {
    fragment.node_id.is_none()
        && fragment.kind == FragmentKind::Box
        && fragment.baseline_offset > 0.0
}

/// A part of a table that is painted behind all rows.
fn is_backdrop(fragment: &Fragment) -> bool {
    matches!(
        fragment.table_part,
        Some(
            FragmentTablePart::GridDecoration
                | FragmentTablePart::Column { .. }
                | FragmentTablePart::ColumnGroup { .. }
        )
    )
}

/// Where a box is in the flow, without its relative position.
fn flow_top(fragment: &Fragment) -> LayoutUnit {
    fragment.offset.top - fragment.fragmentation_visual_offset.top
}

/// Make a box longer at its lower edge.
fn lengthen(fragment: &mut Fragment, by: LayoutUnit) {
    let height = |size: &mut PhysicalSize| {
        size.height = (size.height + by).max_of(LayoutUnit::zero());
    };
    height(&mut fragment.size);
    if let Some(rect) = &mut fragment.principal_box_rect {
        height(&mut rect.size);
    }
    if let Some(area) = &mut fragment.scroll_area {
        height(&mut area.client_rect.size);
        height(&mut area.content_rect.size);
    }
    let own = PhysicalRect::new(PhysicalOffset::zero(), fragment.size);
    let mut overflow = fragment.overflow_rect.unwrap_or(own).unite(&own);
    for child in &fragment.children {
        let mut shown = PhysicalRect::new(PhysicalOffset::zero(), child.size);
        if let Some(rect) = child.overflow_rect.filter(|_| !child.has_overflow_clip) {
            shown = shown.unite(&rect);
        }
        shown.offset.left = shown.offset.left + child.offset.left;
        shown.offset.top = shown.offset.top + child.offset.top;
        overflow = overflow.unite(&shown);
    }
    fragment.overflow_rect = (overflow != own).then_some(overflow);
}
