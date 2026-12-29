//! What `IntersectionObserver` measures (Intersection Observer, sections
//! 2.2.3 "root intersection rectangle" and 3.2.7 "compute the intersection of
//! a target element and the root").
//!
//! The engine keeps no observers: it answers a batch of questions about the
//! current layout with one walk over it. The walk places boxes as the client
//! rectangles do (`rebuild_hit_test`), and a target's clips are those of the
//! boxes it is laid out in, so an absolutely positioned target is not clipped
//! by a scroller that is only its DOM ancestor.

use crate::hit_geometry::WorldTransform;
use crate::{Engine, EngineError, NodeHandle};
use div_compositor::SceneRect;
use div_dom::{ElementTag, Namespace, NodeId};
use div_geometry::{LayoutUnit, PhysicalOffset, PhysicalRect};
use div_layout::Fragment;
use std::collections::HashMap;
use std::sync::Arc;

/// One side of a `rootMargin` or a `scrollMargin`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IntersectionMargin {
    /// CSS pixels.
    Px(f64),
    /// Percent of the width (left and right) or height (top and bottom) of the
    /// rectangle that the margin grows.
    Percent(f64),
}

impl Default for IntersectionMargin {
    fn default() -> Self {
        Self::Px(0.0)
    }
}

/// The margins of the top, right, bottom and left side.
pub type IntersectionMargins = [IntersectionMargin; 4];

/// One question: how much of `target` shows in `root`.
#[derive(Debug, Clone, Copy)]
pub struct IntersectionQuery {
    pub target: NodeHandle,
    /// The scroller to look through; `None` is the viewport.
    pub root: Option<NodeHandle>,
    pub root_margin: IntersectionMargins,
    /// Grows every scroller between the target and the root.
    pub scroll_margin: IntersectionMargins,
}

/// The answer, in CSS pixels of the viewport. All rectangles are empty for a
/// target without a box, or whose box is not laid out in the root.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IntersectionGeometry {
    pub target_rect: SceneRect,
    pub intersection_rect: SceneRect,
    pub root_bounds: SceneRect,
    /// Whether the rectangles overlap or touch, even with no common area.
    pub touches: bool,
    /// The share of the target's area that shows, measured in device pixels.
    /// A target without an area has 1 while it touches the root.
    pub ratio: f32,
}

const EMPTY: SceneRect = SceneRect {
    x: 0.0,
    y: 0.0,
    width: 0.0,
    height: 0.0,
};

impl Default for IntersectionGeometry {
    fn default() -> Self {
        Self {
            target_rect: EMPTY,
            intersection_rect: EMPTY,
            root_bounds: EMPTY,
            touches: false,
            ratio: 0.0,
        }
    }
}

/// Grow `rect` by each of `margins`, whose percentages are of `rect`; a pixel
/// is `scale` units of the rectangle, kept in 64ths as every length is
/// (`zoomed_root_fractions` in `observer-events-v1`). A percentage gives whole
/// units, without their fraction (`root_margin_fractions`).
fn grown(rect: SceneRect, margins: &[&IntersectionMargins], scale: f32) -> SceneRect {
    let side = |index: usize, size: f32| {
        margins
            .iter()
            .map(|margins| match margins[index] {
                IntersectionMargin::Px(value) => {
                    LayoutUnit::from_f32(value as f32 * scale).to_f32()
                }
                IntersectionMargin::Percent(value) => {
                    (f64::from(size) * value / 100.0).trunc() as f32
                }
            })
            .sum::<f32>()
    };
    let top = side(0, rect.height);
    let right = side(1, rect.width);
    let bottom = side(2, rect.height);
    let left = side(3, rect.width);
    SceneRect {
        x: rect.x - left,
        y: rect.y - top,
        width: (rect.width + left + right).max(0.0),
        height: (rect.height + top + bottom).max(0.0),
    }
}

