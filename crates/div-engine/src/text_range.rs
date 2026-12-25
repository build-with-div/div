//! Where the characters of laid-out text are, and which character is at a
//! point: a range's client rectangles and the caret position from a point
//! (CSSOM View, sections 8 and 5).
//!
//! Offsets are UTF-8 byte offsets into a text node's data, as everywhere in
//! Div. Layout keeps the text it shaped, after white space processing; the
//! two are lined up here character by character.

use crate::{Engine, EngineError, NodeHandle};
use crate::hit_geometry::WorldTransform;
use div_compositor::SceneRect;
use div_dom::{Document, ElementTag, NodeId};
use div_layout::Fragment;
use div_style::{ComputedStyle, TabSize, WhiteSpace};

/// One text fragment, in the coordinates of its own top-left corner.
struct TextRun<'a> {
    node: NodeId,
    fragment: &'a Fragment,
    world: WorldTransform,
    /// The run's left edge in its line, for tab stops.
    line_left: f32,
}

fn is_space(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\n' | '\r' | '\u{c}')
}

/// Collect the text fragments below `fragment` in layout order.
fn collect<'a>(
    document: &Document,
    fragment: &'a Fragment,
    parent: WorldTransform,
    parent_left: f32,
    out: &mut Vec<TextRun<'a>>,
) {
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
    let is_text =
        !fragment.node_id.is_none() && document.node(fragment.node_id).tag == ElementTag::Text;
    let left = parent_left + fragment.offset.left.to_f32();
    if is_text && fragment.shape_result.is_some() && fragment.text_content.is_some() {
        out.push(TextRun {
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
        collect(document, child, world, child_left, out);
    }
}

/// The spaces layout put in place of a tab that starts at `x` in its line.
fn tab_spaces(style: &ComputedStyle, x: f32, space: f32) -> usize {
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
        let position =
            |index: usize| shape.map_or(0.0, |shape| shape.x_position_for_offset(index));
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
            let preserves = !matches!(
                style.white_space,
                WhiteSpace::Normal | WhiteSpace::Nowrap
            );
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

    fn character_at(&self, x: f32) -> usize {
        let Some(shape) = self.fragment.shape_result.as_deref() else {
            return 0;
        };
        shape.offset_for_x_position(if shape.direction.is_rtl() {
            shape.width - x
        } else {
            x
        })
    }

    fn rect(&self, from: f32, to: f32) -> SceneRect {
        self.world
            .then(WorldTransform::translate(from.min(to) as f64, 0.0))
            .map_rect((to - from).abs(), self.fragment.size.height.to_f32())
    }
}

/// The first character of a run at or after a source offset.
fn character_index(offsets: &[usize], offset: usize) -> usize {
    offsets.partition_point(|&start| start < offset)
}

impl Engine {
    /// The client rectangles of the text between two byte offsets of a text
    /// node, one for each run of text on each line, in CSS pixels. Equal
    /// offsets give one empty rectangle: where a caret there stands.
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
        let Some(root) = self.latest_fragment.clone() else {
            return Ok(Vec::new());
        };
        let mut runs = Vec::new();
        collect(&self.document, &root, WorldTransform::IDENTITY, 0.0, &mut runs);
        runs.retain(|run| run.node == node);
        let offsets = source_offsets(&self.document, &data, &runs);
        let mut rects = Vec::new();
        if start == end {
            // The run that holds the offset, or the last one that ends there.
            let holds = runs.iter().zip(&offsets).find(|(_, offsets)| {
                offsets[0] <= start && start < offsets[offsets.len() - 1]
            });
            let ends = || {
                runs.iter()
                    .zip(&offsets)
                    .rev()
                    .find(|(_, offsets)| offsets[offsets.len() - 1] <= start)
            };
            if let Some((run, offsets)) = holds.or_else(ends).or(runs.iter().zip(&offsets).next())
            {
                let x = run.x(character_index(offsets, start).min(offsets.len() - 1));
                rects.push(run.rect(x, x));
            }
        } else {
            for (run, offsets) in runs.iter().zip(&offsets) {
                let last = offsets.len() - 1;
                let from = character_index(&offsets[..last], start);
                let to = character_index(&offsets[..last], end);
                if from < to {
                    rects.push(run.rect(run.x(from), run.x(to)));
                }
            }
        }
        Ok(rects.into_iter().map(|rect| self.css_rect(rect)).collect())
    }

    /// The text node and byte offset of the caret position nearest to a point
    /// in the viewport, in CSS pixels: on the line at the point's height, or
    /// the nearest line, the nearest edge between two characters. `None` if
    /// the point is outside every element or its element shows no text.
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
        let Some(root) = self.latest_fragment.clone() else {
            return Ok(None);
        };
        let mut runs = Vec::new();
        collect(&self.document, &root, WorldTransform::IDENTITY, 0.0, &mut runs);
        runs.retain(|run| {
            let mut node = run.node;
            while !node.is_none() && node != hit {
                node = self.document.node(node).parent;
            }
            node == hit
        });
        let distance = |low: f32, high: f32, at: f32| (low - at).max(at - high).max(0.0);
        let mut best: Option<(f32, f32, usize, f32)> = None;
        for (index, run) in runs.iter().enumerate() {
            let Some(inverse) = run.world.inverse() else {
                continue;
            };
            let (local_x, local_y) = inverse.project_point(x, y);
            let down = distance(0.0, run.fragment.size.height.to_f32(), local_y);
            let across = distance(0.0, run.width(), local_x);
            if best.is_none_or(|(best_down, best_across, ..)| {
                (down, across) < (best_down, best_across)
            }) {
                best = Some((down, across, index, local_x));
            }
        }
        let Some((_, _, index, local_x)) = best else {
            return Ok(None);
        };
        let node = runs[index].node;
        let character = runs[index].character_at(local_x);
        let before = runs[..index].iter().filter(|run| run.node == node).count();
        runs.retain(|run| run.node == node);
        let Some(&slot) = self.node_slots.get(&node) else {
            return Ok(None);
        };
        let handle = self.handle_for_slot(slot);
        let data = self.text_data(handle)?;
        let offsets = source_offsets(&self.document, data, &runs);
        Ok(Some((handle, offsets[before][character.min(offsets[before].len() - 1)])))
    }
}
