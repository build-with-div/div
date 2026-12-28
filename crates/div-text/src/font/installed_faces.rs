//! Which installed faces a family name stands for.
//!
//! On Linux a name can stand for several families, and for files that text
//! cannot use; `linux_faces` chooses among them. Elsewhere the font manager's
//! answer is taken as it is.

use skia_safe::{FontMgr, FontStyle, FontStyleSet, Typeface};

use super::untrusted_input::installed_family;

#[cfg(target_os = "linux")]
#[path = "linux_faces.rs"]
mod linux_faces;

/// The lookup of installed families for one font manager.
#[derive(Default)]
pub(super) struct InstalledFaces {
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
        let face = fonts.match_family_style_character(family, style, locales, character as i32)?;
        #[cfg(target_os = "linux")]
        if !linux_faces::has_tables(&face) {
            let family = linux_faces::family_for_character(family, style, locales, character)?;
            return self.find(fonts, &family)?.select(style);
        }
        Some(face)
    }
}

/// The installed faces of one name.
pub(super) struct InstalledFamily {
    styles: FontStyleSet,
    count: usize,
    /// Set if only some of the styles may be used.
    #[cfg(target_os = "linux")]
    choice: Option<std::sync::Arc<linux_faces::Choice>>,
}

impl InstalledFamily {
    /// Every face that the font manager has for `name`.
    fn all(fonts: &FontMgr, name: &str) -> Option<Self> {
        let mut styles = installed_family(fonts, name)?;
        let count = styles.count();
        (count != 0).then_some(Self {
            styles,
            count,
            #[cfg(target_os = "linux")]
            choice: None,
        })
    }

    /// The face with exactly this style, else the closest one.
    pub(super) fn select(&mut self, style: FontStyle) -> Option<Typeface> {
        #[cfg(target_os = "linux")]
        if let Some(choice) = &self.choice {
            return choice.select(&mut self.styles, style);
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
    }

    /// The face that the font manager finds closest to this style.
    pub(super) fn closest(&mut self, style: FontStyle) -> Option<Typeface> {
        #[cfg(target_os = "linux")]
        if let Some(choice) = &self.choice {
            return choice.closest(&mut self.styles, style);
        }
        self.styles.match_style(style)
    }
}
