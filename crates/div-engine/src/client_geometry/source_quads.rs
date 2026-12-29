//! Client rectangles of authored boxes in source coordinates.
//!
//! CSSOM View 1, §6 "Extensions to the Element Interface": `getClientRects()`
//! returns one rectangle per box fragment, describing its border area with
//! the transforms that apply to the element and its ancestors applied, and
//! `getBoundingClientRect()` is their union. CSS Fragmentation 3, §5.5
//! "Transforms, Positioning, and Pagination", leaves room here: it describes
//! painting each fragment about its own origin. The pinned Chrome 147
//! recordings (`fragmented-transform-quads-v1`, `device-pixel-boxes-v1`)
//! settle what client rectangles report instead: every fragment of a split
//! box is placed through the transform of the box as a whole. The transform
//! is resolved against the whole, unfragmented reference box and anchored at
//! the box's first border box, and each fragment keeps its physical offset
//! from that anchor in the box's untransformed coordinate space. A fragment's
//! rectangle can therefore lie away from where the fragment paints.
//!
//! The composition follows CSS Transforms 1, §3 "The Transform Rendering
//! Model" (the current transformation matrix post-multiplies each ancestor's
//! transformation matrix from the viewport down to the element), and CSS
//! Transforms 2, §4.1.3 "Transformed element hierarchies" (an element that
//! does not keep its parent's 3D rendering context flattens the accumulated
//! matrix into its parent's plane; `preserve-3d` keeps the depth), with the
//! mapping of §4.2 "Processing of Perspective-Transformed Boxes".
//!
//! The specifications fix the matrices, not the floating-point order in which
//! they reach the viewport. The order used here agrees with every recorded
//! single-precision coordinate, but the recordings do not settle all of it:
//! `Walk::map_to_viewport` names the parts no recording separates from an
//! alternative.

use super::{children_offset, owns_box, translated, SourceBox, SourceWorld};
use crate::hit_geometry::WorldTransform;
use div_compositor::SceneRect;
use div_dom::{Document, NodeId};
use div_layout::Fragment;
use div_style::{AppliedTransform, TransformMatrix};
use std::collections::{HashMap, HashSet};

/// Report the source-coordinate client rectangle of every owned box part in
/// `fragment`'s subtree whose source box lies in the source-coordinate domain.
///
/// `parent_raw` is the physical position, in CSS px before any authored
/// transform, of the parent fragment's origin. Children are visited with the
/// coordinate rules `collect_sources` uses: a fragment adds its offset, a
/// scroll box moves its children by its scroll position, and a box fixed to
/// the viewport ignores the root scroller (CSS Position 3, §3.2).
///
/// Each reported part is its border box, placed by its physical offset from
/// its source box's anchor in the source box's own coordinates and mapped to
/// the viewport through the source box's transform and those of its source
/// ancestors. Boxes outside the domain get no entry, so their ordinary
/// rectangles stay in force.
///
/// `worlds` caches, per source box, the transform the box applies itself
/// (its own transformation matrix, or none for a box whose source parent
/// chain loops) and whether it lies in the domain.
///
/// Cost: resolving the source boxes is linear in their number. Each part
/// then costs one step per mapping level on its source chain: per box that
/// has a transform of its own or keeps its parent's 3D rendering context
/// (see `Walk::map_to_viewport`). Untransformed boxes cost nothing there, so
/// the total is linear in boxes and parts while the number of such levels
/// on a chain is bounded. Chains of nested transforms cost their depth for
/// every part below them, as the recordings require each transform to be
/// applied to the quad in turn.
pub(super) fn project_fragments(
    document: &Document,
    fragment: &Fragment,
    parent_raw: (f64, f64),
    sources: &HashMap<NodeId, SourceBox>,
    worlds: &mut HashMap<NodeId, SourceWorld>,
    rects: &mut HashMap<NodeId, Vec<SceneRect>>,
) {
    let mut levels = HashMap::new();
    let mut looping = HashSet::new();
    let mut walk = Walk {
        document,
        sources,
        worlds,
        levels: &mut levels,
        looping: &mut looping,
        rects,
    };
    walk.visit(fragment, parent_raw);
}

/// The state of one walk over a fragment tree.
struct Walk<'a> {
    document: &'a Document,
    sources: &'a HashMap<NodeId, SourceBox>,
    worlds: &'a mut HashMap<NodeId, SourceWorld>,
    /// Per resolved source box, its nearest mapping level: the box itself or
    /// its nearest source ancestor that has a transform of its own or keeps
    /// its parent's 3D rendering context (`None` when there is none).
    levels: &'a mut HashMap<NodeId, Option<NodeId>>,
    /// Boxes whose source parent chain loops. They are cached in `worlds`
    /// with no transform and outside the domain; this set lets a box that
    /// later reaches one of them through the cache inherit that treatment.
    looping: &'a mut HashSet<NodeId>,
    rects: &'a mut HashMap<NodeId, Vec<SceneRect>>,
}

/// The four corners of a quadrilateral. Once mapped, each coordinate holds a
/// single-precision value, as geometry queries report them.
type Quad = [(f64, f64); 4];

