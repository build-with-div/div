//! The page's own text as AccessKit text runs: one for each line of each text
//! node, so that a screen reader can read a page by character, word, line and
//! paragraph, and knows where each of them is.
//!
//! AccessKit's rules for a run: its characters' lengths add up to its value, a
//! paragraph ends with a line break, and runs in one line name each other.

use crate::accessibility::text_node_id;
use crate::aria::Semantics;
use crate::page_layout::{Collector, Found};
use crate::text_runs::{character_lengths, run_id, split, word_starts};
use accesskit::{Node, NodeId, Rect, Role, TextDirection};
use div_dom::{ElementTag, NodeId as DomNodeId};
use std::collections::HashMap;
use std::ops::Range;

/// The runs of each text node that a screen reader can read.
pub(crate) type StaticRuns = HashMap<DomNodeId, Vec<(NodeId, Node)>>;

/// A run while the lines around it are not known yet.
struct Run {
    text: DomNodeId,
    id: NodeId,
    line: Option<usize>,
    block: DomNodeId,
    node: Node,
}

/// The part of a text node's rendered text that is on one line, and the
/// fragment that shows it.
struct Line<'a> {
    range: Range<usize>,
    found: &'a Found,
    /// Where the fragment's text starts, from the start of `range`, in
    /// characters; negative when the fragment has more before it.
    shift: isize,
}

pub(crate) fn static_text_runs(semantics: &Semantics<'_>) -> StaticRuns {
    let engine = semantics.engine;
    let mut collector = Collector::new(semantics.document);
    for (layout, world) in engine.layouts() {
        collector.walk(layout, world, None, None);
    }
    let mut runs: Vec<Run> = Vec::new();
    for node in &semantics.order {
        if semantics.tag_name(*node) == Some("br") {
            end_paragraph(runs.last_mut());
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
        if runs.last().is_some_and(|last| last.block != block) {
            end_paragraph(runs.last_mut());
        }
        let mut found: Vec<&Found> = collector
            .found
            .get(node)
            .map_or_else(Vec::new, |found| found.iter().collect());
        found.sort_by_key(|found| found.text_start);
        let lines = lines(text, &found);
        let mut index = 0;
        let mut push = |value: &str, line: Option<(&Line<'_>, usize)>| {
            let lengths = character_lengths(value);
            let mut run = Node::new(Role::TextRun);
            run.set_value(value);
            run.set_word_starts(word_starts(value, &lengths));
            if let Some((bounds, edges, backwards)) =
                line.and_then(|(line, before)| place(semantics, line, before, value, &lengths))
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
                text: *node,
                id: run_id(handle, index),
                line: line.map(|(line, _)| line.found.line),
                block,
                node: run,
            });
            index += 1;
        };
        match &lines {
            Some(lines) => {
                for line in lines {
                    let value = &text[line.range.clone()];
                    for (part, _) in split(value, &[]) {
                        push(
                            &value[part.clone()],
                            Some((line, value[..part.start].chars().count())),
                        );
                    }
                }
            }
            // Its lines can't be told apart, but its words can.
            None => {
                for (part, _) in split(text, &[]) {
                    push(&text[part], None);
                }
            }
        }
    }
    end_paragraph(runs.last_mut());
    for index in 1..runs.len() {
        let (before, after) = runs.split_at_mut(index);
        let (previous, next) = (&mut before[index - 1], &mut after[0]);
        let ended = previous
            .node
            .value()
            .is_some_and(|value| value.ends_with('\n'));
        if !ended && previous.line.is_some() && previous.line == next.line {
            previous.node.set_next_on_line(next.id);
            next.node.set_previous_on_line(previous.id);
        }
    }
    let mut result = StaticRuns::new();
    for run in runs {
        result.entry(run.text).or_default().push((run.id, run.node));
    }
    debug_assert!(result.iter().all(|(node, runs)| semantics
        .handle(*node)
        .is_some_and(|handle| runs[0].0 == text_node_id(handle))));
    result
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
fn end_paragraph(run: Option<&mut Run>) {
    let Some(node) = run.map(|run| &mut run.node) else {
        return;
    };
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

/// The lines of a text, which together are all of it: a space that a line's
/// end removes goes with the line before it. `None` when a fragment shows
/// something else than the text, as one with an ellipsis does.
fn lines<'a>(text: &str, found: &[&'a Found]) -> Option<Vec<Line<'a>>> {
    let mut lines: Vec<Line<'a>> = Vec::with_capacity(found.len());
    let mut end = 0;
    for found in found {
        let core = found.text.trim();
        if core.is_empty() {
            continue;
        }
        let gap = text[end..].find(core)?;
        if !text[end..end + gap].chars().all(char::is_whitespace) {
            return None;
        }
        let start = if let Some(last) = lines.last_mut() {
            last.range.end = end + gap;
            end + gap
        } else {
            0
        };
        let leading = found.text.len() - found.text.trim_start().len();
        lines.push(Line {
            range: start..end + gap + core.len(),
            found,
            shift: text[start..end + gap].chars().count() as isize
                - found.text[..leading].chars().count() as isize,
        });
        end += gap + core.len();
    }
    if !text[end..].chars().all(char::is_whitespace) {
        return None;
    }
    lines.last_mut()?.range.end = text.len();
    Some(lines)
}

/// The box of `value`, which starts `before` characters into the line, the
/// edges of its characters from the side the text starts at, in CSS pixels,
/// and whether that is the right side.
fn place(
    semantics: &Semantics<'_>,
    line: &Line<'_>,
    before: usize,
    value: &str,
    lengths: &[u8],
) -> Option<(Rect, Vec<f32>, bool)> {
    let mut offset = 0;
    let mut characters = Vec::with_capacity(lengths.len() + 1);
    let shift = before as isize - line.shift;
    characters.push(shift.max(0) as usize);
    let mut count = 0;
    for length in lengths {
        let next = offset + usize::from(*length);
        count += value[offset..next].chars().count() as isize;
        characters.push((shift + count).max(0) as usize);
        offset = next;
    }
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
