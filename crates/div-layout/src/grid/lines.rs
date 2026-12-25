//! Grid lines: numbers, names and areas, and the placement of an item between
//! them (CSS Grid 2, sections 7.3, 8.3 and 9).

use div_style::{GridLine, GridPlacement, GridTemplateAreas};

/// Lines further than this from the explicit grid count as this far away
/// (CSS Grid 2, section 5.4, allows a limit).
pub(super) const LINE_LIMIT: i64 = 1_000_000;

/// A named grid area in one axis: its name, start line and end line.
#[derive(Debug, Clone, PartialEq)]
struct NamedArea {
    name: String,
    start: i64,
    end: i64,
}

/// The lines of the explicit grid in one axis. Line 0 is its start.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct AxisLines {
    /// The names given to each line, without the ones that areas imply.
    names: Vec<Vec<String>>,
    areas: Vec<NamedArea>,
    /// The number of explicit tracks.
    explicit: i64,
    /// A subgrid has no implicit tracks in this axis.
    bounded: bool,
}

/// Where an item is in one axis, before automatic placement.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum AxisPlacement {
    /// Between two lines, `start < end`.
    Lines { start: i64, end: i64 },
    /// Automatically placed, over this many tracks.
    Auto { span: usize },
}

fn named_areas(areas: &GridTemplateAreas, columns: bool) -> Vec<NamedArea> {
    let mut result: Vec<NamedArea> = Vec::new();
    for (row, cells) in areas.rows.iter().enumerate() {
        for (column, cell) in cells.iter().enumerate() {
            let Some(name) = cell else { continue };
            let index = if columns { column } else { row } as i64;
            match result.iter_mut().find(|area| area.name == *name) {
                Some(area) => {
                    area.start = area.start.min(index);
                    area.end = area.end.max(index + 1);
                }
                None => result.push(NamedArea {
                    name: name.clone(),
                    start: index,
                    end: index + 1,
                }),
            }
        }
    }
    result
}

/// How many tracks `areas` makes explicit in one axis.
pub(super) fn area_track_count(areas: &GridTemplateAreas, columns: bool) -> usize {
    if columns {
        areas.rows.iter().map(Vec::len).max().unwrap_or(0)
    } else {
        areas.rows.len()
    }
}

impl AxisLines {
    /// The lines of a grid whose template names `names`, one list for each
    /// line, and that has `explicit` tracks.
    pub(super) fn new(
        names: Vec<Vec<String>>,
        explicit: usize,
        areas: &GridTemplateAreas,
        columns: bool,
    ) -> Self {
        Self {
            names,
            areas: named_areas(areas, columns),
            explicit: explicit as i64,
            bounded: false,
        }
    }

    /// The lines of a subgrid over the tracks `start..start + span` of this
    /// axis, counted from the end if the subgrid runs the other way. `names`
    /// and `areas` are the subgrid's own.
    pub(super) fn subgrid(
        &self,
        start: i64,
        span: usize,
        reversed: bool,
        mut names: Vec<Vec<String>>,
        areas: &GridTemplateAreas,
        columns: bool,
    ) -> Self {
        let span = span as i64;
        names.resize(span as usize + 1, Vec::new());
        for (index, inherited) in self.names.iter().enumerate() {
            let line = index as i64 - start;
            if (0..=span).contains(&line) {
                let line = if reversed { span - line } else { line };
                names[line as usize].extend(inherited.iter().cloned());
            }
        }
        let mut areas = named_areas(areas, columns);
        areas.retain(|area| area.start < span);
        for area in &mut areas {
            area.end = area.end.min(span);
        }
        // An area that lies partly outside keeps the part inside.
        for area in &self.areas {
            let (from, to) = (area.start - start, area.end - start);
            if from < span && to > 0 {
                let (from, to) = (from.max(0), to.min(span));
                let (start, end) = if reversed {
                    (span - to, span - from)
                } else {
                    (from, to)
                };
                areas.push(NamedArea {
                    name: area.name.clone(),
                    start,
                    end,
                });
            }
        }
        Self {
            names,
            areas,
            explicit: span,
            bounded: true,
        }
    }

    pub(super) fn explicit(&self) -> usize {
        self.explicit as usize
    }

    pub(super) fn is_bounded(&self) -> bool {
        self.bounded
    }