/// The part of `rect` inside `clip`. Rectangles that only touch have an empty
/// part; `None` means that they are apart.
fn clipped(rect: SceneRect, clip: SceneRect) -> Option<SceneRect> {
    let along = |start: f32, size: f32, clip_start: f32, clip_size: f32| {
        let from = start.max(clip_start);
        let to = (start + size).min(clip_start + clip_size);
        (from <= to).then_some((from, to - from))
    };
    let (x, width) = along(rect.x, rect.width, clip.x, clip.width)?;
    let (y, height) = along(rect.y, rect.height, clip.y, clip.height)?;
    Some(SceneRect {
        x,
        y,
        width,
        height,
    })
}

/// Farther than any box reaches: the clip of an axis that is not clipped.
const FAR: f32 = 1e7;

/// `rect` of the space `from` in the space `to`; both are maps to the viewport.
fn mapped(rect: SceneRect, from: WorldTransform, to: WorldTransform) -> Option<SceneRect> {
    Some(
        to.inverse()?
            .then(from)
            .then(WorldTransform::translate(rect.x.into(), rect.y.into()))
            .map_rect(rect.width, rect.height),
    )
}

fn scene_rect(rect: PhysicalRect) -> SceneRect {
    SceneRect {
        x: rect.offset.left.to_f32(),
        y: rect.offset.top.to_f32(),
        width: rect.size.width.to_f32(),
        height: rect.size.height.to_f32(),
    }
}

/// A box around the target, on the way down from the viewport.
struct Around<'a> {
    fragment: &'a Fragment,
    /// From the fragment's own space to the viewport.
    world: WorldTransform,
}

impl Around<'_> {
    /// How many device pixels a CSS pixel of its margins is: its CSS `zoom`
    /// makes them larger (`zoomed_root` in `observer-events-v1`).
    fn margin_scale(&self, engine: &Engine) -> f32 {
        engine.device_px(engine.document.element_zoom(self.fragment.node_id)) as f32
    }

    /// Whether it is a scroller, and not a box that only clips.
    fn scrolls(&self) -> bool {
        self.fragment
            .scroll_area
            .is_some_and(|area| area.is_scroll_container())
    }

    /// What its `overflow` leaves of its content: the padding box without the
    /// scrollbars. Unlike the clip that is painted, it is not moved to whole
    /// device pixels (`fractional_scroller_between` in `observer-events-v1`).
    fn overflow_clip(&self, engine: &Engine) -> Option<SceneRect> {
        let fragment = self.fragment;
        if fragment.node_id.is_none() {
            return None;
        }
        let document = &engine.document;
        let style = fragment.layout_style(&document.node(fragment.node_id).style);
        if !div_paint::clips_overflow(fragment, style, document) {
            return None;
        }
        let painted = div_paint::compute_overflow_clip_geometry(
            fragment,
            style,
            document,
            PhysicalOffset::zero(),
            div_paint::OverflowClipContourPurpose::DirectFragmentHit,
        );
        let rect = match fragment.scroll_area {
            Some(area) if area.is_scroll_container() => scene_rect(area.client_rect),
            // `overflow-clip-margin` moves the edge that is painted, and an
            // `svg` clips at its content box.
            _ if document.node(fragment.node_id).tag == ElementTag::Svg
                || style.overflow_clip_margin != 0.0
                || style.overflow_clip_box != div_style::OverflowClipBox::PaddingBox =>
            {
                let (x, y, width, height) = painted.rect;
                SceneRect {
                    x,
                    y,
                    width,
                    height,
                }
            }
            _ => {
                let border = div_layout::ScrollArea::used_border(fragment);
                let mut padding_box = fragment.border_box_rect();
                padding_box.offset.left += border.left;
                padding_box.offset.top += border.top;
                padding_box.size.width -= border.left + border.right;
                padding_box.size.height -= border.top + border.bottom;
                scene_rect(padding_box)
            }
        };
        let along = |clips: bool, start: f32, size: f32| {
            if clips {
                (start, size)
            } else {
                (-FAR, 2.0 * FAR)
            }
        };
        let (x, width) = along(painted.clips_x, rect.x, rect.width);
        let (y, height) = along(painted.clips_y, rect.y, rect.height);
        Some(SceneRect {
            x,
            y,
            width,
            height,
        })
    }

    fn border_box(&self) -> SceneRect {
        scene_rect(self.fragment.border_box_rect())
    }

    /// What its `clip` leaves, with edges in 64ths as every length has
    /// (`clip_fractions` in `observer-events-v1`).
    fn clip_rect(&self, engine: &Engine) -> Option<SceneRect> {
        let fragment = self.fragment;
        if fragment.node_id.is_none() || !fragment.owns_element_box() {
            return None;
        }
        let rect = self.border_box();
        let clip = engine.document.node(fragment.node_id).style.clip_rect()?;
        let used = clip.used(rect.width, rect.height);
        let [left, top, right, bottom] = used.map(|edge| LayoutUnit::from_f32(edge).to_f32());
        Some(SceneRect {
            x: rect.x + left,
            y: rect.y + top,
            width: right - left,
            height: bottom - top,
        })
    }

    /// The smallest box around what its `clip-path` leaves.
    fn clip_path(&self, engine: &Engine) -> Option<SceneRect> {
        let fragment = self.fragment;
        if fragment.node_id.is_none() || !fragment.owns_element_box() {
            return None;
        }
        let style = &engine.document.node(fragment.node_id).style;
        if style.clip_path == div_style::SvgReference::None {
            return None;
        }
        let rect = self.border_box();
        let region =
            div_paint::BoxClipRegion::of(&engine.document, fragment, rect.width, rect.height)?;
        let [left, top, right, bottom] = region.bounds();
        Some(SceneRect {
            x: rect.x + left,
            y: rect.y + top,
            width: right - left,
            height: bottom - top,
        })
    }
}

