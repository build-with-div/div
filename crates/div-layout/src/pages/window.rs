//! What one page shows of the flow that [`super::paginate`] has broken.
//!
//! Blocks, table sections and rows that are on other pages are left out. A table
//! with collapsed borders also gets the rows it has on the page: its borders
//! are painted from its grid and the places of those rows.

use div_dom::Document;
use div_geometry::LayoutUnit;
use div_style::Display;

use super::is_backdrop;
use crate::{Fragment, FragmentKind, FragmentTablePart};

/// The page's upper and lower edge in the flow.
pub(super) type Window = (LayoutUnit, LayoutUnit);

/// A copy of `fragment`, whose top is at `top`, without what is out of
/// `window`.
pub(super) fn window_of(
    doc: &Document,
    fragment: &Fragment,
    top: LayoutUnit,
    window: Window,
) -> Fragment {
    let mut copy = fragment.clone();
    if fragment.kind == FragmentKind::Text || fragment.children.is_empty() {
        return copy;
    }
    let is_table = fragment.table_part == Some(FragmentTablePart::Table);
    let is_flow = fragment.kind == FragmentKind::Viewport
        || (fragment.kind == FragmentKind::Box
            && !fragment.node_id.is_none()
            && matches!(
                doc.node(fragment.node_id).style.display,
                Display::Block | Display::FlowRoot | Display::ListItem
            ));
    // The rows of a table with collapsed borders are counted first.
    let is_open_section = is_section(fragment) && fragment.collapsed_table_section.is_none();
    let mut kept = Vec::new();
    for child in &fragment.children {
        let at = top + child.offset.top;
        let (start, end) = if is_open_section {
            row_extent(child)
        } else {
            extent(child)
        };
        let is_shown = at + end > window.0 && at + start < window.1;
        let can_go = is_flow || is_open_section || (is_table && is_section(child));
        if !is_shown && can_go && start != end {
            continue;
        }
        let is_cut = at + start < window.0 || at + end > window.1;
        kept.push(if is_shown && is_cut {
            window_of(doc, child, at, window)
        } else {
            child.clone()
        });
    }
    if is_table && fragment.collapsed_table_border_data.is_some() {
        show_rows(doc, &mut kept, top, window);
    }
    copy.children = kept.into();
    copy
}

/// The upper and lower end of what a fragment shows, from its top.
pub(super) fn extent(fragment: &Fragment) -> (LayoutUnit, LayoutUnit) {
    let zero = LayoutUnit::zero();
    match fragment.overflow_rect {
        Some(rect) if !fragment.has_overflow_clip => (
            rect.offset.top.min_of(zero),
            rect.bottom().max_of(fragment.size.height),
        ),
        _ => (zero, fragment.size.height),
    }
}

/// The upper and lower end of what a table row shows: a cell over several rows
/// is in the first of them.
pub(super) fn row_extent(row: &Fragment) -> (LayoutUnit, LayoutUnit) {
    row.children.iter().fold(extent(row), |(start, end), cell| {
        let (above, below) = extent(cell);
        let top = cell.offset.top;
        (start.min_of(top + above), end.max_of(top + below))
    })
}

fn is_section(fragment: &Fragment) -> bool {
    fragment.table_part == Some(FragmentTablePart::Section)
}

/// Make each section of a table what the page shows of it, from its first row
/// there to its last, and put the sections in their order on the page. The
/// painter takes the borders between two sections from that order.
fn show_rows(doc: &Document, children: &mut Vec<Fragment>, top: LayoutUnit, window: Window) {
    let is_group = |section: &Fragment, display: Display| {
        !section.node_id.is_none() && doc.node(section.node_id).style.display == display
    };
    // The rows of the bodies are between the repeated header and footer.
    let (mut start, mut end) = window;
    for section in children.iter().filter(|child| is_section(child)) {
        let at = top + section.offset.top;
        if is_group(section, Display::TableHeaderGroup) {
            start = start.max_of(at + section.size.height);
        } else if is_group(section, Display::TableFooterGroup) {
            end = end.min_of(at);
        }
    }
    let mut sections = Vec::new();
    let mut others = Vec::new();
    for mut child in children.drain(..) {
        if child.collapsed_table_section.is_none() {
            others.push(child);
            continue;
        }
        let is_repeated = is_group(&child, Display::TableHeaderGroup)
            || is_group(&child, Display::TableFooterGroup);
        let room = if is_repeated { window } else { (start, end) };
        let at = top + child.offset.top;
        show_section_rows(&mut child, (room.0 - at, room.1 - at));
        let at = top + child.offset.top;
        let rows = std::mem::take(&mut child.children).into_vec().into_iter();
        let is_shown = |row: &Fragment| {
            let (start, end) = row_extent(row);
            let at = at + row.offset.top;
            start == end || (at + end > window.0 && at + start < window.1)
        };
        child.children = rows.filter(is_shown).collect::<Vec<_>>().into();
        sections.push(child);
    }
    sections.sort_by_key(|section| section.offset.top.raw());
    // What is behind the rows is painted first.
    let behind = others.iter().filter(|child| is_backdrop(child)).count();
    others.sort_by_key(|child| !is_backdrop(child));
    children.extend(others.drain(..behind));
    children.append(&mut sections);
    children.append(&mut others);
}

/// Make a section the rows it has between `start` and `end`, from its own top.
fn show_section_rows(section: &mut Fragment, (start, end): (LayoutUnit, LayoutUnit)) {
    let zero = LayoutUnit::zero();
    let Some(rows) = section.details.as_mut().and_then(|data| {
        std::sync::Arc::make_mut(data)
            .collapsed_table_section
            .as_mut()
    }) else {
        return;
    };
    // A cell over several rows is in the first of them, so a row can stay for
    // what sticks out of it.
    let places: Vec<_> = section
        .children
        .iter()
        .map(|row| (row.offset.top, row.offset.top + row.size.height))
        .collect();
    let shown = |&(top, bottom): &(LayoutUnit, LayoutUnit)| {
        top < end && bottom > start || top == bottom && top >= start && top < end
    };
    let Some(first) = places.iter().position(shown) else {
        rows.boundaries = vec![zero];
        rows.first_row_is_cut = false;
        rows.last_row_is_cut = false;
        return;
    };
    let last = places.iter().rposition(shown).unwrap_or(first);
    let from = places[first].0.max_of(start);
    let to = places[last].1.min_of(end);
    rows.first_row += first;
    rows.first_row_is_cut = places[first].0 < start;
    rows.last_row_is_cut = places[last].1 > end;
    rows.boundaries = places[first..=last]
        .iter()
        .map(|(top, _)| top.max_of(from) - from)
        .chain([to - from])
        .collect();
    if from == zero && to == section.size.height {
        return;
    }
    section.offset.top = section.offset.top + from;
    section.size.height = to - from;
    section.overflow_rect = None;
    for row in section.children.iter_mut() {
        row.offset.top = row.offset.top - from;
    }
    for clip in &mut section.decoration_clip_rects {
        clip.offset.top = clip.offset.top - from;
    }
}
