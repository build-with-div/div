//! Where layout put the page's text: every text fragment with its line box
//! and its place in the viewport.

use crate::hit_geometry::WorldTransform;
use div_compositor::SceneRect;
use div_dom::{Document, ElementTag, NodeId};
use div_layout::{Fragment, FragmentKind, TextRunOrientation};
use div_style::{ComputedStyle, Visibility};
use std::collections::HashMap;

/// One laid-out piece of a text node, or an empty block.
pub(crate) struct Run {
    pub node: NodeId,
    pub text_start: usize,
    /// Its items in the page's text, `first..last`.
    pub first: usize,
    pub last: usize,
    /// Runs with the same number are in one line box.
    pub line: usize,
    /// Its own width and its line box's height, in device pixels of the
    /// viewport.
    pub bounds: SceneRect,
    /// Not cut away by a scroller or another clip.
    pub visible: bool,
    pub piece: Option<Piece>,
}

/// The geometry of a text fragment.
pub(crate) struct Piece {
    shape: std::sync::Arc<div_text::shaping::ShapeResult>,
    orientation: TextRunOrientation,
    /// From the fragment's top left corner to the viewport's device pixels.
    world: WorldTransform,
    size: (f32, f32),
    baseline: f32,
    /// The line box: left, top, right and bottom, from the same corner.
    line: [f32; 4],
    pub characters: usize,
}

/// A text fragment as the walk of the layout finds it.
pub(crate) struct Found {
    pub text_start: usize,
    pub text: String,
    pub line: usize,
    pub visible: bool,
    pub piece: Piece,
}

#[derive(Clone, Copy)]
pub(crate) struct Line {
    id: usize,
    /// In the coordinates of the fragment whose children are walked.
    rect: [f32; 4],
}

pub(crate) struct Collector<'a> {
    document: &'a Document,
    pub found: HashMap<NodeId, Vec<Found>>,
    pub lines: usize,
}

fn intersection(a: SceneRect, b: SceneRect) -> SceneRect {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    SceneRect {
        x,
        y,
        width: ((a.x + a.width).min(b.x + b.width) - x).max(0.0),
        height: ((a.y + a.height).min(b.y + b.height) - y).max(0.0),
    }
}

impl<'a> Collector<'a> {
    pub fn new(document: &'a Document) -> Self {
        Self {
            document,
            found: HashMap::new(),
            lines: 0,
        }
    }

    fn new_line(&mut self, size: (f32, f32)) -> Line {
        self.lines += 1;
        Line {
            id: self.lines,
            rect: [0.0, 0.0, size.0, size.1],
        }
    }

    pub fn walk(
        &mut self,
        fragment: &Fragment,
        parent: WorldTransform,
        line: Option<Line>,
        clip: Option<SceneRect>,
    ) {
        let document = self.document;
        let mut world = parent;
        for ancestor in &fragment.promoted_transform_ancestors {
            let transform = div_layout::promoted_ancestor_applied_transform(document, ancestor);
            world = world.then(WorldTransform(transform)).flattened();
        }
        let (left, top) = (fragment.offset.left.to_f32(), fragment.offset.top.to_f32());
        world = world.then(WorldTransform::translate(left.into(), top.into()));
        let size = (fragment.size.width.to_f32(), fragment.size.height.to_f32());
        let line = line.map(|Line { id, rect }| Line {
            id,
            rect: [rect[0] - left, rect[1] - top, rect[2] - left, rect[3] - top],
        });
        if fragment.kind == FragmentKind::Text {
            self.text(fragment, world, line, clip);
            return;
        }
        let node = (!fragment.node_id.is_none()).then(|| document.node(fragment.node_id));
        let owns_box = fragment.owns_authored_projection_box()
            && node.is_some_and(|node| node.tag != ElementTag::Text);
        if let Some(node) = node.filter(|_| owns_box) {
            if node.style.has_transform() {
                let resolved = fragment.resolved_transform.unwrap_or_else(|| {
                    div_layout::resolved_fragment_transform(fragment, &node.style)
                });
                world = world.then(WorldTransform(resolved.local_applied));
            }
            if !node.style.preserves_3d() {
                world = world.flattened();
            }
        }
        let unscrolled = world;
        let mut clip = clip;
        if fragment.has_overflow_clip {
            let own = world.map_rect(size.0, size.1);
            clip = Some(clip.map_or(own, |clip| intersection(clip, own)));
            // Nothing in a clip without a width or a height is ever shown.
            if size.0 <= 0.0 || size.1 <= 0.0 {
                return;
            }
        }
        if let Some(node) = node.filter(|_| fragment.owns_scroll_box()) {
            world = world.then(WorldTransform::translate(
                -f64::from(node.scroll_left),
                -f64::from(node.scroll_top),
            ));
        }
        let line = if fragment.node_id.is_none() && fragment.kind == FragmentKind::Box {
            Some(self.new_line(size))
        } else {
            line.filter(|_| fragment.is_inline_box_fragment)
        };
        for child in &fragment.children {
            if child.ignores_root_scroll(document) {
                self.walk(child, unscrolled, line, None);
            } else {
                self.walk(child, world, line, clip);
            }
        }
    }

