//! The colours that the user chose in the system's settings for the parts of
//! a page that the browser draws: controls and selected text.

use crate::{Color, ForcedColors};

/// One colour for a light `color-scheme` and one for a dark one, as red,
/// green and blue.
pub type ColorPair = [[u8; 3]; 2];

/// What the system has for the browser's own parts. A missing colour is the
/// browser's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct PlatformColors {
    /// Checked boxes, sliders and progress bars.
    pub accent: Option<ColorPair>,
    /// The ground of selected text in the system's own text fields, which is
    /// opaque there.
    pub selected_text: Option<ColorPair>,
}

impl PlatformColors {
    /// The accent in a dark `color-scheme` or a light one.
    pub fn accent_color(&self, dark: bool) -> Option<Color> {
        self.accent.map(|pair| opaque(pair[usize::from(dark)]))
    }

    /// The highlight that Chromium draws on macOS for the system's ground of
    /// selected text (ledger F0086): on a light page 60% of a colour that is
    /// the system's again over white, and on a dark one 80% of the system's.
    pub fn highlight(&self, dark: bool) -> Option<Color> {
        let pair = self.selected_text?;
        let [r, g, b] = pair[usize::from(dark)];
        if dark {
            return Some(Color::from_rgba8(r, g, b, 204));
        }
        // (value - 40% of 255) / 60%, and the next whole number below it.
        let below_white = |value: u8| match i32::from(value) - 102 {
            above if above > 0 => ((above * 5 - 1) / 3) as u8,
            _ => 0,
        };
        Some(Color::from_rgba8(
            below_white(r),
            below_white(g),
            below_white(b),
            153,
        ))
    }
}

fn opaque([r, g, b]: [u8; 3]) -> Color {
    Color::from_rgba8(r, g, b, 255)
}

/// The colours that system colours have in place of the browser's.
#[derive(Debug, Clone, Copy, Default)]
pub struct UsedColors<'a> {
    /// A contrast theme.
    pub forced: Option<&'a ForcedColors>,
    /// The system's settings.
    pub platform: PlatformColors,
}

impl UsedColors<'_> {
    /// The system colour called `name`, one of the current names in lower
    /// case, unless it is the browser's.
    pub(crate) fn system_color(&self, name: &str, dark: bool) -> Option<Color> {
        if let Some(color) = self.forced.and_then(|forced| forced.system_color(name)) {
            return Some(color);
        }
        // `SelectedItem` stays as it is in a dark scheme, and `Highlight` in
        // both (F0086).
        let pair = self.platform.selected_text?;
        (name == "selecteditem" && !dark).then(|| opaque(pair[0]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_blue_of_the_system_makes_the_browsers_own_highlight() {
        let blue = PlatformColors {
            accent: None,
            selected_text: Some([[179, 215, 255], [63, 99, 139]]),
        };
        assert_eq!(
            blue.highlight(false),
            Some(Color::from_rgba8(128, 188, 254, 153))
        );
        assert_eq!(
            blue.highlight(true),
            Some(Color::from_rgba8(63, 99, 139, 204))
        );
        let used = UsedColors {
            forced: None,
            platform: blue,
        };
        assert_eq!(
            used.system_color("selecteditem", false),
            Some(Color::from_rgba8(179, 215, 255, 255))
        );
        assert_eq!(used.system_color("selecteditem", true), None);
        assert_eq!(used.system_color("highlight", false), None);
        assert_eq!(PlatformColors::default().highlight(false), None);
    }
}
