//! The header and the footer of a table, which are on each page that the
//! table goes on to.
//!
//! What is around them is what Chrome 147 leaves there (the `table-` cases of
//! `tests/fidelity/fixtures/print-v1`): a repeated header starts at the page's
//! edge, or a collapsed border's half below it, and a repeated footer comes
//! right after the page's last row.

use div_geometry::LayoutUnit;
use div_style::Display;

use super::{Area, Paginator};
use crate::{Fragment, FragmentTablePart};

/// How much of a page a table's header or footer may take, at most, to be
/// repeated: a quarter.
const MOST_REPEATED: f64 = 4.0;

/// The sections of a table that are repeated, by their place among its
/// children, and the room for them.
pub(super) struct Repeated {
    pub(super) header: Option<usize>,
    pub(super) footer: Option<usize>,
    /// What each of them takes from a page, with what is around it.
    pub(super) head: LayoutUnit,
    pub(super) foot: LayoutUnit,
    /// What is above a repeated header.
    above: LayoutUnit,
    /// What is between the last row and a repeated footer, and the least that
    /// is below the footer.
    gap: LayoutUnit,
    below: LayoutUnit,
}

impl Repeated {
    pub(super) fn has(&self, child: usize) -> bool {
        self.header == Some(child) || self.footer == Some(child)
    }
}

fn is_section(fragment: &Fragment) -> bool {
    fragment.table_part == Some(FragmentTablePart::Section)
}

impl Paginator<'_> {
    /// The header and the footer of a table that goes on over a page, if there
    /// is room for them on each one.
    pub(super) fn repeated_sections(
        &mut self,
        table: &Fragment,
        page: usize,
        area: &Area<'_>,
    ) -> Repeated {
        let zero = LayoutUnit::zero();
        let children = &table.children;
        let room = self.end(page, area) - self.page(page).top;
        let section = |display: Display| {
            let found = children.iter().position(|child| {
                is_section(child)
                    && self
                        .style(child)
                        .is_some_and(|style| style.display == display)
            });
            let fits = |height: LayoutUnit| height.to_f64() * MOST_REPEATED <= room.to_f64();
            found.filter(|&index| fits(children[index].size.height))
        };
        let mut repeated = Repeated {
            header: section(Display::TableHeaderGroup),
            footer: section(Display::TableFooterGroup),
            head: zero,
            foot: zero,
            above: zero,
            gap: zero,
            below: zero,
        };
        let is_collapsed = table.collapsed_table_border_data.is_some();
        let grid = children
            .iter()
            .find(|child| child.table_part == Some(FragmentTablePart::GridDecoration));
        let (start, end) = grid.map_or((zero, table.size.height), |grid| {
            (grid.offset.top, grid.offset.top + grid.size.height)
        });
        let edges = |section: &Fragment| {
            let top = section.offset.top;
            (top, top + section.size.height)
        };
        let others = |at: usize| {
            let others = children.iter().enumerate();
            others.filter(move |(index, child)| *index != at && is_section(child))
        };
        if let Some(header) = repeated.header {
            let (top, bottom) = edges(&children[header]);
            let next = others(header)
                .map(|(_, other)| other.offset.top)
                .filter(|&other| other >= bottom)
                .min();
            if is_collapsed {
                repeated.above = top - start;
            }
            repeated.head = repeated.above + next.unwrap_or(bottom) - top;
        }
        if let Some(footer) = repeated.footer {
            let (top, bottom) = edges(&children[footer]);
            let last = others(footer)
                .map(|(_, other)| edges(other).1)
                .filter(|&other| other <= top)
                .max();
            repeated.gap = top - last.unwrap_or(top);
            repeated.foot = bottom - top + repeated.gap;
            repeated.below = repeated.gap;
            if is_collapsed {
                repeated.below = end - bottom;
                repeated.foot = repeated.foot + repeated.below;
            }
        }
        repeated
    }

    /// Put copies of the header and footer on the pages that a table goes on
    /// to, from the page of its header to the last.
    pub(super) fn repeat_sections(
        &mut self,
        fragment: &mut Fragment,
        originals: &[Fragment],
        repeated: &Repeated,
        origin: LayoutUnit,
        (header_page, last): (usize, usize),
        area: &Area<'_>,
    ) {
        let mut copies = Vec::new();
        let zero = LayoutUnit::zero();
        let rows = Area {
            outer: Some(area),
            head: repeated.head,
            foot: repeated.foot,
            first: header_page,
        };
        if let Some(header) = repeated.header {
            for page in header_page + 1..=last {
                if self.taken(page, &rows).0 == zero {
                    continue;
                }
                let mut copy = originals[header].clone();
                copy.offset.top = self.start(page, area) + repeated.above - origin;
                copies.push(copy);
            }
        }
        if let Some(footer) = repeated.footer {
            let sections = || {
                let children = fragment.children.iter().enumerate();
                children.filter(|(index, child)| is_section(child) && *index != footer)
            };
            let places: Vec<(LayoutUnit, LayoutUnit)> = sections()
                .flat_map(|(_, section)| {
                    let top = origin + section.offset.top;
                    section.children.iter().map(move |row| {
                        let top = top + row.offset.top;
                        (top, top + row.size.height)
                    })
                })
                .collect();
            for page in header_page..last {
                if self.taken(page, &rows).1 == zero {
                    continue;
                }
                let mut copy = originals[footer].clone();
                let start = self.page(page).top;
                let end = self.end(page, area);
                let lowest = end - repeated.below - copy.size.height;
                let last_row = places
                    .iter()
                    .filter(|&&(top, bottom)| top < end && bottom > start)
                    .map(|&(_, bottom)| bottom)
                    .max();
                let top = last_row.map_or(lowest, |bottom| bottom + repeated.gap);
                copy.offset.top = top.min_of(lowest) - origin;
                copies.push(copy);
            }
        }
        for copy in copies {
            fragment.children.push(copy);
        }
    }
}
