//! When radii exceed the inner box, the painter clips the sides separately.
//! Two aliased side polygons can both discard a pixel on their shared
//! diagonal. Keep just the join between their outer and inner vertices.
use super::{PaintCanvas, Point, Rect, Samples};

pub(crate) fn square_joins(canvas: &dyn PaintCanvas, outer: Rect, inner: Rect, radii: [Point; 4]) {
    if inner.is_empty() {
        return;
    }
    for (radius, bounds) in radii.into_iter().zip([
        Rect::from_ltrb(outer.left, outer.top, inner.left, inner.top),
        Rect::from_ltrb(inner.right, outer.top, outer.right, inner.top),
        Rect::from_ltrb(inner.right, inner.bottom, outer.right, outer.bottom),
        Rect::from_ltrb(outer.left, inner.bottom, inner.left, outer.bottom),
    ]) {
        if radius.x == 0. && radius.y == 0. && !bounds.is_empty() {
            Samples::Join(bounds).record(canvas);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::damage::ChunkScope;
    use skia_safe::surfaces;

    #[test]
    fn only_square_joins_of_split_sides_need_a_patch() {
        let mut surface = surfaces::raster_n32_premul((320, 200)).unwrap();
        let canvas = surface.canvas();
        let scope = ChunkScope::new(canvas, false);
        let outer = Rect::from_xywh(8., 10., 200., 80.);
        canvas.translate((10., 4.));
        let mut radii = [Point::new(0., 0.); 4];
        radii[0] = Point::new(78., 78.);
        square_joins(canvas, outer, outer.with_inset((2., 2.)), radii);
        let chunks = scope.finish();
        let joins: Vec<_> = chunks
            .samples
            .iter()
            .map(|sample| match sample {
                Samples::Join(r) => *r,
                _ => panic!("unexpected sample"),
            })
            .collect();
        assert_eq!(
            joins,
            [
                Rect::from_xywh(216., 14., 2., 2.),
                Rect::from_xywh(216., 92., 2., 2.),
                Rect::from_xywh(18., 92., 2., 2.),
            ]
        );
    }
}
