//! The caret of an editing host: where it can stand, how the keys move it,
//! and what Ctrl+A selects. All of it stays inside the host.
//!
//! The recorded moves are the `caret`, `extend`, `collapse`, `all` and `atom`
//! cases of `tests/fidelity/fixtures/editing-host-keys-v1/moves-linux.json`.

use super::*;
use crate::mac_editing::{extended, moved_end, Reach};
use crate::page_selection::PageSelection;
use crate::page_text::{HostCell, PageText};
use crate::paragraph_moves::edge_line;
use crate::{InvalidationClass, SceneRect};
use div_style::Direction;

/// How far a key takes the caret of an editing host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostMove {
    /// The next character to the left or the right.
    Character,
    /// The start of the word on the left or the end of the one on the right,
    /// and the other way round where text runs from right to left.
    Word,
    /// The line above or below.
    Line,
    /// The last line of the paragraph above or the first of the one below.
    Paragraph,
    /// The start or the end of the paragraph, and from there that of the next
    /// one in the same direction.
    ParagraphEdge,
    /// Seven eighths of the visible height up or down.
    Page,
    /// The start or the end of the line.
    LineEdge,
    /// The start or the end of the host.
    Document,
}

/// What a key would select. [`Engine::commit_host_move`] does it, unless a
/// `selectstart` listener refuses.
#[derive(Debug, Clone, Copy)]
pub struct HostMovePlan {
    selection: PageSelection,
    column: Option<f32>,
    /// The caret is at the end of a line that wraps, not at the start of the
    /// next one, which is the same place in the text.
    upstream: bool,
    /// Whether anything moves.
    pub changes: bool,
    /// Where `selectstart` goes, if this begins a selection.
    pub select_start: Option<NodeHandle>,
}

/// A place for the caret, before cell `cell`.
struct Stop {
    place: PagePoint,
    /// The place in the host's text.
    at: usize,
    cell: usize,
    line: usize,
    /// The caret is beside the cell after it, not the one before.
    leading: bool,
}

struct StopLine {
    first: usize,
    last: usize,
    /// The line goes on below, where the caret has the same place.
    wraps: bool,
}

struct HostStops<'a> {
    engine: &'a Engine,
    page: PageText,
    host: NodeHandle,
    cells: Vec<HostCell>,
    stops: Vec<Stop>,
    lines: Vec<StopLine>,
}

