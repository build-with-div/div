//! The text half of `BaseRenderingContext2D` (`base_rendering_context_2d.cc`,
//! Chromium BSD): the text attributes, `fillText`, `strokeText` and
//! `measureText`. The algorithms are in [`crate::text`].

use div_style::{parse_literal, StyleProperty, StyleValue, TextAutospace, TypographyValue};
use div_text::shaping::TextRasterPolicy;
use std::sync::Arc;

use div_geometry::RasterConfiguration;
use div_geometry::TextEdging;
use div_text::{Font, FontCollection, FontDescription, GlyphRasterizer, TextDirection};

use super::CanvasRenderingContext2D;
use crate::math::clamp_to_f32;
use crate::state::PaintType;
use crate::text::{
    description_from_shorthand, geometric_precision_raster, is_web_font, CanvasDirection,
    CanvasFontKerning, CanvasFontStretch, CanvasFontVariantCaps, CanvasTextRendering, GlyphUnits,
    PrimaryMetrics, TextAlign, TextBaseline, TextItem, TextMetrics, TextNode, TextState,
};

/// `CanvasFontCache::ParseFont` for a canvas without a computed style: the
/// `font` shorthand, with no CSS-wide keyword.
fn parse_font(input: &str) -> Option<FontDescription> {
    match parse_literal(StyleProperty::Font, input) {
        Ok(StyleValue::Typography(TypographyValue::Font(font))) => {
            Some(description_from_shorthand(&font))
        }
        _ => None,
    }
}

/// `font` with a size in `em`, `rem` or `%` rewritten in pixels against
/// `base` (`em` and `%` against the first, `rem` against the second), as the
/// HTML Standard resolves them against the canvas element's computed font.
/// `None` when the size is already absolute.
fn resolve_relative_size(input: &str, base: (f32, f32)) -> Option<String> {
    let tokens: Vec<&str> = input.split_whitespace().collect();
    for (index, token) in tokens.iter().enumerate() {
        let (size, rest) = token
            .split_once('/')
            .map_or((*token, None), |(s, r)| (s, Some(r)));
        let digits = size
            .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '+' | '-' | 'e' | 'E')))
            .unwrap_or(size.len());
        // `e` belongs to the number only before a digit (`1e3px`, not `2em`).
        let digits = match size[..digits].find(['e', 'E']) {
            Some(at)
                if !size[at + 1..]
                    .starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '+') =>
            {
                at
            }
            _ => digits,
        };
        let (number, unit) = size.split_at(digits);
        let Ok(value) = number.parse::<f32>() else {
            continue;
        };
        let px = match unit.to_ascii_lowercase().as_str() {
            "em" => value * base.0,
            "%" => value / 100.0 * base.0,
            "rem" => value * base.1,
            // A numeric weight, or the angle of `oblique`: the size follows.
            "" | "deg" | "grad" | "rad" | "turn" => continue,
            _ => return None,
        };
        let mut rewritten: Vec<String> = tokens.iter().map(|t| t.to_string()).collect();
        rewritten[index] = match rest {
            Some(rest) => format!("{px}px/{rest}"),
            None => format!("{px}px"),
        };
        return Some(rewritten.join(" "));
    }
    None
}

/// Whether [`CanvasRenderingContext2D::set_font`] resolves this font's size
/// against the base that `set_font_size_base` sets.
pub fn font_size_is_relative(font: &str) -> bool {
    resolve_relative_size(font, (1.0, 1.0)).is_some()
}

impl CanvasRenderingContext2D {
    /// Sets what relative `font` sizes resolve against: `em_px` (for `em`
    /// and `%`) is the canvas element's computed font size and `rem_px` the
    /// root element's. A canvas without a computed style keeps 10px for
    /// both. Fonts already set keep their size.
    pub fn set_font_size_base(&mut self, em_px: f32, rem_px: f32) {
        if em_px.is_finite() && em_px > 0.0 && rem_px.is_finite() && rem_px > 0.0 {
            self.font_size_base = (em_px, rem_px);
        }
    }

    fn text_state(&self) -> &TextState {
        &self.state().text
    }

    fn text_state_mut(&mut self) -> &mut TextState {
        &mut self.state_mut().text
    }

    // ---- font ------------------------------------------------------------

    pub fn font(&self) -> String {
        self.text_state().serialize_font()
    }

