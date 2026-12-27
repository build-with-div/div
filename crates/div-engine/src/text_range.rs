//! Where the characters of laid-out text are, and which character is at a
//! point: a range's client rectangles and the caret position from a point
//! (CSSOM View, sections 8 and 5).
//!
//! Offsets are UTF-8 byte offsets into a text node's data, as everywhere in
//! Div. Layout keeps the text it shaped, after white space processing; the
//! two are lined up here character by character.

use crate::hit_geometry::WorldTransform;
use crate::page_text::PageText;
use crate::{Engine, EngineError, NodeHandle};
use div_compositor::SceneRect;
use div_dom::{Document, ElementTag, NodeId};
use div_layout::{Fragment, FragmentKind};
use div_style::{ComputedStyle, TabSize, WhiteSpace};
use div_text::FontDescription;

/// One text fragment, in the coordinates of its own top-left corner.
struct TextRun<'a> {
    node: NodeId,
    fragment: &'a Fragment,
    world: WorldTransform,
    /// The run's left edge in its line, for tab stops.
    line_left: f32,
    /// The top and height of the run's box, from the fragment's top edge.
    top: f32,
    height: f32,
}

/// The box of a run of text is its font's ascent and descent, each rounded to
/// a whole pixel, around the baseline. The fragment keeps the fractions.
fn text_box(document: &Document, fragment: &Fragment) -> (f32, f32) {
    let style = &document.node(fragment.node_id).style;
    let font = document.resolve_font(FontDescription::from_computed_style(style));
    match font.font_metrics() {
        Some(metrics) => {
            let ascent = metrics.int_ascent();
            (
                fragment.baseline_offset - ascent,
                ascent + metrics.int_descent(),
            )
        }
        None => (0.0, fragment.size.height.to_f32()),
    }
}

fn is_space(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\n' | '\r' | '\u{c}')
}

/// Collect the fragments of a text node below `fragment` in layout order.
/// `path` holds the node and its ancestors: another element's fragment has
/// none of them.
fn collect<'a>(
    document: &Document,
    path: &[NodeId],
    fragment: &'a Fragment,
    parent: WorldTransform,
    parent_left: f32,
    out: &mut Vec<TextRun<'a>>,
) {
    let is_text =
        !fragment.node_id.is_none() && document.node(fragment.node_id).tag == ElementTag::Text;
    // The box around a run of text in a flex or grid container has the node of
    // one text of the run, and can hold others.
    let anonymous_item = is_text && fragment.kind != FragmentKind::Text;
    if !fragment.node_id.is_none() && !anonymous_item && !path.contains(&fragment.node_id) {
        return;
    }
    let mut world = parent;
    for ancestor in &fragment.promoted_transform_ancestors {
        world = world
            .then(WorldTransform(
                div_layout::promoted_ancestor_applied_transform(document, ancestor),
            ))
            .flattened();
    }
    world = world.then(WorldTransform::translate(
        fragment.offset.left.to_f64(),
        fragment.offset.top.to_f64(),
    ));
    let left = parent_left + fragment.offset.left.to_f32();
    if is_text && fragment.shape_result.is_some() && fragment.text_content.is_some() {
        let (top, height) = text_box(document, fragment);
        out.push(TextRun {
            top,
            height,
            node: fragment.node_id,
            fragment,
            world,
            line_left: left,
        });
        return;
    }
    let owns_box = fragment.owns_authored_projection_box() && !is_text;
    let mut child_left = left;
    if owns_box {
        let style = &document.node(fragment.node_id).style;
        if style.has_transform() {
            let resolved = fragment
                .resolved_transform
                .unwrap_or_else(|| div_layout::resolved_fragment_transform(fragment, style));
            world = world.then(WorldTransform(resolved.local_applied));
        }
        world = world.flattened();
        if style.display.is_block_level() {
            child_left = -(fragment.border.left + fragment.padding.left).to_f32();
        }
    }
    if fragment.owns_scroll_box() {
        let node = document.node(fragment.node_id);
        world = world.then(WorldTransform::translate(
            -node.scroll_left as f64,
            -node.scroll_top as f64,
        ));
    }
    for child in &fragment.children {
        collect(document, path, child, world, child_left, out);
    }
}

/// The spaces layout put in place of a tab that starts at `x` in its line.
pub(crate) fn tab_spaces(style: &ComputedStyle, x: f32, space: f32) -> usize {
    let space = if space > 0.0 { space } else { 1.0 };
    let interval = match style.tab_size {
        TabSize::Spaces(count) => count.max(1) as f32 * space,
        TabSize::Length(length) if length > 0.0 => length,
        TabSize::Length(_) => 8.0 * space,
    };
    let mut width = ((x / interval).floor() + 1.0) * interval - x;
    if width < space {
        width += interval;
    }
    (width / space).round().max(1.0) as usize
}

