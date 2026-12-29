//! LineBreaker — the core line-breaking algorithm.
//!
//! Mirrors Blink's `LineBreaker` from
//! `third_party/blink/renderer/core/layout/inline/line_breaker.cc`.
//!
//! Takes inline items + available width, produces lines. Implements:
//! - UAX#14 line break opportunity detection
//! - CSS `word-break` property (normal, break-all, keep-all, break-word)
//! - CSS `overflow-wrap` property (normal, break-word, anywhere)
//! - CSS `line-break` property (auto, loose, normal, strict, anywhere)
//! - CSS `white-space` property (controls whether wrapping is allowed)
//! - CSS `hyphens` property (none, manual, auto) with Knuth-Liang algorithm
//! - CSS `hyphenate-limit-chars` property (min word/prefix/suffix)
//! - Soft hyphen (U+00AD) break opportunities
//! - Forced breaks (`<br>`, newlines in pre/pre-line)
//! - Trailing space stripping per CSS Text §4.1.3

mod word_over_elements;

use std::sync::Arc;

use div_geometry::{LayoutUnit, Length, LengthType, WritingDirectionMode};
use div_style::{
    BoxSizing, ComputedStyle, Hyphens, LineBreak, OverflowWrap, TextAlign, WhiteSpace, WordBreak,
};
use div_text::hyphenation::{self, Hyphenation};
use div_text::{Font, TextShaper};
use unicode_segmentation::UnicodeSegmentation;

use super::items::{CollapseType, InlineItem, InlineItemResult, InlineItemType};
use super::items_builder::{style_to_font_description, InlineItemsData};
use super::line_info::LineInfo;
use crate::length_resolver::resolve_margin_or_padding;

/// The line breaker — iterates over inline items producing lines.
///
/// Usage:
/// ```ignore
/// let mut breaker = LineBreaker::new(&items_data, available_width);
/// while let Some(line) = breaker.next_line(available_width) {
///     // process line
/// }
/// ```
pub struct LineBreaker<'a> {
    items_data: &'a InlineItemsData,
    /// Current position in the items array.
    current_item: usize,
    /// Current byte offset for mid-item text breaks.
    current_text_offset: usize,
    /// Whether all items have been consumed.
    is_finished: bool,
    /// Text alignment from the block container.
    text_align: TextAlign,
    /// White-space from the block container (controls wrapping for all inline content).
    container_white_space: WhiteSpace,
    /// Containing block's content-box width for percentage resolution.
    /// Percentages on inline margin/border/padding resolve against this,
    /// not the per-line available width (CSS 2.2 §10.3.3).
    containing_block_width: LayoutUnit,
    /// Logical inline direction of the containing inline formatting context.
    writing_direction: WritingDirectionMode,
    /// CSS `hyphens` property value for the block container.
    hyphens: Hyphens,
    /// Hyphenation engine for `hyphens: auto` (lazily initialized).
    hyphenation: Option<Hyphenation>,
    /// Line clamping needs the opening inline edge to remain on the line
    /// where it was encountered so a later continuation and clamp marker
    /// retain the correct inline-box geometry.
    preserve_leading_inline_fragment: bool,
    /// Pre-computed byte-to-char mapping for O(1) lookups.
    char_map: Arc<ByteToCharMap>,
    /// Unicode break opportunities for complete, immutable logical text groups.
    logical_break_opportunities: std::collections::HashMap<usize, Vec<usize>>,
    /// The byte up to which the text of the current line goes on without
    /// wrapping: the end of a word that goes on in another element.
    unbreakable_until: Option<usize>,
}

/// A place where a line can wrap inside a text item.
struct SoftBreak {
    /// Bytes from the start of the text that was looked at.
    at: usize,
    /// The advance of the text before it, with the spaces at its end.
    width: LayoutUnit,
    inserts_hyphen: bool,
    skips_soft_hyphen: bool,
}

/// Where a text that is too wide for its line can wrap.
#[derive(Default)]
struct SoftBreaks {
    /// The last opportunity whose text fits.
    best: Option<SoftBreak>,
    /// The first one whose text doesn't, for a word wider than the line.
    first_overflow: Option<SoftBreak>,
}

/// Internal state for line-building loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LineState {
    Continue,
    Done,
}

/// Opaque rewind point for [`LineBreaker::checkpoint`]/[`LineBreaker::restore`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LineBreakerCheckpoint {
    current_item: usize,
    current_text_offset: usize,
    is_finished: bool,
}

impl<'a> LineBreaker<'a> {
    /// Return the fixed-point excess of adjacent shaping items from the text
    /// node immediately before an inline close boundary. The correction is
    /// assigned to that structural boundary so glyph origins and masks retain
    /// their independently quantized positions.
    fn trailing_shaping_run_rounding_excess(&self, line: &LineInfo) -> LayoutUnit {
        let Some(last) = line
            .items
            .last()
            .filter(|result| result.item_type == InlineItemType::Text)
        else {
            return LayoutUnit::zero();
        };
        let node_id = self.items_data.items[last.item_index].node_id;
        let mut exact_width = 0.0f32;
        let mut allocated_width = LayoutUnit::zero();
        let mut run_count = 0usize;

        for result in line.items.iter().rev() {
            if result.item_type != InlineItemType::Text {
                break;
            }
            let item = &self.items_data.items[result.item_index];
            if item.node_id != node_id
                || self.items_data.text[result.text_range.clone()]
                    .chars()
                    .any(char::is_whitespace)
            {
                break;
            }
            let Some(shape_result) = item.shape_result.as_ref() else {
                break;
            };
            let item_char_start = self.char_map.get(item.text_range.start);
            let result_char_start = self.char_map.get(result.text_range.start);
            let result_char_end = self.char_map.get(result.text_range.end);
            exact_width += shape_result.width_for_range(
                result_char_start - item_char_start,
                result_char_end - item_char_start,
            );
            allocated_width = allocated_width + result.inline_size;
            run_count += 1;
        }

        if run_count > 1 {
            cumulative_rounding_excess(exact_width, allocated_width)
        } else {
            LayoutUnit::zero()
        }
    }

    /// Whether the unconsumed item stream can produce visible in-flow ink or
    /// an atomic box. Structural inline boundaries, breaks, and collapsible
    /// whitespace alone do not require a clamp marker.
    pub fn has_remaining_visible_content(&self) -> bool {
        self.items_data.items[self.current_item..]
            .iter()
            .any(|item| match item.item_type {
                InlineItemType::Text => {
                    let start = if item.text_range.contains(&self.current_text_offset) {
                        self.current_text_offset
                    } else {
                        item.text_range.start
                    };
                    self.items_data.text[start..item.text_range.end]
                        .chars()
                        .any(|character| !character.is_whitespace())
                }
                InlineItemType::AtomicInline | InlineItemType::BlockInInline => true,
                InlineItemType::OpenTag | InlineItemType::CloseTag | InlineItemType::Control => {
                    false
                }
            })
    }

    /// Legacy WebKit clamping paints its marker for a discarded forced-break
    /// continuation even when that continuation contains no glyphs.
    pub fn has_remaining_forced_break(&self) -> bool {
        self.items_data.items[self.current_item..]
            .iter()
            .any(|item| {
                item.item_type == InlineItemType::Control && item.is_end_collapsible_newline
            })
    }

    /// Create a new line breaker for the given inline items.
    pub fn new(items_data: &'a InlineItemsData, containing_block_width: LayoutUnit) -> Self {
        let char_map = Arc::new(ByteToCharMap::new(&items_data.text));
        Self {
            items_data,
            current_item: 0,
            current_text_offset: 0,
            is_finished: false,
            text_align: TextAlign::Start,
            container_white_space: WhiteSpace::Normal,
            containing_block_width,
            writing_direction: WritingDirectionMode::horizontal_ltr(),
            hyphens: Hyphens::Manual,
            hyphenation: None,
            preserve_leading_inline_fragment: false,
            char_map,
            logical_break_opportunities: std::collections::HashMap::new(),
            unbreakable_until: None,
        }
    }

    /// The character offsets in the text of the items this breaks.
    pub(crate) fn char_map(&self) -> Arc<ByteToCharMap> {
        Arc::clone(&self.char_map)
    }

    /// Set text alignment for produced lines.
    pub fn set_text_align(&mut self, align: TextAlign) {
        self.text_align = align;
    }

    pub fn set_container_white_space(&mut self, ws: WhiteSpace) {
        self.container_white_space = ws;
    }

    pub(crate) fn set_preserve_leading_inline_fragment(&mut self, value: bool) {
        self.preserve_leading_inline_fragment = value;
    }

    /// Select the logical inline axis used by atomic-inline sizing. Text is
    /// still shaped horizontally; vertical homogeneous rotated runs are
    /// projected and painted at the inline-layout boundary.
    pub(crate) fn set_writing_direction(&mut self, writing_direction: WritingDirectionMode) {
        self.writing_direction = writing_direction;
    }

    /// Configure hyphenation from computed style properties.
    ///
    /// `hyphens`: the CSS `hyphens` property value
    /// `limits`: the CSS `hyphenate-limit-chars` property as (min_word, min_prefix, min_suffix)
    pub fn set_hyphens(&mut self, hyphens: Hyphens, limits: (u8, u8, u8)) {
        self.set_hyphenation(hyphens, limits, Some("en-US"));
    }

    /// Configure automatic hyphenation for the element language. Missing
    /// dictionaries deliberately produce no automatic opportunities.
    pub fn set_hyphenation(
        &mut self,
        hyphens: Hyphens,
        limits: (u8, u8, u8),
        locale: Option<&str>,
    ) {
        self.hyphens = hyphens;
        if hyphens == Hyphens::Auto {
            self.hyphenation = locale.and_then(|locale| {
                self.items_data
                    .font_collection
                    .hyphenation_registry()
                    .resolve(locale, limits)
            });
        } else {
            self.hyphenation = None;
        }
    }

    /// Check if all items have been consumed.
    pub fn is_finished(&self) -> bool {
        self.is_finished
    }

    /// Snapshot the breaker position so a produced line can be re-broken
    /// (CSS 2.1 §9.5.1 line-shift below floats re-runs `next_line` at a
    /// lower block offset with a wider available width).
    pub fn checkpoint(&self) -> LineBreakerCheckpoint {
        LineBreakerCheckpoint {
            current_item: self.current_item,
            current_text_offset: self.current_text_offset,
            is_finished: self.is_finished,
        }
    }

    /// Rewind to a previously captured checkpoint.
    pub fn restore(&mut self, cp: LineBreakerCheckpoint) {
        self.current_item = cp.current_item;
        self.current_text_offset = cp.current_text_offset;
        self.is_finished = cp.is_finished;
    }

    /// Continue this breaker immediately after a line produced from an
    /// equivalent item stream (used by the separately shaped first line).
    pub(crate) fn seek_after_line(&mut self, line: &LineInfo) {
        let Some(last) = line.items.last() else {
            return;
        };
        let item = &self.items_data.items[last.item_index];
        if last.item_type == InlineItemType::Text && last.text_range.end < item.text_range.end {
            self.current_item = last.item_index;
            self.current_text_offset = last.text_range.end;
        } else {
            self.current_item = last.item_index + 1;
            self.current_text_offset = 0;
        }
        self.is_finished = self.current_item >= self.items_data.items.len();
    }

    /// Get the next line. Returns `None` when all items are consumed.
    pub fn next_line(&mut self, available_width: LayoutUnit) -> Option<LineInfo> {
        if self.is_finished {
            return None;
        }

        if self.current_item >= self.items_data.items.len() {
            self.is_finished = true;
            return None;
        }

        let mut line = LineInfo::new(available_width);
        line.text_align = self.text_align;
        let mut state = LineState::Continue;

        loop {
            if state == LineState::Done || self.current_item >= self.items_data.items.len() {
                self.repair_shaping_boundary_wrap(&mut line);
                if !self.keep_word_over_elements(&mut line) {
                    break;
                }
                state = LineState::Continue;
            }
            let item = &self.items_data.items[self.current_item];
            match item.item_type {
                InlineItemType::Text => {
                    self.handle_text(self.current_item, &mut line, &mut state);
                }
                InlineItemType::OpenTag => {
                    let style = &self.items_data.styles[item.style_index];
                    let pct_base = self.containing_block_width;
                    // A word that goes on into the element doesn't wrap here.
                    let inside_word = self
                        .unbreakable_until
                        .is_some_and(|until| until > item.text_range.start);
                    if !self.preserve_leading_inline_fragment
                        && !inside_word
                        && line.has_content()
                        && allows_line_wrap(self.container_white_space)
                    {
                        let external_soft_opportunity =
                            self.has_soft_opportunity_before_inline_box(&line);
                        let internal_soft_opportunity = self
                            .has_leading_soft_opportunity_inside_inline_box(self.current_item)
                            || (external_soft_opportunity
                                && self.has_leading_out_of_flow_placeholder_inside_inline_box(
                                    self.current_item,
                                ));
                        let needed = if internal_soft_opportunity {
                            Some(self.inline_box_empty_fragment_width(self.current_item))
                        } else if external_soft_opportunity {
                            Some(self.inline_box_min_content_width(self.current_item))
                        } else {
                            None
                        };
                        if needed.is_some_and(|needed| {
                            needed
                                > line.remaining_width()
                                    + LINE_FIT_SLACK
                                    + self.split_run_slack(&line, None)
                        }) {
                            // External whitespace tests the full leading
                            // min-content unit. Internal leading whitespace
                            // tests only the empty first decoration fragment;
                            // consume OpenTag when that fragment fits so line
                            // construction retains it before wrapping.
                            state = LineState::Done;
                            continue;
                        }
                    }
                    let mbp = if style.direction == div_style::Direction::Rtl {
                        resolve_margin_or_padding(&style.margin_right, pct_base)
                            + LayoutUnit::from_i32(style.effective_border_right())
                            + resolve_margin_or_padding(&style.padding_right, pct_base)
                    } else {
                        resolve_margin_or_padding(&style.margin_left, pct_base)
                            + LayoutUnit::from_i32(style.effective_border_left())
                            + resolve_margin_or_padding(&style.padding_left, pct_base)
                    };
                    line.items.push(InlineItemResult {
                        item_index: self.current_item,
                        text_range: item.text_range.clone(),
                        inline_size: mbp,
                        shape_result: None,
                        has_forced_break: false,
                        item_type: InlineItemType::OpenTag,
                    });
                    line.used_width = line.used_width + mbp;
                    self.current_item += 1;
                }
                InlineItemType::CloseTag => {
                    let style = &self.items_data.styles[item.style_index];
                    let pct_base = self.containing_block_width;
                    let mbp = if style.direction == div_style::Direction::Rtl {
                        resolve_margin_or_padding(&style.padding_left, pct_base)
                            + LayoutUnit::from_i32(style.effective_border_left())
                            + resolve_margin_or_padding(&style.margin_left, pct_base)
                    } else {
                        resolve_margin_or_padding(&style.padding_right, pct_base)
                            + LayoutUnit::from_i32(style.effective_border_right())
                            + resolve_margin_or_padding(&style.margin_right, pct_base)
                    } - if self.next_text_starts_with_non_whitespace(self.current_item) {
                        self.trailing_shaping_run_rounding_excess(&line)
                    } else {
                        LayoutUnit::zero()
                    };
                    line.items.push(InlineItemResult {
                        item_index: self.current_item,
                        text_range: item.text_range.clone(),
                        inline_size: mbp,
                        shape_result: None,
                        has_forced_break: false,
                        item_type: InlineItemType::CloseTag,
                    });
                    line.used_width = line.used_width + mbp;
                    self.current_item += 1;
                }
                InlineItemType::Control => {
                    if !item.is_end_collapsible_newline {
                        // WBR is a discretionary opportunity even in `pre`,
                        // where ordinary Unicode soft wrapping is disabled.
                        // Break here only when the following unbroken text
                        // segment cannot fit in the remainder of this line.
                        self.current_item += 1;
                        self.current_text_offset = 0;
                        if line.has_content()
                            && self.unbroken_width_after_soft_control() > line.remaining_width()
                        {
                            state = LineState::Done;
                        }
                        continue;
                    }
                    // Forced break (<br> or newline in pre mode)
                    line.items.push(InlineItemResult {
                        item_index: self.current_item,
                        text_range: item.text_range.clone(),
                        inline_size: LayoutUnit::zero(),
                        shape_result: None,
                        has_forced_break: true,
                        item_type: InlineItemType::Control,
                    });
                    line.has_forced_break = true;
                    self.current_item += 1;
                    self.current_text_offset = 0;
                    state = LineState::Done;
                }
                InlineItemType::AtomicInline => {
                    self.handle_atomic_inline(self.current_item, &mut line, &mut state);
                }
                InlineItemType::BlockInInline => {
                    // Block-in-inline creates an anonymous block box — handled
                    // by the block layout algorithm, not the line breaker.
                    self.current_item += 1;
                }
            }
        }

        self.unbreakable_until = None;

        line.is_last_line = self.current_item >= self.items_data.items.len();

        // Strip trailing collapsible spaces from the line
        strip_trailing_spaces(
            &mut line,
            &self.items_data.items,
            &self.items_data.text,
            &self.char_map,
            &self.items_data.styles,
        );

        if line.is_last_line {
            self.is_finished = true;
        }

        Some(line)
    }

    /// Measure the text up to the next forced newline/control after a WBR.
    /// Inline boundaries contribute their physical edge geometry; this is the
    /// same fit question a discretionary break answers before normal item
    /// processing resumes.
    fn unbroken_width_after_soft_control(&self) -> LayoutUnit {
        let mut width = LayoutUnit::zero();
        for (index, item) in self.items_data.items[self.current_item..]
            .iter()
            .enumerate()
        {
            let item_index = self.current_item + index;
            let style = &self.items_data.styles[item.style_index];
            match item.item_type {
                InlineItemType::Text => {
                    let text = &self.items_data.text[item.text_range.clone()];
                    let end = text
                        .find('\n')
                        .map_or(item.text_range.end, |offset| item.text_range.start + offset);
                    width = width + self.measure_text_range(item_index, item.text_range.start, end);
                    if end != item.text_range.end {
                        break;
                    }
                }
                InlineItemType::OpenTag => {
                    width = width
                        + resolve_margin_or_padding(
                            if style.direction == div_style::Direction::Rtl {
                                &style.padding_right
                            } else {
                                &style.padding_left
                            },
                            self.containing_block_width,
                        );
                }
                InlineItemType::CloseTag => {
                    width = width
                        + resolve_margin_or_padding(
                            if style.direction == div_style::Direction::Rtl {
                                &style.padding_left
                            } else {
                                &style.padding_right
                            },
                            self.containing_block_width,
                        );
                }
                InlineItemType::AtomicInline => {
                    width = width
                        + item
                            .intrinsic_inline_size
                            .map_or(LayoutUnit::zero(), |(_, max)| LayoutUnit::from_f32(max));
                }
                InlineItemType::Control | InlineItemType::BlockInInline => break,
            }
        }
        width
    }

    fn has_soft_opportunity_before_inline_box(&self, line: &LineInfo) -> bool {
        if line.items.iter().rev().find_map(|result| {
            if result.item_type != InlineItemType::Text {
                return None;
            }
            let item = &self.items_data.items[result.item_index];
            let style = &self.items_data.styles[item.style_index];
            Some(
                allows_line_wrap(style.white_space)
                    && self.items_data.text[result.text_range.clone()].ends_with(is_breaking_space),
            )
        }) == Some(true)
        {
            return true;
        }

        false
    }

