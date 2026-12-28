//! The raster settings of one resolved face, and the font that measures its
//! advances for shaping.
//!
//! No specification defines how glyphs are rasterized; CSS Fonts 4 supplies
//! only the terms (a face chosen by font matching, synthesis). Every rule here
//! is Chrome 147's as its recordings show it:
//!
//! - `tests/fidelity/fixtures/text-raster-v1`: glyph pixels on Windows and on
//!   Linux, on Linux under each Fontconfig hinting and antialiasing setting;
//! - `tests/fidelity/fixtures/webfont-fontations-v1`: web font glyph pixels;
//! - `tests/fidelity/fixtures/advance-truncation-v1/chromium-windows.json` and
//!   `font-size-precision-v1/chromium-windows.json`: Windows text widths;
//! - `tests/fidelity/fixtures/multi-run-width-v1`: canvas text widths;
//! - `tests/fidelity/fixtures/glyph-advances-raster-v1/chromium-windows.json`:
//!   each glyph's own advance on Windows, in layout and in canvas, at device
//!   scales 1 and 1.25, for both `-webkit-font-smoothing` values `auto` and
//!   `antialiased`, with a raster summary of a sample line.
//!
//! Two platforms answer differently. Chromium on Windows builds every font
//! from one process-wide text setting. Chromium on Linux asks Fontconfig for
//! each face, and form controls and embedded documents carry settings of
//! their own.

use div_geometry::{RasterConfiguration, TextEdging, TextRasterConfiguration};
use skia_safe::{Font, FontHinting};

use super::GlyphRasterizer;

/// What the caller knows about one resolved face before its raster settings
/// are chosen.
#[derive(Debug, Clone, Copy)]
pub(super) struct FontRasterInputs {
    /// The backend reproduces Chromium's text (`RasterBackend::ChromiumLinux`
    /// or `RasterBackend::GaneshGl`); false for the plain Skia backend.
    pub chromium_backend: bool,
    /// The glyph rasterizer of the target platform's Chromium
    /// ([`GlyphRasterizer::platform`]); an input so either can be tested.
    pub rasterizer: GlyphRasterizer,
    /// The face draws text inside a native form control.
    pub native_control_text: bool,
    /// The face draws text inside an embedded document, such as an SVG image.
    pub embedded_document_text: bool,
    /// The author settings are the aliased comparison profile, which this face
    /// is not pinned by.
    pub escapes_aliased_profile: bool,
    /// The text is a native button's label measured with native metrics.
    pub native_button_text_metrics: bool,
}

/// The raster settings chosen for one resolved face.
#[derive(Debug, Clone, Copy)]
pub(super) struct FontRasterChoice {
    /// Chromium on Windows applies: one process-wide text setting for every
    /// face, as [`choose_raster_settings`] describes.
    pub windows_render_style: bool,
    /// The text settings this face uses.
    pub settings: TextRasterConfiguration,
    /// Glyphs are positioned at subpixel offsets.
    pub subpixel: bool,
    /// The Skia hinting level.
    pub hinting: FontHinting,
}

/// The hinting a newly made Skia font has (`SkFont`'s default,
/// `SkFontHinting::kNormal`). Chromium on Windows never changes it: the
/// baseline test `chromium_metric_subpixel_force_is_separate_from_raster_and_linear_flags`
/// in `platform.rs` records it for every requested hinting.
const SKIA_DEFAULT_HINTING: FontHinting = FontHinting::Normal;

