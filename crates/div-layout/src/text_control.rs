//! Line layout of the editable text inside `<input>` and `<textarea>`.
//!
//! Both controls show their value (or placeholder) in an anonymous editor box
//! that is not part of the document. This module breaks that text into lines
//! and answers the questions painting and editing ask about it: where a caret
//! goes, what a selection covers and which offset is under a point. Offsets
//! are UTF-8 bytes of the text the control was given, whatever the shown text
//! looks like: masked passwords, tabs and `text-transform` map back to it.
//!
//! Positions are in the document's device pixels, relative to the editor box
//! before scrolling. The expected geometry is recorded from Chromium 147 in
//! `tests/fidelity/fixtures/text-control-v1`.

use std::cell::RefCell;
use std::sync::{Arc, Weak};

use div_dom::{Document, FormControlRole, NodeId};
use div_geometry::LayoutUnit;
use div_style::{
    ComputedStyle, Direction, LineHeight, OverflowWrap, TabSize, TextAlign, UnicodeBidi, WhiteSpace,
};
use div_text::shaping::ShapeResult;
use div_text::{BidiParagraph, Font, FontCollection, TextDirection, TextShaper};
use unicode_segmentation::UnicodeSegmentation;

use crate::fragment::Fragment;
use crate::inline::items_builder::style_to_font_description;
use crate::inline::line_breaker::find_break_opportunities;

#[path = "editor_ellipsis.rs"]
mod editor_ellipsis;
pub use editor_ellipsis::editor_ellipsis_boundary;

/// A rectangle in the editor's coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EditorRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Shaped text of one direction on one line.
#[derive(Debug, Clone)]
pub struct EditorRun {
    /// The run's left edge.
    pub x: f32,
    pub width: f32,
    pub rtl: bool,
    /// `None` for a tab, which has an advance but no glyphs.
    pub shape: Option<Arc<ShapeResult>>,
    /// The source offset of each shown character, then the run's end.
    offsets: Vec<usize>,
}

impl EditorRun {
    fn start(&self) -> usize {
        self.offsets[0]
    }

    fn end(&self) -> usize {
        self.offsets[self.offsets.len() - 1]
    }

    /// Distance of the character boundary `index` from the run's start edge.
    fn advance_to(&self, index: usize) -> f32 {
        match &self.shape {
            Some(shape) => shape.width_for_range(0, index).abs(),
            None if index == 0 => 0.0,
            None => self.width,
        }
    }

    fn edge(&self, index: usize) -> f32 {
        let advance = self.advance_to(index);
        self.x
            + if self.rtl {
                self.width - advance
            } else {
                advance
            }
    }

    fn index_of(&self, offset: usize) -> usize {
        self.offsets
            .partition_point(|start| *start < offset)
            .min(self.offsets.len() - 1)
    }
}

/// One line of the editor.
#[derive(Debug, Clone)]
pub struct EditorLine {
    /// Source range, without the newline that ends a hard line.
    pub start: usize,
    pub end: usize,
    /// Whether a newline follows, rather than a wrapped line or the end.
    pub hard_break: bool,
    pub top: f32,
    /// The line's left edge and the advance of everything on it.
    pub x: f32,
    pub width: f32,
    pub runs: Vec<EditorRun>,
}

/// The laid-out text of a control.
#[derive(Debug, Clone)]
pub struct EditorLayout {
    pub lines: Vec<EditorLine>,
    pub line_height: f32,
    /// From a line's top to its baseline.
    pub baseline: f32,
    font_ascent: f32,
    font_descent: f32,
    /// The editor box's width, which lines wrap at.
    pub width: f32,
    /// The left- and rightmost edges of the text, at least the box itself.
    pub overflow: (f32, f32),
    pub rtl: bool,
    space: f32,
    len: usize,
}

struct Shown {
    text: String,
    /// The source offset of each character of `text`, then the source length.
    offsets: Vec<usize>,
}