    fn text(
        &mut self,
        fragment: &Fragment,
        world: WorldTransform,
        line: Option<Line>,
        clip: Option<SceneRect>,
    ) {
        let (Some(shape), Some(text)) = (&fragment.shape_result, &fragment.text_content) else {
            return;
        };
        if fragment.node_id.is_none() {
            return;
        }
        let node = self.document.node(fragment.node_id);
        if node.tag != ElementTag::Text || node.style.visibility != Visibility::Visible {
            return;
        }
        let size = (fragment.size.width.to_f32(), fragment.size.height.to_f32());
        let line = line.unwrap_or_else(|| self.new_line(size));
        let piece = Piece {
            shape: shape.clone(),
            orientation: fragment.text_run_orientation,
            world,
            size,
            baseline: fragment.baseline_offset,
            line: line.rect,
            characters: text.chars().count(),
        };
        let bounds = piece.line_bounds();
        let visible = clip.is_none_or(|clip| {
            let shown = intersection(clip, bounds);
            shown.width > 0.0 && shown.height > 0.0
        });
        self.found.entry(fragment.node_id).or_default().push(Found {
            text_start: fragment.text_start,
            text: text.clone(),
            line: line.id,
            visible,
            piece,
        });
    }
}

impl Piece {
    pub fn is_vertical(&self) -> bool {
        matches!(
            self.orientation,
            TextRunOrientation::Clockwise
                | TextRunOrientation::CounterClockwise
                | TextRunOrientation::Upright
        )
    }

    /// The piece's length and its line's height, in the viewport.
    pub fn line_bounds(&self) -> SceneRect {
        let [left, top, right, bottom] = self.line;
        let (x, y, width, height) = if self.is_vertical() {
            (left, 0.0, right - left, self.size.1)
        } else {
            (0.0, top, self.size.0, bottom - top)
        };
        self.world
            .then(WorldTransform::translate(x.into(), y.into()))
            .map_rect(width, height)
    }

    /// Whether a character is in text that runs from right to left.
    pub fn is_rtl_at(&self, glyph: usize) -> bool {
        let run =
            self.shape.runs.iter().find(|run| {
                (run.start_index..run.start_index + run.num_characters).contains(&glyph)
            });
        run.map_or(self.shape.direction, |run| run.direction)
            .is_rtl()
    }

    /// The distance of a character's edge from the fragment's left or top.
    fn edge(&self, glyph: usize) -> f32 {
        let at = if glyph >= self.characters {
            self.shape.width
        } else {
            self.shape.x_position_for_offset(glyph)
        };
        match self.orientation {
            TextRunOrientation::CounterClockwise => self.size.1 - at,
            _ => at,
        }
    }

