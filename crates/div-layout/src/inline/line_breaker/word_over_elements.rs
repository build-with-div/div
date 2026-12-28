//! Words that go on over the edge of an inline element.
//!
//! The breaker takes the texts of a line one by one, and a text that doesn't
//! fit starts the next line. That is right only when the line may wrap
//! between the two texts. The edge of an inline element is no such place (CSS
//! Text 3, section 5.1): `<b>Note</b>:` is one word. When a line ended there,
//! it either ends at its last real opportunity instead, or, without one, goes
//! on to the end of the word (`tests/fidelity/fixtures/inline-gaps-v1/
//! floats-linux.json`, the `word-over-` boxes). A line that broke a word by
//! force (`overflow-wrap: break-word`) had no better place in that text, but it
//! can have one in the element before, and ends there then.

use div_geometry::LayoutUnit;
use div_style::{ComputedStyle, OverflowWrap, WordBreak};

use super::super::items::InlineItemType;
use super::super::line_info::LineInfo;
use super::{allows_line_wrap, find_break_opportunities, forced_newline, LineBreaker};

/// Where a line ended in text that began in another element.
struct WordBreakPoint {
    /// The byte where the line ended.
    at: usize,
    /// The first byte on the line of the text without a gap up to `at`.
    start: usize,
    /// The index in the line's results of the text at `start`.
    first: usize,
    /// The item of the text that did not fit.
    next: usize,
    /// Whether the line ended inside that text, not before it.
    inside: bool,
}

fn is_tag(item_type: InlineItemType) -> bool {
    matches!(
        item_type,
        InlineItemType::OpenTag | InlineItemType::CloseTag
    )
}

fn breaks_words(style: &ComputedStyle) -> bool {
    matches!(
        style.overflow_wrap,
        OverflowWrap::BreakWord | OverflowWrap::Anywhere
    ) || style.word_break == WordBreak::BreakWord
}

