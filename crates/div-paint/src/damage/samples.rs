//! Locations where the choice of an individual sample determines a solid
//! color. Keep these alongside damage metadata without changing the picture
//! or the fingerprints used by the processor.
use super::{with_observer, Matrix, Rect};
use crate::paint_record::PaintCanvas;
use div_layout::Fragment;
use div_style::{ComputedStyle, MaskComposite};
use skia_safe::{Image, Point};

mod joins;
mod projected;
pub(crate) use joins::square_joins;
pub(crate) use projected::projected_text;

#[derive(Clone, Copy)]
pub(crate) enum Samples {
    ProjectedText(Rect),
    Join(Rect),
    Mask(Rect),
    Texels(Rect, i32, i32),
    Pole(Point),
}

impl Samples {
    pub(crate) fn mapped(self, m: &Matrix) -> Option<Self> {
        if m.has_perspective() || m.skew_x() != 0. || m.skew_y() != 0. {
            return None;
        }
        Some(match self {
            Self::ProjectedText(r) => Self::ProjectedText(m.map_rect(r).0),
            Self::Join(r) => Self::Join(m.map_rect(r).0),
            Self::Mask(r) => Self::Mask(m.map_rect(r).0),
            Self::Texels(r, w, h) => Self::Texels(m.map_rect(r).0, w, h),
            Self::Pole(p) => Self::Pole(m.map_point(p)),
        })
    }

    fn record(self, canvas: &dyn PaintCanvas) {
        let target = canvas.raw_tracking_target();
        with_observer(target, |observer| {
            if let Some(area) = self.mapped(&target.local_to_device_as_3x3()) {
                observer.chunks.samples.push(area);
            }
        });
    }
}

pub(crate) fn mask(
    canvas: &dyn PaintCanvas,
    style: &ComputedStyle,
    fragment: &Fragment,
    bounds: Rect,
    operators: &[MaskComposite],
) {
    if !operators.contains(&MaskComposite::Exclude) || style.has_border_radius() {
        return;
    }
    for layer in &style.background_layers {
        let clip = crate::painter::background_box_rect(layer.clip, bounds, Some(fragment));
        Samples::Mask(clip).record(canvas);
    }
}

pub(crate) fn pixelated(canvas: &dyn PaintCanvas, bounds: Rect, image: &Image) {
    Samples::Texels(bounds, image.width(), image.height()).record(canvas);
}

pub(crate) fn conic(canvas: &dyn PaintCanvas, center: Point) {
    Samples::Pole(center).record(canvas);
}
