//! `perspective`: an element looks at its children from a distance (CSS
//! Transforms 2, section 4).

use std::sync::Arc;

use div_dom::ElementTag;
use div_geometry::PhysicalOffset;
use div_style::{AppliedTransform, ComputedStyle, TransformMatrix};

use crate::layout_context::LayoutDocument;
use crate::{Fragment, ResolvedFragmentTransform};

/// The eye of an element with `perspective`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Perspective {
    distance: f64,
    /// Where it looks, in the coordinates of the fragment at hand.
    origin: (f64, f64),
}

impl Perspective {
    /// What `fragment` gives its children: its own perspective, or for a
    /// fragment that is no element's box the one it is in.
    pub(crate) fn for_children(
        document: &dyn LayoutDocument,
        fragment: &Fragment,
        around: Option<Self>,
    ) -> Option<Self> {
        if !fragment.owns_element_box() {
            return around;
        }
        let node = document.node(fragment.node_id);
        if node.tag == ElementTag::Text {
            return around;
        }
        let distance = node.style.perspective_distance()?;
        let area = fragment.border_box_rect();
        let along = |length: div_geometry::Length, start: f64, size: f64| {
            start
                + f64::from(div_style::transform_length_for_reference_box(
                    length,
                    size as f32,
                ))
        };
        let (x, y) = node.style.perspective_origin;
        Some(Self {
            distance,
            origin: (
                along(x, area.x().to_f64(), area.width().to_f64()),
                along(y, area.y().to_f64(), area.height().to_f64()),
            ),
        })
    }

    /// The same eye in the coordinates of a child at `offset`.
    pub(crate) fn from_child(self, offset: PhysicalOffset) -> Self {
        Self {
            distance: self.distance,
            origin: (
                self.origin.0 - offset.left.to_f64(),
                self.origin.1 - offset.top.to_f64(),
            ),
        }
    }

    /// The projection around the eye.
    pub(crate) fn projection(self) -> AppliedTransform {
        let (x, y) = self.origin;
        // translate(x, y) · perspective(distance) · translate(-x, -y), by
        // columns.
        let w = -1.0 / self.distance;
        AppliedTransform::from_matrix(TransformMatrix([
            1.0,
            0.0,
            0.0,
            0.0, //
            0.0,
            1.0,
            0.0,
            0.0, //
            x * w,
            y * w,
            1.0,
            w, //
            0.0,
            0.0,
            0.0,
            1.0,
        ]))
    }
}

/// [`seen`], for a fragment to keep: nothing without a transform, which is
/// what nearly all boxes have.
pub(crate) fn kept(
    fragment: &Fragment,
    style: &ComputedStyle,
    eye: Option<Perspective>,
) -> Option<Arc<ResolvedFragmentTransform>> {
    style
        .has_transform()
        .then(|| Arc::new(seen(fragment, style, eye)))
}

/// The used transform of an element's fragment as `eye` sees it.
pub(crate) fn seen(
    fragment: &Fragment,
    style: &ComputedStyle,
    eye: Option<Perspective>,
) -> ResolvedFragmentTransform {
    let mut resolved = crate::resolved_fragment_transform(fragment, style);
    if let Some(eye) = eye.filter(|_| style.has_transform()) {
        let projection = eye.projection();
        resolved.local_applied = projection.concat(resolved.local_applied);
        resolved.projection = Some(projection);
    }
    resolved
}