impl Walk<'_> {
    fn visit(&mut self, fragment: &Fragment, parent_raw: (f64, f64)) {
        let raw = translated(parent_raw, fragment.offset);
        if owns_box(self.document, fragment) {
            self.report(fragment, raw);
        }
        let child_raw = children_offset(self.document, fragment, raw);
        for child in fragment.children.iter() {
            // A box fixed to the viewport does not move with the root
            // scroller (CSS Position 3, §3.2), as in `collect_sources`.
            let child_raw = if child.ignores_root_scroll(self.document) {
                raw
            } else {
                child_raw
            };
            self.visit(child, child_raw);
        }
    }

    /// Push the rectangle of one physical part of an owned box, at `raw`,
    /// when its source box lies in the source-coordinate domain: the bounds
    /// of its border box quad mapped into the viewport.
    ///
    /// Oracle: `fragmented-transform-quads-v1` (for example `rotate`, whose
    /// second part, 110 px right of the first, is rotated about the centre of
    /// the whole 100×250 box) and `device-pixel-boxes-v1` (`fragmented_100`,
    /// `nested`): a part's offset from the anchor is applied before the
    /// source box's transform, not after it.
    fn report(&mut self, fragment: &Fragment, raw: (f64, f64)) {
        let node = fragment.node_id;
        let sources = self.sources;
        let Some(source) = sources.get(&node) else {
            return;
        };
        if !self.resolve_world(node).source_domain {
            return;
        }
        let border_box = fragment.border_box_rect();
        let part = translated(raw, border_box.offset);
        let left = part.0 - source.anchor.0;
        let top = part.1 - source.anchor.1;
        let right = left + border_box.size.width.to_f64();
        let bottom = top + border_box.size.height.to_f64();
        let quad = [(left, top), (right, top), (right, bottom), (left, bottom)];
        let quad = self.map_to_viewport(node, quad);
        self.rects.entry(node).or_default().push(bounds(quad));
    }

    /// Map `quad`, exact in the local coordinates of `node`'s source box
    /// (from its anchor), into the viewport.
    ///
    /// Each box contributes its offset from its source parent's anchor (its
    /// own anchor at the top) after its own transformation matrix. The
    /// matrices are those of CSS Transforms 1 §3 and CSS Transforms 2 §4.1.3.
    /// The evaluation order below gives every rectangle the Chrome 147
    /// recordings hold (`fragmented-transform-quads-v1`, every recorded
    /// element in the source domain at device scales 1 and 1.25) bit for
    /// bit; where a recording does not separate it from an alternative, that
    /// is said:
    ///
    /// - Offsets of untransformed boxes outside any 3D context add up
    ///   exactly. Their sum moves the quad once, rounded to single
    ///   precision, before the next mapping level or at the top. No
    ///   recording separates this from rounding after each box, which gives
    ///   other bits once several such offsets lie above a transform (for
    ///   example wrappers at +300 and -299.5 px above a split `rotate(30deg)`
    ///   box); a capture of such a page would settle it.
    /// - A box with a transform of its own, outside its parent's 3D
    ///   context, maps the quad through its offset and its matrix at once
    ///   (see [`map_step`]): a translation and scale in single precision per
    ///   coordinate (`split-transformed-in-split-ancestor`,
    ///   `nested-split-ancestors` at 1.25), anything else in double precision
    ///   rounded to single. On this path the box's offset is rounded to
    ///   single precision first, while the 3D path and the summed offsets
    ///   keep it exact; no recording has an offset where that matters (a
    ///   fractional scroll offset or a very large one).
    /// - A box that keeps its parent's 3D rendering context adds its step to
    ///   a pending double-precision matrix instead of mapping the quad. The
    ///   first box above that is outside the context flattens the matrix
    ///   into its parent's plane, and the offsets above join it until the
    ///   next box with a transform, or the top, maps the quad through it
    ///   (`preserve-3d-translate-z` against `flat-translate-z`).
    ///
    /// The walk visits only the mapping levels, through the per-box cache of
    /// [`Self::resolve_world`]; anchors give the sum of the offsets between
    /// two levels directly.
    fn map_to_viewport(&self, node: NodeId, mut quad: Quad) -> Quad {
        let sources = self.sources;
        let mut pending: Option<TransformMatrix> = None;
        let mut current = node;
        while let Some(here) = sources.get(&current) {
            let level = self.levels.get(&current).copied().flatten();
            let level_source = level.and_then(|level| sources.get(&level));
            // The offsets of the untransformed boxes from `current` up to the
            // level, or up to the viewport when there is none, summed exactly
            // and rounded once (see above: no recording separates this from
            // rounding after each box).
            let target = level_source.map_or((0.0, 0.0), |source| source.anchor);
            let shift = (here.anchor.0 - target.0, here.anchor.1 - target.1);
            match pending {
                // `current` lies outside the 3D context unless it is the level
                // itself, so the pending matrix is flattened into its plane.
                Some(inner) if level != Some(current) => {
                    let shifted = TransformMatrix::translation(shift.0, shift.1, 0.0).concat(inner);
                    pending = Some(shifted.flattened());
                }
                Some(_) => {}
                None => quad = moved(quad, shift),
            }
            let Some(source) = level_source else {
                break;
            };
            let parent = source
                .parent
                .and_then(|id| sources.get(&id).map(|parent| (id, parent)));
            let offset = parent.map_or(source.anchor, |(_, parent)| {
                (
                    source.anchor.0 - parent.anchor.0,
                    source.anchor.1 - parent.anchor.1,
                )
            });
            let own = source.local_transform;
            let translation = TransformMatrix::translation(offset.0, offset.1, 0.0);
            match pending {
                Some(inner) if source.in_3d => {
                    pending = Some(translation.concat(own.matrix.concat(inner)));
                }
                Some(inner) => {
                    let flat = translation.concat(own.matrix.concat(inner)).flattened();
                    quad = map_matrix(flat, quad);
                    pending = None;
                }
                None if source.in_3d => pending = Some(translation.concat(own.matrix)),
                None => {
                    // `WorldTransform::translate` rounds the offset to single
                    // precision, unlike the other paths; no recording covers
                    // an offset where that changes the result.
                    let step = WorldTransform::translate(offset.0, offset.1)
                        .then(WorldTransform(own))
                        .0;
                    quad = map_step(step, quad);
                }
            }
            let Some((parent, _)) = parent else {
                break;
            };
            current = parent;
        }
        match pending {
            Some(matrix) => map_matrix(matrix, quad),
            None => quad,
        }
    }

    /// The cached state of `node`: the transform it applies itself and
    /// whether it lies in the source-coordinate domain, computed and cached
    /// with its nearest mapping level for its whole source chain when
    /// missing.
    ///
    /// A box lies in the domain when it, or any source ancestor, is a
    /// transformed box that continues across fragments or has promoted
    /// transformed ancestors. Its own transform is its transformation matrix
    /// (CSS Transforms 1 §3), resolved by `collect_sources` against the whole
    /// reference box. A box is a mapping level when that matrix is not the
    /// identity or when it keeps its parent's 3D rendering context.
    ///
    /// The chain is walked upwards without recursion, up to the first cached
    /// box, so resolving every box stays linear in the number of source
    /// boxes. A box whose chain loops has no transform and lies outside the
    /// domain, as does every box whose chain reaches such a box.
    fn resolve_world(&mut self, node: NodeId) -> SourceWorld {
        let outside = SourceWorld {
            transform: WorldTransform::IDENTITY,
            source_domain: false,
        };
        if self.levels.contains_key(&node) {
            if let Some(world) = self.worlds.get(&node) {
                return *world;
            }
        }
        if self.looping.contains(&node) {
            return outside;
        }
        let sources = self.sources;
        let mut chain = Vec::new();
        let mut on_chain = HashSet::new();
        let mut inherited = (false, None);
        let mut looped = false;
        let mut current = Some(node);
        while let Some(id) = current {
            if self.looping.contains(&id) {
                looped = true;
                break;
            }
            if let (Some(world), Some(level)) = (self.worlds.get(&id), self.levels.get(&id)) {
                inherited = (world.source_domain, *level);
                break;
            }
            let Some(source) = sources.get(&id) else {
                // A parent without a source box: the chain starts here.
                break;
            };
            if !on_chain.insert(id) {
                looped = true;
                break;
            }
            chain.push((id, source));
            current = source.parent;
        }
        if looped {
            for (id, _) in chain {
                self.looping.insert(id);
                self.worlds.insert(id, outside);
            }
            return outside;
        }
        let (mut domain, mut level) = inherited;
        let mut resolved = outside;
        for (id, source) in chain.into_iter().rev() {
            domain |= source.transformed_continuation || source.promoted_ancestry;
            if source.in_3d || source.local_transform.matrix != TransformMatrix::IDENTITY {
                level = Some(id);
            }
            resolved = SourceWorld {
                transform: WorldTransform(source.local_transform),
                source_domain: domain,
            };
            self.worlds.insert(id, resolved);
            self.levels.insert(id, level);
        }
        resolved
    }
}