/// Chooses the text settings, subpixel positioning and hinting of one face.
///
/// **Chromium on Windows** (a Chromium-matching backend with the DirectWrite
/// rasterizer) builds every font from one process-wide text setting, the
/// author text settings:
/// - no face, form control, embedded document or element has settings of
///   its own, so the aliased comparison profile reaches control labels and
///   unpinned faces too
///   (`windows_chromium_text_follows_one_process_wide_render_style`).
///   `glyph-advances-raster-v1` shows the same for one element: with
///   `-webkit-font-smoothing: antialiased` the advances and the pixels are
///   those of the default LCD text;
/// - hinting stays at Skia's default ([`SKIA_DEFAULT_HINTING`]);
/// - glyphs sit at subpixel offsets exactly when the text is antialiased.
///   Antialiased Windows text has fractional advances at every size of
///   `advance-truncation-v1/chromium-windows.json`, and fractional glyph
///   advances in every case of `glyph-advances-raster-v1` (layout and
///   canvas, scales 1 and 1.25). That aliased text keeps whole pixels comes
///   from the baseline test above; no recording has aliased Windows text.
///
/// **Elsewhere** (Chromium on Linux, and the plain Skia backend on any
/// platform) the settings are per control and per face: a native control's
/// own settings, then an embedded document's, then Chromium's ordinary LCD
/// settings for a face the aliased comparison profile does not pin, then the
/// author settings (`text-raster-v1` `settings-*` rows; the selection that
/// `font_source_provenance` records). Subpixel positioning is the one those
/// settings request, and `resolve_hinting` gives the hinting for them; it is
/// called once, and only here.
///
/// On every platform a native button label measured with native metrics never
/// positions glyphs at subpixel offsets.
pub(super) fn choose_raster_settings(
    raster_configuration: &RasterConfiguration,
    inputs: FontRasterInputs,
    resolve_hinting: impl FnOnce(&TextRasterConfiguration) -> FontHinting,
) -> FontRasterChoice {
    let windows_render_style =
        inputs.chromium_backend && inputs.rasterizer == GlyphRasterizer::DirectWrite;
    if windows_render_style {
        let settings = raster_configuration.author_text;
        return FontRasterChoice {
            windows_render_style,
            settings,
            subpixel: settings.edging != TextEdging::Alias && !inputs.native_button_text_metrics,
            hinting: SKIA_DEFAULT_HINTING,
        };
    }
    let settings = per_face_settings(raster_configuration, inputs);
    FontRasterChoice {
        windows_render_style,
        settings,
        subpixel: settings.subpixel_positioning && !inputs.native_button_text_metrics,
        hinting: resolve_hinting(&settings),
    }
}

/// The settings of one face where each face and control has its own: a
/// native control's first, then an embedded document's, then Chromium's
/// ordinary LCD settings for a face outside the aliased comparison profile,
/// then the author's.
fn per_face_settings(
    raster_configuration: &RasterConfiguration,
    inputs: FontRasterInputs,
) -> TextRasterConfiguration {
    if inputs.native_control_text {
        raster_configuration.native_text
    } else if inputs.embedded_document_text {
        raster_configuration.embedded_text
    } else if inputs.escapes_aliased_profile {
        TextRasterConfiguration::chromium_lcd()
    } else {
        raster_configuration.author_text
    }
}

