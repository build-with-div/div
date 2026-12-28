//! `text-underline-position` (CSS Text Decoration 4, section 2.6):
//! `auto | [ from-font | under ] || [ left | right ]`.

use crate::TextUnderlinePosition;

impl TextUnderlinePosition {
    /// The value that `input` writes, in any order of its keywords.
    pub(crate) fn from_css(input: &str) -> Option<Self> {
        let words: Vec<String> = (input.split_ascii_whitespace())
            .map(str::to_ascii_lowercase)
            .collect();
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        Some(match words.as_slice() {
            ["auto"] => Self::Auto,
            ["under"] => Self::Under,
            ["from-font"] => Self::FromFont,
            ["left"] => Self::Left,
            ["right"] => Self::Right,
            ["under", "left"] | ["left", "under"] => Self::UnderLeft,
            ["under", "right"] | ["right", "under"] => Self::UnderRight,
            ["from-font", "left"] | ["left", "from-font"] => Self::FromFontLeft,
            ["from-font", "right"] | ["right", "from-font"] => Self::FromFontRight,
            _ => return None,
        })
    }

    /// Whether the line stands under the text's descenders.
    pub fn is_under(self) -> bool {
        matches!(self, Self::Under | Self::UnderLeft | Self::UnderRight)
    }

    /// Whether the line stands where the font has it.
    pub fn is_from_font(self) -> bool {
        matches!(
            self,
            Self::FromFont | Self::FromFontLeft | Self::FromFontRight
        )
    }

    /// Whether vertical text has the line on its right.
    pub fn is_right(self) -> bool {
        matches!(self, Self::Right | Self::UnderRight | Self::FromFontRight)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keywords_come_in_any_order_and_once() {
        let read = TextUnderlinePosition::from_css;
        assert_eq!(read("from-font"), Some(TextUnderlinePosition::FromFont));
        assert_eq!(
            read("Left  under"),
            Some(TextUnderlinePosition::UnderLeft)
        );
        for wrong in ["", "auto left", "under under", "left right", "under from-font", "below"] {
            assert_eq!(read(wrong), None, "{wrong}");
        }
    }
}
