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
use div_dom::NodeId;
use div_geometry::PhysicalOffset;
use div_layout::Fragment;
use std::collections::HashMap;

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

/// The answer, in CSS pixels of the viewport.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IntersectionGeometry {
    pub target_rect: SceneRect,
    pub intersection_rect: SceneRect,
    pub root_bounds: SceneRect,
    /// Whether the rectangles overlap or touch, even with no common area.
    pub touches: bool,
}

const EMPTY: SceneRect = SceneRect {
    x: 0.0,
    y: 0.0,
    width: 0.0,
    height: 0.0,
};

/// Grow `rect` by `margins`; a pixel is `scale` units of the rectangle.
fn grown(rect: SceneRect, margins: &IntersectionMargins, scale: f64) -> SceneRect {
    let side = |margin: IntersectionMargin, size: f32| match margin {
        IntersectionMargin::Px(value) => (value * scale) as f32,
        IntersectionMargin::Percent(value) => (f64::from(size) * value / 100.0) as f32,
    };
    let top = side(margins[0], rect.height);
    let right = side(margins[1], rect.width);
    let bottom = side(margins[2], rect.height);
    let left = side(margins[3], rect.width);
    SceneRect {
        x: rect.x - left,
        y: rect.y - top,
        width: (rect.width + left + right).max(0.0),
        height: (rect.height + top + bottom).max(0.0),
    }
}

/// The part of `rect` inside `clip` along the clipped axes. Rectangles that
/// only touch have an empty part; `None` means that they are apart.
fn clipped(rect: SceneRect, clip: SceneRect, axes: (bool, bool)) -> Option<SceneRect> {
    let along = |clips: bool, start: f32, size: f32, clip_start: f32, clip_size: f32| {
        if !clips {
            return Some((start, size));
        }
        let from = start.max(clip_start);
        let to = (start + size).min(clip_start + clip_size);
        (from <= to).then_some((from, to - from))
    };
    let (x, width) = along(axes.0, rect.x, rect.width, clip.x, clip.width)?;
    let (y, height) = along(axes.1, rect.y, rect.height, clip.y, clip.height)?;
    Some(SceneRect {
        x,
        y,
        width,
        height,
    })
}

/// `rect` of the space `from` in the space `to`; both are maps to the viewport.
fn mapped(rect: SceneRect, from: WorldTransform, to: WorldTransform) -> Option<SceneRect> {
    Some(
        to.inverse()?
            .then(from)
            .then(WorldTransform::translate(rect.x.into(), rect.y.into()))
            .map_rect(rect.width, rect.height),
    )
}

/// A box around the target, on the way down from the viewport.
struct Around<'a> {
    fragment: &'a Fragment,
    /// From the fragment's own space to the viewport.
    world: WorldTransform,
    /// The placement before transforms and scrolling, which clips are snapped
    /// at.
    paint_offset: PhysicalOffset,
}

