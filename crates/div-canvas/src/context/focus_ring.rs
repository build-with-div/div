//! The ring `drawFocusIfNeeded` draws. Original work. Its look comes from
//! captures of pinned Chrome 147 (`tests/fidelity/fixtures/
//! canvas-focus-ring-v1`, identical on Windows and Linux): a 5-unit wide
//! antialiased stroke of the path in #101010, with butt ends and every
//! corner rounded to a radius of 5, in user space. It is drawn under the
//! transform and the clip, but no other drawing state (style, line settings,
//! alpha, shadow, compositing, filter) applies, and the path is kept. The
//! checks on the element are the caller's.

use skia_safe::{Color, Paint, PaintStyle, Path, PathEffect};

use super::CanvasRenderingContext2D;
use crate::Path2D;

/// The ring's width and the radius its corners are rounded to.
const RING_WIDTH: f32 = 5.0;
/// The ring's colour.
const RING_COLOR: Color = Color::from_rgb(0x10, 0x10, 0x10);

impl CanvasRenderingContext2D {
    /// Draws the focus ring of the current default path, and returns where:
    /// the path's left, top, right and bottom in the bitmap, or `None` for an
    /// empty path.
    pub fn draw_focus_ring(&mut self) -> Option<[f32; 4]> {
        let path = self.path.sk_path();
        self.draw_focus_ring_internal(path)
    }

    /// Draws the focus ring of a `Path2D`'s path, and returns where.
    pub fn draw_focus_ring_path2d(&mut self, path: &Path2D) -> Option<[f32; 4]> {
        let path = path.canvas_path().clone().sk_path();
        self.draw_focus_ring_internal(path)
    }

    fn draw_focus_ring_internal(&mut self, path: Path) -> Option<[f32; 4]> {
        if path.is_empty() {
            return None;
        }
        self.ensure_backing();
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_style(PaintStyle::Stroke);
        paint.set_stroke_width(RING_WIDTH);
        paint.set_color(RING_COLOR);
        paint.set_path_effect(PathEffect::corner_path(RING_WIDTH));
        self.mark_drawn();
        let canvas = self.canvas();
        canvas.draw_path(&path, &paint);
        let (place, _) = canvas
            .local_to_device_as_3x3()
            .map_rect(path.compute_tight_bounds());
        Some([place.left, place.top, place.right, place.bottom])
    }
}