/// Move each corner by `shift` and round it to single precision.
fn moved(quad: Quad, shift: (f64, f64)) -> Quad {
    quad.map(|(x, y)| (single(x + shift.0), single(y + shift.1)))
}

/// Map each corner through one box's step, `step`, as the engine's forward
/// client geometry maps a point (`WorldTransform::map` in `hit_geometry`):
/// a transform tagged as a 2D translation and scale (`axis_2d`) computes
/// `x * scale + translation` in single precision, each product and sum
/// rounded, and any other transform goes through [`map_matrix`].
fn map_step(step: AppliedTransform, quad: Quad) -> Quad {
    let Some(axis) = step.axis_2d else {
        return map_matrix(step.matrix, quad);
    };
    quad.map(|(x, y)| {
        let x = (x as f32) * axis.scale[0] + axis.translation[0];
        let y = (y as f32) * axis.scale[1] + axis.translation[1];
        (saturate(f64::from(x)), saturate(f64::from(y)))
    })
}

/// Map each corner through `matrix` in double precision and round it to
/// single precision.
///
/// The corner is taken as (x, y, 0, 1) and the result divided by its w, as in
/// CSS Transforms 2 §4.2. The arithmetic follows the engine's forward client
/// geometry (`WorldTransform::map` in `hit_geometry`): a w that is zero or
/// not a normal number leaves the point undivided, the division multiplies
/// by w's reciprocal, and the result saturates as [`saturate`] describes.
fn map_matrix(matrix: TransformMatrix, quad: Quad) -> Quad {
    let m = matrix.0;
    quad.map(|(x, y)| {
        let px = x * m[0] + y * m[4] + m[12];
        let py = x * m[1] + y * m[5] + m[13];
        let w = x * m[3] + y * m[7] + m[15];
        if w != 1.0 && w.is_normal() {
            let reciprocal = 1.0 / w;
            (saturate(px * reciprocal), saturate(py * reciprocal))
        } else {
            (saturate(px), saturate(py))
        }
    })
}

/// `value` rounded to single precision.
fn single(value: f64) -> f64 {
    f64::from(value as f32)
}

/// A mapped coordinate in single precision, kept within the bound the
/// engine's other client geometry uses (`f32::MAX` divided by a million, in
/// double precision), with a value that is not a number taken as zero. A
/// degenerate projection thus yields a finite rectangle, never NaN or
/// infinity.
fn saturate(value: f64) -> f64 {
    let limit = f64::from((f64::from(f32::MAX) / 1_000_000.0) as f32);
    if value.is_nan() {
        0.0
    } else {
        single(value.clamp(-limit, limit))
    }
}