/// What a control shows for one source paragraph.
fn shown_text(source: &str, base: usize, style: &ComputedStyle, masked: bool) -> Shown {
    let mut text = String::with_capacity(source.len());
    let mut offsets = Vec::with_capacity(source.len() + 1);
    if masked {
        for (at, _) in source.grapheme_indices(true) {
            text.push('\u{2022}');
            offsets.push(base + at);
        }
    } else {
        let transformed = div_text::apply_text_transform(source, style.text_transform, None);
        if transformed.chars().count() == source.chars().count() {
            text = transformed;
            offsets.extend(source.char_indices().map(|(at, _)| base + at));
        } else {
            for (at, character) in source.char_indices() {
                let mut buffer = [0; 4];
                let one = div_text::apply_text_transform(
                    character.encode_utf8(&mut buffer),
                    style.text_transform,
                    None,
                );
                offsets.extend(one.chars().map(|_| base + at));
                text.push_str(&one);
            }
        }
    }
    offsets.push(base + source.len());
    Shown { text, offsets }
}

/// The width of a space in an element's font.
pub fn space_width(doc: &Document, style: &ComputedStyle) -> f32 {
    let font = doc.resolve_font(style_to_font_description(style));
    TextShaper::new()
        .shape(" ", &font, TextDirection::Ltr)
        .width()
}

struct Breaker<'a> {
    style: &'a ComputedStyle,
    font: &'a Font,
    wrap: bool,
    width: f32,
    space: f32,
    tab_interval: f32,
}

impl Breaker<'_> {
    fn tab_advance(&self, x: f32) -> f32 {
        // A stop nearer than half a character is skipped (CSS Text 3, 4.2).
        let advance = ((x / self.tab_interval).floor() + 1.0) * self.tab_interval - x;
        if advance < self.space / 2.0 {
            advance + self.tab_interval
        } else {
            advance
        }
    }

    /// Character ranges of a paragraph's lines.
    fn lines(&self, shown: &Shown, rtl: bool, indent: f32) -> Vec<(usize, usize)> {
        let characters: Vec<(usize, char)> = shown.text.char_indices().collect();
        let count = characters.len();
        if !self.wrap || count == 0 {
            return vec![(0, count)];
        }
        let direction = direction(rtl);
        let shape = TextShaper::new().shape(&shown.text, self.font, direction);
        let mut can_break = vec![false; count + 1];
        for at in find_break_opportunities(
            &shown.text,
            self.style.word_break,
            OverflowWrap::BreakWord,
            self.style.line_break,
        ) {
            can_break[characters.partition_point(|(byte, _)| *byte < at)] = true;
        }
        let mut grapheme = vec![false; count + 1];
        for (at, _) in shown.text.grapheme_indices(true) {
            grapheme[characters.partition_point(|(byte, _)| *byte < at)] = true;
        }
        // A sixty-fourth of a pixel, the layout grid.
        let limit = self.width + 1.0 / 64.0;
        let mut lines = Vec::new();
        let mut start = 0;
        let mut x = indent;
        let mut opportunity = None;
        let mut index = 0;
        while index < count {
            if index > start && can_break[index] {
                opportunity = Some(index);
            }
            let character = characters[index].1;
            let advance = if character == '\t' {
                self.tab_advance(x)
            } else {
                shape.width_for_range(index, index + 1).abs()
            };
            // Spaces at the end of a line hang past its edge.
            let hangs = matches!(character, ' ' | '\t');
            if !hangs && x + advance > limit && index > start {
                let at = opportunity.unwrap_or_else(|| {
                    (start + 1..=index)
                        .rev()
                        .find(|at| grapheme[*at])
                        .unwrap_or(index)
                });
                lines.push((start, at));
                start = at;
                index = at;
                x = 0.0;
                opportunity = None;
                continue;
            }
            x += advance;
            index += 1;
        }
        lines.push((start, count));
        lines
    }

    fn runs(&self, text: &str, offsets: &[usize], rtl: bool, indent: f32) -> Vec<EditorRun> {
        let mut runs = Vec::new();
        let mut x = indent;
        // `offsets` is per character; bidi runs are in bytes.
        let starts: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
        let character = |byte: usize| starts.partition_point(|at| *at < byte);
        for run in BidiParagraph::new(text, Some(direction(rtl))).visual_runs() {
            let run_rtl = run.direction == TextDirection::Rtl;
            let mut pieces: Vec<(usize, usize)> = Vec::new();
            let mut piece = run.start;
            for (at, found) in text[run.start..run.end].match_indices('\t') {
                let at = run.start + at;
                if at > piece {
                    pieces.push((piece, at));
                }
                pieces.push((at, at + found.len()));
                piece = at + found.len();
            }
            if run.end > piece {
                pieces.push((piece, run.end));
            }
            if run_rtl {
                pieces.reverse();
            }
            for (from, to) in pieces {
                let (shape, width) = if text[from..].starts_with('\t') {
                    (None, self.tab_advance(x))
                } else {
                    let shape =
                        TextShaper::new().shape(&text[from..to], self.font, direction(run_rtl));
                    let width = shape.width();
                    (Some(Arc::new(shape)), width)
                };
                runs.push(EditorRun {
                    x,
                    width,
                    rtl: run_rtl,
                    shape,
                    offsets: offsets[character(from)..=character(to)].to_vec(),
                });
                x += width;
            }
        }
        runs
    }
}

