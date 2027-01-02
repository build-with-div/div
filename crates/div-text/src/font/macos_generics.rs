//! The installed family behind each CSS generic family on macOS.
//!
//! CoreText has no families called `serif` or `system-ui`, so the names need a
//! family that comes with the system. Chromium 147 on macOS 26 takes the same
//! ones for `serif`, `sans-serif`, `monospace`, `cursive`, `fantasy` and
//! `system-ui`: the widths and line heights of its text at six sizes agree.

/// The name under which CoreText gives the font of the system's own
/// interface, San Francisco. It is in no list of families.
const SYSTEM_UI: &str = ".AppleSystemUIFont";

/// The name that finds `family` again. CoreText calls the font of the interface
/// `.SF NS`, and takes another one for that name.
pub(super) fn name_for_coretext(family: String) -> String {
    if family.starts_with(".SF NS") {
        SYSTEM_UI.to_owned()
    } else {
        family
    }
}

/// The families whose line Chromium makes taller: it adds 15% of the font's
/// ascent and descent to the ascent.
const TALLER: [&str; 3] = ["Courier", "Helvetica", "Times"];

/// What an installed face of `family` gets on top of its `ascent`, in whole
/// pixels.
///
/// Measured with Chromium 147 on macOS 26 at 10, 13, 13.333, 16, 20 and
/// 37.5px: the line is taller by the rounded 15% of the rounded ascent and
/// descent, and the baseline lower by as much. Of 32 families these three do
/// so.
pub(super) fn added_ascent(family: &str, ascent: f32, descent: f32) -> f32 {
    if TALLER.contains(&family) {
        ((ascent.round() + descent.round()) * 0.15).round()
    } else {
        0.0
    }
}

/// The installed family for the CSS generic family `name`, or `None` when
/// `name` is no generic family with a face of its own on macOS.
pub(super) fn installed_family(name: &str) -> Option<&'static str> {
    Some(match name {
        "serif" | "ui-serif" => "Times",
        "sans-serif" | "ui-sans-serif" => "Helvetica",
        "monospace" | "ui-monospace" => "Menlo",
        "cursive" => "Apple Chancery",
        "fantasy" => "Papyrus",
        // The last one is the name that pages used before `system-ui`.
        "system-ui" | "ui-rounded" | "BlinkMacSystemFont" => SYSTEM_UI,
        "math" => "STIX Two Math",
        "emoji" => "Apple Color Emoji",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::{added_ascent, installed_family, SYSTEM_UI};
    use crate::font::collection::generic_family_name;
    use div_style::GenericFontFamily;

    #[test]
    fn every_generic_family_with_a_face_has_an_installed_one() {
        for generic in [
            GenericFontFamily::Serif,
            GenericFontFamily::SansSerif,
            GenericFontFamily::Monospace,
            GenericFontFamily::Cursive,
            GenericFontFamily::Fantasy,
            GenericFontFamily::SystemUi,
            GenericFontFamily::UiSerif,
            GenericFontFamily::UiSansSerif,
            GenericFontFamily::UiMonospace,
            GenericFontFamily::UiRounded,
            GenericFontFamily::Math,
            GenericFontFamily::Emoji,
        ] {
            let name = generic_family_name(generic);
            assert!(installed_family(name).is_some(), "{name}");
        }
        assert_eq!(installed_family("Helvetica"), None);
        assert_eq!(installed_family("fangsong"), None);
    }

    /// Chromium's ascents and line heights on a Mac.
    #[test]
    fn three_families_have_a_taller_line() {
        // Helvetica has an ascent of 0.77em and a descent of 0.23em, Times of
        // 0.75em and 0.25em.
        for (family, size, ascent, descent, baseline, line) in [
            ("Helvetica", 10.0_f32, 0.77, 0.23, 10.0, 12.0),
            ("Helvetica", 16.0, 0.77, 0.23, 14.0, 18.0),
            ("Helvetica", 37.5, 0.77, 0.23, 35.0, 44.0),
            ("Times", 10.0, 0.75, 0.25, 10.0, 13.0),
            ("Times", 37.5, 0.75, 0.25, 34.0, 43.0),
        ] {
            let (ascent, descent) = (ascent * size, descent * size);
            let found = ascent.round() + added_ascent(family, ascent, descent);
            assert_eq!(found, baseline, "{family} {size}");
            assert_eq!(found + descent.round(), line, "{family} {size}");
        }
        assert_eq!(added_ascent("Helvetica Neue", 15.2, 3.4), 0.0);
        assert_eq!(added_ascent("Courier New", 13.3, 4.8), 0.0);
    }

    /// The families are there, and CoreText answers with them, not with a
    /// substitute.
    #[cfg(target_os = "macos")]
    #[test]
    fn css_generics_resolve_to_installed_mac_families() {
        use crate::font::{FontCollection, FontDescription};
        let collection = FontCollection::system();
        let description = FontDescription::new();
        for generic in [
            "serif",
            "sans-serif",
            "monospace",
            "cursive",
            "fantasy",
            "system-ui",
            "BlinkMacSystemFont",
            "math",
            "emoji",
        ] {
            let data = collection
                .resolve_family(generic, &description)
                .unwrap_or_else(|| panic!("{generic} resolves on macOS"));
            let family = data.typeface().family_name();
            if installed_family(generic) == Some(SYSTEM_UI) {
                // The alias answers with the name of the face, `.SF NS`.
                assert!(family.starts_with(".SF"), "{generic}: {family}");
            } else {
                assert_eq!(Some(family.as_str()), installed_family(generic));
            }
        }
        assert!(collection
            .resolve_family("Unregistered Family", &description)
            .is_none());
    }
}
