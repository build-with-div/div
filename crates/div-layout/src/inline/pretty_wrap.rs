//! CSS Text 4 wrap quality: equalize short paragraphs or improve an orphaned
//! ending without moving the earlier lines.

use std::collections::{HashMap, VecDeque};

use div_geometry::LayoutUnit;
use unicode_segmentation::UnicodeSegmentation;

use super::items::InlineItemType;
use super::items_builder::InlineItemsData;
use super::line_breaker::{LineBreaker, LineBreakerCheckpoint};
use super::line_info::LineInfo;

// Limit how much text a late edit can reflow and bound the extra breaker work.
const TAIL_LINES: usize = 4;
const BREAKER_BUDGET: usize = 4096;
const MAX_BALANCE_LINES: usize = 6;

pub(super) struct WrapPlan {
    start: usize,
    widths: Vec<LayoutUnit>,
}

impl WrapPlan {
    pub(super) fn width(&self, line: usize) -> Option<LayoutUnit> {
        self.widths.get(line.checked_sub(self.start)?).copied()
    }
}

fn last_line_has_one_word(line: &LineInfo, text: &str) -> bool {
    if line
        .items
        .iter()
        .any(|item| item.item_type == InlineItemType::AtomicInline)
    {
        return false;
    }
    let mut items = line
        .items
        .iter()
        .filter(|item| item.item_type == InlineItemType::Text);
    let Some(first) = items.next() else {
        return false;
    };
    let last = items.next_back().unwrap_or(first);
    text.get(first.text_range.start..last.text_range.end)
        .is_some_and(|s| s.unicode_words().take(2).count() == 1)
}

pub(super) fn pretty(
    breaker: &mut LineBreaker<'_>,
    text: &str,
    width: LayoutUnit,
    first_width: LayoutUnit,
) -> Option<WrapPlan> {
    let origin = breaker.checkpoint();
    let mut checkpoints = VecDeque::with_capacity(TAIL_LINES + 1);
    checkpoints.push_back(origin);
    let mut count = 0;
    let mut orphan = false;
    while let Some(line) = breaker.next_line(if count == 0 { first_width } else { width }) {
        count += 1;
        // A lone word that already fills a substantial part of the line is
        // not an orphan worth reflowing the paragraph for. Use the remaining
        // space to distinguish those endings from a very short last line.
        let used = line.used_width - line.hang_width;
        orphan = used * 2 < width - used && last_line_has_one_word(&line, text);
        if line.has_forced_break {
            checkpoints.clear();
        } else if checkpoints.len() > TAIL_LINES {
            checkpoints.pop_front();
        }
        checkpoints.push_back(breaker.checkpoint());
    }
    breaker.restore(origin);
    if !orphan {
        return None;
    }
    let lines = checkpoints.len().checked_sub(1)?;
    let start = count - lines;
    let checkpoint = *checkpoints.front()?;
    if lines < 2 {
        return None;
    }
    let result = Search {
        breaker,
        text,
        width,
        budget: BREAKER_BUDGET,
        memo: HashMap::new(),
        balance: false,
    }
    .best(
        checkpoint,
        lines,
        if start == 0 { first_width } else { width },
    );
    breaker.restore(origin);
    result.map(|result| WrapPlan {
        start,
        widths: result.widths,
    })
}

/// Width-only scoring cannot distinguish breaks that create lines with
/// different heights. Preserve the established breaker for those paragraphs.
pub(super) fn has_uniform_text_metrics(
    data: &InlineItemsData,
    block: &div_style::ComputedStyle,
) -> bool {
    data.oof_children.is_empty()
        && data.items.iter().all(|item| {
            let style = &data.styles[item.style_index];
            item.item_type != InlineItemType::AtomicInline
                && style.font_size == block.font_size
                && style.font_family == block.font_family
                && style.line_height == block.line_height
                && style.vertical_align == block.vertical_align
        })
}