fn direction(rtl: bool) -> TextDirection {
    if rtl {
        TextDirection::Rtl
    } else {
        TextDirection::Ltr
    }
}

/// How a control lays out its text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EditorOptions {
    pub multiline: bool,
    pub wrap: bool,
    pub masked: bool,
    pub width: f32,
}

impl EditorLayout {
    pub fn new(doc: &Document, style: &ComputedStyle, text: &str, options: EditorOptions) -> Self {
        let font = doc.resolve_font(style_to_font_description(style));
        let metrics = font.font_metrics().copied().unwrap_or_default();
        let leading = if options.multiline {
            style.line_height.clone()
        } else {
            LineHeight::Normal
        };
        let line = div_text::used_line_height_metrics(&metrics, &leading, style.font_size);
        let space = TextShaper::new()
            .shape(" ", &font, TextDirection::Ltr)
            .width();
        let tab_interval = match style.tab_size {
            TabSize::Spaces(count) => count as f32 * space,
            TabSize::Length(length) => length,
        };
        let breaker = Breaker {
            style,
            font: &font,
            wrap: options.multiline && options.wrap,
            width: options.width,
            space,
            tab_interval: if tab_interval > 0.0 {
                tab_interval
            } else {
                space.max(1.0)
            },
        };
        let line_height = line.ascent + line.descent;
        let style_rtl = style.direction == Direction::Rtl;
        let mut layout = Self {
            lines: Vec::new(),
            line_height,
            baseline: line.ascent,
            font_ascent: metrics.int_ascent(),
            font_descent: metrics.int_descent(),
            width: options.width,
            overflow: (0.0, options.width),
            rtl: style_rtl,
            space,
            len: text.len(),
        };
        let mut indent = crate::length_resolver::resolve_length(
            &style.text_indent,
            LayoutUnit::from_f32(options.width),
            LayoutUnit::zero(),
            LayoutUnit::zero(),
        )
        .to_f32();
        let mut base = 0;
        for paragraph in if options.multiline {
            text.split('\n').collect()
        } else {
            vec![text]
        } {
            let shown = shown_text(paragraph, base, style, options.masked);
            let rtl = if style.unicode_bidi == UnicodeBidi::Plaintext {
                BidiParagraph::new(&shown.text, None)
                    .runs()
                    .first()
                    .is_some_and(|run| run.level % 2 == 1)
            } else {
                style_rtl
            };
            let bytes: Vec<usize> = shown
                .text
                .char_indices()
                .map(|(at, _)| at)
                .chain([shown.text.len()])
                .collect();
            let lines = breaker.lines(&shown, rtl, indent);
            let last = lines.len() - 1;
            for (number, (from, to)) in lines.into_iter().enumerate() {
                let line_text = &shown.text[bytes[from]..bytes[to]];
                let runs = breaker.runs(line_text, &shown.offsets[from..=to], rtl, 0.0);
                let width: f32 = runs.iter().map(|run| run.width).sum();
                // Hanging spaces take no part in alignment.
                let hanging: f32 = if breaker.wrap && number < last {
                    let kept = line_text.trim_end_matches([' ', '\t']).chars().count();
                    let edge = shown.offsets[from + kept];
                    runs.iter()
                        .map(|run| run.width - run.advance_to(run.index_of(edge.max(run.start()))))
                        .sum()
                } else {
                    0.0
                };
                // Lines are placed in layout units, so that a font whose
                // advances fall just short of a pixel still ends on it.
                let width = LayoutUnit::from_f32_ceil(width).to_f32();
                let first_indent = if number == 0 { indent } else { 0.0 };
                let free = options.width - (width - hanging) - first_indent;
                let align = match style.text_align {
                    TextAlign::Left => 0.0,
                    TextAlign::Right => free,
                    TextAlign::Center => free / 2.0,
                    TextAlign::End if rtl => 0.0,
                    TextAlign::End => free,
                    _ if rtl => free,
                    _ => 0.0,
                };
                // A line that overflows starts at its paragraph's start edge.
                let x = if free <= 0.0 {
                    if rtl {
                        free
                    } else {
                        first_indent
                    }
                } else if rtl {
                    align
                } else {
                    align + first_indent
                };
                let x = if rtl { x - hanging } else { x };
                let mut line = EditorLine {
                    start: shown.offsets[from],
                    end: shown.offsets[to],
                    hard_break: number == last && base + paragraph.len() < text.len(),
                    top: layout.lines.len() as f32 * line_height,
                    x,
                    width,
                    runs,
                };
                for run in &mut line.runs {
                    run.x += x;
                }
                let (left, right) = if rtl {
                    (x + hanging, x + width)
                } else {
                    (x, x + width - hanging)
                };
                layout.overflow.0 = layout.overflow.0.min(left);
                layout.overflow.1 = layout.overflow.1.max(right);
                layout.lines.push(line);
            }
            indent = 0.0;
            base += paragraph.len() + 1;
        }
        layout
    }

