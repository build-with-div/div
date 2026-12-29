//! The page's own text as AccessKit text runs: one for each line of each text
//! node, so that a screen reader can read a page by character, word, line and
//! paragraph, and knows where each of them is.
//!
//! AccessKit's rules for a run: its characters' lengths add up to its value, a
//! paragraph ends with a line break, and runs in one line name each other.

use crate::aria::Semantics;
use crate::page_layout::{Collector, Found};
use crate::text_runs::{character_lengths, run_id, split, word_starts};
use crate::Engine;
use accesskit::{Node, NodeId, Rect, Role, TextDirection};
use div_compositor::SceneRect;
use div_dom::{ElementTag, NodeId as DomNodeId};
use std::collections::HashMap;
use std::ops::Range;

/// The runs of each text node that is on the page. What stands beside them is
/// known once the tree says which of them a screen reader gets: [`join`].
pub(crate) type StaticRuns = HashMap<DomNodeId, Vec<Run>>;

pub(crate) struct Run {
    pub id: NodeId,
    pub node: Node,
    pub place: RunPlace,
}

/// Where a run is on the page.
#[derive(Clone, Copy)]
pub(crate) struct RunPlace {
    /// What is read as one text: the text node, or the element around it that
    /// says it.
    pub whole: DomNodeId,
    line: Option<usize>,
    block: DomNodeId,
    /// How many `<br>` are before it in the document.
    breaks: usize,
}

/// The part of a text node's rendered text that is on one line, and the
/// fragment that shows it.
struct Line<'a> {
    range: Range<usize>,
    found: &'a Found,
    /// Which character of the fragment shows each character of `range`. One
    /// that isn't shown has the place of the next one that is.
    places: Vec<usize>,
}

pub(crate) fn static_text_runs(semantics: &Semantics<'_>) -> StaticRuns {
    let engine = semantics.engine;
    let mut collector = Collector::new(semantics.document);
    for (layout, world) in engine.layouts() {
        collector.walk(layout, world, None, None);
    }
    let mut result = StaticRuns::new();
    let mut breaks = 0;
    for node in &semantics.order {
        if semantics.tag_name(*node) == Some("br") {
            breaks += 1;
            continue;
        }
        if semantics.document.node(*node).tag != ElementTag::Text {
            continue;
        }
        let (Some(text), Some(handle)) = (semantics.texts.get(node), semantics.handle(*node))
        else {
            continue;
        };
        if !semantics.shows_text(*node) || text.is_empty() {
            continue;
        }
        let block = block_of(semantics, *node);
        let mut runs: Vec<Run> = Vec::new();
        let mut found: Vec<&Found> = collector
            .found
            .get(node)
            .map_or_else(Vec::new, |found| found.iter().collect());
        found.sort_by_key(|found| found.text_start);
        let lines = lines(text, &found);
        let mut push = |value: &str, line: Option<(&Line<'_>, &[usize])>| {
            let lengths = character_lengths(value);
            let mut run = Node::new(Role::TextRun);
            run.set_value(value);
            run.set_word_starts(word_starts(value, &lengths));
            if let Some((bounds, edges, backwards)) =
                line.and_then(|(line, places)| place(semantics, line, places, value, &lengths))
            {
                run.set_bounds(bounds);
                run.set_text_direction(if backwards {
                    TextDirection::RightToLeft
                } else {
                    TextDirection::LeftToRight
                });
                run.set_character_widths(
                    edges
                        .windows(2)
                        .map(|pair| pair[1] - pair[0])
                        .collect::<Vec<_>>(),
                );
                run.set_character_positions(&edges[..lengths.len()]);
            } else if let Some(bounds) = engine.accessibility_bounds(*node) {
                run.set_bounds(bounds);
            }
            run.set_character_lengths(lengths);
            runs.push(Run {
                id: run_id(handle, runs.len()),
                node: run,
                place: RunPlace {
                    whole: *node,
                    line: line.map(|(line, _)| line.found.line),
                    block,
                    breaks,
                },
            });
        };
        // `split` adds an empty run after a last line break, for the caret of
        // a field. Text on the page has no line there.
        let parts = |value| {
            let parts = split(value, &[]).into_iter().map(|(part, _)| part);
            parts.filter(|part: &Range<usize>| !part.is_empty())
        };
        match &lines {
            Some(lines) => {
                for line in lines {
                    let value = &text[line.range.clone()];
                    let mut places = &line.places[..];
                    for part in parts(value) {
                        let part = &value[part];
                        let (own, rest) = places.split_at(part.chars().count());
                        push(part, Some((line, own)));
                        places = rest;
                    }
                }
            }
            // Its lines can't be told apart, but its words can.
            None => {
                for part in parts(text) {
                    push(&text[part], None);
                }
            }
        }
        result.insert(*node, runs);
    }
    result
}

/// Say of the runs that a screen reader gets, which are in `nodes` and here in
/// the order of the tree, where a paragraph ends and which are in one line.
/// An adapter looks up a run that another one names, so only these may be
/// named. It also follows a line from the text it reads, and panics when the
/// line leads out of that, so a line ends where a text does.
pub(crate) fn join(runs: &[(NodeId, RunPlace)], nodes: &mut crate::accessibility_nodes::Nodes) {
    for (index, (id, place)) in runs.iter().enumerate() {
        let Some(node) = nodes.get_mut(id) else {
            continue;
        };
        let next = runs.get(index + 1);
        let goes_on =
            next.filter(|(_, next)| next.block == place.block && next.breaks == place.breaks);
        let Some((next, next_place)) = goes_on else {
            end_paragraph(node);
            continue;
        };
        let ended = node.value().is_some_and(|value| value.ends_with('\n'));
        let same_line = place.line.is_some() && place.line == next_place.line;
        if !ended && same_line && place.whole == next_place.whole {
            node.set_next_on_line(*next);
            if let Some(next) = nodes.get_mut(next) {
                next.set_previous_on_line(*id);
            }
        }
    }
}

