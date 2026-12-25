//! The text of a text field as AccessKit text runs: one for each line, with
//! the lengths, words and places of its characters, so that a screen reader
//! can follow the caret by character, word and line.

use crate::accessibility::{node_id, text_node_id};
use crate::{ControlState, Engine, NodeHandle};
use accesskit::{Node, NodeId, Rect, Role, TextPosition, TextSelection};
use div_dom::NodeId as DomNodeId;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

/// AccessKit stores the place of a word in a run in one byte.
const LONGEST_RUN: usize = 250;

/// A run's own id: the first run of a control has the id the control's text
/// always had; the others carry their number. The generation is cut, which
/// only has to tell nodes of one tree apart.
fn run_id(handle: NodeHandle, run: usize) -> NodeId {
    if run == 0 {
        return text_node_id(handle);
    }
    NodeId(
        3 << 62
            | u64::from(handle.index & 0xff_ffff) << 38
            | (run as u64 & 0xf_ffff) << 18
            | u64::from(handle.generation & 0x3_ffff),
    )
}

/// The lengths in bytes of what the caret steps over one at a time.
pub(crate) fn character_lengths(text: &str) -> Vec<u8> {
    let mut lengths = Vec::new();
    for grapheme in text.graphemes(true) {
        match u8::try_from(grapheme.len()) {
            Ok(length) => lengths.push(length),
            Err(_) => lengths.extend(grapheme.chars().map(|character| character.len_utf8() as u8)),
        }
    }
    lengths
}

/// Where words start, counted in characters. The space after a word belongs
/// to it.
fn word_starts(text: &str, lengths: &[u8]) -> Vec<u8> {
    let mut starts = Vec::new();
    let mut words = text
        .split_word_bound_indices()
        .filter(|(_, word)| !word.trim().is_empty())
        .map(|(start, _)| start)
        .peekable();
    let mut offset = 0;
    for (index, length) in lengths.iter().enumerate() {
        while words.next_if(|start| *start < offset).is_some() {}
        if words.next_if(|start| *start == offset).is_some() {
            starts.extend(u8::try_from(index));
        }
        offset += usize::from(*length);
    }
    starts
}

/// The byte ranges of the runs, and whether each goes on the line before it.
fn split(value: &str, lines: &[usize]) -> Vec<(Range<usize>, bool)> {
    let mut starts: Vec<usize> = std::iter::once(0)
        .chain(lines.iter().copied())
        .chain(value.match_indices('\n').map(|(at, _)| at + 1))
        .filter(|start| value.is_char_boundary(*start))
        .collect();
    starts.sort_unstable();
    starts.dedup();
    let mut runs = Vec::new();
    for (index, start) in starts.iter().enumerate() {
        let end = starts.get(index + 1).copied().unwrap_or(value.len());
        let mut from = *start;
        let mut count = 0;
        let mut at = *start;
        for length in character_lengths(&value[*start..end]) {
            if count == LONGEST_RUN {
                runs.push((from..at, from != *start));
                from = at;
                count = 0;
            }
            count += 1;
            at += usize::from(length);
        }
        runs.push((from..end, from != *start));
    }
    runs
}

/// The text as it is shown: a password as dots.
fn shown_text(control: &ControlState) -> String {
    if control.password {
        "\u{2022}".repeat(control.value.chars().count())
    } else {
        control.value.clone()
    }
}

/// The place in the shown text of a byte offset in the value.
fn shown_offset(control: &ControlState, offset: usize) -> usize {
    let offset = offset.min(control.value.len());
    if control.password {
        control
            .value
            .char_indices()
            .take_while(|(at, _)| *at < offset)
            .count()
            * '\u{2022}'.len_utf8()
    } else {
        offset
    }
}

fn character_at(text: &str, offset: usize) -> usize {
    let mut at = 0;
    character_lengths(text)
        .iter()
        .take_while(|length| {
            at += usize::from(**length);
            at <= offset
        })
        .count()
}

/// The byte offset in a control's value of a position a screen reader names,
/// or `None` when the position is in no run of the control.
pub(crate) fn value_offset(
    engine: &Engine,
    handle: NodeHandle,
    control: &ControlState,
    position: &TextPosition,
) -> Option<usize> {
    let node = engine.resolve(handle).ok()?;
    let shown = shown_text(control);
    let runs = split(&shown, &engine.text_line_starts(node));
    let run = runs
        .iter()
        .enumerate()
        .find(|(index, _)| run_id(handle, *index) == position.node)
        .map(|(_, (range, _))| range.clone())
        // The control itself stands for its whole text.
        .or_else(|| (position.node == node_id(handle)).then_some(0..shown.len()))?;
    let lengths = character_lengths(&shown[run.clone()]);
    if position.character_index > lengths.len() {
        return None;
    }
    let offset = run.start
        + lengths[..position.character_index]
            .iter()
            .map(|length| usize::from(*length))
            .sum::<usize>();
    if control.password {
        return control
            .value
            .char_indices()
            .map(|(at, _)| at)
            .chain([control.value.len()])
            .nth(offset / '\u{2022}'.len_utf8());
    }
    Some(offset)
}