    /// The text's height.
    pub fn height(&self) -> f32 {
        self.lines.len() as f32 * self.line_height
    }

    /// The line a caret at `offset` is on. `upstream` picks the earlier line
    /// where a line wraps.
    pub fn line_at(&self, offset: usize, upstream: bool) -> usize {
        let next = self
            .lines
            .partition_point(|line| line.start <= offset)
            .saturating_sub(1);
        if upstream
            && next > 0
            && self.lines[next].start == offset
            && !self.lines[next - 1].hard_break
        {
            next - 1
        } else {
            next
        }
    }

    fn unclamped_caret_x(&self, line: &EditorLine, offset: usize) -> f32 {
        let line_edge = |start: bool| line.x + if start == self.rtl { line.width } else { 0.0 };
        if line.runs.is_empty() || offset <= line.start {
            return line_edge(true);
        }
        if offset >= line.end {
            return line_edge(false);
        }
        // Between two runs, the one that follows the paragraph's direction
        // places the caret.
        let after = line
            .runs
            .iter()
            .find(|run| run.start() <= offset && offset < run.end());
        let before = line.runs.iter().find(|run| run.end() == offset);
        match (before, after) {
            (Some(before), Some(after)) if after.rtl != self.rtl && before.rtl == self.rtl => {
                before.edge(before.index_of(offset))
            }
            (_, Some(after)) => after.edge(after.index_of(offset)),
            (Some(before), None) => before.edge(before.index_of(offset)),
            (None, None) => line_edge(false),
        }
    }

    /// The caret's box for `offset`, `width` wide.
    pub fn caret_rect(&self, offset: usize, upstream: bool, width: f32) -> EditorRect {
        let line = &self.lines[self.line_at(offset, upstream)];
        let right = self.overflow.1 - width;
        EditorRect {
            x: LayoutUnit::from_f32_round(self.unclamped_caret_x(line, offset))
                .to_f32()
                .min(right)
                .max(self.overflow.0),
            y: line.top + self.baseline - self.font_ascent,
            width,
            height: self.font_ascent + self.font_descent,
        }
    }

