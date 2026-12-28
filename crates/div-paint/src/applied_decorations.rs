//! Drawing the text decorations an element gets from its ancestors
//! (`div_style::decorations`).
//!
//! CSS Text Decoration 4 leaves the position and thickness of an `auto` line
//! to the browser. The rules here are fitted to pinned Chromium 147; the cases
//! `decoration-*` of `tests/fidelity/fixtures/ua-defaults-v1` check them.

use div_style::{ComputedStyle, TextDecorationSkipInk};
use div_style::{TextDecoration, TextDecorationLine, TextDecorationStyle, TextDecorationThickness};
use div_text::font::FontMetrics;
use div_text::shaping::ShapeResult;
use skia_safe::{ColorSpace, Paint, PaintCap, PaintStyle, PathEffect, Point, Rect};

use crate::decoration_baseline::DecoratingBox;
use crate::decoration_painter::{
    is_cjk_character, paint_text_decorations_tracked, DecorationPhase,
};
use crate::paint_record::PaintCanvas;
use crate::text_painter::to_sk_color4f;
use crate::underline_place;

/// Where the decorations of a text go.
pub(crate) struct Place {
    /// The start of the text's baseline.
    pub(crate) origin: (f32, f32),
    /// How long the text is.
    pub(crate) length: f32,
    /// For vertical text, which is painted turned clockwise: how wide its line
    /// is. The right side of the line is at zero.
    pub(crate) across: Option<f32>,
    /// For vertical text: how far the canvas moves for the lines, and by how
    /// many degrees it turns then.
    pub(crate) moved: Option<((f32, f32), f32)>,
    /// Whether the glyphs stand upright beside the lines.
    pub(crate) is_upright: bool,
    /// The boxes that the decorations come from, in their order.
    pub(crate) boxes: Vec<DecoratingBox>,
}

/// The text the decorations are drawn on.
struct Text<'a> {
    shape: &'a ShapeResult,
    place: &'a Place,
    style: &'a ComputedStyle,
    metrics: &'a FontMetrics,
    content: Option<&'a str>,
}

/// Draw the decorations that reach this text, in one phase.
pub(crate) fn paint(
    canvas: &dyn PaintCanvas,
    shape: &ShapeResult,
    place: &Place,
    style: &ComputedStyle,
    metrics: &FontMetrics,
    phase: DecorationPhase,
    content: Option<&str>,
) {
    let Some(decorations) = &style.decorations else {
        return;
    };
    canvas.legacy_helper_boundary();
    let text = Text {
        shape,
        place,
        style,
        metrics,
        content,
    };
    if let Some((by, degrees)) = place.moved {
        canvas.save();
        canvas.translate(Point::new(by.0, by.1));
        canvas.rotate(degrees, None);
    }
    for (decoration, around) in decorations.iter().zip(&place.boxes) {
        text.paint(canvas, decoration, around, phase);
    }
    if place.moved.is_some() {
        canvas.restore();
    }
}

