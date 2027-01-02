//! Immutable raster policy and logical/physical snapping primitives.

#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RasterBackend {
    Skia,
    ChromiumLinux,
    GaneshGl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextEdging {
    Alias,
    AntiAlias,
    SubpixelAntiAlias,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextHinting {
    None,
    Slight,
    Normal,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RasterPixelGeometry {
    Unknown,
    RgbHorizontal,
    BgrHorizontal,
    RgbVertical,
    BgrVertical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TextRasterConfiguration {
    pub edging: TextEdging,
    pub hinting: TextHinting,
    pub subpixel_positioning: bool,
    pub force_autohint: bool,
    /// Horizontal LCD phase in 1/64 physical pixel units.
    pub lcd_phase_64ths: i16,
}

impl TextRasterConfiguration {
    pub const fn aliased(subpixel_positioning: bool) -> Self {
        Self {
            edging: TextEdging::Alias,
            hinting: TextHinting::None,
            subpixel_positioning,
            force_autohint: false,
            lcd_phase_64ths: 0,
        }
    }

    /// Linux Chromium's monochrome font policy: full hinting and integer advances.
    ///
    /// Chromium uses this policy when Fontconfig disables antialiasing.
    pub const fn chromium_monochrome() -> Self {
        Self {
            edging: TextEdging::Alias,
            hinting: TextHinting::Full,
            subpixel_positioning: false,
            force_autohint: false,
            lcd_phase_64ths: 0,
        }
    }

    pub const fn chromium_lcd() -> Self {
        Self {
            edging: TextEdging::SubpixelAntiAlias,
            hinting: TextHinting::Slight,
            subpixel_positioning: true,
            force_autohint: false,
            lcd_phase_64ths: 0,
        }
    }
}

/// Complete immutable raster selection retained by engines, scenes and frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RasterConfiguration {
    pub backend: RasterBackend,
    pub author_text: TextRasterConfiguration,
    pub native_text: TextRasterConfiguration,
    pub embedded_text: TextRasterConfiguration,
    pub pixel_geometry: RasterPixelGeometry,
    /// Surface gamma encoded in thousandths (1200 means 1.2).
    pub gamma_milli: u16,
    /// Surface contrast encoded in thousandths (200 means 0.2).
    pub contrast_milli: u16,
    /// [`Self::display_scale`] as `f64` bits; zero is a scale of 1.
    display_scale_bits: u64,
    /// [`Self::has_grayscale_gamma`].
    grayscale_gamma: bool,
}

impl RasterConfiguration {
    pub const fn deterministic_aliased(subpixel_positioning: bool) -> Self {
        Self {
            backend: RasterBackend::ChromiumLinux,
            author_text: TextRasterConfiguration::aliased(subpixel_positioning),
            native_text: TextRasterConfiguration::chromium_lcd(),
            embedded_text: TextRasterConfiguration::chromium_lcd(),
            pixel_geometry: RasterPixelGeometry::RgbHorizontal,
            gamma_milli: 1200,
            contrast_milli: 200,
            display_scale_bits: 0,
            grayscale_gamma: false,
        }
    }

    /// Explicit Linux Chromium monochrome author-text profile.
    ///
    /// Platform control labels and embedded text retain their own raster policy.
    /// Existing constructors and the selected backend are unchanged.
    pub const fn chromium_linux_monochrome() -> Self {
        let mut configuration = Self::deterministic_aliased(false);
        configuration.author_text = TextRasterConfiguration::chromium_monochrome();
        configuration
    }

    pub const fn chromium_linux_lcd() -> Self {
        let lcd = TextRasterConfiguration::chromium_lcd();
        Self {
            backend: RasterBackend::ChromiumLinux,
            // Chromium's Linux author text uses FreeType's light fitting at
            // every replay scale. The strike size changes with device scale;
            // the hinting mode itself does not.
            author_text: lcd,
            native_text: lcd,
            embedded_text: lcd,
            pixel_geometry: RasterPixelGeometry::RgbHorizontal,
            gamma_milli: 1200,
            contrast_milli: 200,
            display_scale_bits: 0,
            grayscale_gamma: false,
        }
    }

    /// Windows Chromium's text raster with ClearType on, RGB order and no
    /// per-display ClearType tuning: LCD text everywhere, Skia's sRGB gamma
    /// curve and contrast 1.0, Chromium's Windows build defaults (RFC 0012).
    ///
    /// Selecting this configuration never reads system settings. The backend
    /// is the software Skia one, as in the measurement that found it exact.
    pub const fn chromium_windows_lcd() -> Self {
        let lcd = TextRasterConfiguration::chromium_lcd();
        Self {
            backend: RasterBackend::Skia,
            author_text: lcd,
            native_text: lcd,
            embedded_text: lcd,
            pixel_geometry: RasterPixelGeometry::RgbHorizontal,
            // 0 selects Skia's sRGB transfer curve (`SK_GAMMA_SRGB`).
            gamma_milli: 0,
            contrast_milli: 1000,
            display_scale_bits: 0,
            grayscale_gamma: false,
        }
    }

    /// The text of pinned Chromium on macOS: grayscale, as macOS has drawn
    /// its text without colored edges since version 10.14, at subpixel
    /// positions, with the font smoothing of the system and Skia's sRGB gamma
    /// curve. Lines of Helvetica, Times and Menlo in five pairs of colors have
    /// Chromium's pixels at scales of 1, 1.5 and 2 (`docs/macos.md`).
    ///
    /// Skia's port to CoreText has no hinting. It draws with the system's font
    /// smoothing, which makes strokes a little heavier, for every
    /// [`TextHinting`] but [`TextHinting::None`].
    ///
    /// Selecting this configuration never reads system settings.
    pub const fn macos_grayscale() -> Self {
        let text = TextRasterConfiguration {
            edging: TextEdging::AntiAlias,
            hinting: TextHinting::Normal,
            subpixel_positioning: true,
            force_autohint: false,
            lcd_phase_64ths: 0,
        };
        Self {
            backend: RasterBackend::Skia,
            author_text: text,
            native_text: text,
            embedded_text: text,
            pixel_geometry: RasterPixelGeometry::Unknown,
            gamma_milli: 0,
            contrast_milli: 0,
            display_scale_bits: 0,
            grayscale_gamma: true,
        }
    }

    /// The LCD text of pinned Chromium on this platform:
    /// [`Self::chromium_windows_lcd`] on Windows,
    /// [`Self::chromium_linux_lcd`] elsewhere. On macOS, where Chromium draws
    /// no LCD text, it is [`Self::macos_grayscale`].
    ///
    /// [`Self::default`] is grayscale text, which Chromium draws only where
    /// the system names no order of subpixels. A headless render that is
    /// compared with Chromium's LCD text asks for this configuration.
    pub const fn chromium() -> Self {
        if cfg!(windows) {
            Self::chromium_windows_lcd()
        } else if cfg!(target_os = "macos") {
            Self::macos_grayscale()
        } else {
            Self::chromium_linux_lcd()
        }
    }

    /// Chromium-aligned Linux text policy replayed through Ganesh OpenGL.
    ///
    /// Selecting this configuration never probes the environment. Callers
    /// must also build and initialize the `ganesh-gl` compositor explicitly.
    pub const fn chromium_linux_ganesh() -> Self {
        let mut configuration = Self::chromium_linux_lcd();
        configuration.backend = RasterBackend::GaneshGl;
        configuration
    }

    /// This configuration for content already laid out in the device pixels of
    /// a display with `scale` device pixels per CSS pixel (RFC 0011). Font
    /// sizes then no longer show the scale, but hinting depends on it.
    #[doc(hidden)]
    pub fn at_display_scale(mut self, scale: f64) -> Self {
        self.display_scale_bits = if scale == 1.0 { 0 } else { scale.to_bits() };
        self
    }

    /// Device pixels per CSS pixel of the display, for content laid out in
    /// device pixels; 1 for content laid out in CSS pixels.
    #[doc(hidden)]
    pub fn display_scale(self) -> f64 {
        if self.display_scale_bits == 0 {
            1.0
        } else {
            f64::from_bits(self.display_scale_bits)
        }
    }

    pub const fn with_backend(mut self, backend: RasterBackend) -> Self {
        self.backend = backend;
        self
    }

    /// Unit-scale compatibility policy used only to replay the immutable
    /// pre-raster-configuration evidence. The historical environment knobs
    /// selected text properties but left paint on the software Skia backend.
    pub const fn legacy_deterministic_aliased(subpixel_positioning: bool) -> Self {
        let mut configuration = Self::deterministic_aliased(subpixel_positioning);
        configuration.backend = RasterBackend::Skia;
        configuration
    }

    /// Real-font counterpart of [`Self::legacy_deterministic_aliased`].
    pub const fn legacy_chromium_linux_lcd() -> Self {
        let mut configuration = Self::chromium_linux_lcd();
        configuration.backend = RasterBackend::Skia;
        configuration
    }

    pub const fn gamma(self) -> f32 {
        self.gamma_milli as f32 / 1000.0
    }

    /// Whether [`Self::gamma`] and [`Self::contrast`] also hold on a surface
    /// without LCD text. Without this, such a surface keeps the values that
    /// Skia was built with.
    #[doc(hidden)]
    pub const fn has_grayscale_gamma(self) -> bool {
        self.grayscale_gamma
    }

    pub const fn contrast(self) -> f32 {
        self.contrast_milli as f32 / 1000.0
    }
}

impl Default for RasterConfiguration {
    fn default() -> Self {
        Self {
            backend: RasterBackend::Skia,
            author_text: TextRasterConfiguration {
                edging: TextEdging::AntiAlias,
                hinting: TextHinting::Slight,
                subpixel_positioning: true,
                force_autohint: false,
                lcd_phase_64ths: 0,
            },
            native_text: TextRasterConfiguration::chromium_lcd(),
            embedded_text: TextRasterConfiguration::chromium_lcd(),
            pixel_geometry: RasterPixelGeometry::Unknown,
            gamma_milli: 1000,
            contrast_milli: 0,
            display_scale_bits: 0,
            grayscale_gamma: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhysicalSnap {
    Floor,
    Nearest,
    Ceil,
}

/// One immutable logical-to-physical snapping policy for a frame.
///
/// Layout and hit testing continue to use logical coordinates. Paint code
/// uses this helper only at raster boundaries so every subsystem applies the
/// same device-scale conversion and rounding rules.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RasterSnapping {
    device_scale: f64,
}

impl RasterSnapping {
    pub fn new(device_scale: f64) -> Self {
        debug_assert!(device_scale.is_finite() && device_scale > 0.0);
        Self { device_scale }
    }

    pub fn device_scale(self) -> f64 {
        self.device_scale
    }

    /// Convert a logical coordinate directly to an integral physical pixel.
    pub fn physical_coordinate(self, value: f32, mode: PhysicalSnap) -> i64 {
        let physical = f64::from(value) * self.device_scale;
        match mode {
            PhysicalSnap::Floor => physical.floor() as i64,
            PhysicalSnap::Nearest => physical.round() as i64,
            PhysicalSnap::Ceil => physical.ceil() as i64,
        }
    }

    /// Snap a logical coordinate through the physical pixel grid.
    pub fn logical_coordinate(self, value: f32, mode: PhysicalSnap) -> f32 {
        self.physical_coordinate(value, mode) as f32 / self.device_scale as f32
    }

    /// Snap a non-negative logical length while enforcing a physical-pixel
    /// minimum. This is used for decorations, borders and carets whose CSS
    /// width remains logical but whose raster strike cannot disappear.
    pub fn logical_length(
        self,
        value: f32,
        mode: PhysicalSnap,
        minimum_physical_pixels: u32,
    ) -> f32 {
        let physical = self
            .physical_coordinate(value.max(0.0), mode)
            .max(i64::from(minimum_physical_pixels));
        physical as f32 / self.device_scale as f32
    }

    /// Snap a finite positive logical interval outward into physical pixels.
    pub fn outward_physical_span(self, start: f32, length: f32) -> Option<(i64, i64)> {
        if !start.is_finite() || !length.is_finite() || length <= 0.0 {
            return None;
        }
        let first = self.physical_coordinate(start, PhysicalSnap::Floor);
        let last = self.physical_coordinate(start + length, PhysicalSnap::Ceil);
        (last > first).then_some((first, last))
    }
}

/// Snap a logical coordinate through physical pixels and return logical units.
pub fn snap_logical(value: f32, device_scale: f64, mode: PhysicalSnap) -> f32 {
    RasterSnapping::new(device_scale).logical_coordinate(value, mode)
}

/// Select a font strike/hinting size in physical pixels while layout advances
/// remain expressed in logical CSS pixels.
pub fn physical_font_size(logical_size: f32, device_scale: f64) -> f32 {
    (f64::from(logical_size) * device_scale) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snaps_coordinates_through_fractional_device_scales() {
        let snapping = RasterSnapping::new(1.25);
        assert_eq!(snapping.physical_coordinate(1.0, PhysicalSnap::Floor), 1);
        assert_eq!(snapping.physical_coordinate(1.0, PhysicalSnap::Ceil), 2);
        assert_eq!(snapping.logical_coordinate(1.0, PhysicalSnap::Nearest), 0.8);
    }

    #[test]
    fn snaps_lengths_with_a_physical_minimum() {
        let snapping = RasterSnapping::new(2.0);
        assert_eq!(snapping.logical_length(0.1, PhysicalSnap::Nearest, 1), 0.5);
        assert_eq!(snapping.logical_length(0.9, PhysicalSnap::Nearest, 1), 1.0);
    }

    #[test]
    fn outward_span_contains_fractional_logical_bounds() {
        let snapping = RasterSnapping::new(1.5);
        assert_eq!(snapping.outward_physical_span(0.5, 1.0), Some((0, 3)));
        assert_eq!(snapping.outward_physical_span(0.5, 0.0), None);
    }

    #[test]
    fn legacy_profiles_preserve_text_policy_on_the_software_backend() {
        let aliased = RasterConfiguration::legacy_deterministic_aliased(true);
        assert_eq!(aliased.backend, RasterBackend::Skia);
        assert_eq!(aliased.author_text.edging, TextEdging::Alias);
        assert_eq!(aliased.native_text.edging, TextEdging::SubpixelAntiAlias);
        assert_eq!(aliased.embedded_text.edging, TextEdging::SubpixelAntiAlias);
        assert!(aliased.author_text.subpixel_positioning);

        let lcd = RasterConfiguration::legacy_chromium_linux_lcd();
        assert_eq!(lcd.backend, RasterBackend::Skia);
        assert_eq!(lcd.author_text.edging, TextEdging::SubpixelAntiAlias);
        assert_eq!(lcd.author_text.hinting, TextHinting::Slight);
        assert_eq!(lcd.native_text.hinting, TextHinting::Slight);
    }

    #[test]
    fn windows_lcd_profile_matches_chromium_windows_defaults() {
        let configuration = RasterConfiguration::chromium_windows_lcd();
        assert_eq!(configuration.backend, RasterBackend::Skia);
        for text in [
            configuration.author_text,
            configuration.native_text,
            configuration.embedded_text,
        ] {
            assert_eq!(text, TextRasterConfiguration::chromium_lcd());
        }
        assert_eq!(
            configuration.pixel_geometry,
            RasterPixelGeometry::RgbHorizontal
        );
        assert_eq!(configuration.gamma(), 0.0);
        assert_eq!(configuration.contrast(), 1.0);
        // The app default stays grayscale until the framework adopts the
        // system configuration (RFC 0012).
        assert_ne!(RasterConfiguration::default(), configuration);
    }

    #[test]
    fn macos_text_is_grayscale_with_font_smoothing() {
        let configuration = RasterConfiguration::macos_grayscale();
        assert_eq!(configuration.backend, RasterBackend::Skia);
        for text in [
            configuration.author_text,
            configuration.native_text,
            configuration.embedded_text,
        ] {
            assert_eq!(text.edging, TextEdging::AntiAlias);
            assert_eq!(text.hinting, TextHinting::Normal);
            assert!(text.subpixel_positioning);
        }
        // Without an order of subpixels nothing can draw LCD text.
        assert_eq!(configuration.pixel_geometry, RasterPixelGeometry::Unknown);
        // Skia's name for the sRGB curve.
        assert_eq!(configuration.gamma(), 0.0);
        assert!(configuration.has_grayscale_gamma());
        assert!(!RasterConfiguration::default().has_grayscale_gamma());
    }

    #[test]
    fn each_system_has_its_own_text() {
        let expected = match std::env::consts::OS {
            "windows" => RasterConfiguration::chromium_windows_lcd(),
            "macos" => RasterConfiguration::macos_grayscale(),
            _ => RasterConfiguration::chromium_linux_lcd(),
        };
        assert_eq!(RasterConfiguration::chromium(), expected);
    }

    #[test]
    fn ganesh_profile_is_explicit_and_immutable() {
        let configuration = RasterConfiguration::chromium_linux_ganesh();
        assert_eq!(configuration.backend, RasterBackend::GaneshGl);
        assert_eq!(
            configuration.author_text,
            RasterConfiguration::chromium_linux_lcd().author_text
        );
    }
}