    /// The boxes a selection from `start` to `end` covers. A selected newline
    /// is as wide as a space.
    pub fn selection_rects(&self, start: usize, end: usize) -> Vec<EditorRect> {
        let mut rects: Vec<EditorRect> = Vec::new();
        let mut push = |x: f32, y: f32, width: f32| {
            if width <= 0.0 {
                return;
            }
            match rects.last_mut() {
                Some(last) if last.y == y && (last.x + last.width - x).abs() < 0.01 => {
                    last.width += width
                }
                _ => rects.push(EditorRect {
                    x,
                    y,
                    width,
                    height: self.line_height,
                }),
            }
        };
        for line in &self.lines {
            if line.end < start || line.start >= end && !(line.start == end && line.end < end) {
                continue;
            }
            let newline = line.hard_break && start <= line.end && line.end < end;
            if newline && self.rtl {
                push(line.x - self.space, line.top, self.space);
            }
            for run in &line.runs {
                let from = start.max(run.start());
                let to = end.min(run.end());
                if from >= to {
                    continue;
                }
                let (a, b) = (run.edge(run.index_of(from)), run.edge(run.index_of(to)));
                push(a.min(b), line.top, (b - a).abs());
            }
            if newline && !self.rtl {
                push(line.x + line.width, line.top, self.space);
            }
        }
        rects
    }

    /// The boxes of the letters from `start` to `end`, as high as the font.
    pub fn composition_rects(&self, start: usize, end: usize) -> Vec<EditorRect> {
        let mut rects = self.selection_rects(start, end);
        for rect in &mut rects {
            rect.y += self.baseline - self.font_ascent;
            rect.height = self.font_ascent + self.font_descent;
        }
        rects
    }

    /// The offset nearest to `x` on a line, and whether the caret belongs to
    /// that line's end rather than the next line's start.
    pub fn offset_on_line(&self, line: usize, x: f32) -> (usize, bool) {
        let entry = &self.lines[line];
        let wraps = !entry.hard_break && line + 1 < self.lines.len();
        let offset = if entry.runs.is_empty() {
            entry.start
        } else if x <= entry.x {
            if self.rtl {
                entry.end
            } else {
                entry.start
            }
        } else if x >= entry.x + entry.width {
            if self.rtl {
                entry.start
            } else {
                entry.end
            }
        } else {
            let run = entry
                .runs
                .iter()
                .find(|run| x < run.x + run.width)
                .unwrap_or_else(|| &entry.runs[entry.runs.len() - 1]);
            let mut nearest = (f32::INFINITY, run.start());
            for index in 0..run.offsets.len() {
                let distance = (run.edge(index) - x).abs();
                // Halfway between two boundaries is the one on the right.
                let closer = distance < nearest.0 || distance == nearest.0 && !run.rtl;
                if closer {
                    nearest = (distance, run.offsets[index]);
                }
            }
            nearest.1
        };
        (offset, wraps && offset == entry.end)
    }

    /// The offset where a line starts or ends for the Home and End keys, and
    /// whether it belongs to that line's end rather than the next line's start.
    pub fn line_edge(&self, line: usize, end: bool) -> (usize, bool) {
        let entry = &self.lines[line];
        if end {
            let wraps = !entry.hard_break && line + 1 < self.lines.len();
            (entry.end, wraps)
        } else {
            (entry.start, false)
        }
    }

    /// The offset under a point.
    pub fn offset_at(&self, x: f32, y: f32) -> (usize, bool) {
        let line = ((y / self.line_height).floor().max(0.0) as usize).min(self.lines.len() - 1);
        self.offset_on_line(line, x)
    }