impl Engine {
    /// Changes when a layout, a scroll, a transform or a clip may have moved
    /// something since the last value; equal values mean equal answers from
    /// [`Self::intersections`] to equal questions.
    pub fn intersection_stamp(&self) -> [u64; 6] {
        let generations = self.dirty_generations;
        [
            generations.tree,
            generations.intrinsic,
            generations.layout,
            generations.paint,
            generations.compositing,
            self.scroll_motion.moved,
        ]
    }

    /// Answer `queries` from the current style and layout, in their order.
    pub fn intersections(
        &mut self,
        queries: &[IntersectionQuery],
    ) -> Result<Vec<IntersectionGeometry>, EngineError> {
        self.update()?;
        let mut answers = vec![IntersectionGeometry::default(); queries.len()];
        let mut wanted: HashMap<NodeId, Vec<usize>> = HashMap::new();
        for (index, query) in queries.iter().enumerate() {
            let Ok(target) = self.resolve(query.target) else {
                continue;
            };
            if let Some(owner) = self.measured_box(target) {
                wanted.entry(owner).or_default().push(index);
            }
        }
        if wanted.is_empty() {
            return Ok(answers);
        }
        // The HTML in an inline `svg` is laid out on its own, so each such
        // layout has its own walk.
        let mut layouts: Vec<(&Arc<Fragment>, NodeId)> = Vec::new();
        for owner in wanted.keys() {
            if let Some(layout) = self.layout_of(*owner) {
                if !layouts.iter().any(|(known, _)| Arc::ptr_eq(known, layout)) {
                    layouts.push((layout, *owner));
                }
            }
        }
        for (layout, owner) in layouts {
            let mut path = Vec::new();
            self.path_to_layout_of(owner, &mut path);
            self.answer_inside(
                layout,
                self.layout_world(owner),
                queries,
                &mut wanted,
                &mut path,
                &mut answers,
            );
        }
        Ok(answers)
    }

    /// The node whose box holds `target`: the target, or the `svg` around a
    /// shape, which has no box of its own.
    fn measured_box(&self, target: NodeId) -> Option<NodeId> {
        if !self.node_is_connected(target) {
            return None;
        }
        let is_shape = |node: NodeId| {
            self.document.node(node).namespace == Namespace::Svg
                && !self.hit_map().rects.contains_key(&node)
        };
        let mut owner = target;
        while !owner.is_none() && is_shape(owner) {
            owner = self.document.node(owner).parent;
        }
        (!owner.is_none()).then_some(owner)
    }

