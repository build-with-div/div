//! `div-svg` drawing on the recording facade, so that the recording knows
//! every draw: what an element changed can then be damaged alone.

use div_svg::canvas::Canvas;
use skia_safe::canvas::SaveLayerFlags;
use skia_safe::{ClipOp, Matrix, Paint, Path, Picture, Rect, M44};

use crate::paint_record::PaintCanvas;

impl Canvas for dyn PaintCanvas {
    fn save(&self) {
        <dyn PaintCanvas>::save(self);
    }

    fn save_layer(&self, paint: Option<&Paint>) {
        self.save_layer_owned(None, paint, SaveLayerFlags::empty());
    }

    fn restore(&self) {
        <dyn PaintCanvas>::restore(self);
    }

    fn concat(&self, matrix: &Matrix) {
        <dyn PaintCanvas>::concat(self, matrix);
    }

    fn set_matrix(&self, matrix: &M44) {
        <dyn PaintCanvas>::set_matrix(self, matrix);
    }

    fn local_to_device(&self) -> M44 {
        <dyn PaintCanvas>::local_to_device(self)
    }

    fn clip_rect(&self, rect: Rect, op: ClipOp, anti_alias: bool) {
        <dyn PaintCanvas>::clip_rect(self, rect, op, anti_alias);
    }

    fn clip_path(&self, path: &Path, op: ClipOp, anti_alias: bool) {
        <dyn PaintCanvas>::clip_path(self, path, op, anti_alias);
    }

    fn draw_rect(&self, rect: Rect, paint: &Paint) {
        <dyn PaintCanvas>::draw_rect(self, rect, paint);
    }

    fn draw_oval(&self, rect: Rect, paint: &Paint) {
        <dyn PaintCanvas>::draw_oval(self, rect, paint);
    }

    fn draw_path(&self, path: &Path, paint: &Paint) {
        <dyn PaintCanvas>::draw_path(self, path, paint);
    }

    fn draw_picture(&self, picture: &Picture) {
        <dyn PaintCanvas>::draw_picture(self, picture, None, None);
    }
}