impl HostStops<'_> {
    fn point(&self, cell: usize, after: bool) -> Option<PagePoint> {
        let (page, engine) = (&self.page, self.engine);
        match self.cells[cell] {
            HostCell::Text(first, last) => engine.page_point(if after {
                (page.items[last - 1].node, page.items[last - 1].end)
            } else {
                (page.items[first].node, page.items[first].start)
            }),
            HostCell::Space(item) | HostCell::Hard(item) | HostCell::Empty(item) => {
                engine.page_point((page.items[item].node, page.items[item].start))
            }
            HostCell::Atom(node) => {
                let node = engine.page_point((node, 0))?.node;
                let gap = engine.editing_gap_before(node).ok()?;
                Some(PagePoint {
                    offset: gap.offset + usize::from(after),
                    ..gap
                })
            }
            HostCell::Edge => None,
        }
    }

    fn layout_line(&self, cell: Option<&HostCell>) -> Option<usize> {
        match cell {
            Some(HostCell::Text(first, _)) => {
                let run = self.page.runs.get(self.page.items[*first].run)?;
                Some(run.line)
            }
            _ => None,
        }
    }

    fn find_stops(&mut self, flow: &HostFlow) {
        let mut shown = None;
        for cell in 0..=self.cells.len() {
            let before = cell.checked_sub(1).map(|before| self.cells[before]);
            let after = self.cells.get(cell).copied();
            let beside = matches!(
                before,
                Some(HostCell::Text(..) | HostCell::Space(_) | HostCell::Atom(_))
            );
            if !beside && matches!(after, None | Some(HostCell::Edge)) {
                continue;
            }
            let line = self.layout_line(after.as_ref());
            let wrapped = beside && line.is_some() && shown.is_some() && line != shown;
            let starts = !beside || wrapped;
            if line.is_some() || starts {
                shown = line;
            }
            let leading = match before {
                _ if starts => true,
                Some(HostCell::Text(..)) => false,
                // Beside noneditable text the caret goes into the next text.
                Some(HostCell::Atom(node)) => {
                    matches!(after, Some(HostCell::Text(..)))
                        && self.engine.document.node(node).replaced.is_none()
                        && self.engine.document.node(node).form_control.is_none()
                }
                _ => after.is_some(),
            };
            let place = if leading {
                self.point(cell, false)
            } else {
                self.point(cell - 1, true)
            };
            let Some((place, at)) = place.and_then(|place| Some((place, flow.index(place)?)))
            else {
                continue;
            };
            let index = self.stops.len();
            if starts || self.lines.is_empty() {
                if let Some(line) = self.lines.last_mut().filter(|_| wrapped) {
                    line.wraps = true;
                }
                self.lines.push(StopLine {
                    first: index,
                    last: index,
                    wraps: false,
                });
            }
            let line = self.lines.len() - 1;
            self.lines[line].last = index;
            self.stops.push(Stop {
                place,
                at,
                cell,
                line,
                leading,
            });
        }
    }

    /// The stop at a point, or else the next one.
    fn stop_at(&self, (at, point): (usize, PagePoint)) -> usize {
        let exact = self.stops.iter().position(|stop| stop.place == point);
        exact
            .or_else(|| self.stops.iter().position(|stop| stop.at >= at))
            .unwrap_or(self.stops.len() - 1)
    }

    fn geometry(&self, stop: usize) -> SceneRect {
        let Stop {
            cell,
            leading,
            place,
            ..
        } = self.stops[stop];
        let edge = |x: f32, bounds: SceneRect| SceneRect {
            x,
            width: 0.0,
            ..bounds
        };
        let run = |item: usize| self.page.runs.get(self.page.items[item].run);
        let found = match (leading, if leading { cell } else { cell - 1 }) {
            (true, cell) => match self.cells[cell] {
                HostCell::Text(item, _) | HostCell::Empty(item) => {
                    let glyph = self.page.items[item].glyph;
                    run(item).map(|run| edge(run.glyph_x(glyph), run.bounds))
                }
                HostCell::Atom(node) => {
                    let bounds = self.engine.node_bounds(node);
                    bounds.map(|bounds| edge(bounds.x, bounds))
                }
                _ => None,
            },
            (false, cell) => match self.cells[cell] {
                HostCell::Text(_, last) => run(last - 1).map(|run| {
                    let own = self.page.items[last - 1].run;
                    let next = self.page.items.get(last).filter(|next| next.run == own);
                    let glyph = next.map_or(usize::MAX, |next| next.glyph);
                    edge(run.glyph_x(glyph), run.bounds)
                }),
                HostCell::Atom(node) => {
                    let bounds = self.engine.node_bounds(node);
                    bounds.map(|bounds| edge(bounds.x + bounds.width, bounds))
                }
                _ => None,
            },
        };
        found
            .or_else(|| self.engine.host_caret_bounds(self.host, place))
            .unwrap_or(SceneRect {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
            })
    }

    /// The direction of a cell's text.
    fn text_is_rtl(&self, cell: Option<usize>) -> Option<bool> {
        let Some(HostCell::Text(item, _)) = self.cells.get(cell?) else {
            return None;
        };
        let item = &self.page.items[*item];
        let piece = self.page.runs.get(item.run)?.piece.as_ref()?;
        Some(piece.is_rtl_at(item.glyph))
    }

    fn x(&self, stop: usize) -> f32 {
        self.geometry(stop).x
    }

    fn nearest(&self, line: usize, x: f32) -> usize {
        let StopLine { first, last, .. } = self.lines[line];
        let away = |stop: &usize| (self.x(*stop) - x).abs();
        (first..=last)
            .min_by(|a, b| away(a).total_cmp(&away(b)))
            .unwrap_or(first)
    }

    fn character(&self, from: usize, exact: bool, forward: bool) -> usize {
        if !forward {
            from.saturating_sub(1)
        } else if exact {
            (from + 1).min(self.stops.len() - 1)
        } else {
            from
        }
    }

    fn word(&self, from: usize, exact: bool, forward: bool) -> usize {
        // The text up to a block, a hard break or something that is no text.
        let in_word =
            |cell: &usize| matches!(self.cells[*cell], HostCell::Text(..) | HostCell::Space(_));
        let cell = self.stops[from].cell;
        let first = (0..cell).rev().take_while(in_word).last().unwrap_or(cell);
        let last = (cell..self.cells.len()).take_while(in_word).last();
        let last = last.map_or(cell, |last| last + 1);
        if cell == if forward { last } else { first } {
            return self.character(from, exact, forward);
        }
        let mut text = String::new();
        let mut starts = Vec::new();
        for cell in &self.cells[first..last] {
            starts.push(text.len());
            let (from, to) = match *cell {
                HostCell::Text(from, to) => (from, to),
                HostCell::Space(item) => (item, item + 1),
                _ => continue,
            };
            for item in from..to {
                text.push_str(self.page.shown(item));
            }
        }
        starts.push(text.len());
        let to = word_move(&text, starts[cell - first], forward, false);
        let to = first + starts.partition_point(|start| *start < to);
        let found = if forward {
            self.stops.iter().position(|stop| stop.cell >= to)
        } else {
            self.stops.iter().rposition(|stop| stop.cell <= to)
        };
        found.unwrap_or(from)
    }

    /// The end of a range at a stop. The later one, at the start of a block's
    /// text, is in the block.
    fn range_end(&self, stop: usize, later: bool) -> PagePoint {
        let Stop { place, cell, .. } = self.stops[stop];
        let edge = cell
            .checked_sub(1)
            .is_some_and(|before| matches!(self.cells[before], HostCell::Edge));
        match self.cells.get(cell) {
            Some(HostCell::Text(item, _)) if later && edge => self
                .page
                .block_place(&self.engine.document, *item)
                .and_then(|place| self.engine.page_point(place))
                .unwrap_or(place),
            _ => place,
        }
    }
}