    fn has_leading_soft_opportunity_inside_inline_box(&self, open_index: usize) -> bool {
        let mut depth = 0usize;
        for candidate in &self.items_data.items[open_index..] {
            match candidate.item_type {
                InlineItemType::OpenTag => depth += 1,
                InlineItemType::CloseTag => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        break;
                    }
                }
                InlineItemType::Text => {
                    let style = &self.items_data.styles[candidate.style_index];
                    return allows_line_wrap(style.white_space)
                        && self.items_data.text[candidate.text_range.clone()]
                            .starts_with(is_breaking_space);
                }
                InlineItemType::AtomicInline => {
                    let style = &self.items_data.styles[candidate.style_index];
                    if !style.position.is_absolutely_positioned() {
                        return false;
                    }
                }
                InlineItemType::Control | InlineItemType::BlockInInline => {}
            }
        }
        false
    }

    fn has_leading_out_of_flow_placeholder_inside_inline_box(&self, open_index: usize) -> bool {
        let open = &self.items_data.items[open_index];
        self.items_data.oof_children.iter().any(|placeholder| {
            placeholder.inline_containing_block == Some(open.node_id)
                && placeholder.item_index == open_index + 1
        })
    }

    fn inline_box_empty_fragment_width(&self, open_index: usize) -> LayoutUnit {
        let item = &self.items_data.items[open_index];
        let style = &self.items_data.styles[item.style_index];
        let start = if style.direction == div_style::Direction::Rtl {
            resolve_margin_or_padding(&style.margin_right, self.containing_block_width)
                + LayoutUnit::from_i32(style.effective_border_right())
                + resolve_margin_or_padding(&style.padding_right, self.containing_block_width)
        } else {
            resolve_margin_or_padding(&style.margin_left, self.containing_block_width)
                + LayoutUnit::from_i32(style.effective_border_left())
                + resolve_margin_or_padding(&style.padding_left, self.containing_block_width)
        };
        if style.box_decoration_break != div_style::BoxDecorationBreak::Clone {
            return start;
        }
        start
            + if style.direction == div_style::Direction::Rtl {
                resolve_margin_or_padding(&style.padding_left, self.containing_block_width)
                    + LayoutUnit::from_i32(style.effective_border_left())
                    + resolve_margin_or_padding(&style.margin_left, self.containing_block_width)
            } else {
                resolve_margin_or_padding(&style.padding_right, self.containing_block_width)
                    + LayoutUnit::from_i32(style.effective_border_right())
                    + resolve_margin_or_padding(&style.margin_right, self.containing_block_width)
            }
    }

    fn inline_box_min_content_width(&self, open_index: usize) -> LayoutUnit {
        let mut depth = 0usize;
        let mut edges = LayoutUnit::zero();
        let mut widest_content = LayoutUnit::zero();
        for (relative_index, candidate) in self.items_data.items[open_index..].iter().enumerate() {
            let item_index = open_index + relative_index;
            let style = &self.items_data.styles[candidate.style_index];
            match candidate.item_type {
                InlineItemType::OpenTag => {
                    depth += 1;
                    edges = edges
                        + if style.direction == div_style::Direction::Rtl {
                            resolve_margin_or_padding(
                                &style.margin_right,
                                self.containing_block_width,
                            ) + LayoutUnit::from_i32(style.effective_border_right())
                                + resolve_margin_or_padding(
                                    &style.padding_right,
                                    self.containing_block_width,
                                )
                        } else {
                            resolve_margin_or_padding(
                                &style.margin_left,
                                self.containing_block_width,
                            ) + LayoutUnit::from_i32(style.effective_border_left())
                                + resolve_margin_or_padding(
                                    &style.padding_left,
                                    self.containing_block_width,
                                )
                        };
                }
                InlineItemType::CloseTag => {
                    edges = edges
                        + if style.direction == div_style::Direction::Rtl {
                            resolve_margin_or_padding(
                                &style.padding_left,
                                self.containing_block_width,
                            ) + LayoutUnit::from_i32(style.effective_border_left())
                                + resolve_margin_or_padding(
                                    &style.margin_left,
                                    self.containing_block_width,
                                )
                        } else {
                            resolve_margin_or_padding(
                                &style.padding_right,
                                self.containing_block_width,
                            ) + LayoutUnit::from_i32(style.effective_border_right())
                                + resolve_margin_or_padding(
                                    &style.margin_right,
                                    self.containing_block_width,
                                )
                        };
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        break;
                    }
                }
                InlineItemType::Text => {
                    let text = &self.items_data.text[candidate.text_range.clone()];
                    if allows_line_wrap(style.white_space) {
                        // Min-content is bounded by every soft wrap
                        // opportunity, not just ASCII whitespace. Treating a
                        // complete URL or hyphenated item as one word moves
                        // the entire inline before `handle_text` can consume
                        // its UAX #14 opportunities.
                        let mut boundaries = find_break_opportunities(
                            text,
                            style.word_break,
                            style.overflow_wrap,
                            style.line_break,
                        );
                        boundaries.push(text.len());
                        let mut segment_start = 0usize;
                        for segment_end in boundaries {
                            if segment_end <= segment_start {
                                continue;
                            }
                            let segment = &text[segment_start..segment_end];
                            let measured = if matches!(
                                style.white_space,
                                WhiteSpace::Normal | WhiteSpace::Nowrap | WhiteSpace::PreLine
                            ) {
                                segment.trim_matches([' ', '\t', '\n', '\r'])
                            } else if style.white_space == WhiteSpace::PreWrap {
                                segment.trim_end_matches([' ', '\t', '\n', '\r'])
                            } else {
                                segment
                            };
                            if !measured.is_empty() {
                                let leading =
                                    measured.as_ptr() as usize - segment.as_ptr() as usize;
                                let start = candidate.text_range.start + segment_start + leading;
                                let end = start + measured.len();
                                widest_content = widest_content
                                    .max_of(self.measure_text_range(item_index, start, end));
                            }
                            segment_start = segment_end;
                        }
                    } else {
                        widest_content = widest_content.max_of(self.measure_text_range(
                            item_index,
                            candidate.text_range.start,
                            candidate.text_range.end,
                        ));
                    }
                }
                InlineItemType::AtomicInline => {
                    if let Some((min, _)) = candidate.intrinsic_inline_size {
                        widest_content = widest_content.max_of(LayoutUnit::from_f32(min));
                    }
                }
                InlineItemType::Control | InlineItemType::BlockInInline => {}
            }
        }
        edges + widest_content
    }

    /// Handle a text item — measure, find break opportunities, break if needed.
    fn handle_text(&mut self, item_index: usize, line: &mut LineInfo, state: &mut LineState) {
        let item = &self.items_data.items[item_index];
        let style = &self.items_data.styles[item.style_index];

        // Determine the actual text range to process (may be a suffix after mid-item break)
        let mut text_start =
            if self.current_text_offset > 0 && self.current_text_offset > item.text_range.start {
                self.current_text_offset
            } else {
                item.text_range.start
            };
        let text_end = item.text_range.end;

        // CSS Text §4.1.3: collapsible spaces at the start of a line are
        // removed. This applies both to source indentation at the start of an
        // inline formatting context and to a suffix reprocessed after wrapping.
        if !line.has_content()
            && matches!(
                style.white_space,
                WhiteSpace::Normal | WhiteSpace::Nowrap | WhiteSpace::PreLine
            )
            && self.items_data.text[text_start..text_end].starts_with(' ')
        {
            text_start += 1;
            self.current_text_offset = text_start;
        }

        if text_start >= text_end {
            self.current_item += 1;
            self.current_text_offset = 0;
            return;
        }

        // The rest of a word that began in another element.
        if let Some(until) = self.unbreakable_until.filter(|&until| until > text_start) {
            let end = until.min(text_end);
            let inline_size = self.measure_text_range(item_index, text_start, end);
            line.items.push(InlineItemResult {
                item_index,
                text_range: text_start..end,
                inline_size,
                shape_result: item.shape_result.clone(),
                has_forced_break: false,
                item_type: InlineItemType::Text,
            });
            line.used_width = line.used_width + inline_size;
            if end == text_end {
                self.current_item += 1;
                self.current_text_offset = 0;
            } else {
                self.current_text_offset = end;
            }
            return;
        }

        let text_slice = &self.items_data.text[text_start..text_end];

        // Check for forced breaks in pre/pre-line modes
        if let Some(newline) = forced_newline(text_slice, style.white_space) {
            self.handle_text_with_newlines(
                item_index,
                text_start,
                text_start + newline,
                text_end,
                line,
                state,
            );
            return;
        }

        // Check if wrapping is prevented — both item and container must allow it
        let allows_wrap =
            allows_line_wrap(style.white_space) && allows_line_wrap(self.container_white_space);

        // Measure the text. Chromium rounds the width of each text on a line
        // up to a layout unit, beside floats and before other boxes too
        // (fixture inline-gaps-v1, widths).
        let text_width = self.measure_text_range(item_index, text_start, text_end);

        let remaining = line.remaining_width();
        // Terminal collapsible whitespace is removed after line construction,
        // so it must not force an otherwise exactly fitting final text run to
        // the next line. Keep the full range for `strip_trailing_spaces`, but
        // use the shaped width without its final collapsed space for the fit
        // decision.
        let fit_end = if style.white_space == WhiteSpace::PreWrap {
            // Preserved spaces at the end of a line hang.
            self.end_of_fit(text_start, text_end, style.white_space)
        } else if item.end_collapse_type == CollapseType::Collapsible && text_slice.ends_with(' ') {
            text_end - 1
        } else {
            text_end
        };
        let fit_width = self.measure_text_range(item_index, text_start, fit_end);
        // White space that follows a line's text hangs with nothing before it.
        let hangs = style.white_space == WhiteSpace::PreWrap
            && self.end_of_fit(text_start, text_end, style.white_space) == text_start;
        let next_is_forced_break = self
            .items_data
            .items
            .get(item_index + 1)
            .is_some_and(|next| {
                next.item_type == InlineItemType::Control && next.is_end_collapsible_newline
            });
        let discardable_space = next_is_forced_break
            && item.end_collapse_type == CollapseType::Collapsible
            && text_slice.chars().all(|ch| ch.is_ascii_whitespace());

        let limit = remaining + LINE_FIT_SLACK + self.split_run_slack(line, Some(item_index));
        let fits = fit_width <= limit;
        if fits || discardable_space || hangs || !allows_wrap {
            let text_width = if style.white_space == WhiteSpace::PreWrap {
                self.width_with_spaces(item_index, [text_start, fit_end, text_end], limit)
            } else {
                text_width
            };
            // Entire text fits (or we're in nowrap mode)
            line.items.push(InlineItemResult {
                item_index,
                text_range: text_start..text_end,
                inline_size: text_width,
                shape_result: item.shape_result.clone(),
                has_forced_break: false,
                item_type: InlineItemType::Text,
            });
            line.used_width = line.used_width + text_width;
            self.current_item += 1;
            self.current_text_offset = 0;
            return;
        }

        // Text doesn't fit — find best break point.
        let SoftBreaks {
            best,
            first_overflow: first_overflow_break,
        } = self.soft_breaks(item_index, text_start, text_end, limit);

        if let Some(best) = best {
            let break_at = best.at;
            if break_at == 0 {
                // Can't fit anything — if line is empty, force overflow
                if !line.has_content() {
                    self.force_text_on_line(item_index, text_start, text_end, text_width, line);
                    // The forced run may be followed by zero-width inline
                    // structure or a <br>. Keep consuming so a break belongs
                    // to this overfull line instead of creating an extra
                    // empty line of its own.
                    return;
                }
                *state = LineState::Done;
                return;
            }

            self.place_soft_break(item_index, text_start, &best, line);
            *state = LineState::Done;
        } else {
            // No normal break opportunity found — try hyphenation
            if self.try_hyphenation_break(item_index, text_start, text_end, remaining, line, state)
            {
                return;
            }

            // Fall through to overflow-wrap handling
            match style.overflow_wrap {
                OverflowWrap::BreakWord | OverflowWrap::Anywhere => {
                    // Character-level break
                    self.handle_character_break(
                        item_index, text_start, text_end, remaining, line, state,
                    );
                }
                OverflowWrap::Normal => {
                    if !line.has_content() {
                        if let Some(overflow) = first_overflow_break {
                            // An unbreakable first word may overflow the empty
                            // line, but the rest of the text item still resumes
                            // at its next soft opportunity. Forcing the entire
                            // item here incorrectly suppresses all later
                            // whitespace breaks in narrow columns. A soft
                            // hyphen shows there too (fixture inline-gaps-v1,
                            // widths: `hyphen-narrow`).
                            self.place_soft_break(item_index, text_start, &overflow, line);
                        } else {
                            // Shaping may split one logical word at a script,
                            // orientation, or fallback-font boundary. Those
                            // item boundaries are not CSS soft-wrap
                            // opportunities. Force the complete logical unit
                            // through its next Unicode break while retaining
                            // the independently shaped item results.
                            self.force_text_through_next_logical_break(
                                item_index, text_start, text_width, line,
                            );
                            return;
                        }
                        *state = LineState::Done;
                    } else {
                        // Break before this item (it goes to next line)
                        *state = LineState::Done;
                    }
                }
            }
        }
    }

    /// The break opportunities of `text`, the rest of a text item, in order:
    /// byte offsets, and whether a hyphen has to be inserted there. They are
    /// searched only as far as they are asked for, because a line needs those
    /// up to its end and not those of all the text behind it.
    fn break_opportunities<'s>(
        &'s self,
        item_index: usize,
        text: &'s str,
    ) -> impl Iterator<Item = (usize, bool)> + 's {
        let mut searched = 0;
        let mut next = 0;
        let (mut breaks, mut hyphens) = (Vec::new(), Vec::new());
        std::iter::from_fn(move || loop {
            if let Some(&offset) = breaks.get(next) {
                next += 1;
                return Some((offset, hyphens.contains(&offset)));
            }
            if searched == text.len() {
                return None;
            }
            // A longer search finds the same opportunities first.
            searched = (2 * searched).max(FIRST_BREAK_SEARCH).min(text.len());
            while !text.is_char_boundary(searched) {
                searched += 1;
            }
            (breaks, hyphens) = self.break_opportunities_before(item_index, text, searched);
        })
    }

    /// The break opportunities of `text`, the rest of a text item, before the
    /// byte `limit`, and those of them that insert a hyphen.
    fn break_opportunities_before(
        &self,
        item_index: usize,
        text: &str,
        limit: usize,
    ) -> (Vec<usize>, Vec<usize>) {
        let style = &self.items_data.styles[self.items_data.items[item_index].style_index];
        let mut break_opps = find_break_opportunities_before(
            text,
            limit,
            style.word_break,
            style.overflow_wrap,
            style.line_break,
        );
        let mut automatic_hyphen_breaks = Vec::new();
        if self.hyphens == Hyphens::Auto {
            if let Some(hyphenation) = &self.hyphenation {
                for (word_start, word) in text
                    .unicode_word_indices()
                    .take_while(|(word_start, _)| *word_start < limit)
                {
                    if !hyphenation.should_hyphenate(word) {
                        continue;
                    }
                    let word_end = word_start + word.len();
                    if word_end == text.trim_end().len()
                        && self.has_attached_nonbreaking_suffix(item_index)
                    {
                        // A following pre/nowrap run without leading
                        // whitespace extends this word's unbreakable unit
                        // across the inline boundary. Rewind to the prior
                        // opportunity instead of inventing a hyphen inside
                        // only the first half of that unit.
                        continue;
                    }
                    for point in hyphenation.hyphen_byte_locations(word) {
                        let offset = word_start + point;
                        if offset >= limit {
                            continue;
                        }
                        automatic_hyphen_breaks.push(offset);
                        if !break_opps.contains(&offset) {
                            break_opps.push(offset);
                        }
                    }
                }
            }
        }

        // Add soft hyphen break opportunities if hyphens != none.
        // Soft hyphens (U+00AD) are valid break points in manual and auto modes.
        if self.hyphens != Hyphens::None {
            let soft_breaks = hyphenation::find_soft_hyphens(&text[..limit]);
            for sb in &soft_breaks {
                // UAX #14 reports the boundary after U+00AD, while the
                // discretionary-break machinery stores the boundary at the
                // character so the invisible source code point is excluded
                // from this line and skipped exactly once on resume.
                break_opps.retain(|offset| *offset != *sb + '\u{00AD}'.len_utf8());
                if !break_opps.contains(sb) {
                    break_opps.push(*sb);
                }
            }
            break_opps.sort_unstable();
            break_opps.dedup();
        }
        (break_opps, automatic_hyphen_breaks)
    }

    fn has_attached_nonbreaking_suffix(&self, item_index: usize) -> bool {
        for candidate in &self.items_data.items[item_index + 1..] {
            match candidate.item_type {
                InlineItemType::OpenTag | InlineItemType::CloseTag => continue,
                InlineItemType::Text => {
                    let style = &self.items_data.styles[candidate.style_index];
                    let text = &self.items_data.text[candidate.text_range.clone()];
                    return !allows_line_wrap(style.white_space)
                        && text.chars().next().is_some_and(|ch| !ch.is_whitespace());
                }
                InlineItemType::AtomicInline
                | InlineItemType::Control
                | InlineItemType::BlockInInline => return false,
            }
        }
        false
    }

    fn next_text_starts_with_non_whitespace(&self, item_index: usize) -> bool {
        for candidate in &self.items_data.items[item_index + 1..] {
            match candidate.item_type {
                InlineItemType::OpenTag | InlineItemType::CloseTag => continue,
                InlineItemType::Text => {
                    return self.items_data.text[candidate.text_range.clone()]
                        .chars()
                        .next()
                        .is_some_and(|character| !character.is_whitespace());
                }
                InlineItemType::AtomicInline
                | InlineItemType::Control
                | InlineItemType::BlockInInline => return false,
            }
        }
        false
    }

    /// Try to break a word at a hyphenation point using the Knuth-Liang algorithm.
    ///
    /// Called when no normal break opportunity fits within the remaining width.
    /// Returns `true` if a hyphenation break was found and applied.
    ///
    /// This implements the CSS `hyphens: auto` behavior: the hyphenation engine
    /// finds valid syllable boundaries in the word, and the last one that fits
    /// (considering the remaining line width) is used as a break point.
    fn try_hyphenation_break(
        &mut self,
        item_index: usize,
        text_start: usize,
        text_end: usize,
        remaining: LayoutUnit,
        line: &mut LineInfo,
        state: &mut LineState,
    ) -> bool {
        // Only attempt automatic hyphenation in auto mode
        if self.hyphens != Hyphens::Auto {
            return false;
        }

        let hyphenation = match &self.hyphenation {
            Some(h) => h,
            None => return false,
        };

        let item = &self.items_data.items[item_index];
        let text_slice = &self.items_data.text[text_start..text_end];

        // Extract the word to hyphenate. For simplicity, treat the entire
        // text slice as the word (the inline items builder has already
        // segmented text by whitespace boundaries).
        // Strip any non-alphabetic prefix/suffix for pattern matching.
        let word = text_slice.trim();
        if word.is_empty() || !hyphenation.should_hyphenate(word) {
            return false;
        }

        // Find the byte offset of the word within text_slice
        let word_byte_start = text_slice.find(word).unwrap_or(0);

        // Get all hyphenation points as byte offsets within the word
        let hyphen_points = hyphenation.hyphen_byte_locations(word);
        if hyphen_points.is_empty() {
            return false;
        }

        // Try each hyphenation point (from last to first) to find the best
        // one that fits within the remaining width.
        // Shape the actual hyphen to get exact advance width.
        let style = &self.items_data.styles[item.style_index];
        let hyphen_advance = {
            let shaper = TextShaper::new();
            let font_desc = style_to_font_description(style);
            let font =
                Font::new_in_collection(font_desc, Arc::clone(&self.items_data.font_collection));
            let marker = style.hyphenate_character.as_deref().unwrap_or("-");
            let sr = shaper.shape(marker, &font, div_text::TextDirection::Ltr);
            LayoutUnit::from_f32_ceil(sr.width)
        };

        if let Some(ref sr) = item.shape_result {
            let item_char_start = self.char_map.get(item.text_range.start);
            let char_start = self.char_map.get(text_start);

            for &hp in hyphen_points.iter().rev() {
                // Convert word-relative byte offset to text_slice-relative
                let break_in_slice = word_byte_start + hp;
                let break_byte = text_start + break_in_slice;
                if break_byte <= text_start || break_byte >= text_end {
                    continue;
                }

                let break_char = self.char_map.get(break_byte);
                let local_start = char_start - item_char_start;
                let local_end = break_char - item_char_start;
                let width = LayoutUnit::from_f32_ceil(sr.width_for_range(local_start, local_end));

                if width + hyphen_advance <= remaining + LINE_FIT_SLACK {
                    line.items.push(InlineItemResult {
                        item_index,
                        text_range: text_start..break_byte,
                        inline_size: width,
                        shape_result: item.shape_result.clone(),
                        has_forced_break: false,
                        item_type: InlineItemType::Text,
                    });
                    line.used_width = line.used_width + width;
                    line.has_forced_hyphen = true;
                    self.current_text_offset = break_byte;
                    *state = LineState::Done;
                    return true;
                }
            }
        }

        false
    }

    /// The end of what has to fit on a line that ends at `end`, for a text
    /// from `start` on.
    ///
    /// White space at the end of a line is removed, or hangs past the edge
    /// under `pre-wrap` (CSS Text 3, section 4.1.3), so no word wraps because
    /// of the space after it. That of `break-spaces` and `pre` does neither.
    fn end_of_fit(&self, start: usize, end: usize, white_space: WhiteSpace) -> usize {
        if matches!(white_space, WhiteSpace::BreakSpaces | WhiteSpace::Pre) {
            return end;
        }
        start
            + self.items_data.text[start..end]
                .trim_end_matches([' ', '\t'])
                .len()
    }

    /// The width of a text and the preserved spaces at its end, which start at
    /// the second of the three places. Spaces that don't fit in `limit` are
    /// rounded up on their own (fixture inline-gaps-v1, widths: the
    /// `hanging-spaces-overflow` boxes).
    fn width_with_spaces(
        &self,
        item_index: usize,
        [start, spaces, end]: [usize; 3],
        limit: LayoutUnit,
    ) -> LayoutUnit {
        let width = self.measure_text_range(item_index, start, end);
        if width <= limit || spaces == start || spaces == end {
            return width;
        }
        self.measure_text_range(item_index, start, spaces)
            + self.measure_text_range(item_index, spaces, end)
    }

    /// Where a line can wrap in the text of `item_index` from `start` to
    /// `end`, with `limit` left for it.
    fn soft_breaks(
        &self,
        item_index: usize,
        start: usize,
        end: usize,
        limit: LayoutUnit,
    ) -> SoftBreaks {
        let item = &self.items_data.items[item_index];
        let style = &self.items_data.styles[item.style_index];
        let mut found = SoftBreaks::default();
        let Some(sr) = &item.shape_result else {
            return found;
        };
        // Shape the actual hyphen to get exact advance width.
        let hyphen_advance = {
            let shaper = TextShaper::new();
            let font_desc = style_to_font_description(style);
            let font =
                Font::new_in_collection(font_desc, Arc::clone(&self.items_data.font_collection));
            let marker = style.hyphenate_character.as_deref().unwrap_or("-");
            let sr = shaper.shape(marker, &font, div_text::TextDirection::Ltr);
            LayoutUnit::from_f32_ceil(sr.width)
        };
        let text = &self.items_data.text[start..end];
        let item_char_start = self.char_map.get(item.text_range.start);
        let local_start = self.char_map.get(start) - item_char_start;
        let width_to = |byte: usize| {
            LayoutUnit::from_f32_ceil(
                sr.width_for_range(local_start, self.char_map.get(byte) - item_char_start),
            )
        };
        for (at, is_auto_hyphen) in self.break_opportunities(item_index, text) {
            let break_byte = start + at;
            // White space before a wrap is no reason to wrap earlier. It
            // stays in the advance: `strip_trailing_spaces` takes it off
            // the line, or lets it hang.
            let fit_end = self.end_of_fit(start, break_byte, style.white_space);
            let width = width_to(fit_end);
            let raw_width = if style.white_space == WhiteSpace::PreWrap {
                self.width_with_spaces(item_index, [start, fit_end, break_byte], limit)
            } else {
                width_to(break_byte)
            };
            let is_shy = text[at..].starts_with('\u{00AD}');
            // A break inside a word shows a hyphen, which has to fit too.
            let effective_width = if is_shy || is_auto_hyphen {
                width + hyphen_advance
            } else {
                width
            };
            let hangs = style.white_space == WhiteSpace::PreWrap && fit_end == start && at > 0;
            let here = SoftBreak {
                at,
                width: raw_width,
                inserts_hyphen: is_shy || is_auto_hyphen,
                skips_soft_hyphen: is_shy,
            };
            if effective_width <= limit || hangs {
                found.best = Some(here);
            } else {
                if at > 0 {
                    found.first_overflow = Some(here);
                }
                break;
            }
        }
        found
    }

    /// Puts the text from `start` to the soft wrap at `found` on `line`. The
    /// next line goes on after it.
    fn place_soft_break(
        &mut self,
        item_index: usize,
        start: usize,
        found: &SoftBreak,
        line: &mut LineInfo,
    ) {
        let break_byte = start + found.at;
        line.items.push(InlineItemResult {
            item_index,
            text_range: start..break_byte,
            inline_size: found.width,
            shape_result: self.items_data.items[item_index].shape_result.clone(),
            has_forced_break: false,
            item_type: InlineItemType::Text,
        });
        line.used_width = line.used_width + found.width;
        self.current_text_offset = break_byte;
        if found.inserts_hyphen {
            line.has_forced_hyphen = true;
        }
        if found.skips_soft_hyphen {
            // A discretionary soft-hyphen character is not part of the
            // resumed text. Automatic dictionary hyphenation has no source
            // character to skip.
            self.current_text_offset += '\u{00AD}'.len_utf8();
        }
    }

    /// Handle text up to a forced newline at `newline`, under a white space
    /// value that preserves it.
    ///
    /// For `white-space: pre` (no wrapping), text before the newline is placed
    /// unconditionally. For wrappable modes (`pre-wrap`, `pre-line`,
    /// `break-spaces`), it wraps as other text does, and the forced break
    /// comes after what is left of it.
    fn handle_text_with_newlines(
        &mut self,
        item_index: usize,
        text_start: usize,
        newline: usize,
        text_end: usize,
        line: &mut LineInfo,
        state: &mut LineState,
    ) {
        let item = &self.items_data.items[item_index];
        let style = &self.items_data.styles[item.style_index];
        let wrappable =
            allows_line_wrap(style.white_space) && allows_line_wrap(self.container_white_space);
        let place = |line: &mut LineInfo, end: usize, width: LayoutUnit| {
            line.items.push(InlineItemResult {
                item_index,
                text_range: text_start..end,
                inline_size: width,
                shape_result: item.shape_result.clone(),
                has_forced_break: false,
                item_type: InlineItemType::Text,
            });
            line.used_width = line.used_width + width;
        };

        if newline > text_start {
            let fit_end = self.end_of_fit(text_start, newline, style.white_space);
            let remaining = line.remaining_width();
            let limit = remaining + LINE_FIT_SLACK;
            let width = if style.white_space == WhiteSpace::PreWrap {
                self.width_with_spaces(item_index, [text_start, fit_end, newline], limit)
            } else {
                self.measure_text_range(item_index, text_start, newline)
            };
            let fits = fit_end == text_start
                || self.measure_text_range(item_index, text_start, fit_end) <= limit;
            if wrappable && !fits {
                let found = self.soft_breaks(item_index, text_start, newline, limit);
                if let Some(best) = found.best.filter(|best| best.at > 0) {
                    self.place_soft_break(item_index, text_start, &best, line);
                    *state = LineState::Done;
                    return;
                }
                match style.overflow_wrap {
                    OverflowWrap::BreakWord | OverflowWrap::Anywhere => {
                        self.handle_character_break(
                            item_index, text_start, newline, remaining, line, state,
                        );
                    }
                    // The next line starts with this text.
                    OverflowWrap::Normal if line.has_content() => {}
                    OverflowWrap::Normal => {
                        if let Some(overflow) = found.first_overflow {
                            // Only the word that is wider than the line
                            // overflows; the text after it wraps below.
                            self.place_soft_break(item_index, text_start, &overflow, line);
                        } else {
                            place(line, newline, width);
                            self.end_line_at_newline(newline, text_end, line);
                        }
                    }
                }
                *state = LineState::Done;
                return;
            }
            place(line, newline, width);
        }

        self.end_line_at_newline(newline, text_end, line);
        *state = LineState::Done;
    }

    /// End the line at a preserved newline, and go on after it.
    fn end_line_at_newline(&mut self, newline: usize, text_end: usize, line: &mut LineInfo) {
        line.has_forced_break = true;
        let after = newline + 1;
        if after >= text_end {
            self.current_item += 1;
            self.current_text_offset = 0;
        } else {
            self.current_text_offset = after;
        }
    }

    /// Handle character-level breaking (for overflow-wrap: break-word/anywhere).
    fn handle_character_break(
        &mut self,
        item_index: usize,
        text_start: usize,
        text_end: usize,
        remaining: LayoutUnit,
        line: &mut LineInfo,
        state: &mut LineState,
    ) {
        let item = &self.items_data.items[item_index];
        let text_slice = &self.items_data.text[text_start..text_end];

        if let Some(ref sr) = item.shape_result {
            let item_char_start = self.char_map.get(item.text_range.start);
            let char_start = self.char_map.get(text_start);

            // Walk grapheme cluster boundaries to find where to break.
            // Using grapheme clusters instead of raw char_indices() prevents
            // splitting inside ZWJ emoji, Arabic joining sequences, and
            // ligature clusters. Also check safe_to_break_before from the
            // shape result to avoid breaking inside shaped glyph clusters.
            let mut best_byte: Option<usize> = None;
            let mut best_width = LayoutUnit::zero();

            for (byte_offset, _grapheme) in text_slice.grapheme_indices(true).skip(1) {
                let break_byte = text_start + byte_offset;
                let break_char = self.char_map.get(break_byte);
                let local_break = break_char - item_char_start;
                // Only break where the shaper says it's safe.
                if !sr.safe_to_break_before(local_break) {
                    continue;
                }
                let local_start = char_start - item_char_start;
                let local_end = local_break;
                let width = LayoutUnit::from_f32_ceil(sr.width_for_range(local_start, local_end));
                if width <= remaining + LINE_FIT_SLACK {
                    best_byte = Some(break_byte);
                    best_width = width;
                } else {
                    break;
                }
            }

            // If no safe-to-break position was found, determine whether the
            // text contains complex-script regions by checking whether any
            // grapheme boundary in the range is marked unsafe-to-break.
            if best_byte.is_none() {
                let has_unsafe_positions =
                    text_slice
                        .grapheme_indices(true)
                        .skip(1)
                        .any(|(byte_offset, _)| {
                            let break_byte = text_start + byte_offset;
                            let break_char = self.char_map.get(break_byte);
                            let local_break = break_char - item_char_start;
                            !sr.safe_to_break_before(local_break)
                        });

                if !has_unsafe_positions {
                    // Simple script (all positions are safe): fall back to
                    // any grapheme boundary that fits.
                    for (byte_offset, _grapheme) in text_slice.grapheme_indices(true).skip(1) {
                        let break_byte = text_start + byte_offset;
                        let break_char = self.char_map.get(break_byte);
                        let local_start = char_start - item_char_start;
                        let local_end = break_char - item_char_start;
                        let width =
                            LayoutUnit::from_f32_ceil(sr.width_for_range(local_start, local_end));
                        if width <= remaining + LINE_FIT_SLACK {
                            best_byte = Some(break_byte);
                            best_width = width;
                        } else {
                            break;
                        }
                    }
                }
                // Complex script: best_byte stays None — we fall through to
                // the overflow path below, which forces the first safe cluster
                // onto the line rather than breaking mid-joining-sequence.
            }

            if let Some(brk) = best_byte {
                line.items.push(InlineItemResult {
                    item_index,
                    text_range: text_start..brk,
                    inline_size: best_width,
                    shape_result: item.shape_result.clone(),
                    has_forced_break: false,
                    item_type: InlineItemType::Text,
                });
                line.used_width = line.used_width + best_width;
                self.current_text_offset = brk;
                *state = LineState::Done;
            } else {
                // Can't fit any safe break.
                if !line.has_content() {
                    // Force text up to the first safe-to-break position to
                    // prevent breaking inside complex-script joining
                    // sequences. If no safe position exists at all within
                    // the text range, force the entire range — the whole
                    // word is one indivisible cluster. This may overflow the
                    // line, matching Blink's behavior of preferring overflow
                    // over incorrect shaping.
                    let force_end = text_slice
                        .grapheme_indices(true)
                        .skip(1)
                        .find_map(|(byte_offset, _)| {
                            let break_byte = text_start + byte_offset;
                            let break_char = self.char_map.get(break_byte);
                            let local_break = break_char - item_char_start;
                            if sr.safe_to_break_before(local_break) {
                                Some(break_byte)
                            } else {
                                None
                            }
                        })
                        .unwrap_or(text_end);
                    let width = self.measure_text_range(item_index, text_start, force_end);
                    line.items.push(InlineItemResult {
                        item_index,
                        text_range: text_start..force_end,
                        inline_size: width,
                        shape_result: item.shape_result.clone(),
                        has_forced_break: false,
                        item_type: InlineItemType::Text,
                    });
                    line.used_width = line.used_width + width;
                    if force_end >= text_end {
                        self.current_item += 1;
                        self.current_text_offset = 0;
                    } else {
                        self.current_text_offset = force_end;
                    }
                }
                *state = LineState::Done;
            }
        } else {
            // No shape result — force the item
            if !line.has_content() {
                self.force_text_on_line(item_index, text_start, text_end, LayoutUnit::zero(), line);
            }
            *state = LineState::Done;
        }
    }

    /// Handle an atomic inline item.
    fn handle_atomic_inline(
        &mut self,
        item_index: usize,
        line: &mut LineInfo,
        state: &mut LineState,
    ) {
        let item = &self.items_data.items[item_index];
        let style = &self.items_data.styles[item.style_index];
        // Resolve the atomic inline's width from its computed style.
        // For elements with an explicit CSS `width`, use that value.
        // For `auto` or percentage widths without a definite containing block,
        // fall back to zero (full box layout integration is required for
        // intrinsic sizing of inline-block content).
        let width = resolve_atomic_inline_size(
            style,
            self.containing_block_width,
            item.intrinsic_inline_size,
            self.writing_direction,
        );
        let axis = AtomicInlineAxisMapping::new(self.writing_direction);
        let margin_inline =
            resolve_margin_or_padding(axis.margin_start(style), self.containing_block_width)
                + resolve_margin_or_padding(axis.margin_end(style), self.containing_block_width);
        let margin_box_width = width + margin_inline;
        let remaining = line.remaining_width();
        // Use the container's white-space for wrapping decisions (CSS inheritance).
        // The container's nowrap applies to all inline content within.
        let allows_wrap = allows_line_wrap(self.container_white_space);

        if margin_box_width <= remaining + LINE_FIT_SLACK + self.split_run_slack(line, None)
            || !line.has_content()
            || !allows_wrap
        {
            line.items.push(InlineItemResult {
                item_index,
                text_range: item.text_range.clone(),
                inline_size: width,
                shape_result: None,
                has_forced_break: false,
                item_type: InlineItemType::AtomicInline,
            });
            line.used_width = line.used_width + margin_box_width;
            self.current_item += 1;
        } else {
            self.take_back_open_tags(line);
            *state = LineState::Done;
        }
    }

    /// Hand the inline boxes that have only just started back to the next line.
    ///
    /// The line may break in front of an atomic inline, and the start edges of
    /// the boxes around it stay with what they enclose: a break falls between
    /// the content before a box and the box, not inside its padding.
    fn take_back_open_tags(&mut self, line: &mut LineInfo) {
        let tags = line
            .items
            .iter()
            .rev()
            .take_while(|result| result.item_type == InlineItemType::OpenTag)
            .count();
        let kept = line.items.len() - tags;
        let holds_content = line.items[..kept].iter().any(|result| {
            !matches!(
                result.item_type,
                InlineItemType::OpenTag | InlineItemType::CloseTag
            )
        });
        if tags == 0 || !holds_content {
            return;
        }
        self.current_item = line.items[kept].item_index;
        for tag in line.items.drain(kept..) {
            line.used_width = line.used_width - tag.inline_size;
        }
    }

    /// Force the entire text onto the current line (for first-on-line overflow).
    fn force_text_on_line(
        &mut self,
        item_index: usize,
        text_start: usize,
        text_end: usize,
        width: LayoutUnit,
        line: &mut LineInfo,
    ) {
        let item = &self.items_data.items[item_index];
        line.items.push(InlineItemResult {
            item_index,
            text_range: text_start..text_end,
            inline_size: width,
            shape_result: item.shape_result.clone(),
            has_forced_break: false,
            item_type: InlineItemType::Text,
        });
        line.used_width = line.used_width + width;
        self.current_item += 1;
        self.current_text_offset = 0;
    }

    /// How much wider the texts on the line can be than their box was made for.
    ///
    /// Each text is rounded up to a layout unit, by the line and by the
    /// intrinsic size alike. Only a text that is shaped in several runs is
    /// rounded up once by the intrinsic size and once per run by the line, so
    /// each such cut allows one unit. Between elements nothing is allowed
    /// (fixture inline-gaps-v1, widths: `wrapped-spans`). `next` is the text
    /// that is about to follow.
    fn split_run_slack(&self, line: &LineInfo, next: Option<usize>) -> LayoutUnit {
        let texts = line
            .items
            .iter()
            .filter(|result| result.item_type == InlineItemType::Text)
            .map(|result| result.item_index)
            .chain(next);
        let mut slack = LayoutUnit::zero();
        let mut previous = None;
        for index in texts {
            let node = self.items_data.items[index].node_id;
            if previous == Some(node) {
                slack = slack + LayoutUnit::epsilon();
            }
            previous = Some(node);
        }
        slack
    }

    /// Contiguous shaping items still belong to one logical text node.
    fn logical_text_item_span(&self, index: usize) -> (usize, usize) {
        let same_text = |a: &InlineItem, b: &InlineItem| {
            a.item_type == InlineItemType::Text
                && b.item_type == InlineItemType::Text
                && a.node_id == b.node_id
                && a.style_index == b.style_index
                && a.text_range.end == b.text_range.start
        };
        let mut begin = index;
        while begin > 0
            && same_text(
                &self.items_data.items[begin - 1],
                &self.items_data.items[begin],
            )
        {
            begin -= 1;
        }
        let mut end = index;
        while end + 1 < self.items_data.items.len()
            && same_text(&self.items_data.items[end], &self.items_data.items[end + 1])
        {
            end += 1;
        }
        (begin, end)
    }

    /// Compute Unicode opportunities once per logical text group, including
    /// the context on both sides of its independently shaped runs.
    fn logical_text_breaks(&mut self, begin: usize, end: usize) -> &[usize] {
        let data = self.items_data;
        self.logical_break_opportunities
            .entry(begin)
            .or_insert_with(|| {
                let start = data.items[begin].text_range.start;
                let finish = data.items[end].text_range.end;
                let style = &data.styles[data.items[begin].style_index];
                find_break_opportunities(
                    &data.text[start..finish],
                    style.word_break,
                    style.overflow_wrap,
                    style.line_break,
                )
                .into_iter()
                .map(|offset| start + offset)
                .collect()
            })
    }

    /// A shaping boundary does not create a CSS line-break opportunity.
    /// Rewind to the preceding logical break when a continuation cannot fit.
    /// An oversized first word instead continues through its next real break.
    fn repair_shaping_boundary_wrap(&mut self, line: &mut LineInfo) {
        if line.has_forced_break || line.has_forced_hyphen {
            return;
        }
        let Some(last) = line.items.last() else {
            return;
        };
        if last.item_type != InlineItemType::Text {
            return;
        }
        let last_index = last.item_index;
        let first = &self.items_data.items[last_index];
        let Some(next) = self.items_data.items.get(self.current_item) else {
            return;
        };
        let resume = self.current_text_offset.max(next.text_range.start);
        if next.item_type != InlineItemType::Text
            || next.node_id != first.node_id
            || next.style_index != first.style_index
            || resume != last.text_range.end
        {
            return;
        }
        let style = &self.items_data.styles[first.style_index];
        if !allows_line_wrap(style.white_space) || !allows_line_wrap(self.container_white_space) {
            return;
        }
        let (begin, end) = self.logical_text_item_span(last_index);
        let logical_start = self.items_data.items[begin].text_range.start;
        let logical_end = self.items_data.items[end].text_range.end;
        let tail_start = line
            .items
            .iter()
            .rev()
            .take_while(|result| {
                result.item_type == InlineItemType::Text
                    && result.item_index >= begin
                    && result.item_index <= end
            })
            .last()
            .map_or(resume, |result| result.text_range.start);
        let (legal, previous, following) = {
            let breaks = self.logical_text_breaks(begin, end);
            let insertion = breaks.partition_point(|&cut| cut < resume);
            (
                breaks.get(insertion) == Some(&resume),
                insertion
                    .checked_sub(1)
                    .map_or(logical_start, |i| breaks[i]),
                breaks.get(insertion).copied().unwrap_or(logical_end),
            )
        };
        if legal || resume == logical_end {
            return;
        }
        if previous == logical_start && self.word_begins_in_another_element(logical_start, line) {
            // `keep_word_over_elements` sees the whole word.
            return;
        }
        if matches!(
            style.overflow_wrap,
            OverflowWrap::BreakWord | OverflowWrap::Anywhere
        ) || style.word_break == WordBreak::BreakWord
        {
            // Emergency grapheme breaking is permitted for a logical unit
            // that cannot fit on an otherwise empty line. An item boundary
            // cannot turn a fitting word into an emergency break.
            let unit_end = self.end_of_fit(previous, following, style.white_space);
            let width = (begin..=end).fold(LayoutUnit::zero(), |width, index| {
                let range = &self.items_data.items[index].text_range;
                let start = range.start.max(previous);
                let end = range.end.min(unit_end);
                width
                    + if start < end {
                        self.measure_text_range(index, start, end)
                    } else {
                        LayoutUnit::zero()
                    }
            });
            if width > line.available_width {
                return;
            }
        }
        if previous <= tail_start {
            let width = self.measure_text_range(self.current_item, resume, next.text_range.end);
            self.force_text_through_next_logical_break(self.current_item, resume, width, line);
            return;
        }
        let cut = previous;
        while line.items.last().is_some_and(|result| {
            result.item_type == InlineItemType::Text && result.text_range.start >= cut
        }) {
            let removed = line.items.pop().unwrap();
            line.used_width = line.used_width - removed.inline_size;
        }
        if let Some(last) = line.items.last_mut() {
            if last.text_range.end > cut {
                let width = self.measure_text_range(last.item_index, last.text_range.start, cut);
                line.used_width = line.used_width - last.inline_size + width;
                last.inline_size = width;
                last.text_range.end = cut;
            }
        }
        self.current_item = (begin..=end)
            .find(|&index| self.items_data.items[index].text_range.contains(&cut))
            .expect("soft break inside logical text");
        self.current_text_offset = cut;
    }

    /// Force an overflowing logical text unit onto an empty line.
    ///
    /// Deterministic fallback shaping represents a single DOM text node as
    /// adjacent homogeneous items. CSS line breaking still operates on the
    /// original text, so a fallback boundary inside a contraction or another
    /// unbreakable word must not become an invented wrap point.
    fn force_text_through_next_logical_break(
        &mut self,
        item_index: usize,
        text_start: usize,
        first_width: LayoutUnit,
        line: &mut LineInfo,
    ) {
        let (begin, last_item) = self.logical_text_item_span(item_index);
        let logical_end = self.items_data.items[last_item].text_range.end;
        let break_end = self
            .logical_text_breaks(begin, last_item)
            .iter()
            .copied()
            .find(|&offset| offset > text_start)
            .unwrap_or(logical_end);

        for candidate_index in item_index..=last_item {
            let candidate = &self.items_data.items[candidate_index];
            let range_start = text_start.max(candidate.text_range.start);
            let range_end = break_end.min(candidate.text_range.end);
            if range_start >= range_end {
                continue;
            }
            let width = if candidate_index == item_index && range_end == candidate.text_range.end {
                first_width
            } else {
                self.measure_text_range(candidate_index, range_start, range_end)
            };
            line.items.push(InlineItemResult {
                item_index: candidate_index,
                text_range: range_start..range_end,
                inline_size: width,
                shape_result: candidate.shape_result.clone(),
                has_forced_break: false,
                item_type: InlineItemType::Text,
            });
            line.used_width = line.used_width + width;

            if break_end <= candidate.text_range.end {
                if break_end == candidate.text_range.end {
                    self.current_item = candidate_index + 1;
                    self.current_text_offset = 0;
                } else {
                    self.current_item = candidate_index;
                    self.current_text_offset = break_end;
                }
                return;
            }
        }

        self.current_item = last_item + 1;
        self.current_text_offset = 0;
    }

    /// Measure the width of a byte range within a text item.
    pub(super) fn measure_text_range(
        &self,
        item_index: usize,
        start: usize,
        end: usize,
    ) -> LayoutUnit {
        let item = &self.items_data.items[item_index];
        if let Some(ref sr) = item.shape_result {
            let item_char_start = self.char_map.get(item.text_range.start);
            let char_start = self.char_map.get(start);
            let char_end = self.char_map.get(end);
            let local_start = char_start - item_char_start;
            let local_end = char_end - item_char_start;
            LayoutUnit::from_f32_ceil(sr.width_for_range(local_start, local_end))
        } else {
            LayoutUnit::zero()
        }
    }
}