    pub fn set_font(&mut self, font: &str) {
        let relative = resolve_relative_size(font, self.font_size_base);
        let state = self.text_state();
        // Re-resolve the font when its base changed: a relative size may
        // resolve differently against a new base.
        if relative.is_none()
            && font == state.unparsed_font
            && state.font.is_some()
            && !state.lang_is_dirty
        {
            return;
        }
        let Some(description) = parse_font(relative.as_deref().unwrap_or(font)) else {
            return;
        };
        let (fonts, raster) = (self.fonts.clone(), self.raster);
        let state = self.text_state_mut();
        state.set_font(description, |d| {
            GlyphUnits::of(&canvas_font(d, raster, &fonts))
        });
        state.unparsed_font = font.to_string();
    }

    /// `if (!state.HasRealizedFont()) setFont(font())`.
    fn realize_font(&mut self) {
        if self.text_state().font.is_none() {
            let font = self.font();
            self.set_font(&font);
        }
    }

    // ---- text attributes -------------------------------------------------

    pub fn text_align(&self) -> &'static str {
        self.text_state().align.name()
    }

    pub fn set_text_align(&mut self, value: &str) {
        if let Some(align) = TextAlign::parse(value) {
            self.text_state_mut().align = align;
        }
    }

    pub fn text_baseline(&self) -> &'static str {
        self.text_state().baseline.name()
    }

    pub fn set_text_baseline(&mut self, value: &str) {
        if let Some(baseline) = TextBaseline::parse(value) {
            self.text_state_mut().baseline = baseline;
        }
    }

    /// `inherit` resolves to the canvas element's direction, which is `ltr`
    /// for a canvas without a document.
    pub fn direction(&self) -> &'static str {
        match self.text_state().direction {
            CanvasDirection::Rtl => "rtl",
            CanvasDirection::Ltr | CanvasDirection::Inherit => "ltr",
        }
    }

    pub fn set_direction(&mut self, value: &str) {
        if let Some(direction) = CanvasDirection::parse(value) {
            self.text_state_mut().direction = direction;
        }
    }

    fn text_direction(&self) -> TextDirection {
        match self.text_state().direction {
            CanvasDirection::Rtl => TextDirection::Rtl,
            CanvasDirection::Ltr | CanvasDirection::Inherit => TextDirection::Ltr,
        }
    }

    pub fn letter_spacing(&self) -> String {
        self.text_state().letter_spacing.parsed.clone()
    }

    pub fn set_letter_spacing(&mut self, value: &str) {
        self.realize_font();
        if self.text_state_mut().letter_spacing.set(value) {
            let (fonts, raster) = (self.fonts.clone(), self.raster);
            let state = self.text_state_mut();
            let description = state.font.clone().expect("realized font");
            let px = state.letter_spacing.px(description.size, || {
                GlyphUnits::of(&canvas_font(&description, raster, &fonts))
            });
            state.update_font(|d| d.letter_spacing = px);
        }
    }

    pub fn word_spacing(&self) -> String {
        self.text_state().word_spacing.parsed.clone()
    }

    pub fn set_word_spacing(&mut self, value: &str) {
        self.realize_font();
        if self.text_state_mut().word_spacing.set(value) {
            let (fonts, raster) = (self.fonts.clone(), self.raster);
            let state = self.text_state_mut();
            let description = state.font.clone().expect("realized font");
            let px = state.word_spacing.px(description.size, || {
                GlyphUnits::of(&canvas_font(&description, raster, &fonts))
            });
            state.update_font(|d| d.word_spacing = px);
        }
    }

    pub fn font_kerning(&self) -> &'static str {
        self.text_state().kerning.name()
    }

    pub fn set_font_kerning(&mut self, value: &str) {
        let Some(kerning) = CanvasFontKerning::parse(value) else {
            return;
        };
        self.realize_font();
        let state = self.text_state_mut();
        state.kerning = kerning;
        state.update_font(|d| d.kerning = kerning.to_style());
    }

    pub fn font_stretch(&self) -> &'static str {
        self.text_state().stretch.name()
    }

    pub fn set_font_stretch(&mut self, value: &str) {
        let Some(stretch) = CanvasFontStretch::parse(value) else {
            return;
        };
        self.realize_font();
        let state = self.text_state_mut();
        if state.stretch == stretch {
            return;
        }
        state.stretch = stretch;
        state.update_font(|d| d.stretch = stretch.to_style());
    }

    pub fn font_variant_caps(&self) -> &'static str {
        self.text_state().variant_caps.name()
    }

    pub fn set_font_variant_caps(&mut self, value: &str) {
        let Some(caps) = CanvasFontVariantCaps::parse(value) else {
            return;
        };
        self.realize_font();
        let state = self.text_state_mut();
        state.variant_caps = caps;
        state.update_font(|d| d.variant_caps = caps.to_style());
    }

    pub fn text_rendering(&self) -> &'static str {
        self.text_state().text_rendering.name()
    }

    pub fn set_text_rendering(&mut self, value: &str) {
        let Some(rendering) = CanvasTextRendering::parse(value) else {
            return;
        };
        self.realize_font();
        let state = self.text_state_mut();
        if state.text_rendering == rendering {
            return;
        }
        state.text_rendering = rendering;
        state.update_font(|d| d.text_rendering = rendering.to_style());
    }

    pub fn lang(&self) -> String {
        self.text_state().lang.clone()
    }

    pub fn set_lang(&mut self, value: &str) {
        if self.text_state().lang == value {
            return;
        }
        let state = self.text_state_mut();
        state.lang = value.to_string();
        state.lang_is_dirty = true;
        if self.text_state().font.is_some() {
            let font = self.font();
            self.set_font(&font);
        }
    }

    // ---- drawing and measuring -------------------------------------------

    /// `AccessFont`: the realized font, resolved against the canvas's fonts
    /// with the platform's text raster and the `lang` locale.
    fn access_font(&mut self) -> Font {
        self.realize_font();
        let state = self.text_state();
        let mut description = state.font.clone().expect("realized font");
        description.raster_configuration =
            geometric_precision_raster(description.text_rendering, self.raster).0;
        description.device_scale_factor = 1.0;
        // Canvas text has no `text-autospace`: Blink applies it in layout.
        description.text_autospace = TextAutospace::NoAutospace;
        description.locale = (state.lang != "inherit").then(|| state.lang.clone());
        let font = Font::new_in_collection(description.clone(), self.fonts.clone());
        // TEMPORARY: compensates for div-text. A canvas surface has no known
        // pixel geometry, so Skia draws an LCD request as grayscale coverage
        // built from an LCD mask (`kGenA8FromLCD`). Linux Chromium draws a
        // web font with the Fontations scaler, whose `onFilterRec` drops that
        // flag: its glyphs are plain grayscale coverage, and so are their
        // bounds. div-text draws a web font through a custom typeface that
        // keeps the flag, so canvas asks for grayscale directly. Windows
        // Chromium draws web fonts with DirectWrite, which keeps it.
        // To be removed with a fix in div-text: its web-font path gives
        // plain grayscale on a surface without pixel geometry. A run that
        // mixes web and system fonts stays approximate until then. See
        // "Temporary compensations" in
        // docs/progress/canvas-text-2026-11-21.md.
        if GlyphRasterizer::platform() == GlyphRasterizer::FreeTypeOrFontations
            && primary_is_web_font(&font)
        {
            description.raster_configuration.author_text.edging = TextEdging::AntiAlias;
            return Font::new_in_collection(description, self.fonts.clone());
        }
        font
    }

    /// The text's `PlainTextNode`, from the canvas's shape caches.
    fn text_node(&mut self, font: &Font, text: &str, direction: TextDirection) -> Arc<TextNode> {
        let description_key = format!("{:?}", font.description());
        let shaper = &self.shaper;
        self.shape_caches
            .node(&description_key, text, direction, |segment| {
                TextItem::shape(segment, |word, dir, starts_text| {
                    shaper.shape_with_caps(word, font, dir, !starts_text)
                })
            })
    }

    /// Ends an animation frame for the text caches
    /// (`CanvasRenderingContextHost::NotifyCachesOfSwitchingFrame`): words
    /// and texts not used in the frame that ends are shaped again later.
    pub fn did_switch_frame(&mut self) {
        self.shape_caches.did_switch_frame();
    }

    /// How many shaped texts are kept for later draws. For tests.
    #[doc(hidden)]
    pub fn cached_text_count(&self) -> usize {
        self.shape_caches.text_count()
    }

    pub fn fill_text(&mut self, text: &str, x: f64, y: f64, max_width: Option<f64>) {
        self.draw_text(text, x, y, max_width, PaintType::Fill);
    }

    pub fn stroke_text(&mut self, text: &str, x: f64, y: f64, max_width: Option<f64>) {
        self.draw_text(text, x, y, max_width, PaintType::Stroke);
    }

    /// `DrawTextInternal`.
    fn draw_text(
        &mut self,
        text: &str,
        x: f64,
        y: f64,
        max_width: Option<f64>,
        paint_type: PaintType,
    ) {
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        if max_width.is_some_and(|m| !m.is_finite() || m <= 0.0) {
            return;
        }
        let font = self.access_font();
        let Some(primary) = font.primary_font().cloned() else {
            return;
        };
        let subpixel = geometric_precision_raster(font.description().text_rendering, self.raster).1;
        let metrics = PrimaryMetrics::of(&primary, subpixel);
        let direction = self.text_direction();
        let node = self.text_node(&font, text, direction);

        let mut location = (clamp_to_f32(x), clamp_to_f32(y));
        let (font_width, ink) = node.accumulate_inline_size();
        let font_width = font_width as f64;
        let use_max_width = max_width.is_some_and(|m| m < font_width);
        let width = if use_max_width {
            max_width.unwrap()
        } else {
            font_width
        };
        let rtl = direction.is_rtl();
        let align = match self.text_state().align {
            TextAlign::Start if rtl => TextAlign::Right,
            TextAlign::Start => TextAlign::Left,
            TextAlign::End if rtl => TextAlign::Left,
            TextAlign::End => TextAlign::Right,
            align => align,
        };
        match align {
            TextAlign::Center => location.0 = (location.0 as f64 - width / 2.0) as f32,
            TextAlign::Right => location.0 = (location.0 as f64 - width) as f32,
            _ => {}
        }
        location.1 += metrics.baseline(self.text_state().baseline);

        let mut bounds = (
            ink.x + location.0,
            ink.y + location.1,
            ink.width,
            ink.height,
        );
        if paint_type == PaintType::Stroke {
            bounds = self.inflate_stroke_rect(bounds);
        }

        let result = node.to_result();
        if use_max_width {
            let scale = clamp_to_f32(width / font_width);
            let canvas = self.canvas();
            canvas.save();
            canvas.scale((scale, 1.0));
            location.0 /= scale;
        }
        // The blob is built once, under the current transform, and a shadow
        // draws the same blob at its offset.
        let device = self.canvas().local_to_device_as_3x3();
        let blob = result.to_text_blob_under(None, TextRasterPolicy::Skia, 1.0, Some(&device));
        // Drawn even when there is no glyph, so `copy` still clears.
        self.draw(bounds, paint_type, |canvas, paint| {
            if let Some(blob) = &blob {
                canvas.draw_text_blob(blob, location, paint);
            }
        });
        if use_max_width {
            self.canvas().restore();
        }
    }

    /// `measureText`.
    pub fn measure_text(&mut self, text: &str) -> TextMetrics {
        let font = self.access_font();
        let Some(primary) = font.primary_font().cloned() else {
            return TextMetrics::default();
        };
        let subpixel = geometric_precision_raster(font.description().text_rendering, self.raster).1;
        let metrics = PrimaryMetrics::of(&primary, subpixel);
        let direction = self.text_direction();
        let node = self.text_node(&font, text, direction);
        let state = self.text_state();
        TextMetrics::new(&node, &metrics, direction, state.align, state.baseline)
    }
}