impl LineBreaker<'_> {
    /// Repair a line that ended inside a word, at the edge of an element.
    ///
    /// Returns whether the line goes on, up to `self.unbreakable_until`.
    pub(super) fn keep_word_over_elements(&mut self, line: &mut LineInfo) -> bool {
        if line.has_forced_break || line.has_forced_hyphen {
            return false;
        }
        let Some(edge) = self.element_edge_in_text(line) else {
            return false;
        };
        let (breaks, end) = self.breaks_around(&edge, line);
        if breaks.contains(&edge.at) {
            return false;
        }
        let before = breaks.iter().rev().copied().find(|&cut| cut < edge.at);
        let after = breaks
            .iter()
            .copied()
            .find(|&cut| cut > edge.at)
            .unwrap_or(end);
        if let Some(cut) = before {
            self.end_line_at(cut, line);
            return false;
        }
        let follows_a_box = line.items[..edge.first]
            .iter()
            .any(|result| result.item_type == InlineItemType::AtomicInline);
        if follows_a_box {
            self.end_line_before(edge.first, line);
            return false;
        }
        let style = &self.items_data.styles[self.items_data.items[edge.next].style_index];
        if breaks_words(style)
            && (edge.inside || self.text_inline_size(edge.start, after) > line.available_width)
        {
            // A word that no line can hold may break anywhere.
            return false;
        }
        self.unbreakable_until = Some(after);
        true
    }

    /// Whether the text at the byte `start` goes on, without a gap, from a
    /// text that is before it on the line.
    pub(super) fn word_begins_in_another_element(&self, start: usize, line: &LineInfo) -> bool {
        !self.items_data.text[..start].ends_with(char::is_whitespace)
            && line.items.iter().any(|result| {
                result.item_type == InlineItemType::Text && result.text_range.end == start
            })
    }

    /// The place where the line ended, when only tags are between the text
    /// before it and the text after it.
    fn element_edge_in_text(&self, line: &LineInfo) -> Option<WordBreakPoint> {
        let data = self.items_data;
        let last = line
            .items
            .iter()
            .rposition(|result| !is_tag(result.item_type))?;
        if line.items[last].item_type != InlineItemType::Text {
            return None;
        }
        let previous = line.items[last].item_index;
        let at = line.items[last].text_range.end;
        let inside = at < data.items[previous].text_range.end;
        let next = if inside {
            if !breaks_words(&data.styles[data.items[previous].style_index]) {
                return None;
            }
            previous
        } else {
            let next = previous
                + 1
                + data.items[previous + 1..]
                    .iter()
                    .position(|item| !is_tag(item.item_type))?;
            let item = &data.items[next];
            if item.item_type != InlineItemType::Text
                || item.text_range.start != at
                || data.text[at..].starts_with(char::is_whitespace)
                || self.current_item > next
                || (self.current_item == next && self.current_text_offset > at)
            {
                return None;
            }
            next
        };
        let (mut first, mut start) = (last, at);
        for (index, result) in line.items[..=last].iter().enumerate().rev() {
            match result.item_type {
                InlineItemType::Text if result.text_range.end == start => {
                    (first, start) = (index, result.text_range.start);
                }
                InlineItemType::OpenTag | InlineItemType::CloseTag => {}
                _ => break,
            }
        }
        Some(WordBreakPoint {
            at,
            start,
            first,
            next,
            inside,
        })
    }

    /// The bytes where the text around `edge` may wrap, from the text's start
    /// on the line to the first one after the edge, and the end of the text
    /// that was looked at.
    fn breaks_around(&self, edge: &WordBreakPoint, line: &LineInfo) -> (Vec<usize>, usize) {
        let data = self.items_data;
        let mut end = edge.at;
        let mut breaks = Vec::new();
        for item in &data.items[edge.next..] {
            if is_tag(item.item_type) {
                continue;
            }
            if item.item_type != InlineItemType::Text || item.text_range.start > end {
                break;
            }
            let style = &data.styles[item.style_index];
            let newline = forced_newline(&data.text[end..item.text_range.end], style.white_space);
            end = newline.map_or(item.text_range.end, |at| end + at);
            breaks = find_break_opportunities(
                &data.text[edge.start..end],
                style.word_break,
                OverflowWrap::Normal,
                style.line_break,
            );
            breaks.iter_mut().for_each(|cut| *cut += edge.start);
            if newline.is_some() || breaks.last().is_some_and(|&cut| cut > edge.at) {
                break;
            }
        }
        let texts = &line.items[edge.first..];
        breaks.retain(|&cut| {
            // A soft hyphen needs its hyphen, which only the text's own
            // breaks draw; text that doesn't wrap has no opportunity.
            !data.text[..cut].ends_with('\u{AD}')
                && texts
                    .iter()
                    .filter(|result| result.item_type == InlineItemType::Text)
                    .find(|result| result.text_range.start < cut && cut <= result.text_range.end)
                    .is_none_or(|result| {
                        let style = data.items[result.item_index].style_index;
                        allows_line_wrap(data.styles[style].white_space)
                    })
        });
        (breaks, end)
    }

    /// The advance of the text from `start` to `end`, without the spaces that
    /// a line would drop at its end.
    fn text_inline_size(&self, start: usize, end: usize) -> LayoutUnit {
        let data = self.items_data;
        let end = start + data.text[start..end].trim_end_matches(' ').len();
        let mut size = LayoutUnit::zero();
        for (index, item) in data.items.iter().enumerate() {
            let from = item.text_range.start.max(start);
            let to = item.text_range.end.min(end);
            if item.item_type == InlineItemType::Text && from < to {
                size = size + self.measure_text_range(index, from, to);
            }
        }
        size
    }

    /// End the line at `cut`, a byte inside or at the end of one of its texts.
    fn end_line_at(&mut self, cut: usize, line: &mut LineInfo) {
        let Some(index) = line.items.iter().position(|result| {
            result.item_type == InlineItemType::Text
                && result.text_range.start < cut
                && cut <= result.text_range.end
        }) else {
            return;
        };
        if cut < line.items[index].text_range.end {
            let item = line.items[index].item_index;
            let size = self.measure_text_range(item, line.items[index].text_range.start, cut);
            self.end_line_before(index + 1, line);
            line.used_width = line.used_width - line.items[index].inline_size + size;
            line.items[index].inline_size = size;
            line.items[index].text_range.end = cut;
            self.current_item = item;
            self.current_text_offset = cut;
            return;
        }
        let next = line.items[index + 1..]
            .iter()
            .position(|result| !is_tag(result.item_type));
        self.end_line_before(next.map_or(line.items.len(), |next| index + 1 + next), line);
    }

    /// Give the line's results from `index` on back, with the elements that
    /// open right before them.
    fn end_line_before(&mut self, mut index: usize, line: &mut LineInfo) {
        while index > 0 && line.items[index - 1].item_type == InlineItemType::OpenTag {
            index -= 1;
        }
        for result in line.items.drain(index..) {
            line.used_width = line.used_width - result.inline_size;
            self.current_item = self.current_item.min(result.item_index);
        }
        self.current_text_offset = 0;
    }
}
