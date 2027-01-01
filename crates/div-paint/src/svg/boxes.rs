//! `clip-path` and `mask` references of boxes: HTML elements and the outer
//! `svg` (CSS Masking 1). User space starts at the top left corner of the
//! border box, which is the reference box, and its unit is a CSS pixel.

use div_dom::{Document, Namespace, NodeId};
use div_geometry::{PhysicalOffset, PhysicalRect};
use div_layout::Fragment;
use div_style::SvgReference;
use div_svg::clip::ClipPath;
use div_svg::mask::Mask;
use div_svg::paint::to_sk_matrix;
use div_svg::transform::Matrix;
use div_svg::Rect;
use skia_safe::canvas::SaveLayerFlags;
use skia_safe::{BlendMode, ClipOp, Paint, Picture, Rect as SkRect};

use super::style::{Source, Viewport};
use super::{Canvas, Painter, Space};

/// A box's user space.
struct UserSpace {
    to_canvas: skia_safe::Matrix,
    reference_box: Rect,
}

impl UserSpace {
    fn new(doc: &Document, border_box: PhysicalRect, offset: PhysicalOffset) -> Self {
        let zoom = doc.zoom();
        let origin = Matrix::translate(
            (offset.left + border_box.x()).to_f64(),
            (offset.top + border_box.y()).to_f64(),
        );
        Self {
            to_canvas: to_sk_matrix(&origin.then_apply(&Matrix::scale(zoom, zoom))),
            reference_box: Rect::new(
                0.0,
                0.0,
                (border_box.width().to_f64() / zoom) as f32,
                (border_box.height().to_f64() / zoom) as f32,
            ),
        }
    }

    fn viewport(&self) -> Viewport {
        Viewport {
            width: self.reference_box.width,
            height: self.reference_box.height,
        }
    }

    /// Draw `content` in this space onto what the canvas's top layer holds,
    /// keeping the layer only where `content` is.
    fn keep_inside(&self, canvas: &Canvas, content: impl FnOnce(&Canvas)) {
        let mut paint = Paint::default();
        paint.set_blend_mode(BlendMode::DstIn);
        canvas.save_layer_owned(None, Some(&paint), SaveLayerFlags::empty());
        canvas.concat(&self.to_canvas);
        content(canvas);
        canvas.restore();
    }
}

fn clip_of(doc: &Document, node: NodeId, viewport: Viewport) -> Option<ClipPath> {
    let source = Source { doc };
    let reference = &source.style(node).clip_path;
    // Without a fragment to look up there is no clipPath. Skip the
    // traversal state and the reference budget in this common case.
    reference.fragment()?;
    Painter::new(source).clip_path(reference, viewport, &mut Vec::new())
}

/// Whether the box is a `foreignObject`'s, whose effects are painted around
/// it, with those of the other SVG elements.
pub(crate) fn is_html_in_svg(doc: &Document, node: NodeId) -> bool {
    if node.is_none() {
        return false;
    }
    let data = doc.node(node);
    data.namespace == Namespace::Svg && data.local_name() == Some("foreignObject")
}

/// A box's `clip-path` that is applied to the canvas until `end`.
pub(crate) struct BoxClip {
    /// The clip, when it is not a path and so is drawn over the content.
    mask: Option<(ClipPath, UserSpace)>,
}

impl BoxClip {
    /// Start clipping to what the box's `clip-path` refers to. `None` when it
    /// refers to no `clipPath`; the box is not clipped then.
    pub(crate) fn begin(
        canvas: &Canvas,
        doc: &Document,
        fragment: &Fragment,
        offset: PhysicalOffset,
    ) -> Option<Self> {
        if is_html_in_svg(doc, fragment.node_id) {
            return None;
        }
        let space = UserSpace::new(doc, fragment.border_box_rect(), offset);
        let clip = clip_of(doc, fragment.node_id, space.viewport())?;
        canvas.save();
        if let Some(path) = clip.path_based_clip(space.reference_box) {
            canvas.clip_path(
                &path.with_transform(&space.to_canvas),
                ClipOp::Intersect,
                true,
            );
            return Some(Self { mask: None });
        }
        canvas.save_layer_owned(None, None, SaveLayerFlags::empty());
        Some(Self {
            mask: Some((clip, space)),
        })
    }