impl Text<'_> {
    fn paint(
        &self,
        canvas: &dyn PaintCanvas,
        decoration: &TextDecoration,
        around: &DecoratingBox,
        phase: DecorationPhase,
    ) {
        let lines: &[TextDecorationLine] = match phase {
            DecorationPhase::BeforeText => {
                &[TextDecorationLine::UNDERLINE, TextDecorationLine::OVERLINE]
            }
            DecorationPhase::AfterText => &[TextDecorationLine::LINE_THROUGH],
        };
        let origin = self.place.origin;
        // Upright and turned text is not raised or lowered here.
        let drop = if self.place.across.is_some() {
            0.0
        } else {
            around.drop
        };
        if decoration.style == TextDecorationStyle::Wavy {
            // Waves keep the older painter until their shape is measured.
            for &line in lines {
                if decoration.line.0 & line.0 == 0 {
                    continue;
                }
                let is_under = line == TextDecorationLine::UNDERLINE;
                let style = self.style.derive(|fields| {
                    fields.text_decoration_line = line;
                    fields.text_decoration_style = decoration.style;
                    fields.text_decoration_color =
                        div_style::StyleColor::Resolved(decoration.color);
                    fields.text_decoration_thickness = decoration.thickness;
                    fields.text_underline_offset = underline_place::wave_offset(decoration, around);
                });
                paint_text_decorations_tracked(
                    canvas,
                    self.shape,
                    (origin.0, origin.1 + if is_under { drop } else { 0.0 }),
                    &style,
                    self.metrics,
                    phase,
                    self.content,
                );
            }
            return;
        }
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_color4f(to_sk_color4f(&decoration.color), None::<&ColorSpace>);
        let thickness = match decoration.thickness {
            TextDecorationThickness::Auto => around.font_size / 10.0,
            TextDecorationThickness::FromFont if self.metrics.underline_thickness > 0.0 => {
                self.metrics.underline_thickness
            }
            TextDecorationThickness::FromFont => around.font_size / 10.0,
            TextDecorationThickness::Length(length) => length.round(),
        }
        .max(1.0);
        let whole = thickness.floor();
        let double = decoration.style == TextDecorationStyle::Double;
        let baseline = origin.1;
        for &line in lines {
            if decoration.line.0 & line.0 == 0 {
                continue;
            }
            let beside = (self.place.across).and_then(|across| {
                underline_place::beside(decoration, around, line, across, thickness)
            });
            // The top of the line, and where a second one is.
            let (top, second) = if let Some(tops) = beside {
                tops
            } else if line == TextDecorationLine::UNDERLINE {
                // An underline runs straight under raised text; the others
                // follow the text.
                let gap = underline_place::gap(decoration, around, thickness);
                let top = baseline + drop + gap;
                (top, top + thickness + 1.0)
            } else if line == TextDecorationLine::OVERLINE {
                let top = baseline - self.metrics.int_ascent() - whole;
                (top, top - thickness - 1.0)
            } else {
                // As far under the top of the text as in the box that has it.
                let top = baseline - self.metrics.int_ascent();
                let middle = top + around.ascent * 2.0 / 3.0 - thickness / 2.0;
                (middle, (middle + 0.5).floor() + whole + 1.0)
            };
            let skips = line != TextDecorationLine::LINE_THROUGH;
            for top in std::iter::once(top).chain(double.then_some(second)) {
                for (from, to) in self.stretches(skips, (top + 0.5).floor(), thickness) {
                    draw(canvas, &paint, decoration.style, (from, to), top, thickness);
                }
            }
        }
    }

    /// Where glyphs' ink crosses a line at `top`, from left to right. `auto`
    /// does not skip ideographs and kana (CSS Text Decoration 4, section 5.1).
    fn ink(&self, top: f32, thickness: f32) -> Vec<(f32, f32)> {
        let skip = self.style.text_decoration_skip_ink;
        if skip == TextDecorationSkipInk::None || self.place.is_upright {
            return Vec::new();
        }
        let Some(blob) = self.shape.to_text_blob() else {
            return Vec::new();
        };
        let above = top - self.place.origin.1;
        let characters: Vec<char> = self.content.unwrap_or("").chars().collect();
        let mut ink: Vec<(f32, f32)> = blob
            .get_intercepts([above, above + thickness.floor()], None)
            .chunks_exact(2)
            .filter(|ink| {
                skip != TextDecorationSkipInk::Auto || {
                    let at = self.shape.offset_for_x_position((ink[0] + ink[1]) / 2.0);
                    !characters.get(at).is_some_and(|&c| is_cjk_character(c))
                }
            })
            .map(|ink| (ink[0] + self.place.origin.0, ink[1] + self.place.origin.0))
            .collect();
        ink.sort_by(|a, b| a.0.total_cmp(&b.0));
        ink
    }

    /// The parts of a line at `top` that no glyph's ink interrupts.
    fn stretches(&self, skips: bool, top: f32, thickness: f32) -> Vec<(f32, f32)> {
        let (left, right) = (self.place.origin.0, self.place.origin.0 + self.place.length);
        if !skips {
            return vec![(left, right)];
        }
        let gaps = self.ink(top, thickness);
        // A line stays as far from ink as it is thick.
        let margin = thickness.floor();
        let mut stretches = Vec::with_capacity(gaps.len() + 1);
        let mut from = left;
        for (start, end) in gaps {
            if start - margin > from {
                stretches.push((from, start - margin));
            }
            from = from.max(end + margin);
        }
        if from < right {
            stretches.push((from, right));
        }
        stretches
    }
}

/// One stretch of a line whose top is `top`.
fn draw(
    canvas: &dyn PaintCanvas,
    paint: &Paint,
    style: TextDecorationStyle,
    (from, to): (f32, f32),
    top: f32,
    thickness: f32,
) {
    let dotted = style == TextDecorationStyle::Dotted;
    if !dotted && style != TextDecorationStyle::Dashed {
        let top = (top + 0.5).floor();
        canvas.draw_rect(
            Rect::from_ltrb(from, top, to, top + thickness.floor()),
            paint,
        );
        return;
    }
    // Dots and dashes start and end on whole pixels. They are as thick as
    // computed, about a pixel's middle or edge for an odd or even thickness.
    let unit = thickness.round();
    let middle = (top + thickness / 2.0).floor() + if unit % 2.0 == 0.0 { 0.0 } else { 0.5 };
    let (from, to) = (from.floor(), to.floor());
    let (on, off) = if dotted {
        (unit, unit)
    } else if thickness >= 3.0 {
        (2.0 * unit, unit)
    } else {
        (3.0 * unit, 2.0 * unit)
    };
    // Dashes and round dots stretch or shrink the gaps so that the last one
    // ends where the line does; square dots do not.
    let round_dots = dotted && unit > 3.0;
    let off = if dotted && !round_dots {
        off
    } else {
        fitted_gap(to - from, on, off)
    };
    let mut paint = paint.clone();
    paint.set_style(PaintStyle::Stroke);
    paint.set_stroke_width(thickness);
    let (from, to) = if round_dots {
        paint.set_stroke_cap(PaintCap::Round);
        paint.set_path_effect(PathEffect::dash(&[0.0, on + off], 0.0));
        // Half a pixel more keeps the last dot, whose place is rounded.
        (from + unit / 2.0, to - unit / 2.0 + 0.5)
    } else {
        paint.set_path_effect(PathEffect::dash(&[on, off], 0.0));
        (from, to)
    };
    canvas.draw_line(Point::new(from, middle), Point::new(to, middle), &paint);
}

/// The gap nearest to `off` with which marks of length `on` fill `length`.
fn fitted_gap(length: f32, on: f32, off: f32) -> f32 {
    let gap = |marks: f32| (length - marks * on) / (marks - 1.0);
    let fewer = ((length + off) / (on + off)).floor();
    if fewer < 2.0 {
        return length.max(1.0);
    }
    let more = gap(fewer + 1.0);
    if more <= 0.0 || (gap(fewer) - off).abs() <= (more - off).abs() {
        gap(fewer)
    } else {
        more
    }
}