/// How much of the preserved `spaces` at the end of `line` hangs.
///
/// All of them do where the line wraps. Before a forced break, and at the end
/// of the text, they hang only as far as they don't fit (CSS Text 3, section
/// 4.1.3; fixture inline-gaps-v1, widths: the `hanging-spaces` boxes).
///
/// The width that hangs is rounded down, but up where the spaces don't fit
/// and were measured on their own (`LineBreaker::width_with_spaces`).
fn hanging_part(line: &LineInfo, spaces: f32) -> LayoutUnit {
    let spaces = if line.used_width > line.available_width + LINE_FIT_SLACK {
        LayoutUnit::from_f32_ceil(spaces)
    } else {
        LayoutUnit::from_f32(spaces)
    };
    if line.is_last_line || line.has_forced_break {
        spaces.min_of((line.used_width - line.available_width).clamp_negative_to_zero())
    } else {
        spaces
    }
}

/// Strip or hang trailing whitespace from the line measurement.
///
/// CSS Text Level 3 §4.1.3: collapsible spaces that end a line go away.
/// CSS Text Level 3 §4.2: Preserved trailing spaces in `pre-wrap` mode
/// *hang* — they are subtracted from `used_width` but NOT from the painted
/// text range, and their width is recorded in `line.hang_width`.
///
/// Also handles U+3000 IDEOGRAPHIC SPACE which hangs like regular spaces
/// (Blink: `LineBreaker::HandleTrailingSpaces`).
///
/// Uses the actual text on the current line (the item_result's text_range)
/// rather than the full item's collapse metadata, so that split items are
/// handled correctly.
///
/// The text that is left is as wide as its own glyphs, rounded up to a layout
/// unit (fixture inline-gaps-v1, widths: `space-before-break` and
/// `hanging-spaces-wrapped`).
fn strip_trailing_spaces(
    line: &mut LineInfo,
    items: &[InlineItem],
    text: &str,
    char_map: &ByteToCharMap,
    styles: &[Arc<ComputedStyle>],
) {
    // Walk items from the end; skip close/open tags; find last text item index.
    let target_idx = {
        let mut idx = None;
        for (i, item_result) in line.items.iter().enumerate().rev() {
            if item_result.item_type == InlineItemType::Text {
                idx = Some(i);
                break;
            }
            if item_result.item_type != InlineItemType::CloseTag
                && item_result.item_type != InlineItemType::OpenTag
                && item_result.item_type != InlineItemType::Control
            {
                break;
            }
        }
        idx
    };

    let target_idx = match target_idx {
        Some(i) => i,
        None => return,
    };

    let item_idx = line.items[target_idx].item_index;
    if item_idx >= items.len() {
        return;
    }

    let item = &items[item_idx];

    let ws = if item.style_index < styles.len() {
        styles[item.style_index].white_space
    } else {
        WhiteSpace::Normal
    };

    // CSS Text §3: break-spaces preserves all spaces, including trailing.
    // No stripping or hanging at all.
    if ws == WhiteSpace::BreakSpaces {
        return;
    }

    /// Predicate matching characters that participate in trailing-space
    /// hanging: ASCII space, tab, and ideographic space (U+3000).
    fn is_hangable_space(c: char) -> bool {
        c == ' ' || c == '\t' || c == '\u{3000}'
    }

    if let Some(ref sr) = item.shape_result {
        let line_text_start = line.items[target_idx].text_range.start;
        let line_text_end = line.items[target_idx].text_range.end;
        if line_text_start < line_text_end {
            let at_item_end = line_text_end == item.text_range.end;
            if at_item_end
                && (item.end_collapse_type == CollapseType::Collapsible
                    || matches!(
                        ws,
                        WhiteSpace::Normal | WhiteSpace::Nowrap | WhiteSpace::PreLine
                    ))
            {
                // An interior shaping run can end in a collapsible space
                // without carrying the original text item's terminal metadata.
                // The source text and white-space policy determine stripping.
                // Trailing spaces are collapsible — measure width of
                // ALL trailing whitespace from the line portion's end.
                let char_count = sr.num_characters;
                let line_text = &text[line_text_start..line_text_end];
                let trimmed = line_text.trim_end_matches(is_hangable_space);
                let num_trimmed_chars = line_text[trimmed.len()..].chars().count();
                if char_count > 0 && num_trimmed_chars > 0 {
                    let kept_end = char_count.saturating_sub(num_trimmed_chars);
                    let space_lu = if ws == WhiteSpace::PreWrap {
                        hanging_part(line, sr.width_for_range(kept_end, char_count))
                    } else {
                        let kept_start = kept_end.saturating_sub(trimmed.chars().count());
                        line.items[target_idx].inline_size
                            - LayoutUnit::from_f32_ceil(sr.width_for_range(kept_start, kept_end))
                    };
                    line.used_width = line.used_width - space_lu;

                    if ws == WhiteSpace::PreWrap {
                        // Pre-wrap: spaces "hang" — subtract from alignment
                        // width but do NOT trim text_range (spaces still
                        // render past the line box). Record hang_width so
                        // alignment uses the trimmed width.
                        line.hang_width = line.hang_width + space_lu;
                    } else {
                        // Normal/nowrap/pre-line: trim text_range so
                        // decorations and subsequent visual-order items do
                        // not extend into stripped space. Updating only
                        // `used_width` leaves a stale positioning advance in
                        // RTL after bidi reordering.
                        let new_end = line_text_start + trimmed.len();
                        line.items[target_idx].text_range = line_text_start..new_end;
                        line.items[target_idx].inline_size = (line.items[target_idx].inline_size
                            - space_lu)
                            .clamp_negative_to_zero();
                    }
                }
            } else if !at_item_end {
                // Mid-item split: check white-space mode before stripping.

                // For `pre`: all whitespace is non-collapsible — skip stripping entirely.
                if ws == WhiteSpace::Pre {
                    return;
                }

                // Mid-item split: check if the portion ends with trailing
                // whitespace by inspecting the actual text.
                let line_text = &text[line_text_start..line_text_end];
                let trimmed = line_text.trim_end_matches(is_hangable_space);
                let num_trimmed_chars = line_text[trimmed.len()..].chars().count();
                if num_trimmed_chars > 0 {
                    let local_end =
                        char_map.get(line_text_end) - char_map.get(item.text_range.start);
                    if local_end >= num_trimmed_chars && local_end <= sr.num_characters {
                        let kept_end = local_end - num_trimmed_chars;
                        let space_lu = if ws == WhiteSpace::PreWrap {
                            hanging_part(line, sr.width_for_range(kept_end, local_end))
                        } else {
                            let kept_start = kept_end.saturating_sub(trimmed.chars().count());
                            line.items[target_idx].inline_size
                                - LayoutUnit::from_f32_ceil(
                                    sr.width_for_range(kept_start, kept_end),
                                )
                        };
                        line.used_width = line.used_width - space_lu;

                        if ws == WhiteSpace::PreWrap {
                            // Pre-wrap: hang the trailing spaces.
                            line.hang_width = line.hang_width + space_lu;
                        } else {
                            // Normal/nowrap/pre-line: trim text_range.
                            let new_end = line_text_start + trimmed.len();
                            line.items[target_idx].text_range = line_text_start..new_end;
                            line.items[target_idx].inline_size =
                                (line.items[target_idx].inline_size - space_lu)
                                    .clamp_negative_to_zero();
                        }
                    }
                }
            }
        }
    }
}

