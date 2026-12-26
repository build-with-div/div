//! Font metrics and the baseline a line aligns on.
//!
//! Specifications: CSS Inline Layout 3, §3.2 "Baselines and Metrics", and CSS
//! Writing Modes 4, §4 "Inline-level Alignment".

use div_style::FontOrientation;

/// The dominant baseline of a line of text (CSS Inline Layout 3, §4.1
/// "Dominant Baselines").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FontBaseline {
    /// The bottom of most Latin letters.
    #[default]
    Alphabetic,
    /// The middle of the em box.
    Central,
}

impl FontBaseline {
    /// The dominant baseline of text set in `orientation`: central for
    /// vertical text that is `mixed` or `upright`, alphabetic for horizontal
    /// and sideways text (CSS Writing Modes 4, §4.2 "Text Baselines").
    pub fn for_orientation(orientation: FontOrientation) -> Self {
        match orientation {
            FontOrientation::Horizontal | FontOrientation::VerticalRotated => Self::Alphabetic,
            FontOrientation::VerticalMixed | FontOrientation::VerticalUpright => Self::Central,
        }
    }
}

/// Metrics of one face at its used size, in CSS pixels.
///
/// Heights above the alphabetic baseline and depths below it are both
/// positive. These are metrics of the face as a whole, not of any one glyph
/// (CSS Inline Layout 3, §3.2.1 "Ascent and Descent Metrics").
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FontMetrics {
    // The design grid the face is drawn on.
    /// Font design units in one em.
    pub units_per_em: u16,

    // The height of a line.
    /// Height above the baseline (CSS Inline Layout 3, §3.2.1).
    pub ascent: f32,
    /// Depth below the baseline (CSS Inline Layout 3, §3.2.1).
    pub descent: f32,
    /// Recommended space between lines, which `line-height: normal` adds
    /// (CSS Inline Layout 3, §3.2.2 "Line Gap Metrics").
    pub line_gap: f32,
    /// Ascent, descent and line gap together, before any rounding.
    pub line_spacing: f32,

    // The size of representative glyphs.
    /// Height of capital letters (CSS Inline Layout 3, §3.2, "cap-height").
    pub cap_height: f32,
    /// Height of short lowercase letters (CSS Inline Layout 3, §3.2,
    /// "x-height").
    pub x_height: f32,
    /// Advance of the digit zero, U+0030.
    pub zero_width: f32,

    // Line decorations, from top to bottom.
    /// Distance from the baseline up to the overline (CSS Text Decoration 4,
    /// §2.5 "Determining the Position and Thickness of Line Decorations").
    pub overline_offset: f32,
    /// Distance from the baseline up to the line-through (CSS Text Decoration
    /// 4, §2.5).
    pub strikeout_position: f32,
    /// Line-through thickness the face recommends (CSS Text Decoration 4,
    /// §2.4 "Text Decoration Line Thickness").
    pub strikeout_thickness: f32,
    /// Distance from the baseline down to the underline (CSS Text Decoration
    /// 4, §2.8.2 "Using Font Metrics for Automatic Positioning").
    pub underline_offset: f32,
    /// Underline thickness the face recommends (CSS Text Decoration 4, §2.4).
    pub underline_thickness: f32,
}

impl FontMetrics {
    /// Metrics that take no space, for text without a face.
    pub const fn zero() -> Self {
        Self {
            units_per_em: 0,
            ascent: 0.0,
            descent: 0.0,
            line_gap: 0.0,
            line_spacing: 0.0,
            cap_height: 0.0,
            x_height: 0.0,
            zero_width: 0.0,
            overline_offset: 0.0,
            strikeout_position: 0.0,
            strikeout_thickness: 0.0,
            underline_offset: 0.0,
            underline_thickness: 0.0,
        }
    }

