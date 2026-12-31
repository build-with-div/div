//! Full retained transforms for native geometry and element hit testing.
//!
//! Float geometry boundaries follow pinned Chromium 147.0.7727.50 ui/gfx.
//! The retained matrix remains double precision; clipping and hit coordinates
//! use inverse plane projection after checking the full matrix is invertible.

use div_compositor::SceneRect;
use div_geometry::LayoutUnit;
use div_style::TransformMatrix;
use div_style::{AppliedTransform, AxisTransform2d};

#[derive(Debug, Clone, Copy)]
pub(crate) struct WorldTransform(pub(crate) AppliedTransform);

/// Both directions of the transforms kept by one hit map. Most
/// boxes have only the four floats of an axis transform. Explicit
/// matrices, even an explicit identity, keep all sixteen doubles.
#[derive(Default)]
pub(super) struct Worlds {
    forward: crate::NodeTable<StoredWorld>,
    matrices: Vec<TransformMatrix>,
    clips: Vec<Contour>,
}

/// A matrix index belongs to the map that made it. The map drops all
/// of its entries before reusing the storage for the next walk.
#[derive(Clone, Copy, Debug)]
pub(super) enum StoredWorld {
    Axis(AxisTransform2d),
    Matrix(usize),
}

impl StoredWorld {
    pub(super) fn translation(x: f32, y: f32) -> Self {
        Self::Axis(AxisTransform2d {
            translation: [x, y],
            ..AxisTransform2d::IDENTITY
        })
    }
}

impl Worlds {
    pub(super) fn emptied(mut self) -> Self {
        self.forward = self.forward.emptied();
        self.clips.clear();
        self.matrices.clear();
        self
    }

    pub(super) fn keep(&mut self, world: WorldTransform) -> StoredWorld {
        if let Some(axis) = world.0.axis_2d {
            return StoredWorld::Axis(axis);
        }
        let index = self.matrices.len();
        self.matrices.push(world.0.matrix);
        StoredWorld::Matrix(index)
    }

    pub(super) fn keep_first(&mut self, node: div_dom::NodeId, world: WorldTransform) {
        if !self.contains_key(&node) {
            let kept = self.keep(world);
            *self.forward.place(node) = Some(kept);
        }
    }

    pub(super) fn contains_key(&self, node: &div_dom::NodeId) -> bool {
        self.forward.contains_key(node)
    }

    pub(super) fn retained(&self) -> usize {
        self.forward.retained()
    }

    pub(super) fn get(&self, node: &div_dom::NodeId) -> Option<WorldTransform> {
        Some(self.restore(*self.forward.get(node)?))
    }

    fn restore(&self, stored: StoredWorld) -> WorldTransform {
        WorldTransform(match stored {
            StoredWorld::Axis(axis) => AppliedTransform::from_axis(axis),
            StoredWorld::Matrix(index) => AppliedTransform::from_matrix(self.matrices[index]),
        })
    }

    pub(super) fn project(&self, stored: StoredWorld, x: f32, y: f32) -> (f32, f32) {
        match stored {
            StoredWorld::Axis(axis) => map_axis(axis, x, y),
            StoredWorld::Matrix(_) => self.restore(stored).project_point(x, y),
        }
    }
}

/// A box inherits its parent's clip path, with zero or more extra
/// contours. Indices stay inside this hit map. Appending another clip
/// shares all earlier ones, without a reference-counted list per box.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ClipList(Option<std::num::NonZeroUsize>);

#[derive(Clone)]
struct Contour {
    parent: ClipList,
    inverse: StoredWorld,
    clip: super::HitClip,
}

impl Worlds {
    fn append(&mut self, contour: Contour) -> ClipList {
        self.clips.push(contour);
        ClipList(std::num::NonZeroUsize::new(self.clips.len()))
    }

    pub(super) fn push_clip(
        &mut self,
        list: &mut ClipList,
        inverse: WorldTransform,
        clip: super::HitClip,
    ) {
        let inverse = self.keep(inverse);
        *list = self.append(Contour {
            parent: *list,
            inverse,
            clip,
        });
    }

    pub(super) fn contains(&self, mut list: ClipList, x: f32, y: f32) -> bool {
        while let Some(index) = list.0 {
            let one = &self.clips[index.get() - 1];
            let (x, y) = self.project(one.inverse, x, y);
            if !one.clip.contains(x, y) {
                return false;
            }
            list = one.parent;
        }
        true
    }