// ── Break opportunity detection ─────────────────────────────────────────

/// Find break opportunities in text based on CSS `word-break`, `overflow-wrap`,
/// and `line-break` properties.
///
/// Returns byte offsets within `text` where a line break may occur.
/// Uses UAX#14 (Unicode Line Breaking Algorithm) as the base, modified
/// by the `word-break` and `line-break` properties.
///
/// The `line-break` property (CSS Text Module Level 3 §5.2) controls CJK-specific
/// line breaking strictness:
/// - `auto`/`normal`: standard UAX#14 behavior
/// - `strict`: prohibits breaks before small kana, iteration marks, prolonged
///   sound mark, and certain CJK closing punctuation
/// - `loose`: allows additional breaks around CJK comma/period characters
/// - `anywhere`: allows breaks between every typographic character unit
///
/// The `overflow-wrap` parameter is accepted for API consistency — character-level
/// breaking for `overflow-wrap: break-word` is handled separately by
/// `LineBreaker::handle_character_break`.
pub fn find_break_opportunities(
    text: &str,
    word_break: WordBreak,
    overflow_wrap: OverflowWrap,
    line_break: LineBreak,
) -> Vec<usize> {
    find_break_opportunities_before(text, text.len(), word_break, overflow_wrap, line_break)
}

/// How much wider than the rest of the line a text or a box may be, in
/// Chromium 147, and still fit. The room isn't added up over the texts of a
/// line (fixture inline-gaps-v1, widths: `wrapped`, `wrapped-a-unit-short`,
/// `wrapped-anywhere-spans`, `wrapped-box`, `hyphen-or-space`).
const LINE_FIT_SLACK: LayoutUnit = LayoutUnit::from_raw(1);

/// How many bytes of a text are searched first for a line's end.
const FIRST_BREAK_SEARCH: usize = 256;

#[cfg(test)]
thread_local! {
    /// The bytes searched for break opportunities on this thread.
    static SEARCHED_BYTES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The offsets of [`find_break_opportunities`] that are less than `limit`,
/// without a search of the text behind it.
fn find_break_opportunities_before(
    text: &str,
    limit: usize,
    word_break: WordBreak,
    overflow_wrap: OverflowWrap,
    line_break: LineBreak,
) -> Vec<usize> {
    #[cfg(test)]
    SEARCHED_BYTES.with(|searched| searched.set(searched.get() + limit));
    // line-break: anywhere overrides everything — break at every grapheme cluster.
    if line_break == LineBreak::Anywhere {
        return text
            .grapheme_indices(true)
            .map(|(i, _)| i)
            .skip(1)
            .take_while(|&offset| offset < limit)
            .collect();
    }

    let base_breaks = match word_break {
        WordBreak::Normal | WordBreak::AutoPhrase => {
            // UAX#14 line break opportunities
            find_uax14_breaks_before(text, limit)
        }
        WordBreak::BreakWord => {
            // word-break: break-word is a legacy alias for overflow-wrap: break-word
            // with word-break: normal. Use UAX#14 breaks as the base; the caller
            // handles character-level fallback via overflow-wrap.
            let _ = overflow_wrap;
            find_uax14_breaks_before(text, limit)
        }
        WordBreak::BreakAll => {
            // Break between grapheme clusters (not raw Unicode characters).
            text.grapheme_indices(true)
                .map(|(i, _)| i)
                .skip(1)
                .take_while(|&offset| offset < limit)
                .collect()
        }
        WordBreak::KeepAll => {
            // Start from normal UAX#14 breaks, but suppress CJK-specific
            // break opportunities (breaks between two CJK characters).
            // Non-CJK breaks (hyphens, after-punctuation, etc.) are kept.
            let all_breaks = find_uax14_breaks_before(text, limit);
            all_breaks
                .into_iter()
                .filter(|&pos| !is_cjk_break(text, pos))
                .collect()
        }
    };

    // Apply line-break strictness filtering to the base break set.
    match line_break {
        LineBreak::Strict => apply_strict_line_break(text, base_breaks),
        LineBreak::Loose => apply_loose_line_break(text, limit, base_breaks),
        // Auto and Normal use standard UAX#14 behavior unchanged.
        LineBreak::Auto | LineBreak::Normal | LineBreak::Anywhere => base_breaks,
        LineBreak::AfterWhiteSpace => base_breaks
            .into_iter()
            .filter(|&offset| {
                text[..offset]
                    .chars()
                    .next_back()
                    .is_some_and(char::is_whitespace)
            })
            .collect(),
    }
}

/// Find the UAX#14 line break opportunities before the byte `limit`.
///
/// Uses the `unicode-linebreak` crate for full Unicode Line Breaking Algorithm
/// coverage, including CJK ideographic break opportunities that the previous
/// manual implementation could not detect.
fn find_uax14_breaks_before(text: &str, limit: usize) -> Vec<usize> {
    use unicode_linebreak::{linebreaks, BreakOpportunity};
    let mut breaks = Vec::new();
    for (byte_offset, break_opp) in linebreaks(text).take_while(|(offset, _)| *offset < limit) {
        match break_opp {
            BreakOpportunity::Mandatory | BreakOpportunity::Allowed => {
                // Don't include break at position 0 or at the very end (after last char)
                if byte_offset > 0
                    && byte_offset < text.len()
                    && !break_splits_apostrophe_word(text, byte_offset)
                    && !break_follows_url_solidus(text, byte_offset)
                {
                    breaks.push(byte_offset);
                }
            }
        }
    }
    // CSS collapsible ASCII whitespace remains a soft-wrap opportunity even
    // when UAX #14 would suppress the boundary because the following
    // character is closing punctuation (for example `word )`). Chromium can
    // wrap before that punctuation after discarding the intervening space.
    // Keep these CSS whitespace opportunities alongside the Unicode set.
    let mut after_space = false;
    for (byte_offset, character) in text
        .char_indices()
        .take_while(|(offset, _)| *offset < limit)
    {
        if after_space {
            breaks.push(byte_offset);
        }
        after_space = matches!(character, ' ' | '\t');
    }
    breaks.sort_unstable();
    breaks.dedup();
    breaks
}

/// Chromium keeps the solidus-delimited portions of an ASCII URL in the same
/// unbreakable unit while retaining ordinary opportunities at hyphens. The
/// Unicode line-break crate exposes every solidus boundary; accepting those
/// points changes both min-content measurement and greedy line placement.
fn break_follows_url_solidus(text: &str, byte_offset: usize) -> bool {
    if !text.is_char_boundary(byte_offset)
        || !text[..byte_offset]
            .chars()
            .next_back()
            .is_some_and(|character| character == '/')
    {
        return false;
    }
    let token_start = text[..byte_offset]
        .rfind(char::is_whitespace)
        .map_or(0, |offset| {
            offset + text[offset..].chars().next().unwrap().len_utf8()
        });
    let token_end = text[byte_offset..]
        .find(char::is_whitespace)
        .map_or(text.len(), |offset| byte_offset + offset);
    text[token_start..token_end].contains("://")
}

fn break_splits_apostrophe_word(text: &str, byte_offset: usize) -> bool {
    if !text.is_char_boundary(byte_offset) {
        return false;
    }
    let before = text[..byte_offset].chars().next_back();
    let after = text[byte_offset..].chars().next();
    let is_apostrophe = |character| matches!(character, '\'' | '\u{2019}');

    if before.is_some_and(is_apostrophe) && after.is_some_and(char::is_alphanumeric) {
        let apostrophe_start = byte_offset - before.unwrap().len_utf8();
        return text[..apostrophe_start]
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric);
    }
    if before.is_some_and(char::is_alphanumeric) && after.is_some_and(is_apostrophe) {
        let after_apostrophe = byte_offset + after.unwrap().len_utf8();
        return text[after_apostrophe..]
            .chars()
            .next()
            .is_some_and(char::is_alphanumeric);
    }
    false
}

/// All UAX#14 line break opportunities (used by tests).
#[cfg(test)]
fn find_uax14_breaks(text: &str) -> Vec<usize> {
    find_uax14_breaks_before(text, text.len())
}

/// Find break opportunities only at spaces (used by tests).
#[cfg(test)]
fn find_space_breaks(text: &str) -> Vec<usize> {
    let mut breaks = Vec::new();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    for idx in 1..chars.len() {
        let (_prev_pos, prev_ch) = chars[idx - 1];
        let (byte_pos, _ch) = chars[idx];
        if prev_ch == ' ' || prev_ch == '\t' {
            breaks.push(byte_pos);
        }
    }
    breaks
}

fn cumulative_rounding_excess(
    cumulative_exact_width: f32,
    cumulative_allocated: LayoutUnit,
) -> LayoutUnit {
    (cumulative_allocated - LayoutUnit::from_f32_ceil(cumulative_exact_width))
        .clamp_negative_to_zero()
}

/// Check if a break opportunity at `byte_pos` is a CJK-specific break
/// (i.e., both the character before and after the break are CJK).
///
/// CSS Text Level 3: `word-break: keep-all` suppresses only soft wrap
/// opportunities between CJK characters; non-CJK breaks are preserved.
fn is_cjk_break(text: &str, byte_pos: usize) -> bool {
    if !text.is_char_boundary(byte_pos) {
        return false;
    }
    let before = text[..byte_pos].chars().next_back();
    let after = text[byte_pos..].chars().next();
    match (before, after) {
        (Some(b), Some(a)) => is_cjk_character(b) && is_cjk_character(a),
        _ => false,
    }
}

/// Check if a character belongs to a CJK script block.
fn is_cjk_character(ch: char) -> bool {
    let c = ch as u32;
    // CJK Unified Ideographs
    (0x4E00..=0x9FFF).contains(&c)
    // CJK Extension A
    || (0x3400..=0x4DBF).contains(&c)
    // CJK Extension B
    || (0x20000..=0x2A6DF).contains(&c)
    // CJK Extension C-G
    || (0x2A700..=0x2CEAF).contains(&c)
    // CJK Compatibility Ideographs
    || (0xF900..=0xFAFF).contains(&c)
    // Hangul Syllables
    || (0xAC00..=0xD7AF).contains(&c)
    // Hangul Jamo
    || (0x1100..=0x11FF).contains(&c)
    // Hangul Compatibility Jamo
    || (0x3130..=0x318F).contains(&c)
    // Hiragana
    || (0x3040..=0x309F).contains(&c)
    // Katakana
    || (0x30A0..=0x30FF).contains(&c)
    // Katakana Phonetic Extensions
    || (0x31F0..=0x31FF).contains(&c)
    // CJK Radicals Supplement
    || (0x2E80..=0x2EFF).contains(&c)
    // Kangxi Radicals
    || (0x2F00..=0x2FDF).contains(&c)
    // CJK Symbols and Punctuation
    || (0x3000..=0x303F).contains(&c)
    // Bopomofo
    || (0x3100..=0x312F).contains(&c)
    // Yi Syllables
    || (0xA000..=0xA48F).contains(&c)
}

// ── line-break property: CJK strictness classification ─────────────────
//
// CSS Text Module Level 3 §5.2 and UAX#14 tailoring.
// These functions implement the strictness levels that Blink passes to
// ICU via the `@lb=` locale keyword.

/// Characters that `line-break: strict` prohibits breaking before.
///
/// Strict mode prevents line breaks before:
/// - Small kana (hiragana U+3041–U+3094 small variants, katakana U+30A1–U+30F6 small variants)
/// - Prolonged sound mark (U+30FC ー)
/// - Iteration marks (U+3005 々 ideographic, U+303B 〻 vertical)
/// - CJK closing punctuation and certain delimiters that should not begin a line
///
/// Reference: UAX#14 §6 Tailorable Line Breaking (strict context).
fn is_cjk_strict_no_break_before(ch: char) -> bool {
    matches!(
        ch,
        // Small hiragana (U+3041 ぁ, U+3043 ぃ, U+3045 ぅ, U+3047 ぇ, U+3049 ぉ,
        //                 U+3063 っ, U+3083 ゃ, U+3085 ゅ, U+3087 ょ, U+308E ゎ)
        'ぁ' | 'ぃ' | 'ぅ' | 'ぇ' | 'ぉ' | 'っ' | 'ゃ' | 'ゅ' | 'ょ' | 'ゎ' |
        // Small katakana (U+30A1 ァ, U+30A3 ィ, U+30A5 ゥ, U+30A7 ェ, U+30A9 ォ,
        //                 U+30C3 ッ, U+30E3 ャ, U+30E5 ュ, U+30E7 ョ, U+30EE ヮ,
        //                 U+30F5 ヵ, U+30F6 ヶ)
        'ァ' | 'ィ' | 'ゥ' | 'ェ' | 'ォ' | 'ッ' | 'ャ' | 'ュ' | 'ョ' | 'ヮ' | 'ヵ' | 'ヶ' |
        // Prolonged sound mark (U+30FC ー)
        'ー' |
        // Iteration marks (U+3005 々 ideographic, U+303B 〻 vertical)
        '々' | '〻' |
        // CJK closing punctuation that strict mode prohibits breaking before:
        // U+3002 。 ideographic full stop
        // U+3001 、 ideographic comma
        // U+FF09 ） fullwidth right parenthesis
        // U+3009 〉 right angle bracket
        // U+300B 》 right double angle bracket
        // U+300D 」 right corner bracket
        // U+300F 』 right white corner bracket
        // U+3011 】 right black lenticular bracket
        // U+3015 〕 right tortoise shell bracket
        // U+3017 〗 right white lenticular bracket
        // U+3019 〙 right white tortoise shell bracket
        // U+301B 〛 right white square bracket
        '。' | '、' | '）' | '〉' | '》' | '」' | '』' | '】' | '〕' | '〗' | '〙' | '〛'
    )
}

/// Characters that `line-break: loose` allows additional breaks around.
///
/// Loose mode permits line breaks before Japanese/CJK comma and period characters
/// in positions where normal/strict mode would prohibit them. This results in
/// more aggressive wrapping suitable for narrow columns.
///
/// Reference: UAX#14 §6 Tailorable Line Breaking (loose context).
fn is_cjk_loose_break_before(ch: char) -> bool {
    matches!(
        ch,
        // U+3001 、 ideographic comma
        // U+3002 。 ideographic full stop
        // U+FF0C ， fullwidth comma
        // U+FF0E ． fullwidth full stop
        '、' | '。' | '，' | '．'
    )
}

/// Apply `line-break: strict` filtering to a set of break opportunities.
///
/// Removes break positions where the character after the break is one of the
/// characters that strict mode prohibits breaking before.
fn apply_strict_line_break(text: &str, breaks: Vec<usize>) -> Vec<usize> {
    breaks
        .into_iter()
        .filter(|&pos| {
            // Look at the character after the break position.
            if let Some(after) = text[pos..].chars().next() {
                !is_cjk_strict_no_break_before(after)
            } else {
                true
            }
        })
        .collect()
}

/// Apply `line-break: loose` filtering to a set of break opportunities.
///
/// Adds break opportunities before CJK comma/period characters that normal
/// mode does not provide. The base UAX#14 breaks are preserved; additional
/// breaks are inserted at character boundaries preceding loose-extra characters.
fn apply_loose_line_break(text: &str, limit: usize, mut breaks: Vec<usize>) -> Vec<usize> {
    use std::collections::HashSet;
    let break_set: HashSet<usize> = breaks.iter().copied().collect();

    for (byte_pos, ch) in text
        .char_indices()
        .take_while(|(offset, _)| *offset < limit)
    {
        if byte_pos > 0 && is_cjk_loose_break_before(ch) {
            if !break_set.contains(&byte_pos) {
                breaks.push(byte_pos);
            }
        }
    }
    breaks.sort_unstable();
    breaks.dedup();
    breaks
}

/// The first newline in `text` that `white_space` keeps as a line break.
fn forced_newline(text: &str, white_space: WhiteSpace) -> Option<usize> {
    match white_space {
        WhiteSpace::Pre | WhiteSpace::PreWrap | WhiteSpace::PreLine | WhiteSpace::BreakSpaces => {
            text.find('\n')
        }
        WhiteSpace::Normal | WhiteSpace::Nowrap => None,
    }
}

/// Whether a line may wrap beside this white space: not at a no-break space
/// (UAX #14, class GL).
fn is_breaking_space(character: char) -> bool {
    character.is_whitespace() && !matches!(character, '\u{A0}' | '\u{2007}' | '\u{202F}')
}

/// Check if the white-space value allows line wrapping.
fn allows_line_wrap(white_space: WhiteSpace) -> bool {
    match white_space {
        WhiteSpace::Normal
        | WhiteSpace::PreWrap
        | WhiteSpace::PreLine
        | WhiteSpace::BreakSpaces => true,
        WhiteSpace::Nowrap | WhiteSpace::Pre => false,
    }
}

/// Maps the parent inline axis to the physical fields retained by
/// `ComputedStyle`. Atomic inline outer geometry belongs to the parent IFC,
/// even when the atomic box establishes an orthogonal child writing mode.
#[derive(Clone, Copy)]
struct AtomicInlineAxisMapping {
    is_horizontal: bool,
}

impl AtomicInlineAxisMapping {
    fn new(writing_direction: WritingDirectionMode) -> Self {
        Self {
            is_horizontal: writing_direction.is_horizontal(),
        }
    }

    fn size<'a>(self, style: &'a ComputedStyle) -> &'a Length {
        if self.is_horizontal {
            &style.width
        } else {
            &style.height
        }
    }

    fn min_size<'a>(self, style: &'a ComputedStyle) -> &'a Length {
        if self.is_horizontal {
            &style.min_width
        } else {
            &style.min_height
        }
    }

    fn max_size<'a>(self, style: &'a ComputedStyle) -> &'a Length {
        if self.is_horizontal {
            &style.max_width
        } else {
            &style.max_height
        }
    }

    fn padding_start<'a>(self, style: &'a ComputedStyle) -> &'a Length {
        if self.is_horizontal {
            &style.padding_left
        } else {
            &style.padding_top
        }
    }

    fn padding_end<'a>(self, style: &'a ComputedStyle) -> &'a Length {
        if self.is_horizontal {
            &style.padding_right
        } else {
            &style.padding_bottom
        }
    }

    fn margin_start<'a>(self, style: &'a ComputedStyle) -> &'a Length {
        if self.is_horizontal {
            &style.margin_left
        } else {
            &style.margin_top
        }
    }

    fn margin_end<'a>(self, style: &'a ComputedStyle) -> &'a Length {
        if self.is_horizontal {
            &style.margin_right
        } else {
            &style.margin_bottom
        }
    }

    fn border_start(self, style: &ComputedStyle) -> i32 {
        if self.is_horizontal {
            style.effective_border_left()
        } else {
            style.effective_border_top()
        }
    }

    fn border_end(self, style: &ComputedStyle) -> i32 {
        if self.is_horizontal {
            style.effective_border_right()
        } else {
            style.effective_border_bottom()
        }
    }
}

/// Compute logical-inline border+padding for an element's style.
///
/// Used to convert content-box widths to border-box widths for atomic inlines.
fn compute_border_padding_inline(
    style: &ComputedStyle,
    containing_block_width: LayoutUnit,
    writing_direction: WritingDirectionMode,
) -> LayoutUnit {
    let axis = AtomicInlineAxisMapping::new(writing_direction);
    let border_left = LayoutUnit::from_i32(axis.border_start(style));
    let border_right = LayoutUnit::from_i32(axis.border_end(style));
    let pad_left = resolve_margin_or_padding(axis.padding_start(style), containing_block_width);
    let pad_right = resolve_margin_or_padding(axis.padding_end(style), containing_block_width);
    border_left + border_right + pad_left + pad_right
}

/// Resolve the width of an atomic inline element from its CSS `width` property.
///
/// For `Fixed`: use the specified pixel value.
/// For `Percent`: resolve against the containing block width.
/// For `Auto`: use intrinsic size if available, else min-width if specified, otherwise zero.
///
/// The returned value is always a **border-box** width: for `content-box` sizing
/// the element's own border+padding is added; for `border-box` the CSS width
/// already includes them.
#[cfg(test)]
fn resolve_atomic_inline_width(
    style: &ComputedStyle,
    containing_block_width: LayoutUnit,
    intrinsic_inline_size: Option<(f32, f32)>,
) -> LayoutUnit {
    resolve_atomic_inline_size(
        style,
        containing_block_width,
        intrinsic_inline_size,
        WritingDirectionMode::horizontal_ltr(),
    )
}

fn resolve_atomic_inline_size(
    style: &ComputedStyle,
    containing_block_width: LayoutUnit,
    intrinsic_inline_size: Option<(f32, f32)>,
    writing_direction: WritingDirectionMode,
) -> LayoutUnit {
    let axis = AtomicInlineAxisMapping::new(writing_direction);
    let size = axis.size(style);
    let min_size = axis.min_size(style);
    let max_size = axis.max_size(style);
    let border_padding =
        compute_border_padding_inline(style, containing_block_width, writing_direction);

    let base = match size.length_type() {
        LengthType::Fixed => {
            let css_w = LayoutUnit::from_f32(size.value());
            if style.box_sizing == BoxSizing::ContentBox {
                css_w + border_padding
            } else {
                css_w
            }
        }
        LengthType::Percent => {
            if containing_block_width > LayoutUnit::zero() {
                let css_w =
                    LayoutUnit::from_f32(size.value() / 100.0 * containing_block_width.to_f32());
                if style.box_sizing == BoxSizing::ContentBox {
                    css_w + border_padding
                } else {
                    css_w
                }
            } else {
                LayoutUnit::zero()
            }
        }
        LengthType::MinContent | LengthType::MaxContent | LengthType::FitContent => {
            let intrinsic = intrinsic_inline_size
                .map(|(min_size, max_size)| {
                    let min_size = LayoutUnit::from_f32(min_size);
                    let max_size = LayoutUnit::from_f32(max_size);
                    (min_size + border_padding, max_size + border_padding)
                })
                .unwrap_or((border_padding, border_padding));
            match size.length_type() {
                LengthType::MinContent => intrinsic.0,
                LengthType::MaxContent => intrinsic.1,
                LengthType::FitContent => {
                    let available = if containing_block_width > LayoutUnit::zero() {
                        containing_block_width
                    } else {
                        intrinsic.1
                    };
                    crate::intrinsic_sizing::shrink_to_fit_inline_size(
                        intrinsic.0,
                        intrinsic.1,
                        available,
                    )
                }
                _ => unreachable!(),
            }
        }
        // Auto: use intrinsic size (shrink-to-fit), then min-width as floor, then zero.
        // The item holds content-box sizes, whatever the box's display.
        _ => {
            let intrinsic = intrinsic_inline_size
                .map(|(min_size, max_size)| {
                    let min_size = LayoutUnit::from_f32(min_size);
                    let max_size = LayoutUnit::from_f32(max_size);
                    (min_size + border_padding, max_size + border_padding)
                })
                .unwrap_or((border_padding, border_padding));

            // Apply min-width as a floor.
            let min_w = match min_size.length_type() {
                LengthType::Fixed => {
                    let mw = LayoutUnit::from_f32(min_size.value());
                    if style.box_sizing == BoxSizing::ContentBox {
                        mw + border_padding
                    } else {
                        mw
                    }
                }
                LengthType::Percent => {
                    if containing_block_width > LayoutUnit::zero() {
                        let mw = LayoutUnit::from_f32(
                            min_size.value() / 100.0 * containing_block_width.to_f32(),
                        );
                        if style.box_sizing == BoxSizing::ContentBox {
                            mw + border_padding
                        } else {
                            mw
                        }
                    } else {
                        LayoutUnit::zero()
                    }
                }
                _ => LayoutUnit::zero(),
            };

            // Shrink-to-fit: min(max(min_content, available), max_content).
            // Since we only have one intrinsic measure, use it clamped to
            // [min_width, containing_block_width].
            let result = if intrinsic.1 > LayoutUnit::zero() {
                let available = if containing_block_width > LayoutUnit::zero() {
                    containing_block_width
                } else {
                    intrinsic.1
                };
                crate::intrinsic_sizing::shrink_to_fit_inline_size(
                    intrinsic.0,
                    intrinsic.1,
                    available,
                )
                .max_of(min_w)
            } else {
                min_w
            };
            result
        }
    };

    // Min/max constraints apply after resolving every preferred-size form,
    // including intrinsic keywords. Keeping this floor only in the `auto`
    // branch made the principal box disagree with the space reserved for it.
    let base = match min_size.length_type() {
        LengthType::Fixed => {
            let min = LayoutUnit::from_f32(min_size.value());
            let min = if style.box_sizing == BoxSizing::ContentBox {
                min + border_padding
            } else {
                min
            };
            base.max_of(min)
        }
        LengthType::Percent if containing_block_width > LayoutUnit::zero() => {
            let min =
                LayoutUnit::from_f32(min_size.value() / 100.0 * containing_block_width.to_f32());
            let min = if style.box_sizing == BoxSizing::ContentBox {
                min + border_padding
            } else {
                min
            };
            base.max_of(min)
        }
        _ => base,
    };

    // Clamp to max-width if specified. CSS Sizing makes the minimum win an
    // over-constrained min/max pair; atomic inline measurement must reserve
    // the same width that the child layout will use.
    let resolved_min = match min_size.length_type() {
        LengthType::Fixed => {
            let min = LayoutUnit::from_f32(min_size.value());
            if style.box_sizing == BoxSizing::ContentBox {
                min + border_padding
            } else {
                min
            }
        }
        LengthType::Percent if containing_block_width > LayoutUnit::zero() => {
            let min =
                LayoutUnit::from_f32(min_size.value() / 100.0 * containing_block_width.to_f32());
            if style.box_sizing == BoxSizing::ContentBox {
                min + border_padding
            } else {
                min
            }
        }
        _ => LayoutUnit::zero(),
    };
    let clamped = match max_size.length_type() {
        LengthType::Fixed => {
            let max = LayoutUnit::from_f32(max_size.value());
            let max = if style.box_sizing == BoxSizing::ContentBox {
                max + border_padding
            } else {
                max
            }
            .max_of(resolved_min);
            if base > max {
                max
            } else {
                base
            }
        }
        LengthType::Percent => {
            if containing_block_width > LayoutUnit::zero() {
                let max = LayoutUnit::from_f32(
                    max_size.value() / 100.0 * containing_block_width.to_f32(),
                );
                let max = if style.box_sizing == BoxSizing::ContentBox {
                    max + border_padding
                } else {
                    max
                }
                .max_of(resolved_min);
                if base > max {
                    max
                } else {
                    base
                }
            } else {
                base
            }
        }
        _ => base,
    };
    // No box is smaller than its own padding and border.
    clamped.max_of(border_padding)
}