    /// The boxes around the layout that `node` is in: none for the page's own,
    /// and those down to the `svg` for the layout of HTML in it.
    fn path_to_layout_of<'a>(&'a self, node: NodeId, path: &mut Vec<Around<'a>>) {
        let Some(html) = self.svg_html_around(node) else {
            return;
        };
        let Some(svg) = self.measured_box(self.document.node(html).parent) else {
            return;
        };
        self.path_to_layout_of(svg, path);
        if let Some(layout) = self.layout_of(svg) {
            self.path_to(layout, self.layout_world(svg), svg, path);
        }
    }

    /// Add the boxes from `fragment` down to the first box of `node`, if it is
    /// in there.
    fn path_to<'a>(
        &'a self,
        fragment: &'a Fragment,
        parent_world: WorldTransform,
        node: NodeId,
        path: &mut Vec<Around<'a>>,
    ) -> bool {
        let around = self.around(fragment, parent_world);
        let world = around.world;
        path.push(around);
        if fragment.node_id == node && fragment.owns_element_box() {
            return true;
        }
        for child in &fragment.children {
            if self.path_to(child, self.child_world(fragment, child, world), node, path) {
                return true;
            }
        }
        path.pop();
        false
    }

    /// The viewport's box without its scrollbars, in device pixels.
    fn intersection_viewport(&self) -> SceneRect {
        let (width, height) = self.viewport().logical_size();
        let mut rect = SceneRect {
            x: 0.0,
            y: 0.0,
            width: self.device_px(width) as f32,
            height: self.device_px(height) as f32,
        };
        if let Some(area) = self
            .latest_fragment
            .as_ref()
            .and_then(|root| root.scroll_area)
        {
            rect.width = rect.width.min(area.client_rect.width().to_f32());
            rect.height = rect.height.min(area.client_rect.height().to_f32());
        }
        rect
    }

    /// Place `fragment` as the client rectangles do.
    fn around<'a>(&self, fragment: &'a Fragment, parent_world: WorldTransform) -> Around<'a> {
        let mut world = parent_world;
        for ancestor in &fragment.promoted_transform_ancestors {
            world = world
                .then(WorldTransform(
                    div_layout::promoted_ancestor_applied_transform(&self.document, ancestor),
                ))
                .flattened();
        }
        world = world.then(WorldTransform::translate(
            fragment.offset.left.to_f64(),
            fragment.offset.top.to_f64(),
        ));
        if !fragment.node_id.is_none() && fragment.owns_authored_projection_box() {
            let style = &self.document.node(fragment.node_id).style;
            if style.has_transform() {
                let resolved = div_layout::used_fragment_transform(fragment, style);
                world = world.then(WorldTransform(resolved.local_applied));
            }
        }
        Around { fragment, world }
    }

    /// The space `child` is placed in: flat unless the box keeps depth, and
    /// scrolled unless the child is fixed to the viewport.
    fn child_world(
        &self,
        fragment: &Fragment,
        child: &Fragment,
        world: WorldTransform,
    ) -> WorldTransform {
        let node = (!fragment.node_id.is_none()).then(|| self.document.node(fragment.node_id));
        let keeps_depth = node.is_some_and(|node| node.style.preserves_3d());
        let world = if fragment.owns_authored_projection_box() && !keeps_depth {
            world.flattened()
        } else {
            world
        };
        match node {
            Some(node)
                if fragment.owns_scroll_box() && !child.ignores_root_scroll(&self.document) =>
            {
                world.then(WorldTransform::translate(
                    -f64::from(node.scroll_left),
                    -f64::from(node.scroll_top),
                ))
            }
            _ => world,
        }
    }

    fn answer_inside<'a>(
        &'a self,
        fragment: &'a Fragment,
        parent_world: WorldTransform,
        queries: &[IntersectionQuery],
        wanted: &mut HashMap<NodeId, Vec<usize>>,
        path: &mut Vec<Around<'a>>,
        answers: &mut [IntersectionGeometry],
    ) {
        if wanted.is_empty() {
            return;
        }
        let around = self.around(fragment, parent_world);
        let world = around.world;
        path.push(around);
        if fragment.owns_element_box() {
            for index in wanted.remove(&fragment.node_id).unwrap_or_default() {
                self.answer_question(path, &queries[index], &mut answers[index]);
            }
        }
        for child in &fragment.children {
            let child_world = self.child_world(fragment, child, world);
            self.answer_inside(child, child_world, queries, wanted, path, answers);
        }
        path.pop();
    }

    /// Clip `target` by the boxes around it, up to the root of the question.
    /// Everything is compared in the root's space, as the boxes around what
    /// the clips and the target are there: a turned scroller leaves the box
    /// around it (`transformed` and `rotated_between` in
    /// `observer-events-v1`).
    ///
    /// `path` ends at the target's box, or at that of the `svg` which holds the
    /// target.
    fn answer_question(
        &self,
        path: &[Around<'_>],
        query: &IntersectionQuery,
        answer: &mut IntersectionGeometry,
    ) {
        let (Ok(node), Some((last, before))) = (self.resolve(query.target), path.split_last())
        else {
            return;
        };
        let own_box = last.fragment.node_id == node;
        let path = if own_box { before } else { path };
        let (from, root_rect, scrolls, space, scale) = match query.root {
            // The layout root's own clip is the viewport.
            None => (
                1.min(path.len()),
                self.intersection_viewport(),
                true,
                WorldTransform::IDENTITY,
                self.device_px(1.0) as f32,
            ),
            Some(root) => {
                let Ok(root) = self.resolve(root) else {
                    return;
                };
                let Some(index) = path.iter().rposition(|around| {
                    around.fragment.node_id == root && around.fragment.owns_element_box()
                }) else {
                    return;
                };
                let root = &path[index];
                let rect = root
                    .overflow_clip(self)
                    .unwrap_or_else(|| root.border_box());
                let scale = root.margin_scale(self);
                (index + 1, rect, root.scrolls(), root.world, scale)
            }
        };
        let Some(bounds) = self.node_bounds(node) else {
            return;
        };
        let root_bounds = grown(root_rect, &[&query.root_margin], scale);
        answer.target_rect = self.css_rect(bounds);
        answer.root_bounds = mapped(root_bounds, space, WorldTransform::IDENTITY)
            .map_or(EMPTY, |rect| self.css_rect(rect));
        // Several boxes, as of a wrapped inline, are measured as one.
        let one_box = own_box
            && self
                .hit_map()
                .rects
                .get(&node)
                .is_some_and(|rects| rects.len() == 1);
        let mut shown = if one_box {
            mapped(last.border_box(), last.world, space)
        } else {
            mapped(bounds, WorldTransform::IDENTITY, space)
        };
        let mut clip = |clip: Option<SceneRect>, from: WorldTransform| {
            if let Some(clip) = clip {
                shown = shown
                    .zip(mapped(clip, from, space))
                    .and_then(|(rect, clip)| clipped(rect, clip));
            }
        };
        if one_box {
            clip(last.clip_rect(self), last.world);
            clip(last.clip_path(self), last.world);
        }
        for around in path[from..].iter().rev() {
            let overflow = around.overflow_clip(self).map(|rect| {
                if around.scrolls() {
                    grown(rect, &[&query.scroll_margin], around.margin_scale(self))
                } else {
                    rect
                }
            });
            clip(overflow, around.world);
            clip(around.clip_rect(self), around.world);
            clip(around.clip_path(self), around.world);
        }
        let root_clip = if scrolls {
            grown(
                root_rect,
                &[&query.root_margin, &query.scroll_margin],
                scale,
            )
        } else {
            root_bounds
        };
        clip(Some(root_clip), space);
        if let Some(shown) = shown.and_then(|rect| mapped(rect, space, WorldTransform::IDENTITY)) {
            let area = |rect: SceneRect| rect.width * rect.height;
            let whole = area(bounds);
            answer.intersection_rect = self.css_rect(shown);
            answer.touches = true;
            answer.ratio = if whole > 0.0 {
                (area(shown) / whole).min(1.0)
            } else {
                1.0
            };
        }
    }
}