    // Crossing a structural boundary can remove clips from the middle
    // of the chain. Only copy links whose parent changed. This path is
    // specific to authored projections.
    pub(super) fn without(
        &mut self,
        mut list: ClipList,
        crosses: impl Fn(&super::HitClip) -> bool,
    ) -> ClipList {
        let mut chain = Vec::new();
        while let Some(index) = list.0 {
            chain.push(index);
            list = self.clips[index.get() - 1].parent;
        }
        for index in chain.into_iter().rev() {
            let one = &self.clips[index.get() - 1];
            if !crosses(&one.clip) {
                list = if one.parent == list {
                    ClipList(Some(index))
                } else {
                    self.append(Contour {
                        parent: list,
                        ..one.clone()
                    })
                };
            }
        }
        list
    }
}

#[test]
fn siblings_keep_independent_clip_paths_after_a_structural_crossing() {
    let mut map = Worlds::default();
    let clip = |width| super::HitClip {
        width,
        height: 80.,
        clip_x: true,
        clip_y: true,
        radii: [(0., 0.); 4],
        structural_projection: None,
        region: None,
    };
    let mut path = ClipList::default();
    let plain = WorldTransform::translate(-8., -3.);
    map.push_clip(&mut path, plain, clip(20.));
    let ancestor = path;
    map.push_clip(
        &mut path,
        WorldTransform::from_matrix(plain.0.matrix),
        clip(10.),
    );
    map.push_clip(&mut path, WorldTransform::translate(-11., -6.), clip(15.));
    assert_eq!(path, map.without(path, |_| false));
    assert_eq!(map.clips.len(), 3);
    let crossed = map.without(path, |c| c.width == 10.);
    assert_eq!(map.clips.len(), 4);
    assert!(map.contains(ancestor, 10., 4.));
    assert!(!map.contains(crossed, 10., 4.));
    assert!(map.contains(crossed, 21., 10.));
    assert!(!map.contains(path, 21., 10.));
    assert!(map.contains(path, 12., 8.));
    let fresh = map.emptied();
    assert!(fresh.clips.is_empty());
    assert!(fresh.matrices.is_empty());
}

impl Worlds {
    // A box has no pointer targets in this viewport if *all* points
    // project above or all project below its [0, height) in local space.
    // Use the same inverse transform, precision and clamping as a query.
    pub(super) fn outside_rows(&self, stored: StoredWorld, w: f32, h: f32, height: f32) -> bool {
        match stored {
            StoredWorld::Axis(axis) => {
                if !axis.scale[1].is_finite() || !axis.translation[1].is_finite() {
                    return false;
                }
                let a = map_axis(axis, 0., 0.).1;
                let b = map_axis(axis, 0., h).1;
                (a < 0. && b < 0.) || (a >= height && b >= height)
            }
            StoredWorld::Matrix(index) => {
                outside_matrix_rows(&self.matrices[index].0, w as f64, h as f64, height)
                    .unwrap_or(false)
            }
        }
    }
}

// Bound the exact sequence of operations in WorldTransform::project.
// Components may be correlated. Treating their ranges independently
// can only widen the result. Keep the box whenever projection may clamp
// at the eye plane or any intermediate could become non-finite.
fn outside_matrix_rows(m: &[f64; 16], width: f64, height: f64, local_height: f32) -> Option<bool> {
    if !m[10].is_normal() || !local_height.is_finite() || local_height <= 0. {
        return None;
    }
    let xy = |row: usize| {
        let x = m[row] * width;
        let y = m[row + 4] * height;
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        Some((x.min(0.) + y.min(0.), x.max(0.) + y.max(0.)))
    };
    let (lo, hi) = xy(2)?;
    let z0 = -(lo + m[14]) / m[10];
    let z1 = -(hi + m[14]) / m[10];
    if !z0.is_finite() || !z1.is_finite() {
        return None;
    }
    let component = |row: usize| {
        let (lo, hi) = xy(row)?;
        let a = m[row + 8] * z0;
        let b = m[row + 8] * z1;
        if !a.is_finite() || !b.is_finite() {
            return None;
        }
        let lo = lo + a.min(b) + m[row + 12];
        let hi = hi + a.max(b) + m[row + 12];
        (lo.is_finite() && hi.is_finite()).then_some((lo, hi))
    };
    let (w_min, w_max) = component(3)?;
    if w_min <= 0. {
        return None;
    }
    let (y_min, y_max) = component(1)?;
    // Positive w. The largest denominator is closest to zero on
    // either side, including values that round to signed zero.
    Some(
        (y_max < 0. && clamp_geometry(y_max / w_max) < 0.)
            || (y_min > 0. && clamp_geometry(y_min / w_max) >= local_height),
    )
}