impl Engine {
    fn host_stops(&self, flow: &HostFlow, root: NodeId, host: NodeHandle) -> Option<HostStops<'_>> {
        let page = PageText::build(self)?;
        let in_line = flow.runs.iter().filter_map(|run| match run.kind {
            HostRunKind::Atom(node) => Some((run.range.start, node, false)),
            _ => None,
        });
        let own_line = flow.lines.iter().map(|line| (line.start, line.block, true));
        let mut atoms: Vec<_> = in_line
            .chain(own_line)
            .filter_map(|(at, node, block)| Some((at, self.resolve(node).ok()?, block)))
            .filter(|(_, node, _)| self.is_editing_atom(*node))
            .collect();
        atoms.sort_by_key(|(at, ..)| *at);
        let atoms: Vec<_> = atoms
            .into_iter()
            .map(|(_, node, block)| (node, block))
            .collect();
        let mut stops = HostStops {
            engine: self,
            cells: page.host_cells(root, &atoms),
            page,
            host,
            stops: Vec::new(),
            lines: Vec::new(),
        };
        stops.find_stops(flow);
        Some(stops)
    }

    fn caret_is_upstream(&self, point: PagePoint) -> bool {
        self.page_selection.upstream == Some(point)
    }

    /// How far Page Up and Page Down go in the host, in device pixels.
    fn host_page_height(&self, host: NodeHandle) -> f32 {
        let start = self.resolve(host).unwrap_or(self.document.root());
        let visible = std::iter::successors(Some(start), |node| {
            let parent = self.document.node(*node).parent;
            (!parent.is_none()).then_some(parent)
        })
        .find_map(|node| self.scrollport(node))
        .map_or(0.0, |(_, client)| client.height);
        self.device_point(0.0, visible * 0.875).1
    }

    /// What a caret key selects in a host. `forward` is to the right, down or
    /// to the end, and `extend` keeps the anchor. `None` if the selection
    /// isn't the host's.
    pub fn plan_host_move(
        &mut self,
        host: NodeHandle,
        to: HostMove,
        forward: bool,
        extend: bool,
    ) -> Result<Option<HostMovePlan>, EngineError> {
        self.update()?;
        let root = self.resolve(host)?;
        let flow = self.host_flow(root, host);
        let Some([anchor, focus]) = self.host_ends(&flow, root, host)? else {
            return Ok(None);
        };
        let current = PageSelection {
            anchor: anchor.1,
            focus: focus.1,
        };
        let stay = HostMovePlan {
            selection: current,
            column: self.page_selection.column,
            upstream: self.caret_is_upstream(focus.1),
            changes: false,
            select_start: None,
        };
        let Some(stops) = self
            .host_stops(&flow, root, host)
            .filter(|stops| !stops.stops.is_empty())
        else {
            return Ok(Some(stay));
        };
        let block = flow
            .places
            .get(&focus.1.node)
            .map_or(host, |place| place.block);
        let rtl = self.document.node(self.resolve(block)?).style.direction == Direction::Rtl;
        let reach = match to {
            HostMove::Character | HostMove::Word => Reach::Word,
            HostMove::Line | HostMove::Paragraph => Reach::Line,
            HostMove::Page => Reach::Page,
            HostMove::LineEdge => Reach::LineEdge,
            HostMove::ParagraphEdge | HostMove::Document => Reach::Edge,
        };
        let ends = (anchor.0, focus.0);
        let (_, from_anchor) = moved_end(self.mac_editing, ends, forward, (reach, extend));
        let start = if from_anchor { anchor } else { focus };
        let from = stops.stop_at(start);
        let exact = stops.stops[from].at == start.0;
        // The line above, unless it has stopped wrapping since.
        let own_line = stops.stops[from].line;
        let above = own_line.checked_sub(1).filter(|above| {
            stay.upstream && stops.lines[*above].wraps && stops.lines[own_line].first == from
        });
        let line = above.unwrap_or(own_line);
        let mut column = None;
        let mut upstream = false;
        let (next, collapses) = match to {
            HostMove::Character if !extend && !current.is_collapsed() => {
                let other = stops.stop_at(anchor);
                let (first, last) = (from.min(other), from.max(other));
                // The end on that side, in the direction that the text has
                // at both ends, or else in that of the block.
                let inside = (
                    stops.text_is_rtl(Some(stops.stops[first].cell)),
                    stops.text_is_rtl(stops.stops[last].cell.checked_sub(1)),
                );
                let turned = match inside {
                    (Some(first), Some(last)) if first == last => first,
                    _ => rtl,
                };
                (if forward != turned { last } else { first }, true)
            }
            HostMove::Character => (stops.character(from, exact, forward != rtl), false),
            HostMove::Word => (stops.word(from, exact, forward != rtl), false),
            HostMove::Document if forward => (stops.stops.len() - 1, false),
            HostMove::Document => (0, false),
            HostMove::LineEdge if !forward => (stops.lines[line].first, false),
            HostMove::LineEdge => {
                upstream = stops.lines[line].wraps;
                (stops.lines[line].last + usize::from(upstream), false)
            }
            HostMove::ParagraphEdge => {
                let ends = |line: usize| !stops.lines[line].wraps;
                let last = stops.lines.len() - 1;
                let line = &stops.lines[edge_line(ends, last, line, forward)];
                (if forward { line.last } else { line.first }, false)
            }
            HostMove::Line | HostMove::Paragraph | HostMove::Page => {
                let own_column = !from_anchor || reach == Reach::Line;
                let x = stay.column.filter(|_| own_column).unwrap_or_else(|| {
                    stops.x(if above.is_some() {
                        stops.lines[line].last
                    } else if own_column {
                        stops.stop_at(focus)
                    } else {
                        from
                    })
                });
                column = Some(x);
                let count = stops.lines.len();
                let target = match (to, forward) {
                    (HostMove::Line, true) => Some(line + 1),
                    (HostMove::Line, false) => line.checked_sub(1),
                    (HostMove::Paragraph, true) => (line..count)
                        .find(|line| !stops.lines[*line].wraps)
                        .map(|line| line + 1),
                    (HostMove::Paragraph, false) => {
                        (0..line).rev().find(|line| !stops.lines[*line].wraps)
                    }
                    _ => {
                        let top = |line: usize| stops.geometry(stops.lines[line].first).y;
                        let (own, by) = (top(line), self.host_page_height(host));
                        if forward {
                            // Past the last line there is only its end.
                            let end = stops.geometry(stops.lines[count - 1].first);
                            let below = (line + 1..count)
                                .take_while(|line| top(*line) <= own + by)
                                .last();
                            below.filter(|_| end.y + end.height > own + by)
                        } else {
                            let first = top(0);
                            let above = (0..line)
                                .rev()
                                .take_while(|line| top(*line) >= own - by)
                                .last();
                            above.filter(|_| first < own - by)
                        }
                    }
                };
                let edge = if forward { stops.stops.len() - 1 } else { 0 };
                let target = target.filter(|line| *line < count);
                (target.map_or(edge, |line| stops.nearest(line, x)), false)
            }
        };
        let selection = if extend {
            let fixed = if from_anchor { focus.1 } else { anchor.1 };
            let other = stops.stop_at(if from_anchor { focus } else { anchor });
            let next = extended(self.mac_editing, (other, from), next, reach);
            if next == other {
                PageSelection {
                    anchor: fixed,
                    focus: fixed,
                }
            } else {
                let fixed = if stops.stops[other].place == fixed {
                    stops.range_end(other, other > next)
                } else {
                    fixed
                };
                let moved = stops.range_end(next, next > other);
                let (anchor, focus) = if from_anchor {
                    (moved, fixed)
                } else {
                    (fixed, moved)
                };
                PageSelection { anchor, focus }
            }
        } else {
            let place = stops.stops[next].place;
            PageSelection {
                anchor: place,
                focus: place,
            }
        };
        let begins = extend && current.is_collapsed() && !selection.is_collapsed();
        Ok(Some(HostMovePlan {
            selection,
            column,
            upstream,
            changes: collapses || selection != current || upstream != above.is_some(),
            select_start: begins.then_some(selection.anchor.node),
        }))
    }

    /// What Ctrl+A selects in a host: all of its content and nothing around
    /// it. `None` if the host is empty.
    pub fn plan_select_host(
        &mut self,
        host: NodeHandle,
    ) -> Result<Option<HostMovePlan>, EngineError> {
        self.update()?;
        let root = self.resolve(host)?;
        let flow = self.host_flow(root, host);
        let current = self.page_selection();
        let ends = self.host_stops(&flow, root, host).and_then(|stops| {
            let (first, last) = (stops.stops.first()?, stops.stops.last()?);
            Some(PageSelection {
                anchor: first.place,
                focus: last.place,
            })
        });
        Ok(ends.map(|selection| HostMovePlan {
            selection,
            column: None,
            upstream: false,
            changes: current != Some(selection),
            select_start: Some(selection.anchor.node),
        }))
    }

    /// Delete the selection, or from the host's caret to the edge of its
    /// visual line.
    pub fn delete_line_in_editing_host(
        &mut self,
        host: NodeHandle,
        direction: TextDirection,
    ) -> Result<bool, EngineError> {
        let caret = self
            .page_selection()
            .is_none_or(|selection| selection.is_collapsed());
        if caret {
            let forward = direction == TextDirection::Forward;
            match self.plan_host_move(host, HostMove::LineEdge, forward, true)? {
                Some(plan) if !plan.selection.is_collapsed() => self.commit_host_move(&plan)?,
                // Backward from its start, the character before the line goes.
                Some(_) if !forward => {}
                _ => return Ok(false),
            }
        }
        self.delete_in_editing_host(host, direction, TextUnit::Grapheme)
    }

    /// Delete the selection, or from the host's caret to the end of its
    /// paragraph. At the end, delete what ends the paragraph.
    pub fn delete_to_paragraph_end_in_editing_host(
        &mut self,
        host: NodeHandle,
    ) -> Result<bool, EngineError> {
        let caret = self
            .page_selection()
            .is_none_or(|selection| selection.is_collapsed());
        if caret {
            if let Some(plan) = self.plan_host_move(host, HostMove::ParagraphEdge, true, true)? {
                if !plan.selection.is_collapsed() {
                    self.commit_host_move(&plan)?;
                }
            }
        }
        self.delete_in_editing_host(host, TextDirection::Forward, TextUnit::Grapheme)
    }

    /// Exchange the characters around the host's caret, as
    /// [`Self::transpose_text`] does in a control.
    pub fn transpose_in_editing_host(&mut self, host: NodeHandle) -> Result<bool, EngineError> {
        self.update()?;
        let root = self.resolve(host)?;
        let flow = self.host_flow(root, host);
        let at = match self.host_ends(&flow, root, host)? {
            Some([(anchor, _), (focus, _)]) if anchor == focus => focus,
            _ => return Ok(false),
        };
        let Some((range, turned)) = transposed(&flow.text, at) else {
            return Ok(false);
        };
        let line = flow.line_at(range.start);
        let ends = (
            flow.text_point(line, range.start),
            flow.text_point(line, range.end),
        );
        let (Some(start), Some(end)) = ends else {
            return Ok(false);
        };
        self.set_page_selection(start, end)?;
        self.type_in_editing_host(host, &turned)
    }

    /// The text of a host, with a line feed between its lines, and where its
    /// selection starts in it.
    pub fn editing_host_text(
        &mut self,
        host: NodeHandle,
    ) -> Result<Option<(String, usize)>, EngineError> {
        self.update()?;
        let root = self.resolve(host)?;
        let flow = self.host_flow(root, host);
        let ends = self.host_ends(&flow, root, host)?;
        Ok(ends.map(|[anchor, focus]| (flow.text, anchor.0.min(focus.0))))
    }

    /// Do what [`Self::plan_host_move`] or [`Self::plan_select_host`] found.
    pub fn commit_host_move(&mut self, plan: &HostMovePlan) -> Result<(), EngineError> {
        self.page_selection.origin = None;
        let kept = self.page_selection.upstream;
        self.replace_page_selection(Some(plan.selection));
        self.page_selection.column = plan.column;
        let upstream = plan.upstream.then_some(plan.selection.focus);
        self.page_selection.upstream = upstream;
        if kept != upstream {
            self.mark_dirty_flags(InvalidationClass::Paint);
        }
        self.reveal_editing_caret()
    }

    /// The point as Chromium keeps it in the history: the later end of a
    /// range is in the block that it starts, and a caret after an image is
    /// beside it.
    pub(super) fn history_point(&self, point: PagePoint, ends_range: bool) -> PagePoint {
        if !self.is_editing_text(point.node) || point.offset != 0 {
            return point;
        }
        let mut gap = point;
        if !ends_range {
            let image = self.previous_sibling(point.node).ok().flatten();
            let image = image.and_then(|node| self.resolve(node).ok());
            let is_image = image.is_some_and(|node| self.document.node(node).replaced.is_some());
            return if is_image {
                self.editing_gap_before(point.node).unwrap_or(point)
            } else {
                point
            };
        }
        while gap.offset == 0 {
            let Ok(outer) = self.editing_gap_before(gap.node) else {
                return point;
            };
            gap = outer;
            let block = self
                .resolve(gap.node)
                .is_ok_and(|id| has_own_lines(self.document.node(id).style.display));
            if block {
                return if gap.offset == 0 { gap } else { point };
            }
        }
        point
    }
}