    /// The box from the first to the last of `characters`, in the viewport,
    /// and how far each of them is from the side the text starts at, in units
    /// of the layout; the third value is whether that is the right side.
    /// `None` for vertical text and for text that runs both ways.
    pub fn reading_box(&self, characters: &[usize]) -> Option<(SceneRect, Vec<f32>, bool)> {
        if self.is_vertical() {
            return None;
        }
        let (first, last) = (*characters.first()?, *characters.last()?);
        let backwards = self.is_rtl_at(first);
        let other_way = |run: &div_text::ShapeResultRun| {
            let end = run.start_index + run.num_characters;
            run.start_index < last && end > first && run.direction.is_rtl() != backwards
        };
        if self.shape.runs.iter().any(other_way) {
            return None;
        }
        // A shape counts from the side its text starts at.
        let edges: Vec<f32> = characters.iter().map(|at| self.edge(*at)).collect();
        let (first, last) = (*edges.first()?, *edges.last()?);
        if edges.windows(2).any(|pair| pair[1] < pair[0]) {
            return None;
        }
        let left = if backwards {
            self.shape.width - last
        } else {
            first
        };
        let [_, top, _, bottom] = self.line;
        let bounds = self
            .world
            .then(WorldTransform::translate(left.into(), top.into()))
            .map_rect(last - first, bottom - top);
        let places = edges.iter().map(|edge| edge - first).collect();
        Some((bounds, places, backwards))
    }

    /// A glyph edge over the font's ascent and descent, in fragment space.
    pub fn caret(
        &self,
        glyph: usize,
        width: f32,
        ascent: f32,
        descent: f32,
    ) -> ([f32; 4], WorldTransform) {
        let edge = self.edge(glyph);
        let x = edge;
        let rect = if self.is_vertical() {
            [self.line[0], x, self.line[2], x + width]
        } else {
            [
                x,
                self.baseline - ascent,
                x + width,
                self.baseline + descent,
            ]
        };
        (rect, self.world)
    }

    /// The character edge nearest to a point of the viewport in device
    /// pixels.
    pub fn glyph_at(&self, x: f32, y: f32) -> usize {
        let Some(inverse) = self.world.inverse() else {
            return 0;
        };
        let (x, y) = inverse.project_point(x, y);
        let along = if self.is_vertical() { y } else { x };
        let mut best = (f32::INFINITY, 0);
        for glyph in 0..=self.characters {
            let distance = (self.edge(glyph) - along).abs();
            if distance <= best.0 {
                best = (distance, glyph);
            }
        }
        best.1
    }

    /// How many characters stand for a tab that begins at `glyph`.
    pub fn tab_length(&self, style: &ComputedStyle, glyph: usize) -> usize {
        let start = self.edge(glyph);
        let space = (self.edge(glyph + 1) - start).abs();
        let from = if self.is_vertical() {
            0.0
        } else {
            self.line[0]
        };
        crate::text_range::tab_spaces(style, start - from, space)
    }

    /// Whichever of two character edges is nearer to a point of the viewport
    /// in device pixels.
    pub fn nearer_edge(&self, x: f32, y: f32, (first, second): (usize, usize)) -> usize {
        let Some(inverse) = self.world.inverse() else {
            return first;
        };
        let (x, y) = inverse.project_point(x, y);
        let along = if self.is_vertical() { y } else { x };
        let distance = |glyph: usize| (self.edge(glyph) - along).abs();
        if distance(first) < distance(second) {
            first
        } else {
            second
        }
    }

    /// The box to highlight for characters `from..to`, from the fragment's
    /// corner, with `extra` more at the end of the line.
    pub fn highlight(&self, from: usize, to: usize, extra: f32) -> [f32; 4] {
        let (a, b) = (self.edge(from), self.edge(to));
        let (mut start, mut end) = (a.min(b), a.max(b));
        // Right-to-left text and counter-clockwise lines end at their start.
        if self.edge(self.characters) < self.edge(0) {
            start -= extra;
        } else {
            end += extra;
        }
        if self.is_vertical() {
            [self.line[0], start, self.line[2], end]
        } else {
            [start, self.line[1], end, self.line[3]]
        }
    }
}

impl Run {
    /// Where a character starts, in device pixels of the viewport.
    pub fn glyph_x(&self, glyph: usize) -> f32 {
        let Some(piece) = &self.piece else {
            return self.bounds.x;
        };
        let edge = f64::from(piece.edge(glyph));
        let (x, y) = if piece.is_vertical() {
            (0.0, edge)
        } else {
            (edge, 0.0)
        };
        piece
            .world
            .then(WorldTransform::translate(x, y))
            .map_rect(0.0, 0.0)
            .x
    }
}