    /// The explicit lines called `name`, in order.
    fn named(&self, name: &str) -> Vec<i64> {
        let mut lines: Vec<i64> = self
            .names
            .iter()
            .enumerate()
            .filter(|(_, names)| names.iter().any(|value| value == name))
            .map(|(line, _)| line as i64)
            .collect();
        let start = name.strip_suffix("-start");
        let end = name.strip_suffix("-end");
        for area in &self.areas {
            if start == Some(area.name.as_str()) {
                lines.push(area.start);
            }
            if end == Some(area.name.as_str()) {
                lines.push(area.end);
            }
        }
        lines.sort_unstable();
        lines.dedup();
        lines
    }

    /// The line that a `<grid-line>` without `span` names. When too few lines
    /// have the name, every implicit line on that side has it.
    fn line(&self, line: &GridLine, end: bool) -> Option<i64> {
        let GridLine::Line { index, name } = line else {
            return None;
        };
        let Some(name) = name else {
            return match *index {
                0 => None,
                index if index > 0 => Some(i64::from(index) - 1),
                index => Some(self.explicit + 1 + i64::from(index)),
            };
        };
        if *index == 0 {
            let edge = if end { "end" } else { "start" };
            if let Some(line) = self.named(&format!("{name}-{edge}")).first() {
                return Some(*line);
            }
        }
        let lines = self.named(name);
        let count = lines.len() as i64;
        let index = if *index == 0 { 1 } else { i64::from(*index) };
        Some(if index > 0 {
            match lines.get(index as usize - 1) {
                Some(line) => *line,
                None => self.explicit + index - count,
            }
        } else if -index <= count {
            lines[(count + index) as usize]
        } else {
            count + index
        })
    }

    /// The line that `count` lines, or lines called `name`, separate from
    /// `from`.
    fn span_from(&self, from: i64, count: u32, name: Option<&str>, forward: bool) -> i64 {
        let mut rest = i64::from(count.max(1));
        let Some(name) = name else {
            return if forward { from + rest } else { from - rest };
        };
        let mut lines = self.named(name);
        lines.retain(|line| {
            if forward {
                *line > from
            } else {
                *line < from
            }
        });
        if !forward {
            lines.reverse();
        }
        if let Some(line) = lines.get(rest as usize - 1) {
            return *line;
        }
        rest -= lines.len() as i64;
        if forward {
            from.max(self.explicit) + rest
        } else {
            from.min(0) - rest
        }
    }

    /// The lines that both ends of a placement name, before conflicts between
    /// them are settled. A span without a line to count from gives none.
    fn ends(&self, placement: &GridPlacement) -> (Option<i64>, Option<i64>) {
        let start = self.line(&placement.start, false);
        let end = self.line(&placement.end, true);
        let span = |line: &GridLine, from: Option<i64>, forward| match line {
            GridLine::Span { count, name } => {
                Some(self.span_from(from?, *count, name.as_deref(), forward))
            }
            _ => None,
        };
        (
            start.or_else(|| span(&placement.start, end, false)),
            end.or_else(|| span(&placement.end, start, true)),
        )
    }

    /// Settle where an item is in this axis (CSS Grid 2, section 8.3.1).
    pub(super) fn resolve(&self, placement: &GridPlacement) -> AxisPlacement {
        let (start, end) = match self.ends(placement) {
            (Some(start), Some(end)) if end > start => (start, end),
            (Some(start), Some(end)) if end < start => (end, start),
            (Some(start), _) => (start, start + 1),
            (None, Some(end)) => (end - 1, end),
            (None, None) => {
                let span = match (&placement.start, &placement.end) {
                    // Of two spans the one at the end is dropped, and a span to
                    // a named line alone is one track.
                    (GridLine::Span { count, name }, _) | (_, GridLine::Span { count, name }) => {
                        if name.is_none() {
                            (*count).max(1) as usize
                        } else {
                            1
                        }
                    }
                    _ => 1,
                };
                return AxisPlacement::Auto {
                    span: self.clamp_span(span),
                };
            }
        };
        let (first, last) = if self.bounded {
            (0, self.explicit)
        } else {
            (-LINE_LIMIT, LINE_LIMIT)
        };
        let start = start.clamp(first, last - 1);
        AxisPlacement::Lines {
            start,
            end: end.clamp(start + 1, last),
        }
    }