fn map_axis(axis: AxisTransform2d, x: f32, y: f32) -> (f32, f32) {
    (
        clamp_geometry((x * axis.scale[0] + axis.translation[0]) as f64),
        clamp_geometry((y * axis.scale[1] + axis.translation[1]) as f64),
    )
}

fn clamp_geometry(value: f64) -> f32 {
    // gfx::FloatGeometrySaturationHandler<float>::max() divides by double 1e6
    // and stores float. Keep that boundary rather than using f32 division.
    const LIMIT: f32 = (f32::MAX as f64 / 1_000_000.0) as f32;
    if value.is_nan() {
        0.0
    } else {
        value.clamp(-(LIMIT as f64), LIMIT as f64) as f32
    }
}

pub(crate) fn enclosing_layout_rect(rect: SceneRect) -> SceneRect {
    // PhysicalRect::EnclosingRect uses fixed-point floor/ceil of the four
    // float edges. This is a geometry operation; raster equality stays exact.
    let x = LayoutUnit::from_f32_floor(rect.x);
    let y = LayoutUnit::from_f32_floor(rect.y);
    let right = LayoutUnit::from_f32_ceil(rect.x + rect.width);
    let bottom = LayoutUnit::from_f32_ceil(rect.y + rect.height);
    SceneRect {
        x: x.to_f32(),
        y: y.to_f32(),
        width: (right - x).to_f32(),
        height: (bottom - y).to_f32(),
    }
}

impl WorldTransform {
    pub(crate) const IDENTITY: Self = Self(AppliedTransform::IDENTITY);

    #[cfg(test)]
    fn from_matrix(matrix: TransformMatrix) -> Self {
        Self(AppliedTransform::from_matrix(matrix))
    }

    /// The matrix `matrix(a, b, c, d, e, f)` of CSS.
    pub(crate) fn affine([a, b, c, d, e, f]: [f64; 6]) -> Self {
        let mut matrix = TransformMatrix::IDENTITY;
        (matrix.0[0], matrix.0[1], matrix.0[4], matrix.0[5]) = (a, b, c, d);
        (matrix.0[12], matrix.0[13]) = (e, f);
        Self(AppliedTransform::from_matrix(matrix))
    }

    pub(crate) fn translate(x: f64, y: f64) -> Self {
        Self(AppliedTransform::translation(x as f32, y as f32))
    }

    pub(crate) fn then(self, rhs: Self) -> Self {
        Self(self.0.concat(rhs.0))
    }

    pub(crate) fn is_invertible(self) -> bool {
        self.0.is_invertible()
    }

    pub(crate) fn inverse(self) -> Option<Self> {
        self.0.inverse().map(Self)
    }

    /// The matrix at the next flat element boundary. An ancestor's original
    /// full invertibility remains a separate input eligibility condition.
    pub(crate) fn flattened(self) -> Self {
        Self(self.0.flattened())
    }

    /// Forward MapPointInternal for client rectangles. Unlike raster clipping,
    /// this geometry operation divides by a normal negative w as well.
    fn map(self, x: f32, y: f32) -> (f32, f32) {
        if let Some(axis) = self.0.axis_2d {
            // AxisTransform2d::MapPoint performs each product and sum in
            // float. Its source representation survives matrix identity.
            return map_axis(axis, x, y);
        }
        let m = self.0.matrix.0;
        let (x, y) = (x as f64, y as f64);
        // MapVector2 omits depth rather than adding a zero depth product.
        let px = x * m[0] + y * m[4] + m[12];
        let py = x * m[1] + y * m[5] + m[13];
        let w = x * m[3] + y * m[7] + m[15];
        if w != 1.0 && w.is_normal() {
            let reciprocal = 1.0 / w;
            (
                clamp_geometry(px * reciprocal),
                clamp_geometry(py * reciprocal),
            )
        } else {
            (clamp_geometry(px), clamp_geometry(py))
        }
    }

    /// ProjectPoint on an already inverted full matrix, as used by Blink's
    /// HitTestingTransformState::MappedPoint. The boolean reports clamping for
    /// ProjectQuad; point hit testing uses the projected coordinates directly.
    fn project(self, x: f32, y: f32) -> ((f32, f32), bool) {
        if self.0.axis_2d.is_some() {
            return (self.map(x, y), false);
        }
        let m = self.0.matrix.0;
        if !m[10].is_normal() {
            return ((0.0, 0.0), true);
        }
        let (x, y) = (x as f64, y as f64);
        let z = -(m[2] * x + m[6] * y + m[14]) / m[10];
        if !z.is_finite() {
            return ((0.0, 0.0), true);
        }
        let p = self.0.matrix.map_homogeneous([x, y, z, 1.0]);
        if p[3] <= 0.0 {
            const INFINITE_PROJECTION: f64 = (1_u32 << 23) as f64;
            return (
                (
                    INFINITE_PROJECTION.copysign(p[0]) as f32,
                    INFINITE_PROJECTION.copysign(p[1]) as f32,
                ),
                true,
            );
        }
        let (px, py) = if p[3] != 1.0 {
            (p[0] / p[3], p[1] / p[3])
        } else {
            (p[0], p[1])
        };
        ((clamp_geometry(px), clamp_geometry(py)), false)
    }