/// Balance the lines before the first forced break while preserving their
/// greedy count. Those after it are left as they are, as in Chromium 147 (the
/// group `wraps` of `tests/fidelity/fixtures/generated-lists-v1`).
pub(super) fn balance(
    breaker: &mut LineBreaker<'_>,
    width: LayoutUnit,
    first_width: LayoutUnit,
) -> Option<WrapPlan> {
    let origin = breaker.checkpoint();
    let mut count = 0;
    let mut supported = true;
    while let Some(line) = breaker.next_line(if count == 0 { first_width } else { width }) {
        count += 1;
        if count > MAX_BALANCE_LINES {
            supported = false;
            break;
        }
        if line.has_forced_break {
            break;
        }
    }
    breaker.restore(origin);
    if !supported || count < 2 {
        return None;
    }
    let result = Search {
        breaker,
        text: "",
        width,
        budget: BREAKER_BUDGET,
        memo: HashMap::new(),
        balance: true,
    }
    .best(origin, count, first_width);
    breaker.restore(origin);
    result.map(|result| WrapPlan {
        start: 0,
        widths: result.widths,
    })
}

#[derive(Clone)]
struct Solution {
    cost: f64,
    widths: Vec<LayoutUnit>,
}

struct Search<'a, 'b> {
    breaker: &'a mut LineBreaker<'b>,
    text: &'a str,
    width: LayoutUnit,
    budget: usize,
    balance: bool,
    memo: HashMap<(LineBreakerCheckpoint, usize), Option<Solution>>,
}

impl Search<'_, '_> {
    fn probe(&mut self, from: LineBreakerCheckpoint, width: LayoutUnit) -> Option<LineInfo> {
        self.budget = self.budget.checked_sub(1)?;
        self.breaker.restore(from);
        self.breaker.next_line(width)
    }

    fn best(
        &mut self,
        from: LineBreakerCheckpoint,
        lines: usize,
        width: LayoutUnit,
    ) -> Option<Solution> {
        if let Some(cached) = self.memo.get(&(from, lines)) {
            return cached.clone();
        }
        let mut best: Option<Solution> = None;
        let mut trial = width;
        while let Some(line) = self.probe(from, trial) {
            let next = self.breaker.checkpoint();
            let finished = self.breaker.is_finished();
            let used = line.used_width - line.hang_width;
            if (line.has_forced_break && !self.balance) || next == from {
                break;
            }
            let finished = finished || line.has_forced_break;
            if lines == 1 {
                if finished
                    && used <= width
                    && (self.balance || !last_line_has_one_word(&line, self.text))
                {
                    let slack = f64::from((width - used).to_f32());
                    best = Some(Solution {
                        cost: if self.balance { slack * slack } else { 0.0 },
                        widths: vec![trial],
                    });
                }
                break;
            }
            if !finished && used <= width && !line.has_forced_hyphen {
                if let Some(mut tail) = self.best(next, lines - 1, self.width) {
                    let slack = f64::from((width - used).to_f32());
                    tail.cost += slack * slack;
                    if best.as_ref().is_none_or(|value| tail.cost < value.cost) {
                        tail.widths.insert(0, trial);
                        best = Some(tail);
                    }
                }
            }
            // Find the largest smaller width that actually changes the break.
            // The regular breaker decides legality, including style boundaries,
            // grapheme clusters and Unicode line-breaking opportunities.
            let mut low = 1;
            let mut high = trial.raw() - 1;
            if high < low {
                break;
            }
            let mut earlier = None;
            while low <= high {
                let mid = low + (high - low) / 2;
                if self.probe(from, LayoutUnit::from_raw(mid)).is_none() {
                    break;
                }
                let end = self.breaker.checkpoint();
                if end != next && end != from {
                    earlier = Some(mid);
                    low = mid + 1;
                } else {
                    high = mid - 1;
                }
            }
            let Some(smaller) = earlier else { break };
            trial = LayoutUnit::from_raw(smaller);
        }
        self.memo.insert((from, lines), best.clone());
        best
    }
}