impl Around<'_> {
    fn overflow_clip(&self, engine: &Engine) -> Option<(SceneRect, (bool, bool))> {
        let fragment = self.fragment;
        if fragment.node_id.is_none() {
            return None;
        }
        let style = fragment.layout_style(&engine.document.node(fragment.node_id).style);
        if !div_paint::clips_overflow(fragment, style, &engine.document) {
            return None;
        }
        let geometry = div_paint::compute_overflow_clip_geometry(
            fragment,
            style,
            &engine.document,
            self.paint_offset,
            div_paint::OverflowClipContourPurpose::DirectFragmentHit,
        );
        let (x, y, width, height) = geometry.rect;
        let rect = SceneRect {
            x: x - self.paint_offset.left.to_f32(),
            y: y - self.paint_offset.top.to_f32(),
            width,
            height,
        };
        Some((rect, (geometry.clips_x, geometry.clips_y)))
    }

    fn border_box(&self) -> SceneRect {
        let border_box = self.fragment.border_box_rect();
        SceneRect {
            x: border_box.offset.left.to_f32(),
            y: border_box.offset.top.to_f32(),
            width: border_box.size.width.to_f32(),
            height: border_box.size.height.to_f32(),
        }
    }

    fn inset_clip(&self, engine: &Engine) -> Option<SceneRect> {
        let fragment = self.fragment;
        if fragment.node_id.is_none() || !fragment.owns_authored_projection_box() {
            return None;
        }
        let inset = engine
            .document
            .node(fragment.node_id)
            .style
            .clip_path_inset?;
        let rect = self.border_box();
        let resolve = |length: &div_geometry::Length, size: f32| {
            if length.is_fixed() || length.is_percent() || length.is_calculated() {
                div_style::transform_length_for_reference_box(*length, size)
            } else {
                0.0
            }
        };
        let top = resolve(&inset[0], rect.height);
        let right = resolve(&inset[1], rect.width);
        let bottom = resolve(&inset[2], rect.height);
        let left = resolve(&inset[3], rect.width);
        Some(SceneRect {
            x: rect.x + left,
            y: rect.y + top,
            width: (rect.width - left - right).max(0.0),
            height: (rect.height - top - bottom).max(0.0),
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

    /// Answer `queries` from the current style and layout, in their order. An
    /// answer is `None` for a target whose node is gone.
    pub fn intersections(
        &mut self,
        queries: &[IntersectionQuery],
    ) -> Result<Vec<Option<IntersectionGeometry>>, EngineError> {
        self.update()?;
        let viewport = self.intersection_viewport();
        let mut answers = vec![None; queries.len()];
        let mut wanted: HashMap<NodeId, Vec<usize>> = HashMap::new();
        for (index, query) in queries.iter().enumerate() {
            let Ok(target) = self.resolve(query.target) else {
                continue;
            };
            let root_bounds = match query.root {
                None => grown(viewport, &query.root_margin, self.device_px(1.0)),
                // Filled in below for a target that is laid out in its root.
                Some(root) => self.resolve(root).map_or(EMPTY, |root| {
                    self.element_root_bounds(root, &query.root_margin)
                }),
            };
            answers[index] = Some(IntersectionGeometry {
                target_rect: EMPTY,
                intersection_rect: EMPTY,
                root_bounds: self.css_rect(root_bounds),
                touches: false,
            });
            if self.node_is_connected(target) {
                wanted.entry(target).or_default().push(index);
            }
        }
        if wanted.is_empty() {
            return Ok(answers);
        }
        // Boxes inside an inline `svg` are laid out on their own, so each such
        // layout has its own walk.
        let mut layouts: Vec<(&std::sync::Arc<Fragment>, WorldTransform)> = Vec::new();
        for target in wanted.keys() {
            let Some(layout) = self.layout_of(*target) else {
                continue;
            };
            if !layouts
                .iter()
                .any(|(known, _)| std::sync::Arc::ptr_eq(known, layout))
            {
                layouts.push((layout, self.layout_world(*target)));
            }
        }
        for (layout, world) in layouts {
            let mut path = Vec::new();
            self.answer_inside(
                layout,
                world,
                PhysicalOffset::zero(),
                queries,
                &mut wanted,
                &mut path,
                &mut answers,
            );
        }
        Ok(answers)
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

    /// An element root's rectangle in the viewport: its padding box if it
    /// clips, else its border box, grown by the margins.
    fn element_root_bounds(&self, root: NodeId, margins: &IntersectionMargins) -> SceneRect {
        let Some(layout) = self.layout_of(root).cloned() else {
            return EMPTY;
        };
        let mut path = Vec::new();
        if !self.path_to(
            &layout,
            self.layout_world(root),
            PhysicalOffset::zero(),
            root,
            &mut path,
        ) {
            return EMPTY;
        }
        let around = path.last().expect("a path ends at its box");
        let (rect, world) = self.root_rect(around, margins);
        mapped(rect, world, WorldTransform::IDENTITY).unwrap_or(EMPTY)
    }

    fn root_rect(
        &self,
        around: &Around<'_>,
        margins: &IntersectionMargins,
    ) -> (SceneRect, WorldTransform) {
        let rect = around
            .overflow_clip(self)
            .map_or_else(|| around.border_box(), |(rect, _)| rect);
        (grown(rect, margins, self.device_px(1.0)), around.world)
    }

    /// The boxes from the layout root down to the first box of `node`.
    fn path_to<'a>(
        &self,
        fragment: &'a Fragment,
        parent_world: WorldTransform,
        parent_paint_offset: PhysicalOffset,
        node: NodeId,
        path: &mut Vec<Around<'a>>,
    ) -> bool {
        let around = self.around(fragment, parent_world, parent_paint_offset);
        let (world, paint_offset) = (around.world, around.paint_offset);
        path.push(around);
        if fragment.node_id == node && fragment.owns_element_box() {
            return true;
        }
        for child in &fragment.children {
            let child_world = self.child_world(fragment, child, world);
            if self.path_to(child, child_world, paint_offset, node, path) {
                return true;
            }
        }
        path.pop();
        false
    }

    /// Place `fragment` as the client rectangles do.
    fn around<'a>(
        &self,
        fragment: &'a Fragment,
        parent_world: WorldTransform,
        parent_paint_offset: PhysicalOffset,
    ) -> Around<'a> {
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
                let resolved = fragment
                    .resolved_transform
                    .unwrap_or_else(|| div_layout::resolved_fragment_transform(fragment, style));
                world = world.then(WorldTransform(resolved.local_applied));
            }
        }
        Around {
            fragment,
            world,
            paint_offset: PhysicalOffset::new(
                parent_paint_offset.left + fragment.offset.left,
                parent_paint_offset.top + fragment.offset.top,
            ),
        }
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

    #[allow(clippy::too_many_arguments)]
    fn answer_inside<'a>(
        &self,
        fragment: &'a Fragment,
        parent_world: WorldTransform,
        parent_paint_offset: PhysicalOffset,
        queries: &[IntersectionQuery],
        wanted: &mut HashMap<NodeId, Vec<usize>>,
        path: &mut Vec<Around<'a>>,
        answers: &mut [Option<IntersectionGeometry>],
    ) {
        if wanted.is_empty() {
            return;
        }
        let around = self.around(fragment, parent_world, parent_paint_offset);
        let (world, paint_offset) = (around.world, around.paint_offset);
        if fragment.owns_element_box() {
            if let Some(indices) = wanted.remove(&fragment.node_id) {
                for index in indices {
                    if let Some(answer) = &mut answers[index] {
                        self.answer(&around, path, &queries[index], answer);
                    }
                }
            }
        }
        path.push(around);
        for child in &fragment.children {
            let child_world = self.child_world(fragment, child, world);
            self.answer_inside(
                child,
                child_world,
                paint_offset,
                queries,
                wanted,
                path,
                answers,
            );
        }
        path.pop();
    }

    /// Clip `target` by the boxes around it, from the inside out, up to the
    /// root of the question.
    fn answer(
        &self,
        target: &Around<'_>,
        path: &[Around<'_>],
        query: &IntersectionQuery,
        answer: &mut IntersectionGeometry,
    ) {
        let node = target.fragment.node_id;
        let from = match query.root {
            // The layout root's own clip is the viewport.
            None => 1.min(path.len()),
            Some(root) => {
                let Ok(root) = self.resolve(root) else {
                    return;
                };
                // Not laid out in the root: the rectangles stay empty.
                let Some(index) = path.iter().rposition(|around| {
                    around.fragment.node_id == root && around.fragment.owns_element_box()
                }) else {
                    return;
                };
                index + 1
            }
        };
        let Some(bounds) = self.node_bounds(node) else {
            return;
        };
        answer.target_rect = self.css_rect(bounds);
        // Several boxes, as of a wrapped inline, are measured as one in the
        // viewport; one box keeps its own space, so that a turned target is
        // clipped as it lies.
        let one_box = self
            .fragment_rects
            .get(&node)
            .is_some_and(|rects| rects.len() == 1);
        let (mut rect, mut space) = if one_box {
            (target.border_box(), target.world)
        } else {
            (bounds, WorldTransform::IDENTITY)
        };
        let scale = self.device_px(1.0);
        for around in path[from..].iter().rev() {
            let overflow = around.overflow_clip(self).map(|(clip, axes)| {
                // `overflow: clip` and paint containment are not scrollers.
                let scrolls = around
                    .fragment
                    .scroll_area
                    .is_some_and(|area| area.is_scroll_container());
                if scrolls {
                    (grown(clip, &query.scroll_margin, scale), axes)
                } else {
                    (clip, axes)
                }
            });
            let inset = around.inset_clip(self).map(|clip| (clip, (true, true)));
            for (clip, axes) in overflow.into_iter().chain(inset) {
                let Some(next) = mapped(rect, space, around.world)
                    .and_then(|rect| clipped(rect, clip, axes))
                else {
                    return;
                };
                (rect, space) = (next, around.world);
            }
        }
        let (root_rect, root_space) = match query.root {
            None => (
                grown(self.intersection_viewport(), &query.root_margin, scale),
                WorldTransform::IDENTITY,
            ),
            Some(_) => self.root_rect(&path[from - 1], &query.root_margin),
        };
        let Some(shown) = mapped(rect, space, root_space)
            .and_then(|rect| clipped(rect, root_rect, (true, true)))
        else {
            return;
        };
        let Some(shown) = mapped(shown, root_space, WorldTransform::IDENTITY) else {
            return;
        };
        answer.intersection_rect = self.css_rect(shown);
        answer.touches = true;
    }
}