/// The font HarfBuzz measures advances with, made from the finished paint
/// font.
///
/// Chromium on Linux measures with subpixel advances, except when the edging
/// is `Alias` or the hinting is `Full`: then the shaping font keeps the paint
/// font's own positioning (`subpixel`). Its linear-metrics flag is the
/// caller's `linear_metrics` argument. Raster hinting and edging stay the
/// paint font's
/// (`chromium_metric_subpixel_force_is_separate_from_raster_and_linear_flags`;
/// `text-raster-v1` `settings-medium-hinting` and `settings-full-hinting`).
///
/// Chromium on Windows shapes with the font it paints with
/// (`windows_chromium_text_follows_one_process_wide_render_style`), and so does
/// the plain Skia backend.
pub(super) fn shaping_font(
    paint_font: &skia_safe::Font,
    chromium_backend: bool,
    windows_render_style: bool,
    hinting: FontHinting,
    edging: TextEdging,
    subpixel: bool,
    linear_metrics: bool,
) -> skia_safe::Font {
    let mut font: Font = paint_font.clone();
    if chromium_backend && !windows_render_style {
        let whole_pixel_advances = hinting == FontHinting::Full || edging == TextEdging::Alias;
        font.set_subpixel(subpixel || !whole_pixel_advances);
        font.set_linear_metrics(linear_metrics);
    }
    font
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_geometry::{RasterBackend, TextHinting};
    use std::cell::Cell;

    const RASTERIZERS: [GlyphRasterizer; 2] = [
        GlyphRasterizer::FreeTypeOrFontations,
        GlyphRasterizer::DirectWrite,
    ];

    fn inputs(chromium_backend: bool, rasterizer: GlyphRasterizer) -> FontRasterInputs {
        FontRasterInputs {
            chromium_backend,
            rasterizer,
            native_control_text: false,
            embedded_document_text: false,
            escapes_aliased_profile: false,
            native_button_text_metrics: false,
        }
    }

    /// Every combination of the per-face and per-control flags.
    fn flag_combinations(base: FontRasterInputs) -> Vec<FontRasterInputs> {
        let mut all = Vec::new();
        for bits in 0..16u8 {
            all.push(FontRasterInputs {
                native_control_text: bits & 1 != 0,
                embedded_document_text: bits & 2 != 0,
                escapes_aliased_profile: bits & 4 != 0,
                native_button_text_metrics: bits & 8 != 0,
                ..base
            });
        }
        all
    }

    /// Author, native and embedded settings that differ from each other and
    /// from `TextRasterConfiguration::chromium_lcd()`.
    fn distinct_configuration(backend: RasterBackend) -> RasterConfiguration {
        let mut configuration = RasterConfiguration::deterministic_aliased(true);
        configuration.backend = backend;
        configuration.native_text = TextRasterConfiguration::chromium_monochrome();
        configuration.embedded_text = TextRasterConfiguration {
            edging: TextEdging::AntiAlias,
            hinting: TextHinting::Normal,
            subpixel_positioning: false,
            force_autohint: true,
            lcd_phase_64ths: 0,
        };
        configuration
    }

    fn profiles() -> Vec<RasterConfiguration> {
        let mut grayscale = RasterConfiguration::default();
        grayscale.backend = RasterBackend::ChromiumLinux;
        vec![
            RasterConfiguration::deterministic_aliased(false),
            RasterConfiguration::deterministic_aliased(true),
            RasterConfiguration::chromium_linux_lcd(),
            RasterConfiguration::chromium_linux_monochrome(),
            RasterConfiguration::chromium_linux_ganesh(),
            grayscale,
            distinct_configuration(RasterBackend::ChromiumLinux),
            distinct_configuration(RasterBackend::GaneshGl),
        ]
    }

    #[test]
    fn windows_chromium_uses_one_process_wide_setting_for_every_face() {
        for configuration in profiles() {
            for flags in flag_combinations(inputs(true, GlyphRasterizer::DirectWrite)) {
                let calls = Cell::new(0);
                let choice = choose_raster_settings(&configuration, flags, |_| {
                    calls.set(calls.get() + 1);
                    FontHinting::Full
                });
                assert!(choice.windows_render_style);
                assert_eq!(choice.settings, configuration.author_text, "{flags:?}");
                assert_eq!(choice.hinting, FontHinting::Normal);
                assert_eq!(calls.get(), 0, "Windows hinting needs no resolver");
                let antialiased = configuration.author_text.edging != TextEdging::Alias;
                assert_eq!(
                    choice.subpixel,
                    antialiased && !flags.native_button_text_metrics,
                    "{configuration:?} {flags:?}"
                );
            }
        }
    }

    #[test]
    fn windows_subpixel_positioning_ignores_the_requested_flag() {
        for requested in [false, true] {
            for (edging, expected) in [
                (TextEdging::Alias, false),
                (TextEdging::AntiAlias, true),
                (TextEdging::SubpixelAntiAlias, true),
            ] {
                let mut configuration = RasterConfiguration::chromium_linux_lcd();
                configuration.author_text.edging = edging;
                configuration.author_text.subpixel_positioning = requested;
                let choice = choose_raster_settings(
                    &configuration,
                    inputs(true, GlyphRasterizer::DirectWrite),
                    |_| FontHinting::None,
                );
                assert_eq!(choice.subpixel, expected, "{edging:?} {requested}");
            }
        }
    }

    #[test]
    fn windows_hinting_is_the_hinting_of_a_new_skia_font() {
        let choice = choose_raster_settings(
            &RasterConfiguration::chromium_linux_lcd(),
            inputs(true, GlyphRasterizer::DirectWrite),
            |_| FontHinting::Slight,
        );
        assert_eq!(choice.hinting, Font::default().hinting());
    }

    #[test]
    fn per_face_settings_prefer_control_then_embedded_then_profile_escape() {
        for (chromium_backend, rasterizer) in [
            (true, GlyphRasterizer::FreeTypeOrFontations),
            (false, GlyphRasterizer::FreeTypeOrFontations),
            (false, GlyphRasterizer::DirectWrite),
        ] {
            let configuration = distinct_configuration(if chromium_backend {
                RasterBackend::ChromiumLinux
            } else {
                RasterBackend::Skia
            });
            for flags in flag_combinations(inputs(chromium_backend, rasterizer)) {
                let expected = if flags.native_control_text {
                    configuration.native_text
                } else if flags.embedded_document_text {
                    configuration.embedded_text
                } else if flags.escapes_aliased_profile {
                    TextRasterConfiguration::chromium_lcd()
                } else {
                    configuration.author_text
                };
                let choice = choose_raster_settings(&configuration, flags, |_| FontHinting::None);
                assert!(!choice.windows_render_style);
                assert_eq!(choice.settings, expected, "{flags:?}");
                assert_eq!(
                    choice.subpixel,
                    expected.subpixel_positioning && !flags.native_button_text_metrics,
                    "{flags:?}"
                );
            }
        }
    }

    #[test]
    fn the_resolver_answers_once_for_the_chosen_settings() {
        for rasterizer in RASTERIZERS {
            for chromium_backend in [false, true] {
                if chromium_backend && rasterizer == GlyphRasterizer::DirectWrite {
                    continue;
                }
                let configuration = distinct_configuration(RasterBackend::ChromiumLinux);
                for flags in flag_combinations(inputs(chromium_backend, rasterizer)) {
                    for answer in [
                        FontHinting::None,
                        FontHinting::Slight,
                        FontHinting::Normal,
                        FontHinting::Full,
                    ] {
                        let seen = Cell::new(None);
                        let calls = Cell::new(0);
                        let choice = choose_raster_settings(&configuration, flags, |settings| {
                            calls.set(calls.get() + 1);
                            seen.set(Some(*settings));
                            answer
                        });
                        assert_eq!(calls.get(), 1);
                        assert_eq!(seen.get(), Some(choice.settings));
                        assert_eq!(choice.hinting, answer);
                    }
                }
            }
        }
    }

    #[test]
    fn linux_aliased_text_keeps_the_requested_positioning() {
        for requested in [false, true] {
            for backend in [
                RasterBackend::ChromiumLinux,
                RasterBackend::GaneshGl,
                RasterBackend::Skia,
            ] {
                let mut configuration = RasterConfiguration::deterministic_aliased(requested);
                configuration.backend = backend;
                let choice = choose_raster_settings(
                    &configuration,
                    inputs(
                        backend != RasterBackend::Skia,
                        GlyphRasterizer::FreeTypeOrFontations,
                    ),
                    |_| FontHinting::Full,
                );
                assert_eq!(choice.settings, configuration.author_text);
                assert_eq!(choice.subpixel, requested);
                assert_eq!(choice.hinting, FontHinting::Full);
            }
        }
    }

    #[test]
    fn the_plain_skia_backend_never_takes_the_windows_style() {
        for rasterizer in RASTERIZERS {
            let configuration = RasterConfiguration::default();
            let choice =
                choose_raster_settings(&configuration, inputs(false, rasterizer), |settings| {
                    assert_eq!(settings.hinting, TextHinting::Slight);
                    FontHinting::Slight
                });
            assert!(!choice.windows_render_style);
            assert_eq!(choice.settings, configuration.author_text);
            assert!(choice.subpixel);
            assert_eq!(choice.hinting, FontHinting::Slight);
        }
    }

    #[test]
    fn a_native_button_label_never_positions_at_subpixels() {
        for rasterizer in RASTERIZERS {
            for chromium_backend in [false, true] {
                let mut flags = inputs(chromium_backend, rasterizer);
                flags.native_button_text_metrics = true;
                for native_control_text in [false, true] {
                    flags.native_control_text = native_control_text;
                    let choice = choose_raster_settings(
                        &RasterConfiguration::chromium_linux_lcd(),
                        flags,
                        |_| FontHinting::Slight,
                    );
                    assert!(!choice.subpixel, "{flags:?}");
                }
            }
        }
    }

    fn paint_font(
        hinting: FontHinting,
        edging: TextEdging,
        subpixel: bool,
        linear_metrics: bool,
    ) -> Font {
        let mut font = Font::default();
        font.set_size(18.72);
        font.set_skew_x(-0.25);
        font.set_embolden(true);
        font.set_hinting(hinting);
        font.set_edging(match edging {
            TextEdging::Alias => skia_safe::font::Edging::Alias,
            TextEdging::AntiAlias => skia_safe::font::Edging::AntiAlias,
            TextEdging::SubpixelAntiAlias => skia_safe::font::Edging::SubpixelAntiAlias,
        });
        font.set_subpixel(subpixel);
        font.set_linear_metrics(linear_metrics);
        font
    }

    const HINTINGS: [FontHinting; 4] = [
        FontHinting::None,
        FontHinting::Slight,
        FontHinting::Normal,
        FontHinting::Full,
    ];
    const EDGINGS: [TextEdging; 3] = [
        TextEdging::Alias,
        TextEdging::AntiAlias,
        TextEdging::SubpixelAntiAlias,
    ];

    fn assert_same_raster(shaping: &Font, paint: &Font) {
        assert_eq!(shaping.hinting(), paint.hinting());
        assert_eq!(shaping.edging(), paint.edging());
        assert_eq!(shaping.size().to_bits(), paint.size().to_bits());
        assert_eq!(shaping.skew_x().to_bits(), paint.skew_x().to_bits());
        assert_eq!(shaping.is_embolden(), paint.is_embolden());
    }

    #[test]
    fn linux_chromium_measures_subpixel_advances_unless_advances_are_whole_pixels() {
        for hinting in HINTINGS {
            for edging in EDGINGS {
                for subpixel in [false, true] {
                    for linear_metrics in [false, true] {
                        let paint = paint_font(hinting, edging, subpixel, !linear_metrics);
                        let shaping = shaping_font(
                            &paint,
                            true,
                            false,
                            hinting,
                            edging,
                            subpixel,
                            linear_metrics,
                        );
                        let whole_pixels =
                            hinting == FontHinting::Full || edging == TextEdging::Alias;
                        assert_eq!(
                            shaping.is_subpixel(),
                            subpixel || !whole_pixels,
                            "{hinting:?} {edging:?} {subpixel}"
                        );
                        assert_eq!(shaping.is_linear_metrics(), linear_metrics);
                        assert_same_raster(&shaping, &paint);
                    }
                }
            }
        }
    }

    #[test]
    fn windows_chromium_and_plain_skia_shape_with_the_paint_font() {
        for (chromium_backend, windows_render_style) in [(true, true), (false, false)] {
            for hinting in HINTINGS {
                for edging in EDGINGS {
                    for subpixel in [false, true] {
                        let paint = paint_font(hinting, edging, subpixel, subpixel);
                        // The flags passed in are ignored: the paint font is kept.
                        let shaping = shaping_font(
                            &paint,
                            chromium_backend,
                            windows_render_style,
                            hinting,
                            edging,
                            !subpixel,
                            !subpixel,
                        );
                        assert_eq!(shaping.is_subpixel(), paint.is_subpixel());
                        assert_eq!(shaping.is_linear_metrics(), paint.is_linear_metrics());
                        assert_same_raster(&shaping, &paint);
                    }
                }
            }
        }
    }

    /// A JSON value, read by [`Reader`] from a recorded oracle.
    #[derive(Debug, PartialEq)]
    enum Json {
        Null,
        True,
        False,
        Number(f64),
        Text(String),
        List(Vec<Json>),
        Object(Vec<(String, Json)>),
    }

    impl Json {
        fn get(&self, key: &str) -> &Json {
            match self {
                Json::Object(members) => members
                    .iter()
                    .find(|(name, _)| name == key)
                    .map(|(_, value)| value)
                    .unwrap_or_else(|| panic!("no member {key}")),
                other => panic!("{other:?} is not an object"),
            }
        }

        fn number(&self) -> f64 {
            match self {
                Json::Number(value) => *value,
                other => panic!("{other:?} is not a number"),
            }
        }

        fn text(&self) -> &str {
            match self {
                Json::Text(value) => value,
                other => panic!("{other:?} is not a string"),
            }
        }

        fn list(&self) -> &[Json] {
            match self {
                Json::List(values) => values,
                other => panic!("{other:?} is not a list"),
            }
        }
    }

    /// A reader of the JSON grammar (RFC 8259) for the oracles, which this
    /// crate has no parser for.
    struct Reader<'a> {
        bytes: &'a [u8],
        at: usize,
    }

    impl Reader<'_> {
        fn parse(text: &str) -> Json {
            let mut reader = Reader {
                bytes: text.as_bytes(),
                at: 0,
            };
            let value = reader.value();
            reader.space();
            assert_eq!(reader.at, reader.bytes.len(), "trailing input");
            value
        }

        fn space(&mut self) {
            while matches!(self.bytes.get(self.at), Some(b' ' | b'\t' | b'\n' | b'\r')) {
                self.at += 1;
            }
        }

        fn expect(&mut self, byte: u8) {
            self.space();
            assert_eq!(self.bytes.get(self.at), Some(&byte), "at byte {}", self.at);
            self.at += 1;
        }

        fn literal(&mut self, word: &str, value: Json) -> Json {
            assert!(self.bytes[self.at..].starts_with(word.as_bytes()));
            self.at += word.len();
            value
        }

        fn value(&mut self) -> Json {
            self.space();
            match self.bytes.get(self.at).copied() {
                Some(b'n') => self.literal("null", Json::Null),
                Some(b't') => self.literal("true", Json::True),
                Some(b'f') => self.literal("false", Json::False),
                Some(b'"') => Json::Text(self.string()),
                Some(b'[') => {
                    self.at += 1;
                    let mut values = Vec::new();
                    self.space();
                    if self.bytes.get(self.at) == Some(&b']') {
                        self.at += 1;
                        return Json::List(values);
                    }
                    loop {
                        values.push(self.value());
                        self.space();
                        let separator = self.bytes.get(self.at).copied();
                        self.at += 1;
                        match separator {
                            Some(b',') => {}
                            Some(b']') => return Json::List(values),
                            other => panic!("{other:?} in a list"),
                        }
                    }
                }
                Some(b'{') => {
                    self.at += 1;
                    let mut members = Vec::new();
                    self.space();
                    if self.bytes.get(self.at) == Some(&b'}') {
                        self.at += 1;
                        return Json::Object(members);
                    }
                    loop {
                        self.space();
                        let name = self.string();
                        self.expect(b':');
                        members.push((name, self.value()));
                        self.space();
                        let separator = self.bytes.get(self.at).copied();
                        self.at += 1;
                        match separator {
                            Some(b',') => {}
                            Some(b'}') => return Json::Object(members),
                            other => panic!("{other:?} in an object"),
                        }
                    }
                }
                _ => {
                    let start = self.at;
                    while matches!(
                        self.bytes.get(self.at),
                        Some(b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')
                    ) {
                        self.at += 1;
                    }
                    let digits = std::str::from_utf8(&self.bytes[start..self.at]).unwrap();
                    Json::Number(
                        digits
                            .parse()
                            .unwrap_or_else(|_| panic!("number {digits:?}")),
                    )
                }
            }
        }

        fn string(&mut self) -> String {
            self.expect(b'"');
            let mut bytes = Vec::new();
            loop {
                let byte = self.bytes[self.at];
                self.at += 1;
                match byte {
                    b'"' => return String::from_utf8(bytes).unwrap(),
                    b'\\' => {
                        let escape = self.bytes[self.at];
                        self.at += 1;
                        let decoded = match escape {
                            b'b' => '\u{8}',
                            b'f' => '\u{c}',
                            b'n' => '\n',
                            b'r' => '\r',
                            b't' => '\t',
                            b'u' => {
                                let hex =
                                    std::str::from_utf8(&self.bytes[self.at..self.at + 4]).unwrap();
                                self.at += 4;
                                let unit = u32::from_str_radix(hex, 16).unwrap();
                                char::from_u32(unit).unwrap_or('\u{fffd}')
                            }
                            other => char::from(other),
                        };
                        let mut buffer = [0; 4];
                        bytes.extend_from_slice(decoded.encode_utf8(&mut buffer).as_bytes());
                    }
                    other => bytes.push(other),
                }
            }
        }
    }

    fn oracle(relative: &str) -> Json {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fidelity/fixtures")
            .join(relative);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
        let json = Reader::parse(&text);
        assert_eq!(json.get("chromium").text(), "147.0.7727.50");
        assert_eq!(json.get("platform").text(), "windows");
        json
    }

    /// The Windows text setting that pinned Chrome draws with: LCD text on a
    /// Chromium-matching backend, as the recordings show it.
    fn windows_lcd_choice(flags: FontRasterInputs) -> FontRasterChoice {
        let configuration =
            RasterConfiguration::chromium_windows_lcd().with_backend(RasterBackend::ChromiumLinux);
        choose_raster_settings(&configuration, flags, |_| FontHinting::Full)
    }

    /// Chrome 147 on Windows draws antialiased text with fractional advances
    /// at every recorded size, in a system face and in a web face
    /// (`advance-truncation-v1/chromium-windows.json`: one letter repeated, so
    /// width / count is its advance): its glyphs are positioned at subpixel
    /// offsets, and it measures with the font it paints with.
    #[test]
    fn windows_antialiased_text_has_the_fractional_advances_of_the_oracle() {
        let json = oracle("advance-truncation-v1/chromium-windows.json");
        let count = json
            .get("texts")
            .list()
            .iter()
            .find(|text| text.get("unit").text() == "n")
            .expect("the repeated letter n")
            .get("count")
            .number();
        let mut checked = 0;
        for run in json.get("runs").list() {
            if run.get("text").text() != "n" {
                continue;
            }
            for case in run.get("cases").list() {
                let advance = case.get("width").number() / count;
                assert_ne!(advance.fract(), 0.0, "{run:?} {case:?}");
                checked += 1;
            }
        }
        assert_eq!(checked, 40, "two fonts at twenty sizes");
        for edging in [TextEdging::AntiAlias, TextEdging::SubpixelAntiAlias] {
            let mut configuration = RasterConfiguration::chromium_linux_lcd();
            configuration.author_text.edging = edging;
            configuration.author_text.subpixel_positioning = false;
            let choice = choose_raster_settings(
                &configuration,
                inputs(true, GlyphRasterizer::DirectWrite),
                |_| FontHinting::Full,
            );
            assert!(choice.subpixel, "{edging:?}");
            let paint = paint_font(choice.hinting, edging, choice.subpixel, false);
            let shaping = shaping_font(
                &paint,
                true,
                choice.windows_render_style,
                choice.hinting,
                edging,
                choice.subpixel,
                false,
            );
            assert!(shaping.is_subpixel());
        }
    }

    /// `glyph-advances-raster-v1/chromium-windows.json`: pinned Chrome 147 on
    /// Windows, at device scales 1 and 1.25, in the default family and in
    /// Arial at 13, 16 and 18.72 px, with `-webkit-font-smoothing` `auto` and
    /// `antialiased`.
    ///
    /// - Each glyph's own advance is fractional for some glyphs of every
    ///   case, in layout and in canvas `measureText`: glyphs sit at subpixel
    ///   offsets, not on whole pixels.
    /// - The sample line has coloured fringes: LCD text.
    /// - Both smoothing values give the same advances and the same pixels:
    ///   one process-wide setting, with no per-element answer.
    #[test]
    fn windows_text_positions_at_subpixels_with_one_setting_for_every_element() {
        let json = oracle("glyph-advances-raster-v1/chromium-windows.json");
        let glyphs = json.get("glyphs").list().len();
        let results = json.get("results").list();
        assert_eq!(
            results.len(),
            24,
            "2 scales, 2 families, 3 sizes, 2 smoothings"
        );
        let fractional = |advances: &[Json]| {
            assert_eq!(advances.len(), glyphs);
            advances
                .iter()
                .filter(|advance| advance.number().fract() != 0.0)
                .count()
        };
        for result in results {
            assert!(fractional(result.get("glyphs").list()) > 0, "{result:?}");
            assert!(result.get("raster").get("coloured").number() > 0.0);
            let twin = results
                .iter()
                .find(|other| {
                    ["scale", "family", "size"]
                        .iter()
                        .all(|key| other.get(key) == result.get(key))
                        && other.get("smoothing") != result.get("smoothing")
                })
                .expect("the other smoothing value");
            assert_eq!(twin.get("glyphs"), result.get("glyphs"));
            // The two lines sit one above the other: their widths and
            // heights match, not their tops.
            assert_eq!(
                twin.get("sample").list()[2..],
                result.get("sample").list()[2..]
            );
            assert_eq!(
                twin.get("raster").get("sha256"),
                result.get("raster").get("sha256")
            );
        }
        let canvas = json.get("canvas").list();
        assert_eq!(canvas.len(), 12, "2 scales, 2 families, 3 sizes");
        for case in canvas {
            assert!(fractional(case.get("glyphs").list()) > 0, "{case:?}");
        }

        for flags in flag_combinations(inputs(true, GlyphRasterizer::DirectWrite)) {
            let choice = windows_lcd_choice(flags);
            assert!(choice.windows_render_style);
            assert_eq!(
                choice.settings,
                RasterConfiguration::chromium_windows_lcd().author_text
            );
            assert_eq!(choice.subpixel, !flags.native_button_text_metrics);
            let paint = paint_font(
                choice.hinting,
                choice.settings.edging,
                choice.subpixel,
                false,
            );
            let shaping = shaping_font(
                &paint,
                true,
                true,
                choice.hinting,
                choice.settings.edging,
                choice.subpixel,
                false,
            );
            assert_eq!(shaping.is_subpixel(), choice.subpixel);
        }
    }
}