/// The runs of a text field, first to last.
pub(crate) fn text_runs(
    engine: &Engine,
    handle: NodeHandle,
    control: &ControlState,
    node: DomNodeId,
) -> Vec<(NodeId, Node)> {
    let shown = shown_text(control);
    let runs = split(&shown, &engine.text_line_starts(node));
    let bounds = engine.accessibility_bounds(node);
    let position = |offset: usize| {
        let offset = shown_offset(control, offset);
        let run = runs
            .iter()
            .position(|(range, _)| offset < range.end)
            .unwrap_or(runs.len() - 1);
        let range = runs[run].0.clone();
        TextPosition {
            node: run_id(handle, run),
            character_index: character_at(&shown[range.clone()], offset.saturating_sub(range.start)),
        }
    };
    let selection = TextSelection {
        anchor: position(control.selection_anchor),
        focus: position(control.selection_focus),
    };
    runs.iter()
        .enumerate()
        .map(|(index, (range, _))| {
            let text = &shown[range.clone()];
            let lengths = character_lengths(text);
            let mut run = Node::new(Role::TextRun);
            run.set_value(text);
            run.set_word_starts(word_starts(text, &lengths));
            match engine.run_place(node, &shown, range, &lengths) {
                Some((place, positions, widths)) => {
                    run.set_bounds(place);
                    run.set_character_positions(positions);
                    run.set_character_widths(widths);
                }
                None => {
                    if let Some(bounds) = bounds {
                        run.set_bounds(bounds);
                    }
                }
            }
            run.set_character_lengths(lengths);
            if runs[index].1 {
                run.set_previous_on_line(run_id(handle, index - 1));
            }
            if runs.get(index + 1).is_some_and(|(_, continues)| *continues) {
                run.set_next_on_line(run_id(handle, index + 1));
            }
            if index == 0 {
                run.set_text_selection(selection);
            }
            (run_id(handle, index), run)
        })
        .collect()
}

impl Engine {
    /// Where the lines of a text control start, in its shown text, in the
    /// latest layout.
    fn text_line_starts(&self, node: DomNodeId) -> Vec<usize> {
        self.latest_editor(node).map_or_else(Vec::new, |editor| {
            editor.layout.lines.iter().map(|line| line.start).collect()
        })
    }

    fn latest_editor(&self, node: DomNodeId) -> Option<div_layout::text_control::TextControlEditor> {
        div_layout::text_control::value_editor(&self.document, self.reveal_fragment(node)?)
    }

    /// The box of a run, and the left edge and width of each character in it.
    #[allow(clippy::type_complexity)]
    fn run_place(
        &self,
        node: DomNodeId,
        shown: &str,
        range: &Range<usize>,
        lengths: &[u8],
    ) -> Option<(Rect, Vec<f32>, Vec<f32>)> {
        let editor = self.latest_editor(node)?;
        let layout = &editor.layout;
        if layout.rtl || layout.len() != shown.len() {
            return None;
        }
        let world = self.fragment_box_worlds.get(&node)?;
        let data = self.document.node(node);
        let caret = |offset, upstream| layout.caret_rect(offset, upstream, 0.0);
        let mut offset = range.start;
        let mut edges = vec![caret(offset, false)];
        for length in lengths {
            offset += usize::from(*length);
            let ends_line = shown[..offset].ends_with('\n');
            edges.push(if ends_line {
                edges[edges.len() - 1]
            } else {
                caret(offset, true)
            });
        }
        let first = edges[0];
        if edges.windows(2).any(|pair| pair[1].x < pair[0].x) {
            return None;
        }
        let last = edges[edges.len() - 1];
        let left = editor.origin.0 - data.scroll_left;
        let top = editor.origin.1 - data.scroll_top + first.y;
        let (x, y) = world.project_point(left + first.x, top);
        let (right, bottom) = world.project_point(left + last.x, top + first.height);
        let css = |value: f32| self.css_px(f64::from(value));
        let positions: Vec<f32> = edges[..lengths.len()]
            .iter()
            .map(|edge| css(edge.x - first.x) as f32)
            .collect();
        let widths = edges
            .windows(2)
            .map(|pair| css(pair[1].x - pair[0].x) as f32)
            .collect();
        Some((
            Rect::new(css(x), css(y), css(right), css(bottom)),
            positions,
            widths,
        ))
    }
}