/// For each run, the byte offset in `data` of every character it shows and
/// then the offset after its last one.
fn source_offsets(document: &Document, data: &str, runs: &[TextRun]) -> Vec<Vec<usize>> {
    let source: Vec<(usize, char)> = data.char_indices().collect();
    let offset = |index: usize| source.get(index).map_or(data.len(), |(offset, _)| *offset);
    let mut next = 0;
    let mut result = Vec::with_capacity(runs.len());
    for run in runs {
        let text = run.fragment.text_content.as_deref().unwrap_or_default();
        let shaped: Vec<char> = text.chars().collect();
        let shape = run.fragment.shape_result.as_deref();
        let position = |index: usize| shape.map_or(0.0, |shape| shape.x_position_for_offset(index));
        let style = &document.node(run.node).style;
        let mut offsets = Vec::with_capacity(shaped.len() + 1);
        let mut end = offset(next);
        let mut index = 0;
        while index < shaped.len() {
            let shown = shaped[index];
            // White space that layout removed before this character: the rest
            // of a collapsed run, a line's end, or a newline that broke it.
            let found = if is_space(shown) {
                (next..source.len()).find(|&at| is_space(source[at].1) && source[at].1 != '\r')
            } else {
                (next..source.len()).find(|&at| !is_space(source[at].1))
            };
            let Some(mut at) = found else {
                offsets.push(end);
                index += 1;
                continue;
            };
            // A preserved newline ends a line and is never shown as a space.
            let preserves = !matches!(style.white_space, WhiteSpace::Normal | WhiteSpace::Nowrap);
            while preserves && shown == ' ' && source[at].1 == '\n' && at + 1 < source.len() {
                at += 1;
            }
            let mut count = 1;
            let spaces_stay = matches!(
                style.white_space,
                WhiteSpace::Pre | WhiteSpace::PreWrap | WhiteSpace::BreakSpaces
            );
            if source[at].1 == '\t' && spaces_stay && shown == ' ' {
                let space = position(index + 1) - position(index);
                count = tab_spaces(style, run.line_left + position(index), space);
            }
            for _ in 0..count.min(shaped.len() - index) {
                offsets.push(offset(at));
                index += 1;
            }
            next = at + 1;
            end = offset(next);
        }
        offsets.push(end);
        result.push(offsets);
    }
    result
}

impl TextRun<'_> {
    fn width(&self) -> f32 {
        self.fragment
            .shape_result
            .as_deref()
            .map_or(0.0, |shape| shape.width)
    }

    /// The distance of a character's starting edge from the run's left edge.
    fn x(&self, character: usize) -> f32 {
        let Some(shape) = self.fragment.shape_result.as_deref() else {
            return 0.0;
        };
        let x = shape.x_position_for_offset(character);
        if shape.direction.is_rtl() {
            shape.width - x
        } else {
            x
        }
    }

    /// Where a piece begins, and a character's distance from there. A piece
    /// begins at a whole 64th of a pixel, as the one before it is as wide as
    /// its text rounded up to one.
    fn within(&self, piece: &Piece, character: usize) -> (f32, f32) {
        let start = self.x(piece.from);
        let rtl = self
            .fragment
            .shape_result
            .as_deref()
            .is_some_and(|shape| shape.direction.is_rtl());
        if rtl {
            (0.0, self.x(character))
        } else {
            ((start * 64.0).ceil() / 64.0, self.x(character) - start)
        }
    }

    /// Where a caret before a character stands, at the 64th of a pixel at or
    /// left of its edge.
    fn caret(&self, piece: &Piece, character: usize) -> SceneRect {
        let (start, x) = self.within(piece, character);
        let x = start + (x * 64.0).floor() / 64.0;
        self.rect(x, x)
    }

    /// The box around the characters from one to another, out to whole 64ths
    /// of a pixel.
    fn span(&self, piece: &Piece, from: usize, to: usize) -> SceneRect {
        let (start, from) = self.within(piece, from);
        let (_, to) = self.within(piece, to);
        self.rect(
            start + (from.min(to) * 64.0).floor() / 64.0,
            start + (from.max(to) * 64.0).ceil() / 64.0,
        )
    }

    fn rect(&self, from: f32, to: f32) -> SceneRect {
        self.world
            .then(WorldTransform::translate(
                from.min(to) as f64,
                self.top as f64,
            ))
            .map_rect((to - from).abs(), self.height)
    }
}

/// Characters of a run that a range reports as one box: a range has a box for
/// each tab stop's tabs and for the text between them.
struct Piece {
    run: usize,
    from: usize,
    to: usize,
    /// The preserved line break after the run. It has no width.
    line_break: bool,
}

fn pieces(document: &Document, data: &str, runs: &[TextRun], offsets: &[Vec<usize>]) -> Vec<Piece> {
    let mut pieces = Vec::new();
    for (index, (run, offsets)) in runs.iter().zip(offsets).enumerate() {
        let last = offsets.len() - 1;
        let preserves = !matches!(
            document.node(run.node).style.white_space,
            WhiteSpace::Normal | WhiteSpace::Nowrap
        );
        let is_tab = |at: usize| preserves && data[offsets[at]..].starts_with('\t');
        let mut from = 0;
        for at in 1..=last {
            if at == last || is_tab(at) != is_tab(at - 1) {
                pieces.push(Piece {
                    run: index,
                    from,
                    to: at,
                    line_break: false,
                });
                from = at;
            }
        }
        if preserves && data[offsets[last]..].starts_with('\n') {
            pieces.push(Piece {
                run: index,
                from: last,
                to: last,
                line_break: true,
            });
        }
    }
    pieces
}

