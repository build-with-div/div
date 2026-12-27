//! The text raster settings of a Linux desktop: what Fontconfig answers for
//! its default font, and the raster configuration pinned Chromium 147 draws
//! text with under those settings.
//!
//! The mapping is measured. `tests/fidelity/fixtures/text-raster-v1` holds
//! Chromium's pictures of one page under eleven Fontconfig settings
//! (`settings-*.png`), and `crates/divui/tests/text_raster_oracle.rs`
//! compares Div's with them.
//!
//! Fontconfig can answer differently for each family. Div asks once, for the
//! default font, and uses the answer for all text. A desktop's own settings
//! outside Fontconfig (GTK's, for example) are not read.
//!
//! Nothing uses this by default: RFC 0012 leaves the default text of Linux
//! windows to an RFC of its own. An app asks for it with
//! [`fontconfig_raster_configuration`] and passes it to its engine options.

// Off Linux only the tests use the mapping.
#![cfg_attr(not(all(feature = "linux", target_os = "linux")), allow(dead_code))]

use div_geometry::{RasterConfiguration, RasterPixelGeometry, TextEdging, TextHinting};

/// Fontconfig's properties of a matched font, by their names there. `None`
/// is a property without a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct FontconfigText {
    pub(crate) antialias: Option<bool>,
    pub(crate) hinting: Option<bool>,
    pub(crate) hintstyle: Option<i32>,
    pub(crate) autohint: Option<bool>,
    pub(crate) rgba: Option<i32>,
}

/// The raster configuration Chromium uses for `settings`.
///
/// - Antialiasing off: aliased text, fully hinted, at whole pixels.
/// - `rgba` names an order of subpixels: LCD text in that order. None, or no
///   value: grayscale.
/// - Hinting off: outlines as they are. Otherwise `hintstyle`, which is full
///   without a value.
pub(crate) fn linux_raster_configuration(settings: FontconfigText) -> RasterConfiguration {
    let mut configuration = if settings.antialias == Some(false) {
        RasterConfiguration::chromium_linux_monochrome()
    } else {
        let mut configuration = RasterConfiguration::chromium_linux_lcd();
        configuration.pixel_geometry = match settings.rgba {
            Some(1) => RasterPixelGeometry::RgbHorizontal,
            Some(2) => RasterPixelGeometry::BgrHorizontal,
            Some(3) => RasterPixelGeometry::RgbVertical,
            Some(4) => RasterPixelGeometry::BgrVertical,
            _ => RasterPixelGeometry::Unknown,
        };
        let text = &mut configuration.author_text;
        if configuration.pixel_geometry == RasterPixelGeometry::Unknown {
            text.edging = TextEdging::AntiAlias;
        }
        text.hinting = match settings.hintstyle {
            _ if settings.hinting == Some(false) => TextHinting::None,
            Some(0) => TextHinting::None,
            Some(1) => TextHinting::Slight,
            Some(2) => TextHinting::Normal,
            _ => TextHinting::Full,
        };
        text.force_autohint = settings.autohint == Some(true);
        configuration
    };
    configuration.native_text = configuration.author_text;
    configuration.embedded_text = configuration.author_text;
    configuration
}

/// The raster configuration of the user's Fontconfig, read once per process.
/// `None` off Linux, without the `linux` feature, and where Fontconfig has no
/// font to answer for.
pub fn fontconfig_raster_configuration() -> Option<RasterConfiguration> {
    #[cfg(all(feature = "linux", target_os = "linux"))]
    {
        static SYSTEM: std::sync::OnceLock<Option<RasterConfiguration>> =
            std::sync::OnceLock::new();
        *SYSTEM.get_or_init(|| read::settings(None).map(linux_raster_configuration))
    }
    #[cfg(not(all(feature = "linux", target_os = "linux")))]
    {
        None
    }
}

#[cfg(all(feature = "linux", target_os = "linux"))]
mod read {
    use super::FontconfigText;
    use std::ffi::{c_char, c_int, c_uchar, c_void, CStr};

