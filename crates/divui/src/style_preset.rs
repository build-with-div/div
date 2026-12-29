//! Style presets (RFC 0004): the starting style of a document.
//!
//! A document starts unstyled ([`StylePreset::NONE`]): elements take CSS
//! initial values and their kind's native `display`. [`StylePreset::BROWSER`]
//! adds Div's user-agent style sheet for HTML elements, written from the HTML
//! Standard's rendering section and checked against Chromium 147. Its rules
//! rank in the user-agent origin: normal declarations rank below every author
//! rule, element style and `style` attribute, and `!important` declarations
//! rank above them, including author `!important`.
//!
//! The sheet comes in parts (`docs/architecture/user-agent-stylesheet.md`),
//! one CSS file each under `user_agent/`: text and sections, lists, tables and
//! form controls.

use std::sync::LazyLock;

use div_style::stylesheet::{CascadeOrigin, StyleSheet};

/// Which user-agent style sheet a document uses.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum UserAgentStyle {
    /// No user-agent sheet: initial values and native `display` defaults.
    #[default]
    None,
    /// Chromium 147's defaults for HTML elements, which also cover Edge.
    Browser,
}

/// A document's starting style: a user-agent sheet, then base sheets.
///
/// Set it for every window with [`AppSpec::style_preset`](crate::AppSpec::style_preset),
/// for one window with [`WindowSpec::style_preset`](crate::window::WindowSpec::style_preset),
/// or for a document with [`Document::set_style_preset`](crate::Document::set_style_preset).
///
/// Two presets are equal when they name the same user-agent style and the
/// very same base sheets: sheets are compared by address, not by content.
#[derive(Clone, Copy, Default)]
#[non_exhaustive]
pub struct StylePreset {
    /// The user-agent sheet.
    pub user_agent: UserAgentStyle,
    /// Author sheets adopted before any other sheet, in this order. Their
    /// `@layer` statements are the document's first.
    pub base: &'static [&'static LazyLock<StyleSheet>],
}

impl StylePreset {
    /// No user-agent sheet and no base sheets. The default.
    pub const NONE: Self = Self::new(UserAgentStyle::None);
    /// The browser's defaults for HTML elements.
    pub const BROWSER: Self = Self::new(UserAgentStyle::Browser);

    /// A preset with this user-agent style and no base sheets.
    pub const fn new(user_agent: UserAgentStyle) -> Self {
        Self {
            user_agent,
            base: &[],
        }
    }

    /// The same preset with these base sheets, as `stylesheet!` makes them:
    ///
    /// ```
    /// use std::sync::LazyLock;
    /// use div::{stylesheet, StylePreset, StyleSheet};
    ///
    /// stylesheet!(theme { :root { --ink: black } });
    ///
    /// static BASE: [&LazyLock<StyleSheet>; 1] = [&theme::SHEET];
    /// const PRESET: StylePreset = StylePreset::BROWSER.with_base(&BASE);
    /// # assert_eq!(PRESET.base.len(), 1);
    /// ```
    pub const fn with_base(self, base: &'static [&'static LazyLock<StyleSheet>]) -> Self {
        Self {
            user_agent: self.user_agent,
            base,
        }
    }
}

impl PartialEq for StylePreset {
    fn eq(&self, other: &Self) -> bool {
        self.user_agent == other.user_agent
            && self.base.len() == other.base.len()
            && self
                .base
                .iter()
                .zip(other.base)
                .all(|(a, b)| std::ptr::eq(*a, *b))
    }
}

impl std::fmt::Debug for StylePreset {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("StylePreset")
            .field("user_agent", &self.user_agent)
            .field("base_sheets", &self.base.len())
            .finish()
    }
}

crate::stylesheet!(html_rules, "src/user_agent/html.css");
crate::stylesheet!(list_rules, "src/user_agent/lists.css");
crate::stylesheet!(table_rules, "src/user_agent/tables.css");
crate::stylesheet!(form_rules, "src/user_agent/forms.css");
crate::stylesheet!(windows_rules, "src/user_agent/windows.css");
crate::stylesheet!(forced_color_rules, "src/user_agent/forced_colors.css");

/// The browser preset's sheet, in the user-agent origin. `stylesheet!` emits
/// author sheets, so its rules are moved into a user-agent sheet once.
pub(crate) static BROWSER_SHEET: LazyLock<StyleSheet> = LazyLock::new(|| {
    let mut sheet = StyleSheet::new(CascadeOrigin::UserAgent);
    for part in [
        &html_rules::SHEET,
        &list_rules::SHEET,
        &table_rules::SHEET,
        &form_rules::SHEET,
        &windows_rules::SHEET,
        &forced_color_rules::SHEET,
    ] {
        if std::ptr::eq(part, &windows_rules::SHEET) && !cfg!(target_os = "windows") {
            continue;
        }
        for rule in part.rules() {
            sheet.push(rule.clone());
        }
    }
    sheet
});

impl UserAgentStyle {
    pub(crate) fn sheet(self) -> Option<&'static StyleSheet> {
        match self {
            Self::None => None,
            Self::Browser => Some(&BROWSER_SHEET),
        }
    }
}