    /// Stop clipping. The canvas is as `begin` left it.
    pub(crate) fn end(self, canvas: &Canvas) {
        if let Some((clip, space)) = &self.mask {
            space.keep_inside(canvas, |canvas| {
                clip.paint_mask(canvas, space.reference_box)
            });
            canvas.restore();
        }
        canvas.restore();
    }
}

/// A box's `mask` that refers to an element, applied until `end`.
pub(crate) struct BoxMask {
    /// `None` when the reference is to no `mask`: a transparent black image,
    /// which hides the box.
    mask: Option<Mask<Picture>>,
    space: UserSpace,
}

impl BoxMask {
    /// Start a layer for what the mask is applied to. `None` without a
    /// reference.
    pub(crate) fn begin(
        canvas: &Canvas,
        doc: &Document,
        fragment: &Fragment,
        offset: PhysicalOffset,
    ) -> Option<Self> {
        let source = Source { doc };
        let reference = &source.style(fragment.node_id).mask_image;
        if *reference == SvgReference::None {
            return None;
        }
        let space = UserSpace::new(doc, fragment.border_box_rect(), offset);
        let mask = Painter::new(source).mask(
            canvas,
            reference,
            Space {
                base: skia_safe::Matrix::new_identity(),
                to_host: Matrix::IDENTITY,
                viewport: space.viewport(),
            },
        );
        canvas.save();
        // The mask is painted in the border box (the initial `mask-clip`).
        let area = &space.reference_box;
        let area = if mask.is_some() {
            SkRect::from_xywh(area.x, area.y, area.width, area.height)
        } else {
            SkRect::new_empty()
        };
        canvas.clip_rect(space.to_canvas.map_rect(area).0, ClipOp::Intersect, true);
        canvas.save_layer_owned(None, None, SaveLayerFlags::empty());
        Some(Self { mask, space })
    }

    /// Apply the mask and draw the layer. The canvas is as `begin` left it.
    pub(crate) fn end(self, canvas: &Canvas) {
        if let Some(mask) = &self.mask {
            self.space.keep_inside(canvas, |canvas| {
                mask.paint_mask(canvas, self.space.reference_box)
            });
        }
        canvas.restore();
        canvas.restore();
    }
}

/// The part of a box that its `clip-path` reference leaves, for hit tests.
#[derive(Clone, Debug)]
pub struct BoxClipRegion {
    path: skia_safe::Path,
}

impl BoxClipRegion {
    /// The region of a `width` by `height` border box, in layout pixels from
    /// its top left corner. `None` when the box is not clipped, or by a clip
    /// that is not a path.
    pub fn of(doc: &Document, fragment: &Fragment, width: f32, height: f32) -> Option<Self> {
        let node = fragment.node_id;
        let border_box = SkRect::from_wh(width, height);
        if let Some(path) = crate::effects::clip_region(doc, fragment, border_box) {
            return Some(Self { path });
        }
        let zoom = doc.zoom() as f32;
        let reference_box = Rect::new(0.0, 0.0, width / zoom, height / zoom);
        let clip = clip_of(
            doc,
            node,
            Viewport {
                width: reference_box.width,
                height: reference_box.height,
            },
        )?;
        let path = clip.path_based_clip(reference_box)?;
        Some(Self {
            path: path.with_transform(&skia_safe::Matrix::scale((zoom, zoom))),
        })
    }

    /// The smallest box around the region: left, top, right and bottom.
    pub fn bounds(&self) -> [f32; 4] {
        let bounds = self.path.compute_tight_bounds();
        [bounds.left, bounds.top, bounds.right, bounds.bottom]
    }

    /// Whether the region holds the point. A rectangle is without its right
    /// and bottom edges, like a box.
    pub fn contains(&self, x: f32, y: f32) -> bool {
        match self.path.is_rect() {
            Some((rect, ..)) => {
                x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom
            }
            None => self.path.contains((x, y)),
        }
    }
}