    type Config = c_void;
    type Pattern = c_void;

    // Fontconfig's documented C interface. Skia links the same library.
    const MATCH_PATTERN: c_int = 0;
    const RESULT_MATCH: c_int = 0;

    #[link(name = "fontconfig")]
    extern "C" {
        fn FcInitLoadConfigAndFonts() -> *mut Config;
        fn FcConfigCreate() -> *mut Config;
        fn FcConfigParseAndLoad(
            config: *mut Config,
            file: *const c_uchar,
            complain: c_int,
        ) -> c_int;
        fn FcConfigBuildFonts(config: *mut Config) -> c_int;
        fn FcConfigDestroy(config: *mut Config);
        fn FcConfigSubstitute(config: *mut Config, pattern: *mut Pattern, kind: c_int) -> c_int;
        fn FcDefaultSubstitute(pattern: *mut Pattern);
        fn FcFontMatch(
            config: *mut Config,
            pattern: *mut Pattern,
            result: *mut c_int,
        ) -> *mut Pattern;
        fn FcPatternCreate() -> *mut Pattern;
        fn FcPatternDestroy(pattern: *mut Pattern);
        fn FcPatternGetBool(
            pattern: *const Pattern,
            object: *const c_char,
            index: c_int,
            value: *mut c_int,
        ) -> c_int;
        fn FcPatternGetInteger(
            pattern: *const Pattern,
            object: *const c_char,
            index: c_int,
            value: *mut c_int,
        ) -> c_int;
    }

    /// What the user's Fontconfig answers for the default font, or for
    /// `file` instead of the user's configuration. `None` without a
    /// configuration or a font.
    pub(crate) fn settings(file: Option<&CStr>) -> Option<FontconfigText> {
        // SAFETY: every pointer passed on comes from the call that creates
        // it and was checked for null; the configuration and the two patterns
        // are destroyed once, after their last use. `file` ends in NUL.
        unsafe {
            let config = match file {
                None => FcInitLoadConfigAndFonts(),
                Some(file) => {
                    let config = FcConfigCreate();
                    if !config.is_null() {
                        FcConfigParseAndLoad(config, file.as_ptr().cast(), 0);
                        FcConfigBuildFonts(config);
                    }
                    config
                }
            };
            if config.is_null() {
                return None;
            }
            let pattern = FcPatternCreate();
            let mut answer = None;
            if !pattern.is_null() {
                FcConfigSubstitute(config, pattern, MATCH_PATTERN);
                FcDefaultSubstitute(pattern);
                let mut result = -1;
                let font = FcFontMatch(config, pattern, &raw mut result);
                if !font.is_null() {
                    answer = Some(FontconfigText {
                        antialias: boolean(font, c"antialias"),
                        hinting: boolean(font, c"hinting"),
                        hintstyle: integer(font, c"hintstyle"),
                        autohint: boolean(font, c"autohint"),
                        rgba: integer(font, c"rgba"),
                    });
                    FcPatternDestroy(font);
                }
                FcPatternDestroy(pattern);
            }
            FcConfigDestroy(config);
            answer
        }
    }

    /// # Safety
    /// `pattern` is a live Fontconfig pattern.
    unsafe fn boolean(pattern: *const Pattern, name: &CStr) -> Option<bool> {
        let mut value = 0;
        let result = FcPatternGetBool(pattern, name.as_ptr(), 0, &raw mut value);
        (result == RESULT_MATCH).then_some(value != 0)
    }

