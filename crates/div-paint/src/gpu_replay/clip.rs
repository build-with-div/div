//! A clipped saveLayer can move Ganesh's layer origin. Even when all
//! geometry is inside the clip, that translation can change antialiased
//! coverage before opacity or blending. Keep the original origin when
//! damage reaches a layer edge. Still clip the right and bottom, and
//! leave damage entirely inside a solid region or outside the layer alone.
use super::{union, IRect};
use crate::damage::{ClipDependent, PaintChunks};

impl ClipDependent {
    pub(crate) fn with_layer(mut self, layered: bool) -> Self {
        self.layered |= layered;
        self
    }
}

pub(super) fn expand(chunks: &PaintChunks, scale: f32, viewport: IRect, mut clip: IRect) -> IRect {
    if chunks.clip_sensitive || !chunks.backdrops.is_empty() {
        clip = viewport;
    } else if clip != viewport {
        // Expanding for a rounded edge may cut another draw earlier in
        // paint order. Stop only when another pass cannot enlarge the clip.
        loop {
            let before = clip;
            for draw in &chunks.dependent {
                let b = draw.bounds;
                let bounds = IRect::from_ltrb(
                    (b.left * scale).floor() as i32,
                    (b.top * scale).floor() as i32,
                    (b.right * scale).ceil() as i32,
                    (b.bottom * scale).ceil() as i32,
                );
                let inside = draw.inside;
                if clip.left >= (inside.left * scale).ceil() as i32
                    && clip.top >= (inside.top * scale).ceil() as i32
                    && clip.right <= (inside.right * scale).floor() as i32
                    && clip.bottom <= (inside.bottom * scale).floor() as i32
                {
                    continue;
                }
                if IRect::intersect(&clip, &bounds).is_some() {
                    if draw.layered {
                        clip.left = viewport.left;
                        clip.top = viewport.top;
                    }
                    clip = IRect::intersect(&union(clip, bounds), &viewport).unwrap_or(viewport);
                }
            }
            if clip == before || clip == viewport {
                break;
            }
        }
    }
    clip
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::damage::ChunkScope;
    use crate::paint_record::PaintCanvas;
    use skia_safe::{surfaces, Paint, Rect};

    #[test]
    fn layered_edges_keep_their_origin_without_expanding_unrelated_damage() {
        let mut surface = surfaces::raster_n32_premul((800, 600)).unwrap();
        let canvas = surface.canvas();
        let scope = ChunkScope::new(canvas, false);
        let drawing: &dyn PaintCanvas = canvas;
        let box_rect = Rect::from_xywh(100., 80., 200., 100.);
        drawing.save_layer_opacity_f(0.5);
        drawing.draw_round_rect(box_rect, 10., 10., &Paint::default());
        drawing.restore();
        drawing.draw_round_rect(
            box_rect.with_offset((360., 0.)),
            10.,
            10.,
            &Paint::default(),
        );
        let chunks = scope.finish();
        let viewport = IRect::from_wh(800, 600);
        let update = |x, y| expand(&chunks, 1., viewport, IRect::from_xywh(x, y, 1, 3));
        // An edge of the opacity group, an ordinary edge, a caret in
        // the interior and an unrelated update outside both boxes.
        assert_eq!(update(103, 83), IRect::from_wh(301, 181));
        assert_eq!(update(463, 83), IRect::from_ltrb(459, 79, 661, 181));
        assert_eq!(update(150, 120), IRect::from_xywh(150, 120, 1, 3));
        assert_eq!(update(720, 500), IRect::from_xywh(720, 500, 1, 3));
    }
}
