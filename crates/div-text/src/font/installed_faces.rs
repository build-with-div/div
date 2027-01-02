//! Which installed faces a family name stands for.
//!
//! On Linux a name can stand for several families, and for files that text
//! cannot use; `linux_faces` chooses among them. On macOS `macos_faces` finds
//! the face of a style. On Windows the font manager's answer is taken as it
//! is.

use skia_safe::{FontMgr, FontStyle, FontStyleSet, Typeface};

use super::untrusted_input::installed_family;

#[cfg(target_os = "linux")]
#[path = "linux_faces.rs"]
mod linux_faces;
#[cfg(target_os = "macos")]
#[path = "macos_faces.rs"]
mod macos_faces;

/// The lookup of installed families for one font manager.
#[derive(Default)]
pub(super) struct InstalledFaces {
    #[cfg(test)]
    pub(super) named_only: bool,
    #[cfg(target_os = "linux")]
    choices: linux_faces::Choices,
}

impl InstalledFaces {
    /// The faces that `name` stands for. `None` if no installed face can be
    /// used for it.
    pub(super) fn find(&self, fonts: &FontMgr, name: &str) -> Option<InstalledFamily> {
        #[cfg(target_os = "linux")]
        {
            self.choices.find(fonts, name)
        }
        #[cfg(not(target_os = "linux"))]
        {
            InstalledFamily::all(fonts, name)
        }
    }

    /// An installed face with a glyph for `character`, preferably of `family`.
    pub(super) fn for_character(
        &self,
        fonts: &FontMgr,
        family: &str,
        style: FontStyle,
        locales: &[&str],
        character: char,
    ) -> Option<Typeface> {
        #[cfg(test)]
        if self.named_only {
            return None;
        }
        let face = fonts.match_family_style_character(family, style, locales, character as i32)?;
        #[cfg(target_os = "linux")]
        if !linux_faces::has_tables(&face) {
            return linux_faces::face_for_character(fonts, family, style, locales, character);
        }
        Some(face)
    }
}

/// The installed faces of one name.
pub(super) struct InstalledFamily {
    #[cfg(target_os = "macos")]
    name: String,
    styles: FontStyleSet,
    count: usize,
    /// Set if only some of the styles may be used.
    #[cfg(target_os = "linux")]
    usable: Option<std::sync::Arc<linux_faces::UsableFaces>>,
}

impl InstalledFamily {
    /// Every face that the font manager has for `name`.
    fn all(fonts: &FontMgr, name: &str) -> Option<Self> {
        let mut styles = installed_family(fonts, name)?;
        let count = styles.count();
        (count != 0).then_some(Self {
            #[cfg(target_os = "macos")]
            name: name.to_owned(),
            styles,
            count,
            #[cfg(target_os = "linux")]
            usable: None,
        })
    }

    /// The face with exactly this style, else the closest one.
    pub(super) fn select(&mut self, style: FontStyle) -> Option<Typeface> {
        #[cfg(target_os = "linux")]
        if let Some(usable) = &self.usable {
            return usable.select(&mut self.styles, style);
        }
        #[cfg(target_os = "macos")]
        if let Some(index) = macos_faces::select(&self.name, &mut self.styles, self.count, style) {
            return self.styles.new_typeface(index);
        }
        let exact = (0..self.count).find(|&index| self.styles.style(index).0 == style);
        exact
            .and_then(|index| self.styles.new_typeface(index))
            .or_else(|| {
                (self.count == 1)
                    .then(|| self.styles.new_typeface(0))
                    .flatten()
            })
            .or_else(|| self.styles.match_style(style))
            .and_then(usable)
    }

    /// The face that the font manager finds closest to this style.
    pub(super) fn closest(&mut self, style: FontStyle) -> Option<Typeface> {
        #[cfg(target_os = "linux")]
        if let Some(usable) = &self.usable {
            return usable.closest(&mut self.styles, style);
        }
        self.styles.match_style(style).and_then(usable)
    }
}

/// On Linux a font can be installed that is no sfnt file.
fn usable(face: Typeface) -> Option<Typeface> {
    #[cfg(target_os = "linux")]
    if !linux_faces::has_tables(&face) {
        return None;
    }
    Some(face)
}