    pub(crate) fn project_point(self, x: f32, y: f32) -> (f32, f32) {
        self.project(x, y).0
    }

    pub(crate) fn map_rect(self, width: f32, height: f32) -> SceneRect {
        // Blink's element client/bounding geometry maps an absolute quad and
        // takes its bounding box, including for an optimized Axis transform.
        // gfx::Transform::MapRect's dimension shortcut belongs to other APIs.
        bounds([
            self.map(0.0, 0.0),
            self.map(width, 0.0),
            self.map(width, height),
            self.map(0.0, height),
        ])
    }

    pub(crate) fn project_rect(self, rect: SceneRect) -> SceneRect {
        let projected = [
            self.project(rect.x, rect.y),
            self.project(rect.x + rect.width, rect.y),
            self.project(rect.x + rect.width, rect.y + rect.height),
            self.project(rect.x, rect.y + rect.height),
        ];
        if projected.iter().all(|(_, clamped)| *clamped) {
            // gfx::Transform::ProjectQuad returns an empty quad here.
            SceneRect {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
            }
        } else {
            bounds(projected.map(|(point, _)| point))
        }
    }
}

fn bounds(points: [(f32, f32); 4]) -> SceneRect {
    let x = points.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
    let y = points.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
    let right = points.iter().map(|p| p.0).fold(f32::NEG_INFINITY, f32::max);
    let bottom = points.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
    SceneRect {
        x,
        y,
        width: right - x,
        height: bottom - y,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axis_and_explicit_matrix_keep_distinct_point_arithmetic() {
        let axis = AppliedTransform::from_axis(div_style::AxisTransform2d {
            scale: [0.1, 1.0],
            translation: [-3.0, 0.0],
        });
        let point = WorldTransform(axis).project_point(29.0, 1.0);
        let full = WorldTransform::from_matrix(axis.matrix).project_point(29.0, 1.0);
        assert_eq!(point.0.to_bits(), (-0.099_999_905_f32).to_bits());
        assert_eq!(full.0.to_bits(), (-0.099_999_96_f32).to_bits());
        assert_ne!(point.0.to_bits(), full.0.to_bits());
    }

    #[test]
    fn client_geometry_keeps_the_absolute_quad_path_for_axis_translation() {
        let world = WorldTransform::translate(16_777_216.0, 0.0);
        let rect = world.map_rect(3.25, 1.0);
        assert_eq!(rect.x, 16_777_216.0);
        assert_eq!(rect.width, 4.0);
    }

    #[test]
    fn inverse_reveal_encloses_fractional_edges_in_fixed_point() {
        assert_eq!(
            enclosing_layout_rect(SceneRect {
                x: 0.1,
                y: -0.1,
                width: 0.1,
                height: 0.1,
            }),
            SceneRect {
                x: 6.0 / 64.0,
                y: -7.0 / 64.0,
                width: 7.0 / 64.0,
                height: 7.0 / 64.0,
            }
        );
    }

    #[test]
    fn full_singular_depth_is_rejected_before_plane_projection() {
        let mut matrix = TransformMatrix::IDENTITY;
        matrix.0[10] = 0.0;
        let world = WorldTransform::from_matrix(matrix);
        assert!(!world.is_invertible());
        assert!(world.inverse().is_none());
        // Flattening a matrix does not revive its CSS subtree eligibility.
        assert!(world.flattened().is_invertible());
    }

    #[test]
    fn tilted_plane_uses_projected_inverse_instead_of_zero_depth_map() {
        let mut matrix = TransformMatrix::IDENTITY;
        matrix.0[0] = 0.5;
        matrix.0[2] = -0.75;
        matrix.0[8] = 0.75;
        matrix.0[10] = 0.5;
        let inverse = WorldTransform::from_matrix(matrix).inverse().unwrap();
        assert_eq!(inverse.project_point(20.0, 7.0), (40.0, 7.0));
        assert_ne!(inverse.map(20.0, 7.0), (40.0, 7.0));
    }

    #[test]
    fn projective_plane_retains_homogeneous_position() {
        let mut matrix = TransformMatrix::IDENTITY;
        matrix.0[3] = 0.125;
        let world = WorldTransform::from_matrix(matrix);
        assert_eq!(world.map(8.0, 4.0), (4.0, 2.0));
        assert_eq!(world.inverse().unwrap().project_point(4.0, 2.0), (8.0, 4.0));
    }

    #[test]
    fn projection_clamp_and_forward_geometry_are_distinct_source_operations() {
        let mut matrix = TransformMatrix::IDENTITY;
        matrix.0[15] = -1.0;
        let transform = WorldTransform::from_matrix(matrix);
        assert_eq!(transform.map(4.0, 2.0), (-4.0, -2.0));
        assert_eq!(
            transform.project_point(4.0, 2.0),
            (8_388_608.0, 8_388_608.0)
        );
        assert_eq!(
            transform.project_rect(SceneRect {
                x: 1.0,
                y: 1.0,
                width: 2.0,
                height: 2.0
            }),
            SceneRect {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0
            }
        );
        matrix.0[10] = 0.0;
        assert_eq!(
            WorldTransform::from_matrix(matrix).project_point(4.0, 2.0),
            (0.0, 0.0)
        );
    }

    #[test]
    fn flat_boundary_prevents_child_depth_from_entering_parent_plane() {
        let mut matrix = TransformMatrix::IDENTITY;
        matrix.0[8] = 2.0;
        matrix.0[2] = 3.0;
        let parent = WorldTransform::from_matrix(matrix);
        let child = WorldTransform::from_matrix(TransformMatrix::translation(0.0, 0.0, 5.0));
        assert_eq!(parent.then(child).map(0.0, 0.0), (10.0, 0.0));
        assert_eq!(parent.flattened().then(child).map(0.0, 0.0), (0.0, 0.0));
    }
}

#[test]
fn storing_transforms_preserves_both_matrix_kinds_and_projection() {
    let mut worlds = Worlds::default();
    let axis = WorldTransform::translate(0.125, -13.75);
    let explicit = WorldTransform::from_matrix(axis.0.matrix);
    let mut projective = TransformMatrix::IDENTITY;
    projective.0[3] = 0.001;
    projective.0[14] = -17.25;
    for input in [axis, explicit, WorldTransform::from_matrix(projective)] {
        let stored = worlds.keep(input);
        assert_eq!(worlds.restore(stored).0, input.0);
        for (x, y) in [(0.125, 1.5), (-1400., 87.5), (154.25, -0.0)] {
            let actual = worlds.project(stored, x, y);
            let expected = input.project_point(x, y);
            assert_eq!(
                (actual.0.to_bits(), actual.1.to_bits()),
                (expected.0.to_bits(), expected.1.to_bits())
            );
        }
    }
    assert_eq!(worlds.matrices.len(), 2);
    let mut doc = div_dom::Document::new();
    let node = doc.create_node(div_dom::ElementTag::Div);
    worlds.keep_first(node, axis);
    worlds.keep_first(node, explicit);
    assert_eq!(worlds.get(&node).unwrap().0, axis.0);
    let mut fresh = worlds.emptied();
    assert!(!fresh.contains_key(&node));
    assert!(fresh.matrices.is_empty());
    fresh.keep_first(node, explicit);
    assert_eq!(fresh.get(&node).unwrap().0, explicit.0);
}

#[test]
fn viewport_rejection_keeps_the_projection_boundary_and_eye_plane() {
    let mut map = Worlds::default();
    let mut misses = |matrix| {
        let stored = map.keep(WorldTransform::from_matrix(matrix));
        map.outside_rows(stored, 90., 60., 20.)
    };
    let mut m = TransformMatrix::IDENTITY;
    m.0[13] = 20.;
    assert!(misses(m));
    m.0[13] = 19.999;
    assert!(!misses(m));
    m.0[13] = -60.;
    assert!(!misses(m));
    m.0[13] -= 1e-14; // local y at the bottom edge is still below zero
    assert!(misses(m));
    m.0[13] = 30.;
    m.0[3] = -1. / 45.; // w crosses zero inside the viewport
    assert!(!misses(m));
    m.0[3] = 0.;
    m.0[5] = 0.;
    m.0[13] = -f64::MIN_POSITIVE; // rounds to negative zero in local f32
    assert!(!misses(m));
    m.0[13] = -3.;
    m.0[9] = 1.;
    m.0[14] = -4.;
    assert!(!misses(m));
    m.0[10] = 0.;
    assert!(!misses(m));
    m.0[10] = 1.;
    m.0[6] = f64::MAX;
    assert!(!misses(m));
}
