//! The context methods that take a `Path2D`: `Canvas2DRecorderContext`'s
//! `fill`, `stroke`, `clip`, `isPointInPath` and `isPointInStroke` overloads
//! (`modules/canvas/canvas2d/canvas_2d_recorder_context.cc`, Chromium BSD).
//! Each runs the default path's code on the `Path2D`'s path, in the current
//! user space.

use super::{CanvasRenderingContext2D, FillRule, PaintType};
use crate::Path2D;

impl CanvasRenderingContext2D {
    /// `fill(path, fillRule)`.
    pub fn fill_path2d(&mut self, path: &Path2D, fill_rule: FillRule) {
        let mut path = path.canvas_path().clone();
        self.draw_path_internal(&mut path, PaintType::Fill, fill_rule);
    }

    /// `stroke(path)`.
    pub fn stroke_path2d(&mut self, path: &Path2D) {
        let mut path = path.canvas_path().clone();
        self.draw_path_internal(&mut path, PaintType::Stroke, FillRule::NonZero);
    }

    /// `clip(path, fillRule)`.
    pub fn clip_path2d(&mut self, path: &Path2D, fill_rule: FillRule) {
        let sk_path = path.canvas_path().clone().sk_path();
        self.clip_internal(sk_path, fill_rule);
    }

    /// `isPointInPath(path, x, y, fillRule)`.
    pub fn is_point_in_path_path2d(
        &mut self,
        path: &Path2D,
        x: f64,
        y: f64,
        fill_rule: FillRule,
    ) -> bool {
        let sk_path = path.canvas_path().clone().sk_path();
        self.is_point_in_path_internal(sk_path, x, y, fill_rule)
    }

    /// `isPointInStroke(path, x, y)`.
    pub fn is_point_in_stroke_path2d(&mut self, path: &Path2D, x: f64, y: f64) -> bool {
        let sk_path = path.canvas_path().clone().sk_path();
        self.is_point_in_stroke_internal(sk_path, x, y)
    }
}