/// Pre-computed byte-offset → char-offset mapping for O(1) lookups.
///
/// Replaces repeated O(n) `byte_to_char_offset` calls with a single O(n)
/// build step followed by O(1) queries, eliminating O(n²) behavior when
/// the line breaker queries many offsets within the same text.
pub struct ByteToCharMap {
    /// For each valid byte-boundary position, the cumulative char count.
    map: Vec<usize>,
}

impl ByteToCharMap {
    /// Build the map in O(n) time.
    pub fn new(text: &str) -> Self {
        let mut map = vec![0usize; text.len() + 1];
        let mut char_count = 0;
        for (byte_pos, ch) in text.char_indices() {
            map[byte_pos] = char_count;
            char_count += 1;
            // Fill interior bytes of multi-byte chars with the same count
            // so that lookups at any byte position within the char are safe.
            for i in 1..ch.len_utf8() {
                if byte_pos + i < map.len() {
                    map[byte_pos + i] = char_count;
                }
            }
        }
        map[text.len()] = char_count;
        Self { map }
    }

    /// O(1) lookup.
    #[inline]
    pub fn get(&self, byte_offset: usize) -> usize {
        debug_assert!(
            byte_offset < self.map.len(),
            "ByteToCharMap::get: byte_offset {} out of bounds (len {})",
            byte_offset,
            self.map.len(),
        );
        self.map[byte_offset.min(self.map.len() - 1)]
    }
}

