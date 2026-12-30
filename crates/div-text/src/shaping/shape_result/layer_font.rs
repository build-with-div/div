//! A layer can restrict a run's mask without changing its layout or the
//! resolved font shared with other fragments.

use super::RasterFont;
use skia_safe::{font::Edging, Font};

pub(super) fn on_layer(font: &Font, lcd: bool) -> Option<Font> {
    if lcd || font.edging() != Edging::SubpixelAntiAlias {
        return None;
    }
    let mut grey = font.clone();
    grey.set_edging(Edging::AntiAlias);
    Some(grey)
}

impl RasterFont<'_> {
    // The system character matcher can supply a glyph missing from the
    // requested family. For the grey strike of that fallback, retain the
    // requested light fitting even on a scaled Linux display (mixed-1).
    // Advances still come from the original shaping font.
    pub(super) fn for_run(self, lcd: bool, run: &super::ShapeResultRun) -> Self {
        use crate::font::{FontSelectionOrigin, GlyphRasterizer};
        use skia_safe::FontHinting;
        let mut layer = self.on_layer(lcd);
        if lcd || GlyphRasterizer::platform() != GlyphRasterizer::FreeTypeOrFontations {
            return layer;
        }
        let source = run.font_data.source_info();
        if let Self::Adjusted(font) = &mut layer {
            if font.edging() == Edging::AntiAlias
                && font.hinting() == FontHinting::None
                && run.font_data.sk_font().edging() == Edging::SubpixelAntiAlias
                && source.origin() == FontSelectionOrigin::InstalledCharacterFallback
                && source.instance_description().is_some_and(|d| {
                    d.raster_configuration.author_text.hinting == div_geometry::TextHinting::Slight
                })
            {
                font.set_hinting(FontHinting::Slight);
            }
        }
        layer
    }

    // The platform outline builder can itself select LCD edging. Make
    // the final choice part of both the blob and its damage fingerprint.
    pub(super) fn on_layer(self, lcd: bool) -> Self {
        match on_layer(self.font(), lcd) {
            Some(font) => Self::Adjusted(font),
            None => self,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_transparent_backing_only_changes_lcd_masks() {
        let mut font = Font::default();
        for edging in [Edging::Alias, Edging::AntiAlias, Edging::SubpixelAntiAlias] {
            font.set_edging(edging);
            let run = RasterFont::Resolved(&font).on_layer(false);
            let expected = if edging == Edging::Alias {
                edging
            } else {
                Edging::AntiAlias
            };
            assert_eq!(run.font().edging(), expected);
            assert_eq!(font.edging(), edging);
            assert!(on_layer(&font, true).is_none());
        }
    }
}
