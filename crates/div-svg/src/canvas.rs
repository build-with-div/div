//! What shapes, clips and masks are drawn on.
//!
//! Painting needs few canvas operations. A caller that records them for more
//! than their pixels, to know what an element damages for one, implements
//! [`Canvas`] for its own recorder; everyone else passes a Skia canvas.

use skia_safe::canvas::SaveLayerRec;
use skia_safe::{ClipOp, Matrix, Paint, Path, Picture, Rect, M44};

/// The canvas operations SVG painting uses, with Skia's meaning.
pub trait Canvas {
    fn save(&self);
    /// A layer without bounds, composited with `paint`.
    fn save_layer(&self, paint: Option<&Paint>);
    fn restore(&self);
    fn concat(&self, matrix: &Matrix);
    fn set_matrix(&self, matrix: &M44);
    fn local_to_device(&self) -> M44;
    fn clip_rect(&self, rect: Rect, op: ClipOp, anti_alias: bool);
    fn clip_path(&self, path: &Path, op: ClipOp, anti_alias: bool);
    fn draw_rect(&self, rect: Rect, paint: &Paint);
    fn draw_oval(&self, rect: Rect, paint: &Paint);
    fn draw_path(&self, path: &Path, paint: &Paint);
    fn draw_picture(&self, picture: &Picture);
}

impl Canvas for skia_safe::Canvas {
    fn save(&self) {
        skia_safe::Canvas::save(self);
    }

    fn save_layer(&self, paint: Option<&Paint>) {
        let layer = SaveLayerRec::default();
        skia_safe::Canvas::save_layer(
            self,
            &match paint {
                Some(paint) => layer.paint(paint),
                None => layer,
            },
        );
    }

    fn restore(&self) {
        skia_safe::Canvas::restore(self);
    }

    fn concat(&self, matrix: &Matrix) {
        skia_safe::Canvas::concat(self, matrix);
    }

    fn set_matrix(&self, matrix: &M44) {
        skia_safe::Canvas::set_matrix(self, matrix);
    }

    fn local_to_device(&self) -> M44 {
        skia_safe::Canvas::local_to_device(self)
    }

    fn clip_rect(&self, rect: Rect, op: ClipOp, anti_alias: bool) {
        skia_safe::Canvas::clip_rect(self, rect, op, anti_alias);
    }

    fn clip_path(&self, path: &Path, op: ClipOp, anti_alias: bool) {
        skia_safe::Canvas::clip_path(self, path, op, anti_alias);
    }

    fn draw_rect(&self, rect: Rect, paint: &Paint) {
        skia_safe::Canvas::draw_rect(self, rect, paint);
    }

    fn draw_oval(&self, rect: Rect, paint: &Paint) {
        skia_safe::Canvas::draw_oval(self, rect, paint);
    }

    fn draw_path(&self, path: &Path, paint: &Paint) {
        skia_safe::Canvas::draw_path(self, path, paint);
    }

    fn draw_picture(&self, picture: &Picture) {
        skia_safe::Canvas::draw_picture(self, picture, None, None);
    }
}
