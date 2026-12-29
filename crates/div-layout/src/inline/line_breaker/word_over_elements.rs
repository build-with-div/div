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
use div_style::{ComputedStyle, LineBreak, OverflowWrap, WordBreak};

use super::super::items::InlineItemType;
use super::super::line_info::LineInfo;
use super::{
    allows_line_wrap, find_break_opportunities_before, forced_newline, is_breaking_space,
    LineBreaker, FIRST_BREAK_SEARCH,
};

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
    /// Whether the text before or after the place may wrap between any two
    /// letters when it is wider than a line.
    breaks_words: bool,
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

/// What decides where a text may wrap, beside its characters.
type BreakRules = (WordBreak, LineBreak);

fn break_rules(style: &ComputedStyle) -> BreakRules {
    (style.word_break, style.line_break)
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
        if edge.breaks_words && (edge.inside || self.overflows(&edge, after, line)) {
            // A word that no line can hold may break anywhere.
            return false;
        }
        if self.unbreakable_until.is_some_and(|until| until >= after) {
            // The line went on to there already: never try the same again.
            return false;
        }
        self.unbreakable_until = Some(after);
        true
    }

    /// Whether the text at the byte `start` goes on, without a gap, from a
    /// text that is before it on the line.
    pub(super) fn word_begins_in_another_element(&self, start: usize, line: &LineInfo) -> bool {
        !self.items_data.text[..start].ends_with(is_breaking_space)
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
                || data.text[at..].starts_with(is_breaking_space)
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
        if inside && !line.items[first..last].iter().any(|r| is_tag(r.item_type)) {
            // The whole piece is of one text, whose own breaks were tried.
            return None;
        }
        Some(WordBreakPoint {
            at,
            start,
            first,
            next,
            inside,
            breaks_words: [previous, next]
                .iter()
                .any(|&item| breaks_words(&data.styles[data.items[item].style_index])),
        })
    }

    /// Whether the text of the line from the edge's start to `end` is wider
    /// than the line.
    fn overflows(&self, edge: &WordBreakPoint, end: usize, line: &LineInfo) -> bool {
        let first_item = line.items[edge.first].item_index;
        self.text_inline_size(first_item, edge.start, end) > line.available_width
    }

    /// The bytes where the text around `edge` may wrap, from the text's start
    /// on the line to the first one after the edge or a little more, and the
    /// end of the text that was looked at.
    ///
    /// A word can go on over any number of elements, and with `overflow-wrap`
    /// each of its lines ends at such an edge. So the text is searched again
    /// only when it is twice as long as before, and not farther than the word
    /// is known not to fit.
    fn breaks_around(&self, edge: &WordBreakPoint, line: &LineInfo) -> (Vec<usize>, usize) {
        let data = self.items_data;
        let mut end = edge.at;
        let mut breaks = Vec::new();
        let mut searched_to = edge.start;
        let mut last_style = &data.styles[data.items[edge.next].style_index];
        for item in &data.items[edge.next..] {
            if is_tag(item.item_type) {
                continue;
            }
            if item.item_type != InlineItemType::Text || item.text_range.start > end {
                break;
            }
            last_style = &data.styles[item.style_index];
            let rest = &data.text[end..item.text_range.end];
            let newline = forced_newline(rest, last_style.white_space);
            end = newline.map_or(item.text_range.end, |at| end + at);
            if newline.is_none() && end - edge.start < 2 * (searched_to - edge.start) {
                continue;
            }
            breaks = self.breaks_past(edge, end, break_rules(last_style));
            searched_to = end;
            if newline.is_some()
                || breaks.last().is_some_and(|&cut| cut > edge.at)
                || (edge.breaks_words && end > edge.at && self.overflows(edge, end, line))
            {
                break;
            }
        }
        if searched_to < end {
            breaks = self.breaks_past(edge, end, break_rules(last_style));
        }
        // A place to wrap follows the rules of the text before it, and text
        // that doesn't wrap has none.
        let behind = breaks.partition_point(|&cut| cut <= edge.at);
        let later = breaks.split_off(behind);
        let mut found = vec![(break_rules(last_style), breaks)];
        let mut cuts = Vec::new();
        for result in &line.items[edge.first..] {
            let style = &data.styles[data.items[result.item_index].style_index];
            if result.item_type != InlineItemType::Text || !allows_line_wrap(style.white_space) {
                continue;
            }
            let rules = break_rules(style);
            let known = found.iter().position(|(others, _)| *others == rules);
            let known = known.unwrap_or_else(|| {
                found.push((rules, self.breaks_past(edge, end, rules)));
                found.len() - 1
            });
            let places = &found[known].1;
            let from = places.partition_point(|&cut| cut <= result.text_range.start);
            let to = places.partition_point(|&cut| cut <= result.text_range.end);
            cuts.extend_from_slice(&places[from..to]);
        }
        cuts.extend(later);
        (cuts, end)
    }

    /// The places to wrap in the text from the edge's start to `end`: all of
    /// them, or as many as there are up to one after the edge. A soft hyphen
    /// is none: it needs its hyphen, which only the text's own breaks draw.
    fn breaks_past(&self, edge: &WordBreakPoint, end: usize, rules: BreakRules) -> Vec<usize> {
        let text = &self.items_data.text[edge.start..end];
        let mut limit = edge.at - edge.start + FIRST_BREAK_SEARCH;
        loop {
            let mut breaks = find_break_opportunities_before(
                text,
                limit.min(text.len()),
                rules.0,
                OverflowWrap::Normal,
                rules.1,
            );
            breaks.retain(|&cut| !text[..cut].ends_with('\u{AD}'));
            breaks.iter_mut().for_each(|cut| *cut += edge.start);
            if limit >= text.len() || breaks.last().is_some_and(|&cut| cut > edge.at) {
                return breaks;
            }
            limit *= 2;
        }
    }

    /// The advance of the text from `start`, in the item `first_item`, to
    /// `end`, without the spaces that a line would drop at its end.
    fn text_inline_size(&self, first_item: usize, start: usize, end: usize) -> LayoutUnit {
        let data = self.items_data;
        let end = start + data.text[start..end].trim_end_matches(' ').len();
        let mut size = LayoutUnit::zero();
        for (index, item) in data.items.iter().enumerate().skip(first_item) {
            if item.text_range.start >= end {
                break;
            }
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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::super::super::items::{CollapseType, InlineItem};
    use super::super::super::items_builder::InlineItemsData;
    use super::super::SEARCHED_BYTES;
    use super::*;

    /// The lines of `texts` in 10px Ahem, each text in an element of its own.
    fn lines(texts: &[&str], width: i32, overflow_wrap: OverflowWrap) -> Vec<String> {
        let style = ComputedStyle::default().derive(|style| {
            style.font_family.families = vec![div_style::FontFamily::Named("Ahem".into())];
            style.font_size = 10.0;
            style.overflow_wrap = overflow_wrap;
        });
        let shaped = |text: &str| {
            let fonts = div_text::FontCollection::deterministic_test();
            InlineItemsData::shape_preprocessed_text(text, &style, fonts)
        };
        let mut data = shaped(&texts.concat());
        data.items.clear();
        // Many texts are the same one.
        let mut known = std::collections::HashMap::new();
        let mut start = 0;
        for text in texts {
            let alone = known.entry(*text).or_insert_with(|| shaped(text));
            let end = start + text.len();
            let tag = |item_type, at: usize| InlineItem {
                item_type,
                text_range: at..at,
                node_id: div_dom::NodeId::NONE,
                shape_result: None,
                style_index: 0,
                end_collapse_type: CollapseType::NotCollapsible,
                is_end_collapsible_newline: false,
                bidi_level: 0,
                intrinsic_inline_size: None,
            };
            data.items.push(tag(InlineItemType::OpenTag, start));
            for mut item in alone.items.iter().cloned() {
                item.text_range = item.text_range.start + start..item.text_range.end + start;
                item.style_index = 0;
                data.items.push(item);
            }
            data.items.push(tag(InlineItemType::CloseTag, end));
            start = end;
        }
        data.styles = vec![Arc::new(style)];
        let width = LayoutUnit::from_i32(width);
        let mut breaker = LineBreaker::new(&data, width);
        let mut lines = Vec::new();
        while let Some(line) = breaker.next_line(width) {
            let texts = line.items.iter();
            lines.push(
                texts
                    .map(|item| &data.text[item.text_range.clone()])
                    .collect(),
            );
        }
        lines
    }

    /// A no-break space is white space, but no place to wrap (UAX #14, class
    /// GL): the element after it is in the same word.
    #[test]
    fn a_word_goes_on_after_a_no_break_space() {
        for space in ['\u{A0}', '\u{202F}', '\u{2007}'] {
            let first = format!("XX{space}");
            let word = format!("XX{space}XXXX");
            for wrap in [OverflowWrap::Normal, OverflowWrap::BreakWord] {
                assert_eq!(lines(&["X ", &first, "XXXX"], 80, wrap), ["X", &word]);
            }
            let alone = lines(&[&first, "XXXX", " X"], 50, OverflowWrap::Normal);
            assert_eq!(alone, [&word, "X"]);
        }
    }

    #[test]
    fn a_word_that_no_line_holds_breaks_anywhere() {
        let texts = ["XXX", "XXX", "XXX"];
        assert_eq!(lines(&texts, 40, OverflowWrap::Normal), ["XXXXXXXXX"]);
        assert_eq!(
            lines(&texts, 40, OverflowWrap::Anywhere),
            ["XXXX", "XXXX", "X"]
        );
    }

    /// Four times the text has four times the lines, and each line looks at
    /// its own text only, whether the text is in one element or in many.
    #[test]
    fn a_line_does_not_search_the_text_behind_it() {
        let searched = |texts: &[&str], wrap| {
            let before = SEARCHED_BYTES.get();
            let count = lines(texts, 100, wrap).len();
            (count, SEARCHED_BYTES.get() - before)
        };
        for wrap in [OverflowWrap::BreakWord, OverflowWrap::Anywhere] {
            for (text, repeat, pieces) in [("XXX XX ", 100, 1), ("X", 1, 150), ("X ", 1, 150)] {
                let text = text.repeat(repeat);
                let long = text.repeat(4);
                let (short_lines, short) = searched(&vec![text.as_str(); pieces], wrap);
                let (long_lines, long) = if pieces == 1 {
                    searched(&[&long], wrap)
                } else {
                    searched(&vec![text.as_str(); 4 * pieces], wrap)
                };
                assert!(short_lines >= 15 && long_lines >= 4 * short_lines - 4);
                assert!(short > 0 && long <= 5 * short, "{short} and {long} bytes");
            }
        }
        let (count, bytes) = searched(&["X"; 600], OverflowWrap::Normal);
        assert_eq!(count, 1);
        assert!(bytes < 20 * 600, "{bytes} bytes for one word");
    }
}