    /// # Safety
    /// `pattern` is a live Fontconfig pattern.
    unsafe fn integer(pattern: *const Pattern, name: &CStr) -> Option<i32> {
        let mut value = 0;
        let result = FcPatternGetInteger(pattern, name.as_ptr(), 0, &raw mut value);
        (result == RESULT_MATCH).then_some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ubuntu's rules: light hinting and RGB subpixels.
    const UBUNTU: FontconfigText = FontconfigText {
        antialias: Some(true),
        hinting: Some(true),
        hintstyle: Some(1),
        autohint: Some(false),
        rgba: Some(1),
    };

    #[test]
    fn light_hinting_and_rgb_order_give_the_lcd_preset() {
        assert_eq!(
            linux_raster_configuration(UBUNTU),
            RasterConfiguration::chromium_linux_lcd()
        );
    }

    #[test]
    fn without_an_order_of_subpixels_text_is_grayscale() {
        for rgba in [None, Some(0), Some(5)] {
            let configuration = linux_raster_configuration(FontconfigText { rgba, ..UBUNTU });
            assert_eq!(configuration.pixel_geometry, RasterPixelGeometry::Unknown);
            for text in [
                configuration.author_text,
                configuration.native_text,
                configuration.embedded_text,
            ] {
                assert_eq!(text.edging, TextEdging::AntiAlias);
                assert_eq!(text.hinting, TextHinting::Slight);
            }
        }
    }

    #[test]
    fn hinting_follows_the_style_unless_it_is_off() {
        let hinting = |hinting, hintstyle| {
            linux_raster_configuration(FontconfigText {
                hinting,
                hintstyle,
                ..UBUNTU
            })
            .author_text
            .hinting
        };
        assert_eq!(hinting(Some(false), Some(3)), TextHinting::None);
        assert_eq!(hinting(Some(true), Some(0)), TextHinting::None);
        assert_eq!(hinting(Some(true), Some(2)), TextHinting::Normal);
        assert_eq!(hinting(None, None), TextHinting::Full);
    }

    #[test]
    fn aliased_text_keeps_no_order() {
        let configuration = linux_raster_configuration(FontconfigText {
            antialias: Some(false),
            ..UBUNTU
        });
        assert_eq!(configuration.native_text, configuration.author_text);
        assert_eq!(configuration.author_text.edging, TextEdging::Alias);
        assert!(!configuration.author_text.subpixel_positioning);
    }

    /// Reads Fontconfig files like the ones the captures ran under.
    #[cfg(all(feature = "linux", target_os = "linux"))]
    #[test]
    fn fontconfig_answers_with_the_settings_of_its_rules() {
        let fonts = concat!(env!("CARGO_MANIFEST_DIR"), "/../div-text/fonts");
        let directory = std::env::temp_dir().join(format!("div-fontconfig-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let answer = |name: &str, edits: &str| {
            let file = directory.join(format!("{name}.conf"));
            let text = format!(
                "<?xml version=\"1.0\"?>\n<!DOCTYPE fontconfig SYSTEM \"fonts.dtd\">\n\
                 <fontconfig><dir>{fonts}</dir><cachedir>{}</cachedir>\
                 <match target=\"font\">{edits}</match></fontconfig>\n",
                directory.join("cache").display()
            );
            std::fs::write(&file, text).unwrap();
            let file = std::ffi::CString::new(file.to_str().unwrap()).unwrap();
            read::settings(Some(&file)).expect("a font")
        };
        let edit = |name: &str, kind: &str, value: &str| {
            format!("<edit name=\"{name}\" mode=\"assign\"><{kind}>{value}</{kind}></edit>")
        };
        let bare = answer("bare", "");
        // Without a rule Chromium's text is grayscale and fully hinted
        // (`settings-no-rules`).
        let text = linux_raster_configuration(bare).author_text;
        assert_eq!(
            (text.edging, text.hinting),
            (TextEdging::AntiAlias, TextHinting::Full),
            "{bare:?}"
        );
        let set = answer(
            "set",
            &(edit("rgba", "const", "bgr")
                + &edit("hintstyle", "const", "hintslight")
                + &edit("autohint", "bool", "true")),
        );
        assert_eq!(
            (set.rgba, set.hintstyle, set.autohint),
            (Some(2), Some(1), Some(true))
        );
        assert_eq!(
            answer("aliased", &edit("antialias", "bool", "false")).antialias,
            Some(false)
        );
        std::fs::remove_dir_all(&directory).unwrap();
    }
}