    /// Length of the text this lays out.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether the control shows no text.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

/// A control's editor and where it sits in the control's border box.
#[derive(Debug, Clone)]
pub struct TextControlEditor {
    pub layout: Arc<EditorLayout>,
    /// The editor's top-left corner before scrolling.
    pub origin: (f32, f32),
    /// Left, top, right and bottom of what scrolls into view.
    pub viewport: (f32, f32, f32, f32),
    pub multiline: bool,
}

thread_local! {
    static RECENT: RefCell<Vec<(Key, Arc<EditorLayout>)>> = const { RefCell::new(Vec::new()) };
}
const RECENT_LAYOUTS: usize = 16;

/// A font collection at one generation. Weak: the collection's address can't
/// go to another one while a key names it.
struct FontsKey(Weak<FontCollection>, u64);

impl PartialEq for FontsKey {
    fn eq(&self, other: &Self) -> bool {
        Weak::ptr_eq(&self.0, &other.0) && self.1 == other.1
    }
}

#[derive(PartialEq)]
struct Key {
    text: String,
    options: EditorOptions,
    fonts: FontsKey,
    style: ComputedStyle,
}

fn cached_layout(
    doc: &Document,
    style: &ComputedStyle,
    text: &str,
    options: EditorOptions,
) -> Arc<EditorLayout> {
    let fonts = doc.font_collection();
    let fonts = FontsKey(Arc::downgrade(fonts), fonts.generation());
    let known = RECENT.with(|recent| {
        let mut recent = recent.borrow_mut();
        let at = recent.iter().position(|(key, _)| {
            key.options == options && key.fonts == fonts && key.text == text && key.style == *style
        })?;
        let entry = recent.remove(at);
        recent.push(entry);
        recent.last().map(|(_, layout)| Arc::clone(layout))
    });
    if let Some(layout) = known {
        return layout;
    }
    let layout = Arc::new(EditorLayout::new(doc, style, text, options));
    RECENT.with(|recent| {
        let mut recent = recent.borrow_mut();
        if recent.len() == RECENT_LAYOUTS {
            recent.remove(0);
        }
        recent.push((
            Key {
                text: text.to_owned(),
                options,
                fonts,
                style: style.clone(),
            },
            Arc::clone(&layout),
        ));
    });
    layout
}

/// The value a control shows: the live one, else a textarea's text children.
pub fn text_control_value(doc: &Document, node: NodeId) -> &str {
    if doc.node(node).form_control == Some(FormControlRole::TextArea) {
        return doc.node(node).textarea_value.as_deref().unwrap_or_default();
    }
    doc.attribute(node, "value").unwrap_or_default()
}

/// The style of the live value, retaining the control font's fractional advances.
pub fn text_control_style(doc: &Document, node: NodeId) -> ComputedStyle {
    doc.node(node).style.clone()
}

/// Whether a textarea's lines wrap at its edge: neither its `wrap` attribute
/// nor its own `white-space` keeps them whole.
pub(crate) fn textarea_wraps(doc: &Document, node: NodeId) -> bool {
    let keeps_lines = matches!(
        doc.node(node).style.white_space,
        WhiteSpace::Pre | WhiteSpace::Nowrap
    );
    !keeps_lines
        && !doc
            .attribute(node, "wrap")
            .is_some_and(|wrap| wrap.eq_ignore_ascii_case("off"))
}

/// Whether a control hides its value behind bullets.
pub fn text_control_masked(doc: &Document, node: NodeId) -> bool {
    doc.node(node).form_control == Some(FormControlRole::TextInput)
        && doc
            .attribute(node, "type")
            .is_some_and(|kind| kind.eq_ignore_ascii_case("password"))
}

/// The editor of a control's live value: the one a caret and a selection
/// belong to, even while a placeholder shows. `None` if the fragment is not a
/// text control.
pub fn value_editor(doc: &Document, fragment: &Fragment) -> Option<TextControlEditor> {
    text_control_editor(
        doc,
        fragment,
        text_control_value(doc, fragment.node_id),
        &text_control_style(doc, fragment.node_id),
        text_control_masked(doc, fragment.node_id),
    )
}

/// Lay out `text` in the control `fragment`, as its value or placeholder.
/// `None` if the fragment is not a text control.
pub fn text_control_editor(
    doc: &Document,
    fragment: &Fragment,
    text: &str,
    style: &ComputedStyle,
    masked: bool,
) -> Option<TextControlEditor> {
    let node = doc.node(fragment.node_id);
    let multiline = match node.form_control? {
        FormControlRole::TextArea => true,
        FormControlRole::TextInput => false,
        _ => return None,
    };
    let border = fragment.border;
    let padding = fragment.padding;
    let gutters = fragment
        .element_scrollbars
        .map(|bars| bars.insets)
        .unwrap_or_default();
    let left = (border.left + gutters.left + padding.left).to_f32();
    let top = (border.top + gutters.top + padding.top).to_f32();
    let right = (fragment.size.width - border.right - gutters.right).to_f32();
    let bottom = (fragment.size.height - border.bottom - gutters.bottom).to_f32();
    let spin = crate::spin_button::spin_button_width(doc, fragment.node_id);
    let rtl = style.direction == div_style::Direction::Rtl;
    let left = if rtl { left + spin } else { left };
    let content_right = right - padding.right.to_f32() - if rtl { 0.0 } else { spin };
    let content_bottom = bottom - padding.bottom.to_f32();
    let options = EditorOptions {
        multiline,
        wrap: textarea_wraps(doc, fragment.node_id),
        masked,
        width: (content_right - left).max(0.0),
    };
    let layout = cached_layout(doc, style, text, options);
    if multiline {
        return Some(TextControlEditor {
            layout,
            origin: (left, top),
            viewport: (
                (border.left + gutters.left).to_f32(),
                (border.top + gutters.top).to_f32(),
                right,
                bottom,
            ),
            multiline,
        });
    }
    let line_top = top + single_line_top(doc, style, content_bottom - top);
    let line_bottom = line_top + layout.line_height;
    Some(TextControlEditor {
        layout,
        origin: (left, line_top),
        viewport: (left, line_top, content_right, line_bottom),
        multiline,
    })
}

/// Where the letters of a single-line control start in its content box, as
/// high as `height`. The line is centred, whichever is taller, and as high as
/// `line-height` says, but not lower than the font. In a box that is no taller
/// than the line, the space that `line-height` adds goes around the letters in
/// whole pixels (`composition-underline-v1`, `input` at 1.25). In a taller box
/// the letters stand exactly in the middle (`input-loose` there, and the fields
/// of `touch-and-caret-v1`).
pub(crate) fn single_line_top(doc: &Document, style: &ComputedStyle, height: f32) -> f32 {
    let font = doc.resolve_font(style_to_font_description(style));
    let metrics = font.font_metrics().copied().unwrap_or_default();
    let of = |leading| div_text::used_line_height_metrics(&metrics, leading, style.font_size);
    let font_line = of(&LineHeight::Normal);
    let line = of(&style.line_height);
    let (own, used) = (
        font_line.ascent + font_line.descent,
        line.ascent + line.descent,
    );
    if used <= own || used < height {
        return (height - own) / 2.0;
    }
    (height - used) / 2.0 + line.ascent - font_line.ascent
}

/// How far a single-line control scrolls: its text beyond the left and the
/// right edge. `None` for any other box.
pub fn line_scroll_range(doc: &Document, fragment: &Fragment) -> Option<(f32, f32)> {
    if doc.node(fragment.node_id).form_control != Some(FormControlRole::TextInput) {
        return None;
    }
    let layout = value_editor(doc, fragment)?.layout;
    let (left, right) = layout.overflow;
    Some((left.min(0.0), (right - layout.width).max(0.0)))
}

/// The scrollable text of a textarea, relative to its editor: left, right and
/// height, from the lines laid out at the width its scrollbars leave.
pub(crate) fn textarea_extent(doc: &Document, fragment: &Fragment) -> Option<(f32, f32, f32)> {
    let node = doc.node(fragment.node_id);
    if node.form_control != Some(FormControlRole::TextArea) {
        return None;
    }
    let editor = value_editor(doc, fragment)?;
    let (left, right) = editor.layout.overflow;
    Some((left, right, editor.layout.height()))
}

#[cfg(test)]
mod fonts_key_tests {
    use super::*;

    /// A document's collection goes when the document does. The next one
    /// often gets its address, at the same generation.
    #[test]
    fn a_kept_key_never_matches_a_later_collection() {
        let mut kept: Vec<FontsKey> = Vec::new();
        for _ in 0..64 {
            let fonts = FontCollection::system();
            let key = FontsKey(Arc::downgrade(&fonts), fonts.generation());
            assert!(!kept.contains(&key));
            assert!(key == FontsKey(Arc::downgrade(&fonts), fonts.generation()));
            kept.push(key);
        }
    }
}