/// Whether the font's primary face is a web font.
/// The font a description gives on this canvas, for its glyph sizes.
fn canvas_font(
    description: &FontDescription,
    raster: RasterConfiguration,
    fonts: &Arc<FontCollection>,
) -> Font {
    let mut description = description.clone();
    description.raster_configuration =
        geometric_precision_raster(description.text_rendering, raster).0;
    description.device_scale_factor = 1.0;
    Font::new_in_collection(description, fonts.clone())
}

fn primary_is_web_font(font: &Font) -> bool {
    font.primary_font()
        .is_some_and(|primary| is_web_font(primary))
}

#[cfg(test)]
mod tests {
    use super::resolve_relative_size;

    #[test]
    fn relative_sizes_resolve_against_the_base() {
        let base = (20.0, 16.0);
        assert_eq!(
            resolve_relative_size("bold 2em serif", base).as_deref(),
            Some("bold 40px serif")
        );
        assert_eq!(
            resolve_relative_size("50% sans-serif", base).as_deref(),
            Some("10px sans-serif")
        );
        assert_eq!(
            resolve_relative_size("1.5rem/2 monospace", base).as_deref(),
            Some("24px/2 monospace")
        );
        assert_eq!(
            resolve_relative_size("700 2em serif", base).as_deref(),
            Some("700 40px serif")
        );
        assert_eq!(
            resolve_relative_size("oblique 10deg 600 1.5rem/2 serif", base).as_deref(),
            Some("oblique 10deg 600 24px/2 serif")
        );
        assert_eq!(resolve_relative_size("12px serif", base), None);
        assert_eq!(resolve_relative_size("700 12px '2em'", base), None);
        assert_eq!(resolve_relative_size("1e1px serif", base), None);
        assert_eq!(resolve_relative_size("italic 700 serif", base), None);
    }
}