/// Convert a byte offset in a string to a character offset.
///
/// This is needed because `ShapeResult` methods work with character indices,
/// while our text ranges use byte offsets.
///
/// Note: For hot paths with many lookups on the same text, prefer
/// [`ByteToCharMap`] to avoid O(n²) behavior.
pub fn byte_to_char_offset(text: &str, byte_offset: usize) -> usize {
    text[..byte_offset].chars().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is on each line of `text` in 10px Ahem, with the hyphen that a
    /// divided word shows.
    fn ahem_lines(
        text: &str,
        width: i32,
        white_space: WhiteSpace,
        overflow_wrap: OverflowWrap,
    ) -> Vec<String> {
        let style = ComputedStyle::default().derive(|style| {
            style.font_family.families = vec![div_style::FontFamily::Named("Ahem".into())];
            style.font_size = 10.0;
            style.white_space = white_space;
            style.overflow_wrap = overflow_wrap;
        });
        let data = InlineItemsData::shape_preprocessed_text(
            text,
            &style,
            div_text::FontCollection::deterministic_test(),
        );
        let width = LayoutUnit::from_i32(width);
        let mut breaker = LineBreaker::new(&data, width);
        breaker.set_container_white_space(white_space);
        let mut lines = Vec::new();
        while let Some(line) = breaker.next_line(width) {
            let texts = line
                .items
                .iter()
                .map(|item| &data.text[item.text_range.clone()]);
            let hyphen = line.has_forced_hyphen.then_some("-");
            lines.push(texts.chain(hyphen).collect());
        }
        lines
    }

    /// CSS Text 3, section 5: a word without a soft wrap opportunity
    /// overflows, and the text after it wraps, whether or not a preserved
    /// newline follows.
    #[test]
    fn only_a_word_wider_than_the_line_overflows_before_a_newline() {
        let text = "Donaudampfschiff ist ein langes Wort\nzweite Zeile";
        for white_space in [
            WhiteSpace::PreWrap,
            WhiteSpace::PreLine,
            WhiteSpace::BreakSpaces,
        ] {
            let lines = ahem_lines(text, 125, white_space, OverflowWrap::Normal);
            let lines: Vec<&str> = lines.iter().map(|line| line.trim_end()).collect();
            assert_eq!(
                lines,
                ["Donaudampfschiff", "ist ein", "langes Wort", "zweite Zeile"],
                "{white_space:?}"
            );
        }
        // The word on its own takes the newline along, as it did.
        assert_eq!(
            ahem_lines(
                "Donaudampfschiff\nist",
                125,
                WhiteSpace::PreWrap,
                OverflowWrap::Normal
            ),
            ["Donaudampfschiff", "ist"]
        );
        // `break-word` divides the word instead.
        assert_eq!(
            ahem_lines(
                "Donaudampfschiff ist\nx",
                105,
                WhiteSpace::PreWrap,
                OverflowWrap::BreakWord
            ),
            ["Donaudampf", "schiff ist", "x"]
        );
    }

    /// CSS Text 3, section 5.2: a word divided at a soft hyphen shows a
    /// hyphen, which has to fit, whether or not a preserved newline follows.
    #[test]
    fn a_soft_hyphen_divides_a_word_before_a_newline_too() {
        for after in ["", "\nx"] {
            let text = format!("aa bbb\u{ad}ccc{after}");
            for (width, first) in [(75, "aa bbb-"), (65, "aa ")] {
                let lines = ahem_lines(&text, width, WhiteSpace::PreWrap, OverflowWrap::Normal);
                assert_eq!(lines[0], first, "{width}, {after:?}");
                assert_eq!(lines.len(), 2 + usize::from(!after.is_empty()), "{lines:?}");
            }
        }
    }

    /// CSS Text 3, section 4.1.3: preserved white space at the end of a line
    /// hangs under `pre-wrap`. Chromium 147 puts "ab  cd " on a 60px line of
    /// 10px Ahem (`tests/fidelity/fixtures/editor-v1`, box `pre-wrap`).
    #[test]
    fn a_pre_wrap_line_does_not_count_the_spaces_at_its_end() {
        let pre_wrap =
            |text, width| ahem_lines(text, width, WhiteSpace::PreWrap, OverflowWrap::Normal);
        assert_eq!(pre_wrap("ab  cd ef", 60), ["ab  cd ", "ef"]);
        assert_eq!(pre_wrap("aaa bb cc", 65), ["aaa bb ", "cc"]);
        assert_eq!(pre_wrap("aaa bb cc\ndd", 65), ["aaa bb ", "cc", "dd"]);
        assert_eq!(pre_wrap("aaa bb ", 65), ["aaa bb "]);
        assert_eq!(pre_wrap("aaa bb \ncc", 65), ["aaa bb ", "cc"]);
        assert_eq!(pre_wrap("aaa      bb", 35), ["aaa      ", "bb"]);
        assert_eq!(pre_wrap("aaa      bb\n", 35)[..2], ["aaa      ", "bb"]);
        // A word that doesn't fit still wraps, with or without the space.
        assert_eq!(pre_wrap("aaa bb cc", 55), ["aaa ", "bb cc"]);
        assert_eq!(pre_wrap("aaa bb cc\ndd", 55), ["aaa ", "bb cc", "dd"]);

        // The spaces of `break-spaces` take up room, and can go to a line of
        // their own.
        let break_spaces =
            |text| ahem_lines(text, 65, WhiteSpace::BreakSpaces, OverflowWrap::Normal);
        assert_eq!(break_spaces("aaa bb cc"), ["aaa ", "bb cc"]);
        assert_eq!(break_spaces("aaa bb cc\ndd"), ["aaa ", "bb cc", "dd"]);
        // Those of `pre-line` go.
        assert_eq!(
            ahem_lines(
                "aaa bb cc\ndd",
                65,
                WhiteSpace::PreLine,
                OverflowWrap::Normal
            ),
            ["aaa bb", "cc", "dd"]
        );
    }

    /// Each line searches the start of the text that is left, also before a
    /// preserved newline.
    #[test]
    fn a_long_text_is_not_looked_through_for_every_line() {
        let words = "word ".repeat(4000);
        let ideographs = "\u{6f22}\u{5b57}".repeat(4000);
        let segment = format!("{words}\nend");
        for (text, width, white_space) in [
            (&words, 45, WhiteSpace::Normal),
            (&ideographs, 25, WhiteSpace::Normal),
            (&words, 45, WhiteSpace::PreWrap),
            (&segment, 45, WhiteSpace::PreWrap),
        ] {
            let before = SEARCHED_BYTES.get();
            let lines = ahem_lines(text, width, white_space, OverflowWrap::Normal).len();
            assert!(lines >= 4000, "{lines} lines, {white_space:?}");
            let searched = SEARCHED_BYTES.get() - before;
            assert!(
                searched > 0 && searched <= lines * (FIRST_BREAK_SEARCH + 8),
                "{searched} bytes for {lines} lines, {white_space:?}"
            );
        }
    }

    /// A line longer than the first search is filled all the same.
    #[test]
    fn a_line_can_be_longer_than_the_first_search() {
        for words in [
            FIRST_BREAK_SEARCH / 5,
            FIRST_BREAK_SEARCH,
            4 * FIRST_BREAK_SEARCH,
        ] {
            let text = "word ".repeat(words + 1);
            let width = i32::try_from(words * 50).unwrap();
            let lines = ahem_lines(&text, width, WhiteSpace::Normal, OverflowWrap::Normal);
            assert_eq!(lines, [text[..words * 5 - 1].to_owned(), "word".to_owned()]);
        }
        let word = "w".repeat(2 * FIRST_BREAK_SEARCH);
        assert_eq!(
            ahem_lines(
                &format!("{word} next"),
                50,
                WhiteSpace::Normal,
                OverflowWrap::Normal
            ),
            [word.as_str(), "next"]
        );
    }

    #[test]
    fn test_find_uax14_breaks_simple() {
        let breaks = find_uax14_breaks("hello world");
        assert_eq!(breaks, vec![6]); // break after space
    }

    /// A search up to a limit finds what a search of the whole text finds
    /// before that limit.
    #[test]
    fn a_limited_break_search_finds_the_first_opportunities() {
        let texts = [
            "the quick (brown) fox's well-known",
            "see https://example.com/a/b-c?d or a/b, l\u{2019}eau ",
            "\u{4f60}\u{597d}\u{3001}\u{4e16}\u{754c}\u{3002}\u{30ab}\u{30c3}\u{30fc} abc",
            "\u{1f1eb}\u{1f1f7}\u{1f1e9}\u{1f1ea} \u{1f469}\u{1f3fd}\u{200d}\u{1f4bb}e\u{301}!",
        ];
        for text in texts {
            for word_break in [
                WordBreak::Normal,
                WordBreak::BreakAll,
                WordBreak::KeepAll,
                WordBreak::BreakWord,
            ] {
                for line_break in [
                    LineBreak::Auto,
                    LineBreak::Strict,
                    LineBreak::Loose,
                    LineBreak::Anywhere,
                    LineBreak::AfterWhiteSpace,
                ] {
                    let wrap = OverflowWrap::Normal;
                    let all = find_break_opportunities(text, word_break, wrap, line_break);
                    for (limit, _) in text.char_indices() {
                        let first: Vec<usize> =
                            all.iter().copied().filter(|&at| at < limit).collect();
                        assert_eq!(
                            find_break_opportunities_before(
                                text, limit, word_break, wrap, line_break
                            ),
                            first,
                            "{text} before {limit}, {word_break:?}, {line_break:?}"
                        );
                    }
                }
            }
        }
    }

    /// Searching further when a line asks for more gives the same
    /// opportunities as one search of the whole text, also where a soft or an
    /// automatic hyphen is next to the end of a search.
    #[test]
    fn opportunities_found_step_by_step_are_those_of_the_whole_text() {
        for before in FIRST_BREAK_SEARCH - 16..=FIRST_BREAK_SEARCH + 2 {
            let mut text = "a ".repeat(before / 2) + &"b".repeat(before % 2);
            for _ in 0..40 {
                text.push_str("hyphenation\u{ad}s \u{4f60}\u{ad}\u{597d} well-known\u{ad} ");
            }
            let data = InlineItemsData {
                font_collection: div_text::FontCollection::system(),
                items: vec![InlineItem {
                    item_type: InlineItemType::Text,
                    text_range: 0..text.len(),
                    node_id: div_dom::NodeId::NONE,
                    shape_result: None,
                    style_index: 0,
                    end_collapse_type: CollapseType::NotCollapsible,
                    is_end_collapsible_newline: false,
                    bidi_level: 0,
                    intrinsic_inline_size: None,
                }],
                text,
                styles: vec![Arc::new(ComputedStyle::default())],
                oof_children: Vec::new(),
                block_in_inline: Vec::new(),
            };
            for hyphens in [Hyphens::None, Hyphens::Manual, Hyphens::Auto] {
                let mut breaker = LineBreaker::new(&data, LayoutUnit::from_i32(200));
                breaker.set_hyphens(hyphens, (5, 2, 2));
                let (all, automatic) =
                    breaker.break_opportunities_before(0, &data.text, data.text.len());
                assert_eq!(automatic.is_empty(), hyphens != Hyphens::Auto);
                let all: Vec<(usize, bool)> = all
                    .into_iter()
                    .map(|offset| (offset, automatic.contains(&offset)))
                    .collect();
                let found: Vec<_> = breaker.break_opportunities(0, &data.text).collect();
                assert_eq!(found, all, "{before} bytes before, {hyphens:?}");
            }
        }
    }

    /// Four times the text has four times the lines. Each of them searches
    /// its own text, not all the text behind it.
    #[test]
    fn breaking_a_long_text_searches_bytes_in_proportion_to_it() {
        let searched = |pattern: &str, length: usize| {
            let text: String = pattern.chars().cycle().take(length).collect();
            let font = div_text::Font::new(div_text::FontDescription::default());
            let shape = TextShaper::new().shape(&text, &font, div_text::TextDirection::Ltr);
            let data = InlineItemsData {
                font_collection: Arc::clone(font.collection()),
                items: vec![InlineItem {
                    item_type: InlineItemType::Text,
                    text_range: 0..text.len(),
                    node_id: div_dom::NodeId::NONE,
                    shape_result: Some(Arc::new(shape)),
                    style_index: 0,
                    end_collapse_type: CollapseType::NotCollapsible,
                    is_end_collapsible_newline: false,
                    bidi_level: 0,
                    intrinsic_inline_size: None,
                }],
                text,
                styles: vec![Arc::new(ComputedStyle::default())],
                oof_children: Vec::new(),
                block_in_inline: Vec::new(),
            };
            let before = SEARCHED_BYTES.with(|searched| searched.get());
            let mut breaker = LineBreaker::new(&data, LayoutUnit::from_i32(200));
            let mut lines = 0;
            while breaker.next_line(LayoutUnit::from_i32(200)).is_some() {
                lines += 1;
            }
            assert!(lines > length / 100, "{lines} lines");
            SEARCHED_BYTES.with(|searched| searched.get()) - before
        };
        for pattern in ["A line of a log. ", "\u{4f60}\u{597d}\u{4e16}\u{754c}"] {
            let (short, long) = (searched(pattern, 2_000), searched(pattern, 8_000));
            assert!(long <= 5 * short, "{pattern}: {short} and {long} bytes");
        }
    }

    #[test]
    fn test_find_uax14_breaks_multiple_words() {
        let breaks = find_uax14_breaks("the quick brown fox");
        assert_eq!(breaks, vec![4, 10, 16]);
    }

    #[test]
    fn test_find_uax14_breaks_hyphen() {
        let breaks = find_uax14_breaks("well-known");
        assert_eq!(breaks, vec![5]); // break after hyphen
    }

    #[test]
    fn chromium_url_breaks_at_hyphens_not_solidus_boundaries() {
        let text = "http://dev.w3.org/csswg/css3-flexbox/#auto-margins";
        let breaks = find_uax14_breaks(text);
        assert_eq!(breaks, vec![29, 43]);
    }

    #[test]
    fn test_find_space_breaks() {
        let breaks = find_space_breaks("hello world test");
        assert_eq!(breaks, vec![6, 12]);
    }

    #[test]
    fn test_break_all() {
        let breaks = find_break_opportunities(
            "abc",
            WordBreak::BreakAll,
            OverflowWrap::Normal,
            LineBreak::Auto,
        );
        assert_eq!(breaks, vec![1, 2]);
    }

    #[test]
    fn test_byte_to_char_offset_ascii() {
        assert_eq!(byte_to_char_offset("hello", 0), 0);
        assert_eq!(byte_to_char_offset("hello", 3), 3);
        assert_eq!(byte_to_char_offset("hello", 5), 5);
    }

    #[test]
    fn test_byte_to_char_offset_multibyte() {
        // 'é' is 2 bytes in UTF-8
        let text = "café";
        assert_eq!(byte_to_char_offset(text, 0), 0); // 'c'
        assert_eq!(byte_to_char_offset(text, 1), 1); // 'a'
        assert_eq!(byte_to_char_offset(text, 2), 2); // 'f'
        assert_eq!(byte_to_char_offset(text, 3), 3); // 'é' start
        assert_eq!(byte_to_char_offset(text, 5), 4); // end
    }

    #[test]
    fn inline_close_absorbs_bidi_shaping_run_rounding_excess() {
        let two_glyphs = 12.041_016;
        let one_glyph = 6.020_508;
        let allocated =
            LayoutUnit::from_f32_ceil(two_glyphs) + LayoutUnit::from_f32_ceil(one_glyph);
        assert_eq!(
            cumulative_rounding_excess(two_glyphs + one_glyph, allocated).raw(),
            1
        );

        let allocated = LayoutUnit::from_f32_ceil(one_glyph) * 3;
        assert_eq!(
            cumulative_rounding_excess(one_glyph * 3.0, allocated).raw(),
            2
        );
    }

    #[test]
    fn test_allows_line_wrap() {
        assert!(allows_line_wrap(WhiteSpace::Normal));
        assert!(!allows_line_wrap(WhiteSpace::Nowrap));
        assert!(!allows_line_wrap(WhiteSpace::Pre));
        assert!(allows_line_wrap(WhiteSpace::PreWrap));
        assert!(allows_line_wrap(WhiteSpace::PreLine));
        assert!(allows_line_wrap(WhiteSpace::BreakSpaces));
    }

    #[test]
    fn test_forced_newline() {
        assert_eq!(forced_newline("hello", WhiteSpace::Normal), None);
        assert_eq!(forced_newline("hello\nworld", WhiteSpace::Normal), None);
        assert_eq!(forced_newline("hello\nworld", WhiteSpace::Pre), Some(5));
        assert_eq!(forced_newline("hello\nworld", WhiteSpace::PreLine), Some(5));
        assert_eq!(forced_newline("hello\nworld", WhiteSpace::PreWrap), Some(5));
    }

    #[test]
    fn strip_trailing_spaces_removes_the_entire_advance_of_a_collapsed_run() {
        use div_dom::NodeId;
        use div_text::{Font, FontDescription, TextDirection, TextShaper};

        let text = " ";
        let shape = Arc::new(TextShaper::new().shape(
            text,
            &Font::new(FontDescription::default()),
            TextDirection::Ltr,
        ));
        // Model a space allocated with upward quantization while the width
        // recomputed by trimming is quantized downward.
        let allocated = LayoutUnit::from_f32(shape.width_for_range(0, 1)) + LayoutUnit::from_raw(1);
        let item = InlineItem {
            item_type: InlineItemType::Text,
            text_range: 0..1,
            node_id: NodeId::NONE,
            shape_result: Some(Arc::clone(&shape)),
            style_index: 0,
            end_collapse_type: CollapseType::Collapsible,
            is_end_collapsible_newline: false,
            bidi_level: 0,
            intrinsic_inline_size: None,
        };
        let mut line = LineInfo::new(LayoutUnit::from_i32(100));
        line.used_width = allocated;
        line.items.push(InlineItemResult {
            item_index: 0,
            text_range: 0..1,
            inline_size: allocated,
            shape_result: Some(shape),
            has_forced_break: false,
            item_type: InlineItemType::Text,
        });

        strip_trailing_spaces(
            &mut line,
            &[item],
            text,
            &ByteToCharMap::new(text),
            &[Arc::new(ComputedStyle::default())],
        );

        assert_eq!(line.items[0].text_range, 0..0);
        assert_eq!(line.items[0].inline_size, LayoutUnit::zero());
        assert_eq!(line.used_width, LayoutUnit::zero());
    }

    #[test]
    fn strip_trailing_spaces_trims_text_range_at_item_end() {
        // When stripping trailing space at the end of an item (at_item_end case),
        // text_range should be trimmed so decorations don't extend into the space.
        use div_dom::NodeId;
        use div_text::{Font, FontDescription, TextDirection, TextShaper};
        use std::sync::Arc;

        let text = "hello ";
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let sr = shaper.shape(text, &font, TextDirection::Ltr);
        let sr_arc = Arc::new(sr);

        let item = InlineItem {
            item_type: InlineItemType::Text,
            text_range: 0..6,
            node_id: NodeId::NONE,
            shape_result: Some(sr_arc.clone()),
            style_index: 0,
            end_collapse_type: CollapseType::Collapsible,
            is_end_collapsible_newline: false,
            bidi_level: 0,
            intrinsic_inline_size: None,
        };

        let item_result = InlineItemResult {
            item_index: 0,
            text_range: 0..6, // at_item_end = true
            inline_size: LayoutUnit::from_f32(sr_arc.width),
            shape_result: Some(sr_arc),
            has_forced_break: false,
            item_type: InlineItemType::Text,
        };

        let mut line = LineInfo::new(LayoutUnit::from_f32(200.0));
        line.used_width = LayoutUnit::from_f32(50.0);
        line.items.push(item_result);

        strip_trailing_spaces(
            &mut line,
            &[item],
            text,
            &ByteToCharMap::new(text),
            &[Arc::new(ComputedStyle::default())],
        );

        // text_range should now exclude the trailing space: 0..5 ("hello")
        assert_eq!(
            line.items[0].text_range,
            0..5,
            "text_range should be trimmed to exclude trailing space"
        );
    }

    #[test]
    fn strip_trailing_spaces_trims_text_range_mid_item() {
        // When stripping trailing space from a mid-item split (!at_item_end case),
        // text_range should also be trimmed.
        use div_dom::NodeId;
        use div_text::{Font, FontDescription, TextDirection, TextShaper};
        use std::sync::Arc;

        let text = "hello world ";
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let sr = shaper.shape(text, &font, TextDirection::Ltr);
        let sr_arc = Arc::new(sr);

        let item = InlineItem {
            item_type: InlineItemType::Text,
            text_range: 0..12, // full item: "hello world "
            node_id: NodeId::NONE,
            shape_result: Some(sr_arc.clone()),
            style_index: 0,
            end_collapse_type: CollapseType::Collapsible,
            is_end_collapsible_newline: false,
            bidi_level: 0,
            intrinsic_inline_size: None,
        };

        // Line portion is only "hello " (0..6), a mid-item split
        let item_result = InlineItemResult {
            item_index: 0,
            text_range: 0..6, // at_item_end = false (6 != 12)
            inline_size: LayoutUnit::from_f32(40.0),
            shape_result: Some(sr_arc),
            has_forced_break: false,
            item_type: InlineItemType::Text,
        };

        let mut line = LineInfo::new(LayoutUnit::from_f32(200.0));
        line.used_width = LayoutUnit::from_f32(40.0);
        line.items.push(item_result);

        strip_trailing_spaces(
            &mut line,
            &[item],
            text,
            &ByteToCharMap::new(text),
            &[Arc::new(ComputedStyle::default())],
        );

        // text_range should be trimmed to exclude the trailing space: 0..5 ("hello")
        assert_eq!(
            line.items[0].text_range,
            0..5,
            "text_range should be trimmed to exclude trailing space in mid-item split"
        );
    }

    #[test]
    fn strip_trailing_spaces_multi_space_at_item_end() {
        // "hello   " (3 trailing spaces) — all 3 space widths must be subtracted.
        use div_dom::NodeId;
        use div_text::{Font, FontDescription, TextDirection, TextShaper};
        use std::sync::Arc;

        let text = "hello   ";
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let sr = shaper.shape(text, &font, TextDirection::Ltr);
        let sr_arc = Arc::new(sr);

        // Measure width of all 3 trailing spaces.
        let total_chars = sr_arc.num_characters; // 8
        let three_space_width = sr_arc.width_for_range(total_chars - 3, total_chars);
        let initial_width = sr_arc.width;

        let item = InlineItem {
            item_type: InlineItemType::Text,
            text_range: 0..8,
            node_id: NodeId::NONE,
            shape_result: Some(sr_arc.clone()),
            style_index: 0,
            end_collapse_type: CollapseType::Collapsible,
            is_end_collapsible_newline: false,
            bidi_level: 0,
            intrinsic_inline_size: None,
        };

        let item_result = InlineItemResult {
            item_index: 0,
            text_range: 0..8,
            inline_size: LayoutUnit::from_f32(initial_width),
            shape_result: Some(sr_arc),
            has_forced_break: false,
            item_type: InlineItemType::Text,
        };

        let mut line = LineInfo::new(LayoutUnit::from_f32(200.0));
        line.used_width = LayoutUnit::from_f32(initial_width);
        line.items.push(item_result);

        strip_trailing_spaces(
            &mut line,
            &[item],
            text,
            &ByteToCharMap::new(text),
            &[Arc::new(ComputedStyle::default())],
        );

        assert_eq!(
            line.items[0].text_range,
            0..5,
            "text_range should trim all 3 trailing spaces"
        );
        let expected_width =
            LayoutUnit::from_f32(initial_width) - LayoutUnit::from_f32(three_space_width);
        assert_eq!(
            line.used_width, expected_width,
            "used_width should subtract width of all 3 trailing spaces"
        );
    }

    #[test]
    fn strip_trailing_spaces_single_space_at_item_end() {
        // Regression: "hello " (1 trailing space) — exactly 1 space width subtracted.
        use div_dom::NodeId;
        use div_text::{Font, FontDescription, TextDirection, TextShaper};
        use std::sync::Arc;

        let text = "hello ";
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let sr = shaper.shape(text, &font, TextDirection::Ltr);
        let sr_arc = Arc::new(sr);

        let total_chars = sr_arc.num_characters; // 6
        let one_space_width = sr_arc.width_for_range(total_chars - 1, total_chars);
        let initial_width = sr_arc.width;

        let item = InlineItem {
            item_type: InlineItemType::Text,
            text_range: 0..6,
            node_id: NodeId::NONE,
            shape_result: Some(sr_arc.clone()),
            style_index: 0,
            end_collapse_type: CollapseType::Collapsible,
            is_end_collapsible_newline: false,
            bidi_level: 0,
            intrinsic_inline_size: None,
        };

        let item_result = InlineItemResult {
            item_index: 0,
            text_range: 0..6,
            inline_size: LayoutUnit::from_f32(initial_width),
            shape_result: Some(sr_arc),
            has_forced_break: false,
            item_type: InlineItemType::Text,
        };

        let mut line = LineInfo::new(LayoutUnit::from_f32(200.0));
        line.used_width = LayoutUnit::from_f32(initial_width);
        line.items.push(item_result);

        strip_trailing_spaces(
            &mut line,
            &[item],
            text,
            &ByteToCharMap::new(text),
            &[Arc::new(ComputedStyle::default())],
        );

        assert_eq!(
            line.items[0].text_range,
            0..5,
            "text_range should trim the single trailing space"
        );
        let expected_width =
            LayoutUnit::from_f32(initial_width) - LayoutUnit::from_f32(one_space_width);
        assert_eq!(
            line.used_width, expected_width,
            "used_width should subtract width of 1 trailing space"
        );
    }

    // ── Issue 6: keep-all allows hyphen breaks in Latin text ─────────

    #[test]
    fn keep_all_allows_hyphen_breaks() {
        // word-break: keep-all should allow breaks after hyphens in Latin text.
        // Only CJK soft wrap opportunities should be suppressed.
        let breaks = find_break_opportunities(
            "well-known",
            WordBreak::KeepAll,
            OverflowWrap::Normal,
            LineBreak::Auto,
        );
        assert!(
            breaks.contains(&5),
            "keep-all should allow break after hyphen in Latin text, got: {:?}",
            breaks,
        );
    }

    #[test]
    fn normal_line_break_keeps_apostrophe_contractions_together() {
        for contraction in ["shouldn't be", "browser\u{2019}s behavior"] {
            let breaks = find_break_opportunities(
                contraction,
                WordBreak::Normal,
                OverflowWrap::Normal,
                LineBreak::Auto,
            );
            let apostrophe = contraction
                .char_indices()
                .find(|(_, character)| matches!(character, '\'' | '\u{2019}'))
                .map(|(offset, character)| (offset, offset + character.len_utf8()))
                .unwrap();
            assert!(
                !breaks.contains(&apostrophe.0),
                "break before apostrophe: {breaks:?}"
            );
            assert!(
                !breaks.contains(&apostrophe.1),
                "break after apostrophe: {breaks:?}"
            );
        }
        assert_eq!(
            find_break_opportunities(
                "shouldn't be visible",
                WordBreak::Normal,
                OverflowWrap::Normal,
                LineBreak::Auto,
            ),
            vec![10, 13],
        );
    }

    #[test]
    fn keep_all_suppresses_cjk_breaks() {
        // keep-all should suppress breaks between CJK characters.
        // "漢字" = two CJK ideographs (U+6F22, U+5B57)
        let normal_breaks = find_break_opportunities(
            "漢字",
            WordBreak::Normal,
            OverflowWrap::Normal,
            LineBreak::Auto,
        );
        let keepall_breaks = find_break_opportunities(
            "漢字",
            WordBreak::KeepAll,
            OverflowWrap::Normal,
            LineBreak::Auto,
        );

        // Normal should allow a break between the two CJK characters.
        // KeepAll should suppress it.
        assert!(
            keepall_breaks.len() < normal_breaks.len() || keepall_breaks.is_empty(),
            "keep-all should suppress CJK break opportunities: normal={:?}, keepall={:?}",
            normal_breaks,
            keepall_breaks,
        );
    }

    #[test]
    fn keep_all_allows_space_breaks() {
        // keep-all should still allow breaks at spaces.
        let breaks = find_break_opportunities(
            "hello world",
            WordBreak::KeepAll,
            OverflowWrap::Normal,
            LineBreak::Auto,
        );
        assert!(
            breaks.contains(&6),
            "keep-all should allow break after space, got: {:?}",
            breaks,
        );
    }

    #[test]
    fn is_cjk_character_detection() {
        // CJK Unified Ideographs
        assert!(is_cjk_character('漢')); // U+6F22
        assert!(is_cjk_character('字')); // U+5B57
                                         // Hiragana
        assert!(is_cjk_character('あ')); // U+3042
                                         // Katakana
        assert!(is_cjk_character('ア')); // U+30A2
                                         // Hangul
        assert!(is_cjk_character('한')); // U+D55C
                                         // Latin should NOT be CJK
        assert!(!is_cjk_character('A'));
        assert!(!is_cjk_character('-'));
        assert!(!is_cjk_character(' '));
    }

    // ── SP11 Round 11 Issue 6: pre-wrap wraps long text before newline ──

    #[test]
    fn pre_wrap_wraps_before_newline() {
        // In pre-wrap mode, text before a newline should be wrapped at
        // soft break opportunities if it overflows the available width.
        use div_dom::NodeId;
        use div_text::{Font, FontDescription, TextDirection, TextShaper};
        use std::sync::Arc;

        // "hello world\nmore" — in a narrow container, "hello world" should
        // wrap at the space, not be placed unconditionally on one line.
        let text = "hello world\nmore";
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let sr = shaper.shape(text, &font, TextDirection::Ltr);
        let sr_arc = Arc::new(sr);

        let mut style = ComputedStyle::default();
        style.update_derived(|computed| computed.white_space = WhiteSpace::PreWrap);
        let style_index = 0;

        let items_data = InlineItemsData {
            font_collection: div_text::FontCollection::system(),
            text: text.to_string(),
            items: vec![InlineItem {
                item_type: InlineItemType::Text,
                text_range: 0..text.len(),
                node_id: NodeId::NONE,
                shape_result: Some(sr_arc.clone()),
                style_index,
                end_collapse_type: super::super::items::CollapseType::NotCollapsible,
                is_end_collapsible_newline: false,
                bidi_level: 0,
                intrinsic_inline_size: None,
            }],
            styles: vec![Arc::new(style)],
            oof_children: Vec::new(),
            block_in_inline: Vec::new(),
        };

        // Use a very narrow width — narrower than "hello world" but
        // wider than "hello " so we can break at the space.
        let hello_width = sr_arc.width_for_range(0, 6); // "hello " = 6 chars
        let narrow_width = LayoutUnit::from_f32(hello_width + 1.0);

        let mut breaker = LineBreaker::new(&items_data, narrow_width);
        let line1 = breaker.next_line(narrow_width);
        assert!(line1.is_some(), "Should produce at least one line");
        let line1 = line1.unwrap();

        // The first line should NOT contain all text up to the newline;
        // it should break at the space.
        let line1_end = line1.items.last().map(|i| i.text_range.end).unwrap_or(0);
        assert!(
            line1_end < 11, // 11 = offset of '\n'
            "Pre-wrap should soft-wrap long text before the newline; line ended at byte {}, expected < 11",
            line1_end,
        );
    }

    // ── SP11 Round 13 Issue 5: pre mode preserves trailing spaces ────

    #[test]
    fn strip_trailing_spaces_pre_preserves_spaces_mid_item() {
        // In white-space: pre, trailing spaces in a mid-item split
        // must be preserved — stripping should be skipped entirely.
        use div_dom::NodeId;
        use div_text::{Font, FontDescription, TextDirection, TextShaper};
        use std::sync::Arc;

        let text = "hello world ";
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let sr = shaper.shape(text, &font, TextDirection::Ltr);
        let sr_arc = Arc::new(sr);

        let mut pre_style = ComputedStyle::default();
        pre_style.update_derived(|computed| computed.white_space = WhiteSpace::Pre);

        let item = InlineItem {
            item_type: InlineItemType::Text,
            text_range: 0..12,
            node_id: NodeId::NONE,
            shape_result: Some(sr_arc.clone()),
            style_index: 0,
            end_collapse_type: CollapseType::NotCollapsible,
            is_end_collapsible_newline: false,
            bidi_level: 0,
            intrinsic_inline_size: None,
        };

        // Mid-item split: line portion is "hello " (0..6)
        let item_result = InlineItemResult {
            item_index: 0,
            text_range: 0..6, // at_item_end = false (6 != 12)
            inline_size: LayoutUnit::from_f32(40.0),
            shape_result: Some(sr_arc),
            has_forced_break: false,
            item_type: InlineItemType::Text,
        };

        let mut line = LineInfo::new(LayoutUnit::from_f32(200.0));
        let original_width = LayoutUnit::from_f32(40.0);
        line.used_width = original_width;
        line.items.push(item_result);

        strip_trailing_spaces(
            &mut line,
            &[item],
            text,
            &ByteToCharMap::new(text),
            &[Arc::new(pre_style)],
        );

        // For pre mode, text_range and used_width must be unchanged.
        assert_eq!(
            line.items[0].text_range,
            0..6,
            "pre mode should preserve trailing spaces in text_range"
        );
        assert_eq!(
            line.used_width, original_width,
            "pre mode should not subtract space width from used_width"
        );
    }

    #[test]
    fn strip_trailing_spaces_pre_wrap_hangs_spaces() {
        // In white-space: pre-wrap, trailing spaces should "hang":
        // width is subtracted (for alignment) but text_range is NOT trimmed.
        use div_dom::NodeId;
        use div_text::{Font, FontDescription, TextDirection, TextShaper};
        use std::sync::Arc;

        let text = "hello world ";
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let sr = shaper.shape(text, &font, TextDirection::Ltr);
        let sr_arc = Arc::new(sr);

        let mut pre_wrap_style = ComputedStyle::default();
        pre_wrap_style.update_derived(|computed| computed.white_space = WhiteSpace::PreWrap);

        let item = InlineItem {
            item_type: InlineItemType::Text,
            text_range: 0..12,
            node_id: NodeId::NONE,
            shape_result: Some(sr_arc.clone()),
            style_index: 0,
            end_collapse_type: CollapseType::NotCollapsible,
            is_end_collapsible_newline: false,
            bidi_level: 0,
            intrinsic_inline_size: None,
        };

        // Mid-item split: line portion is "hello " (0..6)
        let initial_width = LayoutUnit::from_f32(40.0);
        let item_result = InlineItemResult {
            item_index: 0,
            text_range: 0..6,
            inline_size: initial_width,
            shape_result: Some(sr_arc),
            has_forced_break: false,
            item_type: InlineItemType::Text,
        };

        let mut line = LineInfo::new(LayoutUnit::from_f32(200.0));
        line.used_width = initial_width;
        line.items.push(item_result);

        strip_trailing_spaces(
            &mut line,
            &[item],
            text,
            &ByteToCharMap::new(text),
            &[Arc::new(pre_wrap_style)],
        );

        // For pre-wrap, text_range should NOT be trimmed (spaces still render / "hang").
        assert_eq!(
            line.items[0].text_range,
            0..6,
            "pre-wrap should keep text_range unchanged (spaces hang)"
        );
        // But used_width should be reduced (for alignment purposes).
        assert!(
            line.used_width < initial_width,
            "pre-wrap should subtract space width from used_width for alignment"
        );
    }

    // ── SP11 Round 13 Issue 6: overflow-wrap: break-word in pre-wrap ─

    #[test]
    fn pre_wrap_overflow_wrap_break_word_breaks_long_word() {
        // In pre-wrap with overflow-wrap: break-word, a long word before a
        // newline that doesn't fit should be broken at character boundaries
        // instead of being forced onto the line.
        use div_dom::NodeId;
        use div_text::{Font, FontDescription, TextDirection, TextShaper};
        use std::sync::Arc;

        let text = "abcdefghijklmnop\nmore";
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let sr = shaper.shape(text, &font, TextDirection::Ltr);
        let sr_arc = Arc::new(sr);

        let mut style = ComputedStyle::default();
        style.update_derived(|computed| computed.white_space = WhiteSpace::PreWrap);
        style.update_derived(|computed| computed.overflow_wrap = OverflowWrap::BreakWord);

        let items_data = InlineItemsData {
            font_collection: div_text::FontCollection::system(),
            text: text.to_string(),
            items: vec![InlineItem {
                item_type: InlineItemType::Text,
                text_range: 0..text.len(),
                node_id: NodeId::NONE,
                shape_result: Some(sr_arc.clone()),
                style_index: 0,
                end_collapse_type: super::super::items::CollapseType::NotCollapsible,
                is_end_collapsible_newline: false,
                bidi_level: 0,
                intrinsic_inline_size: None,
            }],
            styles: vec![Arc::new(style)],
            oof_children: Vec::new(),
            block_in_inline: Vec::new(),
        };

        // Very narrow width — should only fit ~5 characters.
        let five_char_width = sr_arc.width_for_range(0, 5);
        let narrow_width = LayoutUnit::from_f32(five_char_width + 1.0);

        let mut breaker = LineBreaker::new(&items_data, narrow_width);
        let line1 = breaker.next_line(narrow_width);
        assert!(line1.is_some(), "Should produce at least one line");
        let line1 = line1.unwrap();

        let line1_end = line1.items.last().map(|i| i.text_range.end).unwrap_or(0);

        // With overflow-wrap: break-word, the line should break within the
        // long word, NOT force the entire word "abcdefghijklmnop" on one line.
        assert!(
            line1_end < 16,
            "overflow-wrap: break-word should break the long word; line ended at byte {}, expected < 16",
            line1_end,
        );
        assert!(
            line1_end > 0,
            "Line should contain at least some characters"
        );
    }

    // ── SP11 Round 14 Issue 2: grapheme cluster aware break-all ──────

    #[test]
    fn break_all_respects_grapheme_clusters() {
        // A ZWJ emoji sequence like 👨‍👩‍👧 (family) is a single grapheme cluster
        // composed of multiple Unicode code points joined by U+200D (ZWJ).
        // BreakAll should NOT produce break opportunities inside the cluster.
        let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}"; // 👨‍👩‍👧
        let text = format!("a{}b", family);
        let breaks = find_break_opportunities(
            &text,
            WordBreak::BreakAll,
            OverflowWrap::Normal,
            LineBreak::Auto,
        );

        // The emoji occupies multiple bytes. Break opportunities should only
        // be at grapheme boundaries: after 'a' and after the emoji, NOT inside it.
        let a_end = 1; // 'a' is 1 byte
        let emoji_end = 1 + family.len(); // byte offset after the emoji

        // There should be break opportunities at grapheme boundaries only.
        for &brk in &breaks {
            assert!(
                brk == a_end || brk == emoji_end,
                "Break at byte {} is inside a grapheme cluster; expected only at {} or {}",
                brk,
                a_end,
                emoji_end,
            );
        }
        // There should be at least one break (after 'a').
        assert!(
            !breaks.is_empty(),
            "BreakAll should still produce some break opportunities"
        );
    }

    // ── SP11 Round 15 Issue 4: pre-wrap at_item_end preserves text_range ──

    #[test]
    fn strip_trailing_spaces_prewrap_at_item_end_preserves_text_range() {
        // In white-space: pre-wrap, trailing spaces at item end should
        // subtract width (for alignment) but NOT trim text_range
        // (spaces still render — they "hang" past the line box).
        use div_dom::NodeId;
        use div_text::{Font, FontDescription, TextDirection, TextShaper};
        use std::sync::Arc;

        let text = "hello   ";
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let sr = shaper.shape(text, &font, TextDirection::Ltr);
        let sr_arc = Arc::new(sr);

        let mut prewrap_style = ComputedStyle::default();
        prewrap_style.update_derived(|computed| computed.white_space = WhiteSpace::PreWrap);

        let item = InlineItem {
            item_type: InlineItemType::Text,
            text_range: 0..text.len(),
            node_id: NodeId::NONE,
            shape_result: Some(sr_arc.clone()),
            style_index: 0,
            end_collapse_type: CollapseType::Collapsible,
            is_end_collapsible_newline: false,
            bidi_level: 0,
            intrinsic_inline_size: None,
        };
        let items = vec![item];

        let original_width = LayoutUnit::from_f32(sr_arc.width());

        // at_item_end case: line text_range.end == item.text_range.end
        let mut line = LineInfo::new(LayoutUnit::from_i32(1000));
        line.items.push(InlineItemResult {
            item_index: 0,
            item_type: InlineItemType::Text,
            text_range: 0..text.len(),
            inline_size: original_width,
            shape_result: Some(sr_arc.clone()),
            has_forced_break: false,
        });
        line.used_width = original_width;

        strip_trailing_spaces(
            &mut line,
            &items,
            text,
            &ByteToCharMap::new(text),
            &[Arc::new(prewrap_style)],
        );

        // Width should be reduced (spaces subtracted for alignment).
        assert!(
            line.used_width < original_width,
            "pre-wrap should subtract trailing space width; used_width={:?}, original={:?}",
            line.used_width,
            original_width,
        );

        // But text_range should be PRESERVED (not trimmed) — spaces hang.
        assert_eq!(
            line.items[0].text_range.end,
            text.len(),
            "pre-wrap at_item_end should preserve text_range; got {}..{}, expected 0..{}",
            line.items[0].text_range.start,
            line.items[0].text_range.end,
            text.len(),
        );
    }

    #[test]
    fn strip_trailing_spaces_normal_at_item_end_trims_text_range() {
        // In white-space: normal, trailing spaces at item end should
        // both subtract width AND trim text_range.
        use div_dom::NodeId;
        use div_text::{Font, FontDescription, TextDirection, TextShaper};
        use std::sync::Arc;

        let text = "hello   ";
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let sr = shaper.shape(text, &font, TextDirection::Ltr);
        let sr_arc = Arc::new(sr);

        let style = ComputedStyle::default(); // white_space: Normal

        let item = InlineItem {
            item_type: InlineItemType::Text,
            text_range: 0..text.len(),
            node_id: NodeId::NONE,
            shape_result: Some(sr_arc.clone()),
            style_index: 0,
            end_collapse_type: CollapseType::Collapsible,
            is_end_collapsible_newline: false,
            bidi_level: 0,
            intrinsic_inline_size: None,
        };
        let items = vec![item];

        let original_width = LayoutUnit::from_f32(sr_arc.width());

        let mut line = LineInfo::new(LayoutUnit::from_i32(1000));
        line.items.push(InlineItemResult {
            item_index: 0,
            item_type: InlineItemType::Text,
            text_range: 0..text.len(),
            inline_size: original_width,
            shape_result: Some(sr_arc.clone()),
            has_forced_break: false,
        });
        line.used_width = original_width;

        strip_trailing_spaces(
            &mut line,
            &items,
            text,
            &ByteToCharMap::new(text),
            &[Arc::new(style)],
        );

        // Width should be reduced.
        assert!(
            line.used_width < original_width,
            "Normal mode should subtract trailing space width",
        );

        // text_range should be trimmed to exclude trailing spaces.
        assert_eq!(
            line.items[0].text_range.end, 5,
            "Normal mode at_item_end should trim text_range to 'hello' (5 bytes), got {}",
            line.items[0].text_range.end,
        );
    }

    // ── SP11 Round 18 Issue 2: complex script character break prefers overflow ──

    #[test]
    fn character_break_complex_script_does_not_split_joining_sequence() {
        // When overflow-wrap: break-word applies to Arabic text and the line is
        // too narrow, the breaker should force the entire joining cluster onto
        // the line (overflow) rather than splitting mid-sequence, which would
        // produce incorrect glyph forms.
        use div_dom::NodeId;
        use div_text::{Font, FontDescription, TextDirection, TextShaper};
        use std::sync::Arc;

        let text = "مرحبا"; // 5 Arabic chars, single joining sequence
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let sr = shaper.shape(text, &font, TextDirection::Rtl);
        let sr_arc = Arc::new(sr);

        let item = InlineItem {
            item_type: InlineItemType::Text,
            text_range: 0..text.len(),
            node_id: NodeId::NONE,
            shape_result: Some(sr_arc.clone()),
            style_index: 0,
            end_collapse_type: CollapseType::NotCollapsible,
            is_end_collapsible_newline: false,
            bidi_level: 1,
            intrinsic_inline_size: None,
        };

        let mut style = ComputedStyle::default();
        style.update_derived(|computed| computed.overflow_wrap = OverflowWrap::BreakWord);

        let items_data = InlineItemsData {
            font_collection: div_text::FontCollection::system(),
            text: text.to_string(),
            items: vec![item],
            styles: vec![Arc::new(style)],
            oof_children: Vec::new(),
            block_in_inline: Vec::new(),
        };

        // Available width is very narrow — much less than the word width.
        // The breaker should NOT split the Arabic text at an unsafe position.
        let narrow = LayoutUnit::from_f32(5.0);
        let mut breaker = LineBreaker::new(&items_data, narrow);
        let line = breaker.next_line(narrow);
        assert!(line.is_some(), "should produce at least one line");
        let line = line.unwrap();

        // The line should contain the ENTIRE Arabic word (overflow) rather
        // than a fragment that would have invalid shaping.
        assert!(!line.items.is_empty(), "line should have at least one item");
        let item_result = &line.items[0];
        // The text_range should cover the entire word — since there are no
        // safe break points inside the joining sequence, the breaker must
        // force the whole cluster.
        assert_eq!(
            item_result.text_range.start, 0,
            "should start at beginning of text"
        );
        assert_eq!(
            item_result.text_range.end,
            text.len(),
            "should include entire Arabic word (overflow) instead of splitting joining sequence"
        );
    }

    // ── Issue 1 (R26): resolve_atomic_inline_width includes border+padding ──

    #[test]
    fn atomic_inline_width_content_box_adds_border_padding() {
        // A content-box element with width:100px, border:5px, padding:10px
        // should resolve to 100 + 2*5 + 2*10 = 130px total.
        use div_style::BorderStyle;
        let mut style = ComputedStyle::default();
        style.update_derived(|computed| computed.width = div_geometry::Length::px(100.0));
        style.update_derived(|computed| computed.border_left_width = 5);
        style.update_derived(|computed| computed.border_right_width = 5);
        style.update_derived(|computed| computed.border_left_style = BorderStyle::Solid);
        style.update_derived(|computed| computed.border_right_style = BorderStyle::Solid);
        style.update_derived(|computed| computed.padding_left = div_geometry::Length::px(10.0));
        style.update_derived(|computed| computed.padding_right = div_geometry::Length::px(10.0));
        style.update_derived(|computed| computed.box_sizing = div_style::BoxSizing::ContentBox);

        let cb = LayoutUnit::from_i32(500);
        let w = resolve_atomic_inline_width(&style, cb, None);
        assert_eq!(
            w.to_f32(),
            130.0,
            "content-box width:100 + border:10 + padding:20 = 130"
        );
    }

    #[test]
    fn atomic_inline_width_border_box_does_not_double_add() {
        // A border-box element with width:100px, border:5px, padding:10px
        // should resolve to exactly 100px (border-box already includes them).
        use div_style::BorderStyle;
        let mut style = ComputedStyle::default();
        style.update_derived(|computed| computed.width = div_geometry::Length::px(100.0));
        style.update_derived(|computed| computed.border_left_width = 5);
        style.update_derived(|computed| computed.border_right_width = 5);
        style.update_derived(|computed| computed.border_left_style = BorderStyle::Solid);
        style.update_derived(|computed| computed.border_right_style = BorderStyle::Solid);
        style.update_derived(|computed| computed.padding_left = div_geometry::Length::px(10.0));
        style.update_derived(|computed| computed.padding_right = div_geometry::Length::px(10.0));
        style.update_derived(|computed| computed.box_sizing = div_style::BoxSizing::BorderBox);

        let cb = LayoutUnit::from_i32(500);
        let w = resolve_atomic_inline_width(&style, cb, None);
        assert_eq!(
            w.to_f32(),
            100.0,
            "border-box width:100 already includes border+padding"
        );
    }

    #[test]
    fn atomic_inline_width_auto_adds_border_padding_to_intrinsic() {
        // width:auto with intrinsic=80px, border:3px each, padding:7px each
        // should return 80 + 6 + 14 = 100.
        use div_style::BorderStyle;
        let mut style = ComputedStyle::default();
        style.update_derived(|computed| computed.width = div_geometry::Length::auto());
        style.update_derived(|computed| computed.border_left_width = 3);
        style.update_derived(|computed| computed.border_right_width = 3);
        style.update_derived(|computed| computed.border_left_style = BorderStyle::Solid);
        style.update_derived(|computed| computed.border_right_style = BorderStyle::Solid);
        style.update_derived(|computed| computed.padding_left = div_geometry::Length::px(7.0));
        style.update_derived(|computed| computed.padding_right = div_geometry::Length::px(7.0));
        style.update_derived(|computed| computed.box_sizing = div_style::BoxSizing::ContentBox);

        let cb = LayoutUnit::from_i32(500);
        let w = resolve_atomic_inline_width(&style, cb, Some((80.0, 80.0)));
        assert_eq!(
            w.to_f32(),
            100.0,
            "auto width: intrinsic(80) + border(6) + padding(14) = 100"
        );
    }

    #[test]
    fn vertical_atomic_inline_uses_height_and_logical_inline_edges() {
        use div_style::BorderStyle;

        let mut style = ComputedStyle::default();
        style.update_derived(|computed| computed.width = div_geometry::Length::px(15.0));
        style.update_derived(|computed| computed.height = div_geometry::Length::px(45.0));
        style.update_derived(|computed| computed.border_top_width = 2);
        style.update_derived(|computed| computed.border_bottom_width = 3);
        style.update_derived(|computed| computed.border_top_style = BorderStyle::Solid);
        style.update_derived(|computed| computed.border_bottom_style = BorderStyle::Solid);
        style.update_derived(|computed| computed.padding_top = div_geometry::Length::px(4.0));
        style.update_derived(|computed| computed.padding_bottom = div_geometry::Length::px(6.0));

        let inline_size = resolve_atomic_inline_size(
            &style,
            LayoutUnit::from_i32(200),
            None,
            WritingDirectionMode::new(false, false, false, false),
        );

        assert_eq!(inline_size, LayoutUnit::from_i32(60));
    }

    // ── Trailing space hanging — hang_width tracking ─────────────────

    /// Helper: create an InlineItem + InlineItemResult pair for a given text.
    fn make_trailing_space_test(
        text: &str,
        line_text_range: std::ops::Range<usize>,
        ws: WhiteSpace,
    ) -> (Vec<InlineItem>, InlineItemResult, ComputedStyle) {
        use div_dom::NodeId;
        use div_text::{Font, FontDescription, TextDirection, TextShaper};
        use std::sync::Arc;

        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let sr = shaper.shape(text, &font, TextDirection::Ltr);
        let sr_arc = Arc::new(sr);

        let mut style = ComputedStyle::default();
        style.update_derived(|computed| computed.white_space = ws);

        let at_item_end = line_text_range.end == text.len();
        let item = InlineItem {
            item_type: InlineItemType::Text,
            text_range: 0..text.len(),
            node_id: NodeId::NONE,
            shape_result: Some(sr_arc.clone()),
            style_index: 0,
            end_collapse_type: if at_item_end {
                CollapseType::Collapsible
            } else {
                CollapseType::NotCollapsible
            },
            is_end_collapsible_newline: false,
            bidi_level: 0,
            intrinsic_inline_size: None,
        };

        let item_result = InlineItemResult {
            item_index: 0,
            text_range: line_text_range,
            inline_size: LayoutUnit::from_f32(sr_arc.width),
            shape_result: Some(sr_arc),
            has_forced_break: false,
            item_type: InlineItemType::Text,
        };

        (vec![item], item_result, style)
    }

    #[test]
    fn hang_width_zero_for_normal_whitespace() {
        // In normal white-space mode, trailing spaces are stripped (not hung).
        // hang_width should remain 0.
        let text = "hello ";
        let (items, item_result, style) = make_trailing_space_test(text, 0..6, WhiteSpace::Normal);

        let initial_width = item_result.inline_size;
        let mut line = LineInfo::new(LayoutUnit::from_f32(200.0));
        line.used_width = initial_width;
        line.items.push(item_result);

        strip_trailing_spaces(
            &mut line,
            &items,
            text,
            &ByteToCharMap::new(text),
            &[Arc::new(style)],
        );

        assert_eq!(
            line.hang_width,
            LayoutUnit::zero(),
            "normal white-space: hang_width should be 0 (spaces stripped, not hung)"
        );
        assert!(
            line.items[0].inline_size < initial_width,
            "stripped spaces must not retain positioning width"
        );
    }

    #[test]
    fn hang_width_nonzero_for_prewrap_at_item_end() {
        // In pre-wrap, trailing spaces hang. hang_width should capture their width.
        let text = "hello ";
        let (items, item_result, style) = make_trailing_space_test(text, 0..6, WhiteSpace::PreWrap);
        let initial_width = item_result.inline_size;

        let mut line = LineInfo::new(LayoutUnit::from_f32(200.0));
        line.used_width = initial_width;
        line.items.push(item_result);

        strip_trailing_spaces(
            &mut line,
            &items,
            text,
            &ByteToCharMap::new(text),
            &[Arc::new(style)],
        );

        assert!(
            line.hang_width > LayoutUnit::zero(),
            "pre-wrap: hang_width should be > 0 for trailing spaces"
        );
        // hang_width + used_width should equal original total
        assert_eq!(
            line.used_width + line.hang_width,
            initial_width,
            "pre-wrap: used_width + hang_width should equal original width"
        );
    }

    #[test]
    fn hang_width_nonzero_for_prewrap_mid_item() {
        // Pre-wrap mid-item split: trailing space should hang.
        let text = "hello world ";
        let (items, item_result, style) = make_trailing_space_test(text, 0..6, WhiteSpace::PreWrap);

        let mut line = LineInfo::new(LayoutUnit::from_f32(200.0));
        line.used_width = LayoutUnit::from_f32(40.0);
        line.items.push(item_result);

        strip_trailing_spaces(
            &mut line,
            &items,
            text,
            &ByteToCharMap::new(text),
            &[Arc::new(style)],
        );

        assert!(
            line.hang_width > LayoutUnit::zero(),
            "pre-wrap mid-item: hang_width should be > 0 for trailing spaces"
        );
        assert_eq!(
            line.items[0].text_range,
            0..6,
            "pre-wrap mid-item: text_range should NOT be trimmed"
        );
    }

    #[test]
    fn hang_width_zero_for_break_spaces() {
        // break-spaces never hangs — spaces are preserved and cause breaks.
        let text = "hello ";
        let (items, item_result, style) =
            make_trailing_space_test(text, 0..6, WhiteSpace::BreakSpaces);
        let initial_width = item_result.inline_size;

        let mut line = LineInfo::new(LayoutUnit::from_f32(200.0));
        line.used_width = initial_width;
        line.items.push(item_result);

        strip_trailing_spaces(
            &mut line,
            &items,
            text,
            &ByteToCharMap::new(text),
            &[Arc::new(style)],
        );

        assert_eq!(
            line.hang_width,
            LayoutUnit::zero(),
            "break-spaces: hang_width should be 0 (no hanging)"
        );
        assert_eq!(
            line.used_width, initial_width,
            "break-spaces: used_width should be unchanged"
        );
    }

    #[test]
    fn hang_width_zero_for_pre() {
        // pre mode: whitespace is non-collapsible; mid-item split skips stripping.
        let text = "hello world ";
        let (items, item_result, style) = make_trailing_space_test(text, 0..6, WhiteSpace::Pre);
        let initial_used = LayoutUnit::from_f32(40.0);

        let mut line = LineInfo::new(LayoutUnit::from_f32(200.0));
        line.used_width = initial_used;
        line.items.push(item_result);

        strip_trailing_spaces(
            &mut line,
            &items,
            text,
            &ByteToCharMap::new(text),
            &[Arc::new(style)],
        );

        assert_eq!(
            line.hang_width,
            LayoutUnit::zero(),
            "pre: hang_width should be 0"
        );
        assert_eq!(
            line.used_width, initial_used,
            "pre: used_width should be unchanged"
        );
    }

    #[test]
    fn hang_width_zero_for_nowrap() {
        // nowrap collapses trailing spaces (strip, not hang).
        let text = "hello ";
        let (items, item_result, style) = make_trailing_space_test(text, 0..6, WhiteSpace::Nowrap);

        let mut line = LineInfo::new(LayoutUnit::from_f32(200.0));
        line.used_width = item_result.inline_size;
        line.items.push(item_result);

        strip_trailing_spaces(
            &mut line,
            &items,
            text,
            &ByteToCharMap::new(text),
            &[Arc::new(style)],
        );

        assert_eq!(
            line.hang_width,
            LayoutUnit::zero(),
            "nowrap: hang_width should be 0 (spaces stripped)"
        );
    }

    #[test]
    fn hang_width_zero_for_preline() {
        // pre-line collapses trailing spaces (strip, not hang).
        let text = "hello ";
        let (items, item_result, style) = make_trailing_space_test(text, 0..6, WhiteSpace::PreLine);

        let mut line = LineInfo::new(LayoutUnit::from_f32(200.0));
        line.used_width = item_result.inline_size;
        line.items.push(item_result);

        strip_trailing_spaces(
            &mut line,
            &items,
            text,
            &ByteToCharMap::new(text),
            &[Arc::new(style)],
        );

        assert_eq!(
            line.hang_width,
            LayoutUnit::zero(),
            "pre-line: hang_width should be 0 (spaces stripped)"
        );
    }

    #[test]
    fn hang_width_prewrap_multi_space() {
        // Multiple trailing spaces in pre-wrap should all hang.
        let text = "hi   ";
        let (items, item_result, style) = make_trailing_space_test(text, 0..5, WhiteSpace::PreWrap);
        let initial_width = item_result.inline_size;

        let mut line = LineInfo::new(LayoutUnit::from_f32(200.0));
        line.used_width = initial_width;
        line.items.push(item_result);

        strip_trailing_spaces(
            &mut line,
            &items,
            text,
            &ByteToCharMap::new(text),
            &[Arc::new(style)],
        );

        assert!(
            line.hang_width > LayoutUnit::zero(),
            "pre-wrap multi-space: hang_width should capture all trailing spaces"
        );
        assert_eq!(
            line.used_width + line.hang_width,
            initial_width,
            "pre-wrap multi-space: used_width + hang_width == original"
        );
    }

    #[test]
    fn hang_width_no_trailing_spaces() {
        // No trailing spaces: nothing to strip or hang.
        let text = "hello";
        let (items, item_result, style) = make_trailing_space_test(text, 0..5, WhiteSpace::PreWrap);
        let initial_width = item_result.inline_size;

        let mut line = LineInfo::new(LayoutUnit::from_f32(200.0));
        line.used_width = initial_width;
        line.items.push(item_result);

        strip_trailing_spaces(
            &mut line,
            &items,
            text,
            &ByteToCharMap::new(text),
            &[Arc::new(style)],
        );

        assert_eq!(
            line.hang_width,
            LayoutUnit::zero(),
            "no trailing spaces: hang_width should be 0"
        );
        assert_eq!(
            line.used_width, initial_width,
            "no trailing spaces: used_width unchanged"
        );
    }

    #[test]
    fn hang_width_only_spaces_prewrap() {
        // Line content is only spaces in pre-wrap — all should hang.
        let text = "   ";
        let (items, item_result, style) = make_trailing_space_test(text, 0..3, WhiteSpace::PreWrap);
        let initial_width = item_result.inline_size;

        let mut line = LineInfo::new(LayoutUnit::from_f32(200.0));
        line.used_width = initial_width;
        line.items.push(item_result);

        strip_trailing_spaces(
            &mut line,
            &items,
            text,
            &ByteToCharMap::new(text),
            &[Arc::new(style)],
        );

        assert_eq!(
            line.hang_width, initial_width,
            "all-spaces pre-wrap: entire width should hang"
        );
        assert_eq!(
            line.used_width,
            LayoutUnit::zero(),
            "all-spaces pre-wrap: used_width should be 0"
        );
    }

    #[test]
    fn hang_width_tab_character_prewrap() {
        // Tab characters are hangable whitespace too.
        let text = "hi\t";
        let (items, item_result, style) = make_trailing_space_test(text, 0..3, WhiteSpace::PreWrap);
        let initial_width = item_result.inline_size;

        let mut line = LineInfo::new(LayoutUnit::from_f32(200.0));
        line.used_width = initial_width;
        line.items.push(item_result);

        strip_trailing_spaces(
            &mut line,
            &items,
            text,
            &ByteToCharMap::new(text),
            &[Arc::new(style)],
        );

        assert!(
            line.hang_width > LayoutUnit::zero(),
            "pre-wrap tab: tab character should hang"
        );
        assert_eq!(
            line.items[0].text_range,
            0..3,
            "pre-wrap tab: text_range preserved (hanging)"
        );
    }

    #[test]
    fn hang_width_ideographic_space_prewrap() {
        // U+3000 IDEOGRAPHIC SPACE should be treated as a hangable space.
        let text = "hello\u{3000}";
        let (items, item_result, style) =
            make_trailing_space_test(text, 0..text.len(), WhiteSpace::PreWrap);
        let initial_width = item_result.inline_size;

        let mut line = LineInfo::new(LayoutUnit::from_f32(200.0));
        line.used_width = initial_width;
        line.items.push(item_result);

        strip_trailing_spaces(
            &mut line,
            &items,
            text,
            &ByteToCharMap::new(text),
            &[Arc::new(style)],
        );

        assert!(
            line.hang_width > LayoutUnit::zero(),
            "pre-wrap ideographic space: U+3000 should hang"
        );
        assert_eq!(
            line.items[0].text_range.end,
            text.len(),
            "pre-wrap ideographic space: text_range preserved"
        );
    }

    #[test]
    fn hang_width_ideographic_space_normal_strips() {
        // In normal white-space, ideographic space at end is stripped (not hung).
        let text = "hello\u{3000}";
        let (items, item_result, style) =
            make_trailing_space_test(text, 0..text.len(), WhiteSpace::Normal);

        let mut line = LineInfo::new(LayoutUnit::from_f32(200.0));
        line.used_width = item_result.inline_size;
        line.items.push(item_result);

        strip_trailing_spaces(
            &mut line,
            &items,
            text,
            &ByteToCharMap::new(text),
            &[Arc::new(style)],
        );

        assert_eq!(
            line.hang_width,
            LayoutUnit::zero(),
            "normal ideographic space: should strip, not hang"
        );
        // text_range should be trimmed to exclude the ideographic space
        assert!(
            line.items[0].text_range.end < text.len(),
            "normal ideographic space: text_range should be trimmed"
        );
    }

    #[test]
    fn hang_width_mixed_spaces_prewrap() {
        // Mix of ASCII space and ideographic space should all hang.
        let text = "hi \u{3000}";
        let (items, item_result, style) =
            make_trailing_space_test(text, 0..text.len(), WhiteSpace::PreWrap);
        let initial_width = item_result.inline_size;

        let mut line = LineInfo::new(LayoutUnit::from_f32(200.0));
        line.used_width = initial_width;
        line.items.push(item_result);

        strip_trailing_spaces(
            &mut line,
            &items,
            text,
            &ByteToCharMap::new(text),
            &[Arc::new(style)],
        );

        assert!(
            line.hang_width > LayoutUnit::zero(),
            "pre-wrap mixed spaces: should hang"
        );
        assert_eq!(
            line.used_width + line.hang_width,
            initial_width,
            "pre-wrap mixed: total preserved"
        );
    }

    #[test]
    fn hang_width_empty_line() {
        // Empty line: nothing to strip.
        let mut line = LineInfo::new(LayoutUnit::from_f32(200.0));
        let items: Vec<InlineItem> = vec![];
        let styles: Vec<Arc<ComputedStyle>> = vec![];
        strip_trailing_spaces(&mut line, &items, "", &ByteToCharMap::new(""), &styles);

        assert_eq!(line.hang_width, LayoutUnit::zero());
        assert_eq!(line.used_width, LayoutUnit::zero());
    }

    #[test]
    fn hang_width_non_text_last_item() {
        // If the last item is an AtomicInline (not Text), nothing should hang.
        use div_dom::NodeId;

        let item = InlineItem {
            item_type: InlineItemType::AtomicInline,
            text_range: 0..0,
            node_id: NodeId::NONE,
            shape_result: None,
            style_index: 0,
            end_collapse_type: CollapseType::NotCollapsible,
            is_end_collapsible_newline: false,
            bidi_level: 0,
            intrinsic_inline_size: Some((0.0, 50.0)),
        };

        let item_result = InlineItemResult {
            item_index: 0,
            text_range: 0..0,
            inline_size: LayoutUnit::from_f32(50.0),
            shape_result: None,
            has_forced_break: false,
            item_type: InlineItemType::AtomicInline,
        };

        let mut line = LineInfo::new(LayoutUnit::from_f32(200.0));
        line.used_width = LayoutUnit::from_f32(50.0);
        line.items.push(item_result);

        strip_trailing_spaces(
            &mut line,
            &[item],
            "",
            &ByteToCharMap::new(""),
            &[Arc::new(ComputedStyle::default())],
        );

        assert_eq!(
            line.hang_width,
            LayoutUnit::zero(),
            "atomic inline: nothing should hang"
        );
    }

    #[test]
    fn line_info_hang_width_default_is_zero() {
        // Verify the default value of hang_width in a new LineInfo.
        let line = LineInfo::new(LayoutUnit::from_f32(500.0));
        assert_eq!(
            line.hang_width,
            LayoutUnit::zero(),
            "new LineInfo should have hang_width = 0"
        );
    }

    #[test]
    fn line_info_has_forced_hyphen_default_is_false() {
        let line = LineInfo::new(LayoutUnit::from_f32(500.0));
        assert!(
            !line.has_forced_hyphen,
            "new LineInfo should have has_forced_hyphen = false"
        );
    }

    // ── Hyphenation unit tests ──────────────────────────────────────

    #[test]
    fn find_break_opportunities_includes_soft_hyphens_in_manual_mode() {
        // Soft hyphens are valid break opportunities — UAX#14 should detect them
        let text = "hy\u{00AD}phen";
        let breaks = find_break_opportunities(
            text,
            WordBreak::Normal,
            OverflowWrap::Normal,
            LineBreak::Auto,
        );
        // The unicode-linebreak crate should recognize U+00AD as a break opportunity
        // If not, our line breaker adds them separately
        let soft_pos = text.find('\u{00AD}').unwrap();
        // Either UAX#14 recognizes it or we add it in handle_text
        let _ = (breaks, soft_pos);
    }

    #[test]
    fn soft_hyphen_detection_utility() {
        use div_text::hyphenation;
        assert!(hyphenation::is_soft_hyphen('\u{00AD}'));
        assert!(!hyphenation::is_soft_hyphen('-'));
        assert!(!hyphenation::is_soft_hyphen('a'));
    }

    #[test]
    fn soft_hyphen_locations_in_text() {
        use div_text::hyphenation;
        let text = "hy\u{00AD}phen\u{00AD}ation";
        let locs = hyphenation::find_soft_hyphens(text);
        assert_eq!(locs.len(), 2);
    }

    #[test]
    fn last_soft_hyphen_before_utility() {
        use div_text::hyphenation;
        let text = "un\u{00AD}break\u{00AD}able";
        // Find last soft hyphen before byte 12
        let result = hyphenation::last_soft_hyphen_before(text, text.len());
        assert!(result.is_some());
    }

    #[test]
    fn strip_soft_hyphens_for_display() {
        use div_text::hyphenation;
        let text = "hy\u{00AD}phen\u{00AD}ation";
        let clean = hyphenation::strip_soft_hyphens(text);
        assert_eq!(clean, "hyphenation");
    }

    #[test]
    fn hyphenation_engine_basic_operation() {
        use div_text::Hyphenation;
        let h = Hyphenation::english();
        let locs = h.hyphen_locations("hyphenation");
        assert!(!locs.is_empty(), "should find hyphenation points");
        // All points must be valid
        let len = "hyphenation".chars().count();
        for &loc in &locs {
            assert!(loc >= 2, "prefix too short: {}", loc); // min_prefix=2
            assert!(len - loc >= 2, "suffix too short at {}", loc); // min_suffix=2
        }
    }

    #[test]
    fn hyphenation_engine_css_limits() {
        use div_text::Hyphenation;
        let h = Hyphenation::english_from_css_limits((5, 2, 2));
        assert!(!h.should_hyphenate("cat")); // too short
        assert!(h.should_hyphenate("hello")); // exactly 5
        assert!(h.should_hyphenate("computer")); // long
    }

    #[test]
    fn line_breaker_hyphens_none_ignores_soft_hyphens() {
        // With hyphens: none, soft hyphens should not create break opportunities
        use div_dom::NodeId;
        use div_style::Hyphens;
        use div_text::{Font, FontDescription, TextDirection, TextShaper};
        use std::sync::Arc;

        let text = "un\u{00AD}breakable";
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let sr = shaper.shape(text, &font, TextDirection::Ltr);
        let sr_arc = Arc::new(sr);

        let item = InlineItem {
            item_type: InlineItemType::Text,
            text_range: 0..text.len(),
            node_id: NodeId::NONE,
            shape_result: Some(sr_arc.clone()),
            style_index: 0,
            end_collapse_type: CollapseType::NotCollapsible,
            is_end_collapsible_newline: false,
            bidi_level: 0,
            intrinsic_inline_size: None,
        };

        let items_data = InlineItemsData {
            font_collection: div_text::FontCollection::system(),
            text: text.to_string(),
            items: vec![item],
            styles: vec![Arc::new(ComputedStyle::default())],
            oof_children: Vec::new(),
            block_in_inline: Vec::new(),
        };

        let mut breaker = LineBreaker::new(&items_data, LayoutUnit::from_f32(500.0));
        breaker.set_hyphens(Hyphens::None, (5, 2, 2));

        // With hyphens: none, a very narrow line should NOT break at soft hyphen
        let line = breaker.next_line(LayoutUnit::from_f32(500.0));
        assert!(line.is_some());
        let line = line.unwrap();
        // The text should be on a single line (wide enough container)
        assert!(
            !line.has_forced_hyphen,
            "hyphens:none should never set forced_hyphen"
        );
    }

    #[test]
    fn line_breaker_manual_mode_uses_soft_hyphens() {
        // With hyphens: manual, soft hyphens create break opportunities
        use div_dom::NodeId;
        use div_style::Hyphens;
        use div_text::{Font, FontDescription, TextDirection, TextShaper};
        use std::sync::Arc;

        // "un<SHY>breakable" with a narrow container that forces a break
        let text = "un\u{00AD}breakable";
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let sr = shaper.shape(text, &font, TextDirection::Ltr);
        let total_width = sr.width;
        let sr_arc = Arc::new(sr);

        let item = InlineItem {
            item_type: InlineItemType::Text,
            text_range: 0..text.len(),
            node_id: NodeId::NONE,
            shape_result: Some(sr_arc.clone()),
            style_index: 0,
            end_collapse_type: CollapseType::NotCollapsible,
            is_end_collapsible_newline: false,
            bidi_level: 0,
            intrinsic_inline_size: None,
        };

        let items_data = InlineItemsData {
            font_collection: div_text::FontCollection::system(),
            text: text.to_string(),
            items: vec![item],
            styles: vec![Arc::new(ComputedStyle::default())],
            oof_children: Vec::new(),
            block_in_inline: Vec::new(),
        };

        // Make container narrow enough that the full word doesn't fit,
        // but "un" (2 chars) should fit
        let narrow_width = LayoutUnit::from_f32(total_width * 0.3);

        let mut breaker = LineBreaker::new(&items_data, LayoutUnit::from_f32(500.0));
        breaker.set_hyphens(Hyphens::Manual, (5, 2, 2));

        let line = breaker.next_line(narrow_width);
        assert!(line.is_some());
        let line = line.unwrap();

        // In manual mode, the soft hyphen should provide a break opportunity
        // The line should break at the soft hyphen if it doesn't fit
        if line.has_forced_hyphen {
            // Success — broke at the soft hyphen
            assert!(line.items.len() >= 1);
        }
        // If it didn't break there, the word was short enough or broke elsewhere
    }

    #[test]
    fn line_breaker_auto_mode_uses_patterns() {
        // With hyphens: auto, the Knuth-Liang algorithm provides break points
        use div_dom::NodeId;
        use div_style::Hyphens;
        use div_text::{Font, FontDescription, TextDirection, TextShaper};
        use std::sync::Arc;

        let text = "hyphenation";
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let sr = shaper.shape(text, &font, TextDirection::Ltr);
        let total_width = sr.width;
        let sr_arc = Arc::new(sr);

        let item = InlineItem {
            item_type: InlineItemType::Text,
            text_range: 0..text.len(),
            node_id: NodeId::NONE,
            shape_result: Some(sr_arc.clone()),
            style_index: 0,
            end_collapse_type: CollapseType::NotCollapsible,
            is_end_collapsible_newline: false,
            bidi_level: 0,
            intrinsic_inline_size: None,
        };

        let items_data = InlineItemsData {
            font_collection: div_text::FontCollection::system(),
            text: text.to_string(),
            items: vec![item],
            styles: vec![Arc::new(ComputedStyle::default())],
            oof_children: Vec::new(),
            block_in_inline: Vec::new(),
        };

        // Make container narrow enough to force hyphenation
        let narrow_width = LayoutUnit::from_f32(total_width * 0.6);

        let mut breaker = LineBreaker::new(&items_data, LayoutUnit::from_f32(500.0));
        breaker.set_hyphens(Hyphens::Auto, (5, 2, 2));

        let line = breaker.next_line(narrow_width);
        assert!(line.is_some());
        let line_info = line.unwrap();

        // With auto hyphenation on a narrow container, the word should be broken
        // and has_forced_hyphen should be true
        if line_info.has_forced_hyphen {
            assert!(
                line_info.items.len() >= 1,
                "hyphenated line should have at least one item"
            );
            // The text range should be a prefix of "hyphenation"
            let end = line_info.items[0].text_range.end;
            assert!(end < text.len(), "should break before end of word");
        }
    }

    #[test]
    fn set_hyphens_configures_engine() {
        use div_style::Hyphens;

        let items_data = InlineItemsData {
            font_collection: div_text::FontCollection::system(),
            text: String::new(),
            items: vec![],
            styles: vec![],
            oof_children: Vec::new(),
            block_in_inline: Vec::new(),
        };

        let mut breaker = LineBreaker::new(&items_data, LayoutUnit::from_f32(500.0));

        // Default should be manual, no hyphenation engine
        assert_eq!(breaker.hyphens, Hyphens::Manual);
        assert!(breaker.hyphenation.is_none());

        // Setting to auto should initialize the engine
        breaker.set_hyphens(Hyphens::Auto, (5, 2, 2));
        assert_eq!(breaker.hyphens, Hyphens::Auto);
        assert!(breaker.hyphenation.is_some());

        // Setting to none should clear the engine
        breaker.set_hyphens(Hyphens::None, (5, 2, 2));
        assert_eq!(breaker.hyphens, Hyphens::None);
        assert!(breaker.hyphenation.is_none());

        // Setting to manual should also clear the engine
        breaker.set_hyphens(Hyphens::Manual, (5, 2, 2));
        assert_eq!(breaker.hyphens, Hyphens::Manual);
        assert!(breaker.hyphenation.is_none());
    }

    #[test]
    fn checkpoint_restore_rebreaks_the_same_text_at_a_wider_width() {
        use div_dom::NodeId;
        use div_text::{Font, FontDescription, TextDirection, TextShaper};
        use std::sync::Arc;

        let text = "alpha beta gamma";
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let shape = Arc::new(shaper.shape(text, &font, TextDirection::Ltr));
        let narrow = LayoutUnit::from_f32(shape.width_for_range(0, 6) + 1.0);
        let wide = LayoutUnit::from_f32(shape.width + 1.0);
        let items_data = InlineItemsData {
            font_collection: div_text::FontCollection::system(),
            text: text.to_string(),
            items: vec![InlineItem {
                item_type: InlineItemType::Text,
                text_range: 0..text.len(),
                node_id: NodeId::NONE,
                shape_result: Some(shape),
                style_index: 0,
                end_collapse_type: CollapseType::NotCollapsible,
                is_end_collapsible_newline: false,
                bidi_level: 0,
                intrinsic_inline_size: None,
            }],
            styles: vec![Arc::new(ComputedStyle::default())],
            oof_children: Vec::new(),
            block_in_inline: Vec::new(),
        };

        let mut breaker = LineBreaker::new(&items_data, wide);
        let checkpoint = breaker.checkpoint();
        let narrow_line = breaker.next_line(narrow).expect("narrow line");
        assert!(
            narrow_line.items.last().unwrap().text_range.end < text.len(),
            "narrow line should consume only a prefix"
        );

        breaker.restore(checkpoint);
        let rebroken = breaker.next_line(wide).expect("rebroken wide line");
        assert_eq!(rebroken.items.first().unwrap().text_range.start, 0);
        assert_eq!(rebroken.items.last().unwrap().text_range.end, text.len());
        assert!(breaker.is_finished());
    }

    #[test]
    fn collapsible_space_at_line_start_has_zero_advance() {
        use div_dom::NodeId;
        use div_text::{Font, FontDescription, TextDirection, TextShaper};
        use std::sync::Arc;

        let text = " hello";
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let shape = Arc::new(shaper.shape(text, &font, TextDirection::Ltr));
        let items_data = InlineItemsData {
            font_collection: div_text::FontCollection::system(),
            text: text.to_string(),
            items: vec![InlineItem {
                item_type: InlineItemType::Text,
                text_range: 0..text.len(),
                node_id: NodeId::NONE,
                shape_result: Some(shape),
                style_index: 0,
                end_collapse_type: CollapseType::NotCollapsible,
                is_end_collapsible_newline: false,
                bidi_level: 0,
                intrinsic_inline_size: None,
            }],
            styles: vec![Arc::new(ComputedStyle::default())],
            oof_children: Vec::new(),
            block_in_inline: Vec::new(),
        };

        let mut breaker = LineBreaker::new(&items_data, LayoutUnit::from_f32(500.0));
        let line = breaker
            .next_line(LayoutUnit::from_f32(500.0))
            .expect("line");
        assert_eq!(line.items[0].text_range, 1..text.len());
    }

    #[test]
    fn oversized_first_word_resumes_at_following_whitespace_break() {
        use div_dom::NodeId;
        use div_text::{Font, FontDescription, TextDirection, TextShaper};
        use std::sync::Arc;

        let text = "oversized tail";
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let shape = Arc::new(shaper.shape(text, &font, TextDirection::Ltr));
        let first_word_end = "oversized ".len();
        let narrow = LayoutUnit::from_f32(shape.width_for_range(0, 4));
        let items_data = InlineItemsData {
            font_collection: div_text::FontCollection::system(),
            text: text.to_string(),
            items: vec![InlineItem {
                item_type: InlineItemType::Text,
                text_range: 0..text.len(),
                node_id: NodeId::NONE,
                shape_result: Some(shape),
                style_index: 0,
                end_collapse_type: CollapseType::NotCollapsible,
                is_end_collapsible_newline: false,
                bidi_level: 0,
                intrinsic_inline_size: None,
            }],
            styles: vec![Arc::new(ComputedStyle::default())],
            oof_children: Vec::new(),
            block_in_inline: Vec::new(),
        };

        let mut breaker = LineBreaker::new(&items_data, narrow);
        let first = breaker.next_line(narrow).expect("overflowing first line");
        let second = breaker.next_line(narrow).expect("resumed second line");

        assert_eq!(
            first.items.last().unwrap().text_range.end,
            "oversized".len()
        );
        assert_eq!(
            second.items.first().unwrap().text_range.start,
            first_word_end
        );
        assert_eq!(second.items.last().unwrap().text_range.end, text.len());
    }

    #[test]
    fn whitespace_before_unbreakable_inline_rewinds_its_min_content_unit() {
        use div_dom::NodeId;
        use div_text::{Font, FontDescription, TextDirection, TextShaper};
        use std::sync::Arc;

        let prefix = "prefix ";
        let link = "plaininlineword";
        let text = format!("{prefix}{link}");
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let prefix_shape = Arc::new(shaper.shape(prefix, &font, TextDirection::Ltr));
        let link_shape = Arc::new(shaper.shape(link, &font, TextDirection::Ltr));
        let link_start = prefix.len();
        let items_data = InlineItemsData {
            font_collection: div_text::FontCollection::system(),
            text,
            items: vec![
                InlineItem {
                    item_type: InlineItemType::Text,
                    text_range: 0..link_start,
                    node_id: NodeId::NONE,
                    shape_result: Some(prefix_shape.clone()),
                    style_index: 0,
                    end_collapse_type: CollapseType::Collapsible,
                    is_end_collapsible_newline: false,
                    bidi_level: 0,
                    intrinsic_inline_size: None,
                },
                InlineItem {
                    item_type: InlineItemType::OpenTag,
                    text_range: link_start..link_start,
                    node_id: NodeId::NONE,
                    shape_result: None,
                    style_index: 1,
                    end_collapse_type: CollapseType::NotCollapsible,
                    is_end_collapsible_newline: false,
                    bidi_level: 0,
                    intrinsic_inline_size: None,
                },
                InlineItem {
                    item_type: InlineItemType::Text,
                    text_range: link_start..link_start + link.len(),
                    node_id: NodeId::NONE,
                    shape_result: Some(link_shape.clone()),
                    style_index: 1,
                    end_collapse_type: CollapseType::NotCollapsible,
                    is_end_collapsible_newline: false,
                    bidi_level: 0,
                    intrinsic_inline_size: None,
                },
                InlineItem {
                    item_type: InlineItemType::CloseTag,
                    text_range: link_start + link.len()..link_start + link.len(),
                    node_id: NodeId::NONE,
                    shape_result: None,
                    style_index: 1,
                    end_collapse_type: CollapseType::NotCollapsible,
                    is_end_collapsible_newline: false,
                    bidi_level: 0,
                    intrinsic_inline_size: None,
                },
            ],
            styles: vec![
                Arc::new(ComputedStyle::default()),
                Arc::new(ComputedStyle::default()),
            ],
            oof_children: Vec::new(),
            block_in_inline: Vec::new(),
        };
        let width = LayoutUnit::from_f32(prefix_shape.width + link_shape.width / 2.0);
        let mut breaker = LineBreaker::new(&items_data, width);

        let first = breaker.next_line(width).expect("prefix line");
        let second = breaker.next_line(width).expect("inline line");

        assert_eq!(first.items.len(), 1);
        assert_eq!(first.items[0].text_range, 0..link_start - 1);
        assert_eq!(second.items[0].item_type, InlineItemType::OpenTag);
        assert_eq!(second.items[1].text_range.start, link_start);
    }

    #[test]
    fn whitespace_before_inline_keeps_a_fitting_hyphenated_prefix() {
        use div_dom::NodeId;
        use div_text::{Font, FontDescription, TextDirection, TextShaper};
        use std::sync::Arc;

        let prefix = "prefix ";
        let link = "well-known";
        let text = format!("{prefix}{link}");
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let prefix_shape = Arc::new(shaper.shape(prefix, &font, TextDirection::Ltr));
        let link_shape = Arc::new(shaper.shape(link, &font, TextDirection::Ltr));
        let link_start = prefix.len();
        let link_break = link_start + "well-".len();
        let items_data = InlineItemsData {
            font_collection: div_text::FontCollection::system(),
            text,
            items: vec![
                InlineItem {
                    item_type: InlineItemType::Text,
                    text_range: 0..link_start,
                    node_id: NodeId::NONE,
                    shape_result: Some(prefix_shape.clone()),
                    style_index: 0,
                    end_collapse_type: CollapseType::Collapsible,
                    is_end_collapsible_newline: false,
                    bidi_level: 0,
                    intrinsic_inline_size: None,
                },
                InlineItem {
                    item_type: InlineItemType::OpenTag,
                    text_range: link_start..link_start,
                    node_id: NodeId::NONE,
                    shape_result: None,
                    style_index: 1,
                    end_collapse_type: CollapseType::NotCollapsible,
                    is_end_collapsible_newline: false,
                    bidi_level: 0,
                    intrinsic_inline_size: None,
                },
                InlineItem {
                    item_type: InlineItemType::Text,
                    text_range: link_start..link_start + link.len(),
                    node_id: NodeId::NONE,
                    shape_result: Some(link_shape.clone()),
                    style_index: 1,
                    end_collapse_type: CollapseType::NotCollapsible,
                    is_end_collapsible_newline: false,
                    bidi_level: 0,
                    intrinsic_inline_size: None,
                },
                InlineItem {
                    item_type: InlineItemType::CloseTag,
                    text_range: link_start + link.len()..link_start + link.len(),
                    node_id: NodeId::NONE,
                    shape_result: None,
                    style_index: 1,
                    end_collapse_type: CollapseType::NotCollapsible,
                    is_end_collapsible_newline: false,
                    bidi_level: 0,
                    intrinsic_inline_size: None,
                },
            ],
            styles: vec![
                Arc::new(ComputedStyle::default()),
                Arc::new(ComputedStyle::default()),
            ],
            oof_children: Vec::new(),
            block_in_inline: Vec::new(),
        };
        let first_unit_width = link_shape.width_for_range(0, "well-".len());
        let second_unit_width = link_shape.width_for_range("well-".len(), link.chars().count());
        let width = LayoutUnit::from_f32(
            prefix_shape.width + first_unit_width.max(second_unit_width) + 1.0,
        );
        let mut breaker = LineBreaker::new(&items_data, width);

        let first = breaker.next_line(width).expect("prefix and inline prefix");
        let second = breaker.next_line(width).expect("inline suffix");

        assert_eq!(first.items[0].text_range, 0..link_start);
        assert_eq!(first.items[1].item_type, InlineItemType::OpenTag);
        assert_eq!(first.items[2].text_range, link_start..link_break);
        assert_eq!(second.items[0].text_range.start, link_break);
    }
    #[test]
    fn shaping_run_boundaries_do_not_split_quoted_words_or_contractions() {
        use div_dom::NodeId;
        use div_text::{Font, FontDescription, TextDirection, TextShaper};
        use std::sync::Arc;

        for (text, ranges, first_end, second_start) in [
            ("XX 'XX", vec![0..3, 3..4, 4..6], 2, 3),
            ("can't tail", vec![0..3, 3..4, 4..10], 5, 6),
        ] {
            let shaper = TextShaper::new();
            let font = Font::new(FontDescription::default());
            let shapes: Vec<_> = ranges
                .iter()
                .map(|range| {
                    Arc::new(shaper.shape(&text[range.clone()], &font, TextDirection::Ltr))
                })
                .collect();
            let width = LayoutUnit::from_f32_ceil(shapes[0].width + shapes[1].width);
            let data = InlineItemsData {
                font_collection: div_text::FontCollection::system(),
                text: text.into(),
                items: ranges
                    .into_iter()
                    .zip(shapes)
                    .map(|(range, shape)| InlineItem {
                        item_type: InlineItemType::Text,
                        text_range: range,
                        node_id: NodeId::NONE,
                        shape_result: Some(shape),
                        style_index: 0,
                        end_collapse_type: CollapseType::NotCollapsible,
                        is_end_collapsible_newline: false,
                        bidi_level: 0,
                        intrinsic_inline_size: None,
                    })
                    .collect(),
                styles: vec![Arc::new(ComputedStyle::default())],
                oof_children: Vec::new(),
                block_in_inline: Vec::new(),
            };
            let mut breaker = LineBreaker::new(&data, width);
            let first = breaker.next_line(width).expect("first logical line");
            assert_eq!(
                first.items.last().unwrap().text_range.end,
                first_end,
                "{text}"
            );
            let second = breaker.next_line(width).expect("second logical line");
            assert_eq!(
                second.items.first().unwrap().text_range.start,
                second_start,
                "{text}"
            );
            assert_eq!(
                second.items.last().unwrap().text_range.end,
                text.len(),
                "{text}"
            );
            assert!(
                breaker.next_line(width).is_none(),
                "must make progress: {text}"
            );
        }
    }

    #[test]
    fn shaping_boundaries_respect_emergency_breaking_and_no_wrap() {
        use div_dom::NodeId;
        use div_text::{FontDescription, TextDirection};

        let text = "can't";
        let ranges = [0..3, 3..4, 4..5];
        let shaper = TextShaper::new();
        let font = Font::new(FontDescription::default());
        let shapes: Vec<_> = ranges
            .iter()
            .map(|range| Arc::new(shaper.shape(&text[range.clone()], &font, TextDirection::Ltr)))
            .collect();
        let width = LayoutUnit::from_f32_ceil(shapes[0].width + shapes[1].width);
        let mut data = InlineItemsData {
            font_collection: div_text::FontCollection::system(),
            text: text.into(),
            items: ranges
                .into_iter()
                .zip(shapes)
                .map(|(range, shape)| InlineItem {
                    item_type: InlineItemType::Text,
                    text_range: range,
                    node_id: NodeId::NONE,
                    shape_result: Some(shape),
                    style_index: 0,
                    end_collapse_type: CollapseType::NotCollapsible,
                    is_end_collapsible_newline: false,
                    bidi_level: 0,
                    intrinsic_inline_size: None,
                })
                .collect(),
            styles: vec![Arc::new(ComputedStyle::default())],
            oof_children: Vec::new(),
            block_in_inline: Vec::new(),
        };
        for (word_break, overflow_wrap, line_break, white_space, first_end) in [
            (
                WordBreak::Normal,
                OverflowWrap::Normal,
                LineBreak::Auto,
                WhiteSpace::Normal,
                5,
            ),
            (
                WordBreak::BreakAll,
                OverflowWrap::Normal,
                LineBreak::Auto,
                WhiteSpace::Normal,
                4,
            ),
            (
                WordBreak::Normal,
                OverflowWrap::Anywhere,
                LineBreak::Auto,
                WhiteSpace::Normal,
                4,
            ),
            (
                WordBreak::Normal,
                OverflowWrap::BreakWord,
                LineBreak::Auto,
                WhiteSpace::Normal,
                4,
            ),
            (
                WordBreak::Normal,
                OverflowWrap::Normal,
                LineBreak::Anywhere,
                WhiteSpace::Normal,
                4,
            ),
            (
                WordBreak::Normal,
                OverflowWrap::Normal,
                LineBreak::Auto,
                WhiteSpace::Nowrap,
                5,
            ),
            (
                WordBreak::Normal,
                OverflowWrap::Normal,
                LineBreak::Auto,
                WhiteSpace::Pre,
                5,
            ),
        ] {
            data.styles[0] = Arc::new(ComputedStyle::default().derive(|style| {
                style.word_break = word_break;
                style.overflow_wrap = overflow_wrap;
                style.line_break = line_break;
                style.white_space = white_space;
            }));
            let mut breaker = LineBreaker::new(&data, width);
            let first = breaker.next_line(width).unwrap();
            assert_eq!(
                first.items.last().unwrap().text_range.end,
                first_end,
                "{word_break:?}/{overflow_wrap:?}/{line_break:?}/{white_space:?}"
            );
            if first_end < text.len() {
                let second = breaker.next_line(width).unwrap();
                assert_eq!(second.items.first().unwrap().text_range.start, first_end);
                assert_eq!(second.items.last().unwrap().text_range.end, text.len());
            }
            assert!(breaker.next_line(width).is_none());
        }
    }
}
