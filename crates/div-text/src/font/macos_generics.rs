//! The installed family behind each CSS generic family on macOS.
//!
//! CoreText has no families called `serif` or `system-ui`, so the names need a
//! family that comes with the system. These are Div's own choice among the
//! fonts macOS installs. Which families Chromium takes there is not recorded
//! yet; `docs/macos.md` lists it as a gap.

/// The installed family for the CSS generic family `name`, or `None` when
/// `name` is no generic family with a face of its own on macOS.
pub(super) fn installed_family(name: &str) -> Option<&'static str> {
    Some(match name {
        "serif" | "ui-serif" => "Times",
        "sans-serif" | "ui-sans-serif" => "Helvetica",
        "monospace" | "ui-monospace" => "Menlo",
        "cursive" => "Apple Chancery",
        "fantasy" => "Papyrus",
        // The system's own interface font has no public family name.
        "system-ui" | "ui-rounded" => "Helvetica Neue",
        "math" => "STIX Two Math",
        "emoji" => "Apple Color Emoji",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::installed_family;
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
            "math",
            "emoji",
        ] {
            let data = collection
                .resolve_family(generic, &description)
                .unwrap_or_else(|| panic!("{generic} resolves on macOS"));
            assert_eq!(
                Some(data.typeface().family_name().as_str()),
                installed_family(generic),
                "{generic}"
            );
        }
        assert!(collection
            .resolve_family("Unregistered Family", &description)
            .is_none());
    }
}