/// The first character of a run at or after a source offset.
fn character_index(offsets: &[usize], offset: usize) -> usize {
    offsets.partition_point(|&start| start < offset)
}

impl Engine {
    /// The client rectangles of the text between two byte offsets of a text
    /// node, one for each run of text on each line, in CSS pixels. Equal
    /// offsets give empty rectangles where a caret there stands: two if one
    /// run ends and another begins there.
    ///
    /// A text node without layout gives no rectangles.
    pub fn text_range_rects(
        &mut self,
        handle: NodeHandle,
        start: usize,
        end: usize,
    ) -> Result<Vec<SceneRect>, EngineError> {
        let data = self.text_data(handle)?.to_owned();
        if start > end || !data.is_char_boundary(start) || !data.is_char_boundary(end) {
            return Err(EngineError::InvalidInput(
                "a text range is two ordered character boundaries of the text",
            ));
        }
        let node = self.resolve(handle)?;
        self.update()?;
        let Some(root) = self.layout_of(node).cloned() else {
            return Ok(Vec::new());
        };
        let mut runs = Vec::new();
        let mut path = vec![node];
        while let Some(&last) = path.last() {
            let parent = self.document.node(last).parent;
            if parent.is_none() {
                break;
            }
            path.push(parent);
        }
        collect(
            &self.document,
            &path,
            &root,
            self.layout_world(node),
            0.0,
            &mut runs,
        );
        let offsets = source_offsets(&self.document, &data, &runs);
        let pieces = pieces(&self.document, &data, &runs, &offsets);
        let mut rects = Vec::new();
        if start == end {
            // Each piece that starts, holds or ends at the offset. A line
            // break has no place of its own: the lines around it do.
            for piece in pieces.iter().filter(|piece| !piece.line_break) {
                let offsets = &offsets[piece.run];
                if offsets[piece.from] <= start && start <= offsets[piece.to] {
                    let at = character_index(offsets, start).min(piece.to);
                    rects.push(runs[piece.run].caret(piece, at));
                }
            }
            if rects.is_empty() {
                // White space that layout removed is where the text after it
                // begins, or where the last text ends.
                let after = pieces
                    .iter()
                    .find(|piece| offsets[piece.run][piece.from] >= start)
                    .map(|piece| (piece, piece.from));
                let last = pieces.last().map(|piece| (piece, piece.to));
                if let Some((piece, at)) = after.or(last) {
                    rects.push(runs[piece.run].caret(piece, at));
                }
            }
        } else {
            for piece in &pieces {
                let (run, offsets) = (&runs[piece.run], &offsets[piece.run]);
                if piece.line_break {
                    if start <= offsets[piece.to] && offsets[piece.to] < end {
                        let end = (run.width() * 64.0).ceil() / 64.0;
                        rects.push(run.rect(end, end));
                    }
                    continue;
                }
                let from = character_index(&offsets[..piece.to], start).max(piece.from);
                let to = character_index(&offsets[..piece.to], end).max(piece.from);
                if from < to {
                    rects.push(run.span(piece, from, to));
                }
            }
            if rects.is_empty() {
                // Only a space that a line's end took: beside it on both lines.
                for piece in pieces.iter().filter(|piece| !piece.line_break) {
                    let (run, offsets) = (&runs[piece.run], &offsets[piece.run]);
                    if offsets[piece.to] == start {
                        rects.push(run.caret(piece, piece.to));
                    } else if offsets[piece.from] == end {
                        rects.push(run.caret(piece, piece.from));
                    }
                }
            }
            if rects.is_empty() {
                return self.text_range_rects(handle, start, start);
            }
        }
        Ok(rects.into_iter().map(|rect| self.css_rect(rect)).collect())
    }

    /// The text node and byte offset of the caret position nearest to a point
    /// in the viewport, in CSS pixels: on the line at the point's height, the
    /// nearest edge between two characters. Above the text of the element the
    /// point is on it is where the text begins, and below where it ends.
    /// `None` if the point is outside every element or the page has no text.
    pub fn caret_position_from_point(
        &mut self,
        x: f32,
        y: f32,
    ) -> Result<Option<(NodeHandle, usize)>, EngineError> {
        let Some(hit) = self.hit_test(x, y)? else {
            return Ok(None);
        };
        let hit = self.resolve(hit)?;
        let (x, y) = self.device_point(x, y);
        let place = PageText::build(self).and_then(|page| {
            let (gap, item) = page.gap_at(Some(hit), x, y)?;
            // At the end of a run the place is in that run, not in the next.
            if gap <= item {
                page.start_place(gap)
            } else {
                page.end_place(gap)
            }
        });
        Ok(place.and_then(|(node, offset)| {
            let slot = *self.node_slots.get(&node)?;
            Some((self.handle_for_slot(slot), offset))
        }))
    }
}
