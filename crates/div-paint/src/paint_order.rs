//! Ordinary child phases shared by fragment painting and input ordering.

use div_geometry::PhysicalOffset;
use div_layout::Fragment;
use div_style::{AppliedTransform, ComputedStyle, Float, Position, Transform2D};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum InFlowPaintPhase {
    BlockBackground,
    Float,
    Atomic,
    StackingContext,
}

pub fn in_flow_paint_phase(style: &ComputedStyle) -> InFlowPaintPhase {
    if style.position != Position::Static
        || style.opacity < 1.0
        || style.transform != Transform2D::IDENTITY
        || style.has_compositing_effect()
        || !style.perspective.is_none()
        || style.transform_style == div_style::TransformStyle::Preserve3d
        || style.filter_blur > 0.0
        || style.filter_grayscale > 0.0
        || style.has_clip_path()
        || style.has_mask()
        || style.has_paint_containment()
    {
        InFlowPaintPhase::StackingContext
    } else if style.float != Float::None {
        InFlowPaintPhase::Float
    } else if style.display.is_inline_level() || style.display.is_flex() || style.display.is_grid()
    {
        InFlowPaintPhase::Atomic
    } else {
        InFlowPaintPhase::BlockBackground
    }
}

/// How near the centre of `child` is in the scene `parent` maps into, in
/// steps of 1/256 pixel; `around` is the corner its offset counts from. The
/// scene's planes are ordered by it, so two that cross are not cut apart.
pub fn scene_depth(parent: AppliedTransform, child: &Fragment, around: PhysicalOffset) -> i64 {
    let mut to_scene = parent.concat(AppliedTransform::translation(
        (around.left + child.offset.left).to_f32(),
        (around.top + child.offset.top).to_f32(),
    ));
    if let Some(transform) = &child.resolved_transform {
        to_scene = to_scene.concat(transform.local_applied);
    }
    let (x, y) = (
        child.size.width.to_f64() / 2.0,
        child.size.height.to_f64() / 2.0,
    );
    let m = &to_scene.matrix.0;
    let z = m[2] * x + m[6] * y + m[14];
    let w = m[3] * x + m[7] * y + m[15];
    (z / w * 256.0).round() as i64
}