    fn clamp_span(&self, span: usize) -> usize {
        let most = if self.bounded {
            self.explicit()
        } else {
            LINE_LIMIT as usize
        };
        span.min(most).max(1)
    }

    /// The lines an absolutely positioned box is placed on. `None` is an
    /// `auto` line. `first` and `last` are the outer lines of the implicit
    /// grid; a line outside counts as `auto`, and so does a span without a
    /// line to count from (CSS Grid 2, section 10.1).
    pub(super) fn positioned(
        &self,
        placement: &GridPlacement,
        first: i64,
        last: i64,
    ) -> (Option<i64>, Option<i64>) {
        let inside = |line: i64| (first..=last).contains(&line).then_some(line);
        match self.ends(placement) {
            (Some(start), Some(end)) if start > end => (inside(end), inside(start)),
            // Equal lines drop the end line, and one track remains.
            (Some(start), Some(end)) if start == end => (inside(start), inside(start + 1)),
            (start, end) => (start.and_then(inside), end.and_then(inside)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(index: i32, name: &str) -> GridLine {
        GridLine::Line {
            index,
            name: (!name.is_empty()).then(|| name.to_owned()),
        }
    }

    fn lines(names: &[&[&str]]) -> AxisLines {
        let names: Vec<Vec<String>> = names
            .iter()
            .map(|names| names.iter().map(|name| (*name).to_owned()).collect())
            .collect();
        let explicit = names.len() - 1;
        AxisLines::new(names, explicit, &GridTemplateAreas::default(), true)
    }

    /// CSS Grid 2, section 8.3: "If not enough lines with that name exist, all
    /// implicit grid lines are assumed to have that name".
    #[test]
    fn missing_names_count_into_the_implicit_grid() {
        let lines = lines(&[&["a"], &["b"], &["a"], &[]]);
        assert_eq!(lines.line(&line(2, "a"), false), Some(2));
        assert_eq!(lines.line(&line(4, "a"), false), Some(5));
        assert_eq!(lines.line(&line(-3, "a"), false), Some(-1));
        assert_eq!(lines.line(&line(0, "zz"), false), Some(4));
        assert_eq!(lines.span_from(0, 2, Some("a"), true), 4);
        assert_eq!(lines.span_from(3, 3, Some("a"), false), -1);
    }

    /// Section 9: a subgrid keeps the names of the lines it covers, and the
    /// part of an area inside it.
    #[test]
    fn a_subgrid_keeps_names_and_clips_areas() {
        let mut parent = lines(&[&["a"], &["b"], &["c"], &["d"]]);
        parent.areas = vec![NamedArea {
            name: "m".to_owned(),
            start: 0,
            end: 2,
        }];
        let areas = GridTemplateAreas::default();
        let child = parent.subgrid(1, 2, false, Vec::new(), &areas, true);
        assert_eq!(child.named("b"), [0]);
        assert_eq!(child.named("a"), [0i64; 0]);
        assert_eq!(child.named("m-end"), [1]);
        let reversed = parent.subgrid(1, 2, true, Vec::new(), &areas, true);
        assert_eq!(reversed.named("b"), [2]);
        assert_eq!(reversed.named("m-start"), [1]);
        assert_eq!(
            child.resolve(&GridPlacement {
                start: line(5, ""),
                end: GridLine::Auto,
            }),
            AxisPlacement::Lines { start: 1, end: 2 }
        );
    }

    #[test]
    fn an_area_name_with_no_cells_has_no_range() {
        let rows: [&[&str]; 2] = [&["b", "b"], &["c", "."]];
        let areas = GridTemplateAreas {
            rows: rows
                .iter()
                .map(|row| {
                    row.iter()
                        .map(|cell| (*cell != ".").then(|| cell.to_string()))
                        .collect()
                })
                .collect(),
        };
        let range = |name: &str, columns: bool| {
            named_areas(&areas, columns)
                .into_iter()
                .find(|area| area.name == name)
                .map(|area| (area.start, area.end))
        };
        assert_eq!(range("a", true), None);
        assert_eq!(range("a", false), None);
        assert_eq!(range("b", true), Some((0, 2)));
        assert_eq!(range("c", false), Some((1, 2)));
    }
}