/// The bounding box of a quad, in single precision: CSSOM View 1 §6 reports
/// each box fragment's border area as the smallest rectangle containing it.
fn bounds(quad: Quad) -> SceneRect {
    let corners = quad.map(|(x, y)| (x as f32, y as f32));
    let left = corners.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
    let top = corners.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
    let right = corners
        .iter()
        .map(|p| p.0)
        .fold(f32::NEG_INFINITY, f32::max);
    let bottom = corners
        .iter()
        .map(|p| p.1)
        .fold(f32::NEG_INFINITY, f32::max);
    SceneRect {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    }
}

#[cfg(test)]
mod tests {
    use super::super::fragment_client_rects;
    use super::*;
    use div_dom::ElementTag;
    use div_geometry::{LayoutUnit, Length, PhysicalOffset, PhysicalRect, PhysicalSize};
    use div_layout::{resolved_transform_for_reference_box, FragmentBoxGeometry};
    use div_style::{
        ComputedStyle, ComputedStyleFields, LengthValue, TransformList, TransformOperation,
        TransformStyle,
    };
    use serde_json::Value;

    /// The recorded device scales, with their keys in the oracle.
    const SCALES: [(&str, f32); 2] = [("1", 1.0), ("1.25", 1.25)];

    /// The recorded Chrome 147 page: `fragmented-transform-quads-v1`.
    fn oracle() -> Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(
            "../../tests/fidelity/fixtures/fragmented-transform-quads-v1/chromium-linux.json",
        );
        let text = std::fs::read_to_string(&path).expect("the recorded oracle is readable");
        serde_json::from_str(&text).expect("the recorded oracle is JSON")
    }

    /// `getClientRects()` of element `id` in `case` at device scale `scale`,
    /// in CSS px.
    fn recorded(oracle: &Value, scale: &str, case: &str, id: &str) -> Vec<SceneRect> {
        let cases = oracle["scales"][scale]
            .as_array()
            .unwrap_or_else(|| panic!("scale {scale} is recorded"));
        let page = cases
            .iter()
            .find(|page| page["case"] == case)
            .unwrap_or_else(|| panic!("{case} is recorded"));
        let rects = page["elements"][id]["client_rects"]
            .as_array()
            .unwrap_or_else(|| panic!("{case} records {id}"));
        rects
            .iter()
            .map(|rect| {
                let n = |i: usize| rect[i].as_f64().expect("a number") as f32;
                SceneRect {
                    x: n(0),
                    y: n(1),
                    width: n(2),
                    height: n(3),
                }
            })
            .collect()
    }

    fn unit(value: f32) -> LayoutUnit {
        LayoutUnit::from_f32(value)
    }

    fn size(width: f32, height: f32) -> PhysicalSize {
        PhysicalSize::new(unit(width), unit(height))
    }

    fn rotate(degrees: f32) -> TransformOperation {
        TransformOperation::Rotate(degrees)
    }

    fn rotate_3d(x: f32, y: f32, degrees: f32) -> TransformOperation {
        TransformOperation::Rotate3d {
            x,
            y,
            z: 0.0,
            degrees,
        }
    }

    fn translate(x: f32, y: f32) -> TransformOperation {
        TransformOperation::Translate(LengthValue::px(x), LengthValue::px(y))
    }

    fn scale(factor: f32) -> TransformOperation {
        TransformOperation::Scale(factor, factor)
    }

    /// A border width at device scale `s`, laid out as whole device pixels:
    /// the layout whose rectangles the recording reproduces bit for bit at
    /// 1.25 (`rotate-bordered`, `rotate-clone`, `nested-split-ancestors`).
    fn border(width: f32, s: f32) -> f32 {
        (width * s).floor()
    }

    /// One box of a recorded page laid out at a device scale, in device px.
    /// `x` is its inline offset and `top..bottom` its block extent in the
    /// unfragmented multicol flow, both from `#mc`'s content box; the columns
    /// cut that flow into parts.
    struct Spec {
        id: &'static str,
        /// The parent box, or `None` for a child of `#mc`.
        parent: Option<&'static str>,
        x: f32,
        top: f32,
        bottom: f32,
        width: f32,
        transform: Vec<TransformOperation>,
        origin_at_corner: bool,
        preserve_3d: bool,
        /// The parent's `perspective` distance, which layout records on this
        /// box's first part.
        perspective: Option<f32>,
    }

    fn spec(
        id: &'static str,
        parent: Option<&'static str>,
        x: f32,
        (top, bottom): (f32, f32),
        width: f32,
    ) -> Spec {
        Spec {
            id,
            parent,
            x,
            top,
            bottom,
            width,
            transform: Vec::new(),
            origin_at_corner: false,
            preserve_3d: false,
            perspective: None,
        }
    }

    impl Spec {
        fn transform(mut self, transform: Vec<TransformOperation>) -> Self {
            self.transform = transform;
            self
        }
    }

    /// The boxes of `case` (`capture_fragmented_transform_quads_oracle.py`)
    /// laid out at device scale `s`.
    fn layout_of(case: &str, s: f32) -> Vec<Spec> {
        let tall = |transform| {
            vec![spec("t", None, 0.0, (0.0, 250.0 * s), 100.0 * s).transform(transform)]
        };
        match case {
            "plain" => tall(vec![]),
            "rotate" => tall(vec![rotate(30.0)]),
            "rotate-origin-corner" => {
                let mut boxes = tall(vec![rotate(30.0)]);
                boxes[0].origin_at_corner = true;
                boxes
            }
            "rotate-45" => tall(vec![rotate(45.0)]),
            "translate-scale" => tall(vec![translate(5.0 * s, 7.0 * s), scale(1.5)]),
            "scale-fractional" => tall(vec![scale(1.25)]),
            "translate-fractional" => tall(vec![translate(0.3 * s, 0.5 * s)]),
            "rotate-mid-column" => vec![
                spec("p", None, 0.0, (0.0, 50.0 * s), 100.0 * s),
                spec("t", None, 0.0, (50.0 * s, 300.0 * s), 100.0 * s)
                    .transform(vec![rotate(20.0)]),
            ],
            "rotate-bordered" => {
                let inset = border(5.0, s) + 7.0 * s;
                vec![
                    spec("t", None, 0.0, (0.0, 250.0 * s + 2.0 * inset), 100.0 * s)
                        .transform(vec![rotate(15.0)]),
                    spec(
                        "c",
                        Some("t"),
                        inset,
                        (inset, inset + 250.0 * s),
                        100.0 * s - 2.0 * inset,
                    ),
                ]
            }
            "ancestor-rotate" => vec![
                spec("a", None, 0.0, (0.0, 250.0 * s), 100.0 * s).transform(vec![rotate(15.0)]),
                spec("t", Some("a"), 0.0, (0.0, 250.0 * s), 100.0 * s),
            ],
            "ancestor-translate-scale" => vec![
                spec("a", None, 0.0, (0.0, 260.0 * s), 100.0 * s)
                    .transform(vec![translate(4.0 * s, 6.0 * s), scale(0.8)]),
                spec("p", Some("a"), 0.0, (0.0, 60.0 * s), 100.0 * s),
                spec("t", Some("a"), 0.0, (60.0 * s, 260.0 * s), 100.0 * s),
            ],
            "split-in-split-ancestor" => {
                let pad = 5.0 * s;
                vec![
                    spec("a", None, 0.0, (0.0, 270.0 * s + 2.0 * pad), 100.0 * s)
                        .transform(vec![translate(3.0 * s, 4.0 * s), rotate(10.0)]),
                    spec("b", Some("a"), pad, (pad, pad + 150.0 * s), 90.0 * s),
                    spec(
                        "t",
                        Some("a"),
                        pad,
                        (pad + 150.0 * s, pad + 270.0 * s),
                        90.0 * s,
                    ),
                ]
            }
            "split-transformed-in-split-ancestor" => {
                let pad = 5.0 * s;
                vec![
                    spec("a", None, 0.0, (0.0, 210.0 * s + 2.0 * pad), 100.0 * s)
                        .transform(vec![rotate(-8.0)]),
                    spec("b", Some("a"), pad, (pad, pad + 90.0 * s), 90.0 * s),
                    spec(
                        "t",
                        Some("a"),
                        pad,
                        (pad + 90.0 * s, pad + 210.0 * s),
                        90.0 * s,
                    )
                    .transform(vec![translate(2.5 * s, 0.0), scale(1.1)]),
                ]
            }
            "unsplit-transformed-in-split-ancestor" => vec![
                spec("a", None, 0.0, (0.0, 260.0 * s), 100.0 * s).transform(vec![rotate(12.0)]),
                spec("b", Some("a"), 0.0, (0.0, 100.0 * s), 100.0 * s),
                spec("t", Some("a"), 0.0, (100.0 * s, 160.0 * s), 100.0 * s)
                    .transform(vec![rotate(30.0)]),
                spec("q", Some("a"), 0.0, (160.0 * s, 260.0 * s), 100.0 * s),
            ],
            "nested-split-ancestors" => {
                let (edge, pad) = (border(2.0, s), 3.0 * s);
                let inner = 260.0 * s;
                vec![
                    spec("a", None, 0.0, (0.0, inner + 2.0 * (pad + edge)), 100.0 * s)
                        .transform(vec![scale(0.9)]),
                    spec(
                        "b",
                        Some("a"),
                        edge,
                        (edge, edge + inner + 2.0 * pad),
                        100.0 * s - 2.0 * edge,
                    )
                    .transform(vec![rotate(5.0)]),
                    spec(
                        "t",
                        Some("b"),
                        edge + pad,
                        (edge + pad, edge + pad + inner),
                        100.0 * s - 2.0 * (edge + pad),
                    ),
                ]
            }
            _ => {
                // The 3D pages: `a` with `transform-style` and, for some,
                // `perspective`, and its child `t`.
                let (keeps, perspective, turned) = match case {
                    "preserve-3d" => (true, None, true),
                    "flat" => (false, None, true),
                    "preserve-3d-perspective" => (true, Some(200.0), true),
                    "flat-perspective" => (false, Some(200.0), true),
                    "preserve-3d-translate-z" => (true, Some(300.0), false),
                    "flat-translate-z" => (false, Some(300.0), false),
                    _ => panic!("{case} is not a modelled page"),
                };
                let mut a = spec("a", None, 0.0, (0.0, 250.0 * s), 100.0 * s);
                a.preserve_3d = keeps;
                let mut t = spec("t", Some("a"), 0.0, (0.0, 250.0 * s), 100.0 * s);
                if turned {
                    a.transform = vec![rotate_3d(0.0, 1.0, 20.0)];
                    t.transform = vec![rotate_3d(1.0, 0.0, 30.0)];
                } else {
                    t.transform = vec![TransformOperation::Translate3d(
                        LengthValue::px(0.0),
                        LengthValue::px(0.0),
                        LengthValue::px(40.0 * s),
                    )];
                }
                t.perspective = perspective.map(|distance| distance * s);
                vec![a, t]
            }
        }
    }

    /// The page of the capture script: a root and `#mc`, the multi-column
    /// container at (10, 10) CSS px, 320×120, three 100 px columns 10 px
    /// apart, holding `boxes` in document order.
    struct Page {
        document: Document,
        mc: NodeId,
        nodes: HashMap<&'static str, NodeId>,
    }

    impl Page {
        fn new(boxes: &[Spec]) -> Self {
            let mut document = Document::new();
            let root = document.root();
            let mc = document.create_node(ElementTag::Div);
            document.append_child(root, mc);
            let mut page = Self {
                document,
                mc,
                nodes: HashMap::new(),
            };
            for spec in boxes {
                let parent = spec.parent.map_or(page.mc, |id| page.nodes[id]);
                let node = page.styled(parent, spec.transform.clone(), |style| {
                    if spec.origin_at_corner {
                        style.transform_origin = (Length::px(0.0), Length::px(0.0));
                    }
                    if spec.preserve_3d {
                        style.transform_style = TransformStyle::Preserve3d;
                    }
                });
                page.nodes.insert(spec.id, node);
            }
            page
        }

        /// A `div` under `parent` with `transform` (none when empty).
        fn element(&mut self, parent: NodeId, transform: Vec<TransformOperation>) -> NodeId {
            self.styled(parent, transform, |_| {})
        }

        fn styled(
            &mut self,
            parent: NodeId,
            transform: Vec<TransformOperation>,
            more: impl FnOnce(&mut ComputedStyleFields),
        ) -> NodeId {
            let node = self.document.create_node(ElementTag::Div);
            self.document.append_child(parent, node);
            self.document.node_mut(node).style = ComputedStyle::initial().derive(|style| {
                if !transform.is_empty() {
                    style.native_transform = Some(TransformList(transform));
                }
                more(style);
            });
            node
        }

        /// The client rectangles, in CSS px, of `columns` laid out in device
        /// px at `s` device pixels per CSS px: each value times the scale's
        /// reciprocal, as the engine reports them (`Engine::css_rect`).
        fn rects(&self, s: f32, columns: Vec<Fragment>) -> HashMap<NodeId, Vec<SceneRect>> {
            let mut mc = Fragment::new_box(self.mc, size(320.0 * s, 120.0 * s));
            mc.offset = PhysicalOffset::new(unit(10.0 * s), unit(10.0 * s));
            mc.children = columns.into();
            let mut root = Fragment::new_box(self.document.root(), size(400.0 * s, 300.0 * s));
            root.children = vec![mc].into();
            let reciprocal = 1.0 / s;
            let mut rects = fragment_client_rects(&self.document, &root);
            for rect in rects.values_mut().flatten() {
                *rect = SceneRect {
                    x: rect.x * reciprocal,
                    y: rect.y * reciprocal,
                    width: rect.width * reciprocal,
                    height: rect.height * reciprocal,
                };
            }
            rects
        }

        /// The fragments of `boxes` at device scale `s`: the parts of each
        /// box in each column, nested as the boxes are, with the slice
        /// decoration break (a continuation starts at its column's top).
        fn columns(&self, boxes: &[Spec], s: f32) -> Vec<Fragment> {
            let height = 120.0 * s;
            let end = boxes.iter().map(|spec| spec.bottom).fold(0.0, f32::max);
            (0..)
                .take_while(|column| *column as f32 * height < end)
                .flat_map(|column| {
                    boxes
                        .iter()
                        .filter(|spec| spec.parent.is_none())
                        .filter(|spec| in_column(spec, column, s))
                        .map(|spec| self.part_of(boxes, spec, column, s))
                        .collect::<Vec<_>>()
                })
                .collect()
        }

        fn part_of(&self, boxes: &[Spec], spec: &Spec, column: usize, s: f32) -> Fragment {
            let (height, pitch) = (120.0 * s, 110.0 * s);
            let column_top = column as f32 * height;
            let start = spec.top.max(column_top);
            let end = spec.bottom.min(column_top + height);
            let parent = spec
                .parent
                .and_then(|id| boxes.iter().find(|other| other.id == id));
            let at = match parent {
                Some(parent) => (spec.x - parent.x, start - parent.top.max(column_top)),
                None => (column as f32 * pitch + spec.x, start - column_top),
            };
            let children = boxes
                .iter()
                .filter(|child| child.parent == Some(spec.id) && in_column(child, column, s))
                .map(|child| self.part_of(boxes, child, column, s))
                .collect();
            let node = self.nodes[spec.id];
            let whole = (spec.width, spec.bottom - spec.top);
            let mut fragment = if spec.top < column_top || spec.bottom > column_top + height {
                part(node, at, (spec.width, end - start), whole, children)
            } else {
                let mut fragment = block(node, at, (spec.width, end - start));
                fragment.children = children.into();
                fragment
            };
            if let (Some(distance), Some(parent), true) =
                (spec.perspective, parent, spec.top >= column_top)
            {
                // The parent's `perspective` as layout records it on the
                // child's first part: translate(x, y) · perspective(d) ·
                // translate(-x, -y) about the perspective origin, by default
                // the centre of the parent's box (CSS Transforms 2, §4.1.1,
                // §8 and §9).
                let reference = PhysicalRect::new(PhysicalOffset::zero(), size(whole.0, whole.1));
                let style = &self.document.node(node).style;
                let mut resolved = resolved_transform_for_reference_box(style, reference);
                let w = -1.0 / f64::from(distance);
                let origin = (
                    f64::from(parent.width) / 2.0,
                    f64::from(parent.bottom - parent.top) / 2.0,
                );
                let mut matrix = TransformMatrix::IDENTITY;
                (matrix.0[8], matrix.0[9], matrix.0[11]) = (origin.0 * w, origin.1 * w, w);
                resolved.projection = Some(AppliedTransform::from_matrix(matrix));
                fragment.resolved_transform = Some(resolved.into());
            }
            fragment
        }
    }

    fn in_column(spec: &Spec, column: usize, s: f32) -> bool {
        let height = 120.0 * s;
        let column_top = column as f32 * height;
        spec.top < column_top + height && spec.bottom > column_top
    }

    /// One part of a box split across columns: at `at` in its parent
    /// fragment, `extent` in size, of a box `whole` in size.
    fn part(
        node: NodeId,
        at: (f32, f32),
        extent: (f32, f32),
        whole: (f32, f32),
        children: Vec<Fragment>,
    ) -> Fragment {
        let mut fragment = Fragment::new_box(node, size(extent.0, extent.1));
        fragment.offset = PhysicalOffset::new(unit(at.0), unit(at.1));
        fragment.children = children.into();
        fragment.box_geometry = Some(FragmentBoxGeometry {
            source_size: size(whole.0, whole.1),
            source_fragment_size: size(whole.0, whole.1),
            source_border_box_rect: PhysicalRect::new(
                PhysicalOffset::zero(),
                size(whole.0, whole.1),
            ),
            source_border: Default::default(),
            source_padding: Default::default(),
            stitched_size: size(whole.0, whole.1),
            writing_direction: div_geometry::WritingDirectionMode::horizontal_ltr(),
            inline_size: unit(whole.0),
            block_size: unit(extent.1),
            consumed_block_size: LayoutUnit::zero(),
            has_next: true,
            is_repeated: false,
            continuation_record: true,
        });
        fragment
    }

    /// An unsplit box at `at`.
    fn block(node: NodeId, at: (f32, f32), extent: (f32, f32)) -> Fragment {
        let mut fragment = Fragment::new_box(node, size(extent.0, extent.1));
        fragment.offset = PhysicalOffset::new(unit(at.0), unit(at.1));
        fragment
    }

    /// Lay `case` out at both recorded scales and compare every box: those
    /// in `reported` with their recorded rectangles, exactly, and every other
    /// box with no entry.
    fn check(oracle: &Value, case: &str, reported: &[&str]) {
        for (key, s) in SCALES {
            let boxes = layout_of(case, s);
            let page = Page::new(&boxes);
            let rects = page.rects(s, page.columns(&boxes, s));
            for spec in &boxes {
                let got = rects.get(&page.nodes[spec.id]);
                if reported.contains(&spec.id) {
                    let expected = recorded(oracle, key, case, spec.id);
                    assert_eq!(got, Some(&expected), "{case} {} at {key}", spec.id);
                } else {
                    assert_eq!(got, None, "{case} {} at {key}", spec.id);
                }
            }
            assert_eq!(rects.len(), reported.len(), "{case} at {key}");
        }
    }

    /// `TALL` boxes with a transform of their own: every part is rotated,
    /// scaled or moved about the whole box's origin, from its anchor. The
    /// translation and scale pages also fix single-precision arithmetic per
    /// coordinate for such a transform.
    #[test]
    fn split_box_parts_share_the_whole_box_transform() {
        let oracle = oracle();
        for case in [
            "rotate",
            "rotate-45",
            "translate-scale",
            "scale-fractional",
            "translate-fractional",
            "rotate-origin-corner",
        ] {
            check(&oracle, case, &["t"]);
        }
    }

    /// `rotate-mid-column`: the box starts 50 px down the first column, so
    /// its anchor is there; the unsplit box before it keeps its ordinary
    /// rectangle.
    #[test]
    fn anchor_is_the_first_part_wherever_it_starts() {
        check(&oracle(), "rotate-mid-column", &["t"]);
    }

    /// `rotate-bordered`: a bordered, padded box split in three and its
    /// child, which is split with it. The child lies in the domain through
    /// its parent and is placed through the parent's whole-box transform.
    #[test]
    fn child_of_a_split_transformed_box_follows_its_source_transform() {
        check(&oracle(), "rotate-bordered", &["t", "c"]);
    }

    /// `rotate-clone`: with `box-decoration-break: clone` every part has its
    /// own border and padding, so the parts are 24 px taller than their
    /// content. The reference box is the stitched box, every part's height
    /// added up, and each part of the child sits inside its own part.
    #[test]
    fn cloned_decorations_keep_the_stitched_reference_box() {
        let oracle = oracle();
        for (key, s) in SCALES {
            let inset = border(5.0, s) + 7.0 * s;
            let (column, content) = (120.0 * s - 2.0 * inset, 250.0 * s);
            let inner = [column, column, content - 2.0 * column];
            let whole = (
                100.0 * s,
                inner.iter().map(|height| height + 2.0 * inset).sum(),
            );
            let mut page = Page::new(&[]);
            let t = page.element(page.mc, vec![rotate(15.0)]);
            let c = page.element(t, vec![]);
            let columns = inner
                .iter()
                .enumerate()
                .map(|(index, &height)| {
                    let child = part(
                        c,
                        (inset, inset),
                        (100.0 * s - 2.0 * inset, height),
                        (100.0 * s - 2.0 * inset, content),
                        vec![],
                    );
                    let at = (index as f32 * 110.0 * s, 0.0);
                    part(t, at, (100.0 * s, height + 2.0 * inset), whole, vec![child])
                })
                .collect();
            let rects = page.rects(s, columns);
            for (node, id) in [(t, "t"), (c, "c")] {
                let expected = recorded(&oracle, key, "rotate-clone", id);
                assert_eq!(
                    rects.get(&node),
                    Some(&expected),
                    "rotate-clone {id} at {key}"
                );
            }
        }
    }

    /// `ancestor-rotate` and `ancestor-translate-scale`: an untransformed box
    /// split inside a split, transformed ancestor is placed through the
    /// ancestor's whole-box transform; so is an unsplit sibling.
    #[test]
    fn untransformed_boxes_in_a_split_transformed_ancestor() {
        let oracle = oracle();
        check(&oracle, "ancestor-rotate", &["a", "t"]);
        check(&oracle, "ancestor-translate-scale", &["a", "p", "t"]);
    }

    /// `split-in-split-ancestor`, `split-transformed-in-split-ancestor`,
    /// `unsplit-transformed-in-split-ancestor` and `nested-split-ancestors`:
    /// transforms compose down the source ancestors, each from its own
    /// anchor, so a part keeps its offset from its own box's first part. At
    /// device scale 1.25 the translation and scale of `t` and the scale of
    /// `a` are applied in single precision per coordinate.
    #[test]
    fn transforms_compose_down_split_source_ancestors() {
        let oracle = oracle();
        check(&oracle, "split-in-split-ancestor", &["a", "b", "t"]);
        check(
            &oracle,
            "split-transformed-in-split-ancestor",
            &["a", "b", "t"],
        );
        check(
            &oracle,
            "unsplit-transformed-in-split-ancestor",
            &["a", "b", "t", "q"],
        );
        check(&oracle, "nested-split-ancestors", &["a", "b", "t"]);
    }

    /// `preserve-3d` against `flat`, with and without the parent's
    /// perspective, and `translateZ` under a perspective: a box whose parent
    /// keeps 3D composes with the parent's full matrix; otherwise the
    /// parent's matrix is flattened first (CSS Transforms 2, §4.1.3).
    #[test]
    fn preserve_3d_keeps_the_parent_depth_and_flat_drops_it() {
        let oracle = oracle();
        for case in [
            "preserve-3d",
            "flat",
            "preserve-3d-perspective",
            "flat-perspective",
            "preserve-3d-translate-z",
            "flat-translate-z",
        ] {
            // `a` only has a transform in the turned pages; the others place
            // `t` through `a`'s perspective alone.
            let turned = !case.ends_with("translate-z");
            let reported: &[&str] = if turned { &["a", "t"] } else { &["t"] };
            check(&oracle, case, reported);
        }
    }

    /// `plain`: an untransformed split box with no transformed ancestor is
    /// outside the domain, so the caller keeps its ordinary rectangles.
    #[test]
    fn boxes_outside_the_domain_get_nothing() {
        check(&oracle(), "plain", &[]);
    }

    /// Five thousand untransformed boxes nested in the split `rotate` box,
    /// each the same size at the same place: every one of them reports
    /// exactly the recorded `rotate` rectangles of the rotated box itself.
    #[test]
    fn a_deep_chain_below_one_transform_reports_like_the_transformed_box() {
        // Source collection and this walk recurse once per nested box, and
        // so does dropping the fragment tree; give them room.
        std::thread::Builder::new()
            .stack_size(1 << 28)
            .spawn(|| {
                let oracle = oracle();
                let depth = 5_000;
                let mut page = Page::new(&[]);
                let mut chain = vec![page.element(page.mc, vec![rotate(30.0)])];
                for _ in 0..depth {
                    let parent = chain[chain.len() - 1];
                    chain.push(page.element(parent, vec![]));
                }
                let columns = [(0.0, 120.0), (110.0, 120.0), (220.0, 10.0)]
                    .into_iter()
                    .flat_map(|(x, height)| {
                        chain.iter().rev().fold(Vec::new(), |inner, &node| {
                            let at = if node == chain[0] {
                                (x, 0.0)
                            } else {
                                (0.0, 0.0)
                            };
                            vec![part(node, at, (100.0, height), (100.0, 250.0), inner)]
                        })
                    })
                    .collect();
                let rects = page.rects(1.0, columns);
                let expected = recorded(&oracle, "1", "rotate", "t");
                assert_eq!(rects.len(), depth + 1);
                for node in &chain {
                    assert_eq!(rects.get(node), Some(&expected));
                }
            })
            .expect("the test thread starts")
            .join()
            .expect("the deep chain is mapped");
    }

    /// A source parent chain that loops must end: its boxes are treated as
    /// having no transform and get nothing, and so does a box below them.
    #[test]
    fn a_looping_parent_chain_reports_nothing() {
        let mut document = Document::new();
        let root = document.root();
        let x = document.create_node(ElementTag::Div);
        let y = document.create_node(ElementTag::Div);
        let z = document.create_node(ElementTag::Div);
        for node in [x, y, z] {
            document.append_child(root, node);
        }
        let source = |parent| SourceBox {
            anchor: (0.0, 0.0),
            parent: Some(parent),
            local_transform: AppliedTransform::IDENTITY,
            transformed_continuation: true,
            promoted_ancestry: false,
            retained_box: true,
            in_3d: false,
        };
        let sources = HashMap::from([(x, source(y)), (y, source(x)), (z, source(x))]);
        let mut tree = Fragment::new_box(NodeId::NONE, size(100.0, 100.0));
        tree.children = vec![
            block(z, (0.0, 0.0), (10.0, 10.0)),
            block(x, (0.0, 0.0), (10.0, 10.0)),
            block(y, (0.0, 0.0), (10.0, 10.0)),
            block(z, (0.0, 0.0), (10.0, 10.0)),
        ]
        .into();
        let mut rects = HashMap::new();
        project_fragments(
            &document,
            &tree,
            (0.0, 0.0),
            &sources,
            &mut HashMap::new(),
            &mut rects,
        );
        assert!(rects.is_empty());
    }
}