/// The box around all lines of a text, in the viewport's device pixels.
pub(crate) fn text_bounds(engine: &Engine, node: DomNodeId) -> Option<SceneRect> {
    let mut collector = Collector::new(&engine.document);
    for (layout, world) in engine.layouts() {
        collector.walk(layout, world, None, None);
    }
    let lines = collector.found.get(&node)?.iter();
    lines.map(|found| found.piece.line_bounds()).reduce(|a, b| {
        let (x, y) = (a.x.min(b.x), a.y.min(b.y));
        SceneRect {
            x,
            y,
            width: (a.x + a.width).max(b.x + b.width) - x,
            height: (a.y + a.height).max(b.y + b.height) - y,
        }
    })
}

/// The box whose lines the text is on.
fn block_of(semantics: &Semantics<'_>, node: DomNodeId) -> DomNodeId {
    let mut current = semantics.document.node(node).parent;
    while !current.is_none() {
        let data = semantics.document.node(current);
        if !matches!(
            data.style.display,
            div_style::Display::Inline | div_style::Display::Contents
        ) {
            return current;
        }
        current = data.parent;
    }
    node
}

/// End the paragraph a run is the last of with a line break of no width.
pub(crate) fn end_paragraph(node: &mut Node) {
    let value = node.value().unwrap_or_default();
    if value.ends_with('\n') || node.character_lengths().len() >= usize::from(u8::MAX) {
        return;
    }
    let value = format!("{value}\n");
    let mut lengths = node.character_lengths().to_vec();
    lengths.push(1);
    if let (Some(positions), Some(widths)) = (node.character_positions(), node.character_widths()) {
        let (mut positions, mut widths) = (positions.to_vec(), widths.to_vec());
        let end = positions
            .last()
            .zip(widths.last())
            .map_or(0.0, |(at, width)| at + width);
        positions.push(end);
        widths.push(0.0);
        node.set_character_positions(positions);
        node.set_character_widths(widths);
    }
    node.set_character_lengths(lengths);
    node.set_value(value);
}

/// The lines of a text, which together are all of it: what a line's end
/// removes goes with the line before it, and so does text that an ellipsis
/// stands for. `None` when no fragment shows the text, or one shows something
/// else than the text.
fn lines<'a>(text: &str, found: &[&'a Found]) -> Option<Vec<Line<'a>>> {
    let mut lines: Vec<Line<'a>> = Vec::with_capacity(found.len());
    let mut at = 0;
    for found in found {
        if found.text.trim().is_empty() {
            continue;
        }
        let mut start = None;
        let mut places = Vec::with_capacity(found.text.len());
        for (place, shown) in found.text.chars().enumerate() {
            // Pass over what the line does not show.
            while let Some(next) = text[at..].chars().next() {
                if next == shown || !(next.is_whitespace() || is_invisible(next)) {
                    break;
                }
                // What follows a line break is the next line's indentation.
                let indents = next != '\n' && text[..at].ends_with('\n');
                match lines.last_mut().filter(|_| start.is_none() && !indents) {
                    Some(last) => {
                        last.places.push(last.found.piece.characters);
                        last.range.end += next.len_utf8();
                    }
                    None => {
                        start.get_or_insert(at);
                        places.push(place);
                    }
                }
                at += next.len_utf8();
            }
            if text[at..].starts_with(shown) {
                start.get_or_insert(at);
                places.push(place);
                at += shown.len_utf8();
            } else if !shown.is_whitespace() && !is_invisible(shown) {
                return None;
            }
        }
        lines.push(Line {
            range: start?..at,
            found,
            places,
        });
    }
    let last = lines.last_mut()?;
    let rest = text[at..].chars().map(|_| last.found.piece.characters);
    last.places.extend(rest);
    last.range.end = text.len();
    Some(lines)
}

/// Characters that say something about the text around them: layout can leave
/// them out.
fn is_invisible(character: char) -> bool {
    matches!(character, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{feff}')
}

/// The box of `value`, whose characters the line shows at `places`, the edges
/// of its characters from the side the text starts at, in CSS pixels, and
/// whether that is the right side.
fn place(
    semantics: &Semantics<'_>,
    line: &Line<'_>,
    places: &[usize],
    value: &str,
    lengths: &[u8],
) -> Option<(Rect, Vec<f32>, bool)> {
    let mut offset = 0;
    let mut count = 0;
    let mut characters = Vec::with_capacity(lengths.len() + 1);
    for length in lengths {
        characters.push(*places.get(count)?);
        let next = offset + usize::from(*length);
        count += value[offset..next].chars().count();
        offset = next;
    }
    // The last one ends where the character after it starts.
    let end = places.last().map_or(0, |last| last + 1);
    characters.push(end.min(line.found.piece.characters));
    let (bounds, edges, backwards) = line.found.piece.reading_box(&characters)?;
    let bounds = semantics.engine.css_rect(bounds);
    let css = |value: f32| semantics.engine.css_px(f64::from(value)) as f32;
    Some((
        Rect::new(
            f64::from(bounds.x),
            f64::from(bounds.y),
            f64::from(bounds.x + bounds.width),
            f64::from(bounds.y + bounds.height),
        ),
        edges.into_iter().map(css).collect(),
        backwards,
    ))
}