    /// These metrics with the ascent and descent measured from `baseline`.
    ///
    /// Line layout adjusts both by the dominant baseline's offset from the
    /// alphabetic one (CSS Inline Layout 3, §5.3). A face without a central
    /// baseline of its own has it halfway between its over and under edges
    /// (CSS Writing Modes 4, §4.2 "Text Baselines").
    ///
    /// The halves are whole pixels that add up to the horizontal line's
    /// height, so a line keeps its height in both directions; the odd pixel
    /// goes to the ascent. Every other metric stays relative to the alphabetic
    /// baseline.
    pub fn relative_to_baseline(&self, baseline: FontBaseline) -> Self {
        match baseline {
            FontBaseline::Alphabetic => *self,
            FontBaseline::Central => {
                let height = self.int_ascent() + self.int_descent();
                let descent = (height / 2.0).floor();
                Self {
                    ascent: height - descent,
                    descent,
                    ..*self
                }
            }
        }
    }

    /// The ascent in whole pixels, as line layout uses it.
    #[inline]
    pub fn int_ascent(&self) -> f32 {
        self.ascent.round()
    }

    /// The descent in whole pixels, as line layout uses it.
    #[inline]
    pub fn int_descent(&self) -> f32 {
        self.descent.round()
    }

    /// The height of a `line-height: normal` line in whole pixels.
    ///
    /// The line has the ascent, the descent and the line gap (CSS Inline Layout
    /// 3, §5.3 "Calculating the Logical Height Contributions of Inline Boxes").
    /// Rounding them one by one before adding is not in the specification: the
    /// layout tests expect it (`sp11_round20_fix_tests` and later rounds).
    #[inline]
    pub fn int_line_spacing(&self) -> f32 {
        self.int_ascent() + self.int_descent() + self.line_gap.round()
    }
}

impl Default for FontMetrics {
    fn default() -> Self {
        Self::zero()
    }
}

#[cfg(test)]
mod unit_tests {
    use super::*;

    fn metrics(ascent: f32, descent: f32, line_gap: f32) -> FontMetrics {
        FontMetrics {
            ascent,
            descent,
            line_gap,
            line_spacing: ascent + descent + line_gap,
            x_height: 7.0,
            ..FontMetrics::zero()
        }
    }

    #[test]
    fn line_spacing_adds_parts_rounded_one_by_one() {
        let metrics = metrics(10.4, 3.4, 0.4);
        assert_eq!((metrics.int_ascent(), metrics.int_descent()), (10.0, 3.0));
        // The unrounded sum, 14.2, would round to 14.
        assert_eq!(metrics.int_line_spacing(), 13.0);
    }

    #[test]
    fn alphabetic_metrics_are_unchanged() {
        let metrics = metrics(12.8, 3.2, 1.0);
        assert_eq!(
            metrics.relative_to_baseline(FontBaseline::Alphabetic),
            metrics
        );
    }

    #[test]
    fn central_baseline_halves_the_line_height() {
        // Ahem at 16px: 12.8 above the baseline and 3.2 below it.
        let alphabetic = metrics(12.8, 3.2, 1.0);
        let central = alphabetic.relative_to_baseline(FontBaseline::Central);
        assert_eq!((central.ascent, central.descent), (8.0, 8.0));
        assert_eq!(central.int_line_spacing(), alphabetic.int_line_spacing());
        assert_eq!(central.x_height, alphabetic.x_height);
    }

    #[test]
    fn central_baseline_keeps_an_odd_line_height() {
        let alphabetic = metrics(15.0, 4.0, 0.0);
        let central = alphabetic.relative_to_baseline(FontBaseline::Central);
        assert_eq!((central.ascent, central.descent), (10.0, 9.0));
        assert_eq!(central.int_line_spacing(), alphabetic.int_line_spacing());
    }

    #[test]
    fn only_vertical_text_with_upright_glyphs_is_centered() {
        for (orientation, baseline) in [
            (FontOrientation::Horizontal, FontBaseline::Alphabetic),
            (FontOrientation::VerticalMixed, FontBaseline::Central),
            (FontOrientation::VerticalUpright, FontBaseline::Central),
            (FontOrientation::VerticalRotated, FontBaseline::Alphabetic),
        ] {
            assert_eq!(FontBaseline::for_orientation(orientation), baseline);
        }
    }
}
