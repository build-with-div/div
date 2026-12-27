//! Scroll bars while the user's own colours are in use: each bar has a frame,
//! and an arrow that can't scroll any further is `GrayText`. Measured in the
//! pinned Chromium at a scale of 1 (`forced-colors-v1`).

use div_dom::Document;
use div_style::{Color, ComputedStyle};
use skia_safe::{Canvas, ClipOp, Paint, PaintStyle, Rect};

use crate::painter::set_paint_css_color;

/// What a bar in the user's colours has and another one has not.
pub(crate) struct ForcedScrollbar {
    frame: Paint,
    /// The frame around a button, which goes with the page's `scrollbar-color`
    /// if `forced-color-adjust` keeps one.
    button_frame: Paint,
    unusable: Paint,
}

fn paint(color: Color) -> Paint {
    let mut paint = Paint::default();
    paint.set_anti_alias(true);
    set_paint_css_color(&mut paint, &color);
    paint
}

impl ForcedScrollbar {
    pub(crate) fn of(doc: &Document, style: &ComputedStyle) -> Option<Self> {
        let forced = doc.forced_colors?;
        let own = style.scrollbar_thumb_color;
        Some(Self {
            frame: paint(forced.canvas_text_color()),
            button_frame: paint(own.unwrap_or_else(|| forced.canvas_text_color())),
            unusable: paint(own.unwrap_or_else(|| forced.gray_text_color())),
        })
    }

    /// The colours of the two arrows, the one at the start first.
    pub(crate) fn arrows<'a>(&'a self, thumb: &'a Paint, usable: [bool; 2]) -> [&'a Paint; 2] {
        usable.map(|usable| if usable { thumb } else { &self.unusable })
    }

    /// The frame of a bar whose buttons are `button` long.
    pub(crate) fn paint_frame(&self, canvas: &Canvas, bar: Rect, horizontal: bool, button: f32) {
        stroke(canvas, bar, &self.frame);
        let ends = if horizontal {
            [
                Rect::new(bar.left, bar.top, bar.left + button, bar.bottom),
                Rect::new(bar.right - button, bar.top, bar.right, bar.bottom),
            ]
        } else {
            [
                Rect::new(bar.left, bar.top, bar.right, bar.top + button),
                Rect::new(bar.left, bar.bottom - button, bar.right, bar.bottom),
            ]
        };
        for end in ends {
            canvas.save();
            canvas.clip_rect(end, ClipOp::Intersect, false);
            stroke(canvas, bar, &self.button_frame);
            canvas.restore();
        }
    }
}

/// A line of one CSS pixel inside the edge of `rect`.
fn stroke(canvas: &Canvas, rect: Rect, color: &Paint) {
    let mut line = color.clone();
    line.set_anti_alias(false);
    line.set_style(PaintStyle::Stroke);
    line.set_stroke_width(1.0);
    canvas.draw_rect(rect.with_inset((0.5, 0.5)), &line);
}
