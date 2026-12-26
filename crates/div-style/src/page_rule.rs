//! `@page` rules (CSS Paged Media Module Level 3).
//!
//! [`PageRule`] is a rule as an adopted sheet holds it: the pages it is for,
//! the `size` descriptor, the declarations for the page box, and those of
//! each page-margin box.

use crate::css_tokens::{component_values, ComponentValue, Token};
use crate::Style;

/// An `@page` rule.
#[derive(Debug, Clone, PartialEq)]
pub struct PageRule {
    /// The pages the rule is for; empty for every page.
    pub selectors: Vec<PageSelector>,
    /// The `size` descriptor, and whether it is `!important`.
    pub size: Option<(PageSize, bool)>,
    /// The declarations for the page box: its margins, border, padding,
    /// background, and the font and color that its margin boxes inherit.
    pub style: Style,
    pub important: Style,
    pub margin_boxes: Vec<MarginBoxRule>,
    /// The rule as text, without comments: what is between `@page` and `{`,
    /// and what the braces hold.
    pub(crate) source: (String, String),
}

/// A page-margin box of an `@page` rule, such as `@top-left`.
#[derive(Debug, Clone, PartialEq)]
pub struct MarginBoxRule {
    pub name: MarginBox,
    pub style: Style,
    pub important: Style,
}

/// One page selector (section 4.2): a page name, then pseudo-classes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageSelector {
    pub name: Option<String>,
    pub pseudo_classes: Vec<PagePseudoClass>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PagePseudoClass {
    First,
    Left,
    Right,
    Blank,
}

/// What a page selector is matched against.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct PageKind {
    /// The page's name, from the `page` property; `None` for `auto`.
    pub name: Option<String>,
    pub first: bool,
    /// A left page; the others are right pages.
    pub left: bool,
    pub blank: bool,
}

impl PageSelector {
    pub fn matches(&self, page: &PageKind) -> bool {
        self.name
            .as_ref()
            .is_none_or(|name| page.name.as_ref() == Some(name))
            && self.pseudo_classes.iter().all(|pseudo| match pseudo {
                PagePseudoClass::First => page.first,
                PagePseudoClass::Left => page.left,
                PagePseudoClass::Right => !page.left,
                PagePseudoClass::Blank => page.blank,
            })
    }

    /// The three counts that section 4.4 compares in turn: names, then
    /// `:first` and `:blank`, then `:left` and `:right`.
    pub fn specificity(&self) -> (usize, usize, usize) {
        let sides = self
            .pseudo_classes
            .iter()
            .filter(|one| matches!(one, PagePseudoClass::Left | PagePseudoClass::Right))
            .count();
        (
            usize::from(self.name.is_some()),
            self.pseudo_classes.len() - sides,
            sides,
        )
    }
}

impl PageRule {
    /// The specificity the rule applies to `page` with, or `None` when it
    /// does not.
    pub fn specificity_for(&self, page: &PageKind) -> Option<(usize, usize, usize)> {
        if self.selectors.is_empty() {
            return Some((0, 0, 0));
        }
        self.selectors
            .iter()
            .filter(|selector| selector.matches(page))
            .map(PageSelector::specificity)
            .max()
    }

    /// The rule as text: what is between `@page` and `{`, and what the braces
    /// hold.
    #[doc(hidden)]
    pub fn source(&self) -> (&str, &str) {
        (&self.source.0, &self.source.1)
    }

    /// A rule that `stylesheet!` has read before, from [`Self::source`].
    #[doc(hidden)]
    pub fn from_source(selectors: &str, block: &str) -> Self {
        let text = format!("@page {selectors} {{{block}}}");
        crate::stylesheet_parser::parse_stylesheet_as_browser(&text)
            .0
            .into_iter()
            .find_map(|item| match item {
                crate::stylesheet_parser::SheetItem::Page(page) => Some(page.rule),
                _ => None,
            })
            .unwrap_or_else(|| Self {
                selectors: Vec::new(),
                size: None,
                style: Style::default(),
                important: Style::default(),
                margin_boxes: Vec::new(),
                source: (selectors.to_owned(), block.to_owned()),
            })
    }
}

/// Read the selector list of an `@page` rule; empty text is no selector.
pub(crate) fn parse_page_selectors(text: &str) -> Result<Vec<PageSelector>, String> {
    let values = component_values(text.trim());
    if values.is_empty() {
        return Ok(Vec::new());
    }
    values
        .split(|value| matches!(value, ComponentValue::Token(Token::Comma)))
        .map(|part| {
            page_selector(part).ok_or_else(|| format!("`{}` is not a page selector", text.trim()))
        })
        .collect()
}

fn page_selector(values: &[ComponentValue]) -> Option<PageSelector> {
    let first = values.iter().position(|value| !value.is_whitespace())?;
    let last = values.iter().rposition(|value| !value.is_whitespace())?;
    let mut values = &values[first..=last];
    let mut selector = PageSelector::default();
    if let Some(name) = values[0].ident() {
        if name.eq_ignore_ascii_case("auto") {
            return None;
        }
        selector.name = Some(name.to_owned());
        values = &values[1..];
    }
    while let [ComponentValue::Token(Token::Colon), name, rest @ ..] = values {
        selector
            .pseudo_classes
            .push(match name.ident()?.to_ascii_lowercase().as_str() {
                "first" => PagePseudoClass::First,
                "left" => PagePseudoClass::Left,
                "right" => PagePseudoClass::Right,
                "blank" => PagePseudoClass::Blank,
                _ => return None,
            });
        values = rest;
    }
    values.is_empty().then_some(selector)
}

/// The `size` descriptor (section 7.1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PageSize {
    /// The paper's size.
    Auto,
    /// The paper's size, turned if need be.
    Orientation(PageOrientation),
    /// Width and height in CSS pixels.
    Fixed(f64, f64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageOrientation {
    Portrait,
    Landscape,
}

impl PageOrientation {
    fn from_css(word: &str) -> Option<Self> {
        match word {
            "portrait" => Some(Self::Portrait),
            "landscape" => Some(Self::Landscape),
            _ => None,
        }
    }

    fn turn(self, (width, height): (f64, f64)) -> (f64, f64) {
        let (short, long) = (width.min(height), width.max(height));
        match self {
            Self::Portrait => (short, long),
            Self::Landscape => (long, short),
        }
    }
}

impl PageSize {
    /// The page box for paper of this size, in CSS pixels.
    pub fn used(self, paper: (f64, f64)) -> (f64, f64) {
        match self {
            Self::Auto => paper,
            Self::Orientation(orientation) => orientation.turn(paper),
            Self::Fixed(width, height) => (width, height),
        }
    }

    /// Read `auto | <length [0,∞]>{1,2} | [ <page-size> || [ portrait |
    /// landscape ] ]`, with lengths in absolute units.
    pub fn from_css(text: &str) -> Option<Self> {
        let values = component_values(text.trim());
        let parts: Vec<_> = values
            .iter()
            .filter(|value| !value.is_whitespace())
            .collect();
        match parts.as_slice() {
            [one] => match one.ident() {
                Some(word) => {
                    let word = word.to_ascii_lowercase();
                    if word == "auto" {
                        return Some(Self::Auto);
                    }
                    if let Some(orientation) = PageOrientation::from_css(&word) {
                        return Some(Self::Orientation(orientation));
                    }
                    named_size(&word).map(|(width, height)| Self::Fixed(width, height))
                }
                None => absolute_length(one).map(|side| Self::Fixed(side, side)),
            },
            [first, second] => match (first.ident(), second.ident()) {
                (Some(first), Some(second)) => {
                    let (first, second) = (first.to_ascii_lowercase(), second.to_ascii_lowercase());
                    let (size, orientation) = match PageOrientation::from_css(&first) {
                        Some(orientation) => (named_size(&second)?, orientation),
                        None => (named_size(&first)?, PageOrientation::from_css(&second)?),
                    };
                    let (width, height) = orientation.turn(size);
                    Some(Self::Fixed(width, height))
                }
                _ => Some(Self::Fixed(
                    absolute_length(first)?,
                    absolute_length(second)?,
                )),
            },
            _ => None,
        }
    }
}

const INCH: f64 = 96.0;
const MILLIMETRE: f64 = INCH / 25.4;

/// The sizes of section 7.1, upright, in CSS pixels.
fn named_size(name: &str) -> Option<(f64, f64)> {
    let (width, height, unit) = match name {
        "a5" => (148.0, 210.0, MILLIMETRE),
        "a4" => (210.0, 297.0, MILLIMETRE),
        "a3" => (297.0, 420.0, MILLIMETRE),
        "b5" => (176.0, 250.0, MILLIMETRE),
        "b4" => (250.0, 353.0, MILLIMETRE),
        "jis-b5" => (182.0, 257.0, MILLIMETRE),
        "jis-b4" => (257.0, 364.0, MILLIMETRE),
        "letter" => (8.5, 11.0, INCH),
        "legal" => (8.5, 14.0, INCH),
        "ledger" => (11.0, 17.0, INCH),
        _ => return None,
    };
    Some((width * unit, height * unit))
}

fn absolute_length(value: &ComponentValue) -> Option<f64> {
    let (value, unit) = match value {
        ComponentValue::Token(Token::Dimension { value, unit, .. }) => (*value, unit.as_str()),
        ComponentValue::Token(Token::Number { value, .. }) if *value == 0.0 => (0.0, "px"),
        _ => return None,
    };
    let pixels = match unit.to_ascii_lowercase().as_str() {
        "px" => 1.0,
        "cm" => MILLIMETRE * 10.0,
        "mm" => MILLIMETRE,
        "q" => MILLIMETRE / 4.0,
        "in" => INCH,
        "pt" => INCH / 72.0,
        "pc" => INCH / 6.0,
        _ => return None,
    };
    (value >= 0.0 && value.is_finite()).then_some(value * pixels)
}

/// The sixteen page-margin boxes (section 5), clockwise from the top left
/// corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MarginBox {
    TopLeftCorner,
    TopLeft,
    TopCenter,
    TopRight,
    TopRightCorner,
    RightTop,
    RightMiddle,
    RightBottom,
    BottomRightCorner,
    BottomRight,
    BottomCenter,
    BottomLeft,
    BottomLeftCorner,
    LeftBottom,
    LeftMiddle,
    LeftTop,
}

impl MarginBox {
    pub const ALL: [Self; 16] = [
        Self::TopLeftCorner,
        Self::TopLeft,
        Self::TopCenter,
        Self::TopRight,
        Self::TopRightCorner,
        Self::RightTop,
        Self::RightMiddle,
        Self::RightBottom,
        Self::BottomRightCorner,
        Self::BottomRight,
        Self::BottomCenter,
        Self::BottomLeft,
        Self::BottomLeftCorner,
        Self::LeftBottom,
        Self::LeftMiddle,
        Self::LeftTop,
    ];

    /// The at-rule's name, without the `@`.
    pub fn css_name(self) -> &'static str {
        match self {
            Self::TopLeftCorner => "top-left-corner",
            Self::TopLeft => "top-left",
            Self::TopCenter => "top-center",
            Self::TopRight => "top-right",
            Self::TopRightCorner => "top-right-corner",
            Self::RightTop => "right-top",
            Self::RightMiddle => "right-middle",
            Self::RightBottom => "right-bottom",
            Self::BottomRightCorner => "bottom-right-corner",
            Self::BottomRight => "bottom-right",
            Self::BottomCenter => "bottom-center",
            Self::BottomLeft => "bottom-left",
            Self::BottomLeftCorner => "bottom-left-corner",
            Self::LeftBottom => "left-bottom",
            Self::LeftMiddle => "left-middle",
            Self::LeftTop => "left-top",
        }
    }

    pub fn from_css_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|one| one.css_name().eq_ignore_ascii_case(name))
    }

    /// The `text-align` and `vertical-align` the box starts with (section 5).
    pub fn default_alignment(self) -> (&'static str, &'static str) {
        match self {
            Self::TopLeftCorner | Self::BottomLeftCorner => ("right", "middle"),
            Self::TopLeft | Self::BottomLeft => ("left", "middle"),
            Self::TopCenter | Self::BottomCenter => ("center", "middle"),
            Self::TopRight | Self::BottomRight => ("right", "middle"),
            Self::TopRightCorner | Self::BottomRightCorner => ("left", "middle"),
            Self::LeftTop | Self::RightTop => ("center", "top"),
            Self::LeftMiddle | Self::RightMiddle => ("center", "middle"),
            Self::LeftBottom | Self::RightBottom => ("center", "bottom"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stylesheet_parser::{parse_stylesheet, parse_stylesheet_as_browser, SheetItem};

    fn page(text: &str) -> PageRule {
        match parse_stylesheet(text).unwrap().into_iter().next().unwrap() {
            SheetItem::Page(page) => page.rule,
            other => panic!("{other:?}"),
        }
    }

    /// CSS Paged Media 3, section 7.1.
    #[test]
    fn sizes_are_lengths_names_and_orientations() {
        let near = |text: &str, width: f64, height: f64| {
            let Some(PageSize::Fixed(w, h)) = PageSize::from_css(text) else {
                panic!("{text}");
            };
            assert!(
                (w - width).abs() < 1e-9 && (h - height).abs() < 1e-9,
                "{text}: {w} {h}"
            );
        };
        near("8.5in 11in", 816.0, 1056.0);
        near("letter", 816.0, 1056.0);
        near("Letter landscape", 1056.0, 816.0);
        near("landscape ledger", 1632.0, 1056.0);
        near("10cm", 100.0 * MILLIMETRE, 100.0 * MILLIMETRE);
        near("A4", 210.0 * 96.0 / 25.4, 297.0 * 96.0 / 25.4);
        near("72pt 6pc", 96.0, 96.0);
        assert_eq!(PageSize::from_css("auto"), Some(PageSize::Auto));
        let turned = PageSize::from_css("landscape").unwrap();
        assert_eq!(turned.used((600.0, 800.0)), (800.0, 600.0));
        for wrong in [
            "",
            "-1in",
            "a4 a5",
            "10px auto",
            "50%",
            "a6",
            "1in 2in 3in",
            "10",
        ] {
            assert_eq!(PageSize::from_css(wrong), None, "{wrong}");
        }
    }

    /// CSS Paged Media 3, sections 4.2 and 4.4.
    #[test]
    fn selectors_match_and_rank() {
        let selectors = parse_page_selectors("toc:first, :LEFT , index:blank:right").unwrap();
        assert_eq!(selectors[0].specificity(), (1, 1, 0));
        assert_eq!(selectors[1].specificity(), (0, 0, 1));
        assert_eq!(selectors[2].specificity(), (1, 1, 1));
        let page = PageKind {
            name: Some("toc".into()),
            first: true,
            left: false,
            blank: false,
        };
        assert!(selectors[0].matches(&page));
        assert!(!selectors[1].matches(&page));
        assert!(!selectors[2].matches(&page));
        assert!(parse_page_selectors("").unwrap().is_empty());
        for wrong in ["auto", "a b", "a :first", ":middle", ":first,", "#a", ": left"] {
            assert!(parse_page_selectors(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_rule_holds_its_size_declarations_and_margin_boxes() {
        let rule = page(
            "@page cover:first { size: A5 !important; margin: 1in 2in; \
             @top-left { content: 'x'; color: red !important } \
             @bottom-center { content: counter(page) } }",
        );
        assert_eq!(rule.selectors[0].name.as_deref(), Some("cover"));
        assert!(matches!(rule.size, Some((PageSize::Fixed(..), true))));
        assert_eq!(rule.style.declarations().len(), 4);
        assert_eq!(rule.margin_boxes.len(), 2);
        assert_eq!(rule.margin_boxes[0].name, MarginBox::TopLeft);
        assert_eq!(rule.margin_boxes[0].important.declarations().len(), 1);
        let (selectors, block) = rule.source();
        assert_eq!(PageRule::from_source(selectors, block), rule);
    }

    #[test]
    fn what_is_wrong_is_an_error_or_left_out() {
        for wrong in [
            "@page { size: a6 }",
            "@page :middle { margin: 0 }",
            "@page { @top-middle { content: 'x' } }",
            "@page { .a { color: red } }",
            "@page;",
            ".a { @page { margin: 0 } }",
        ] {
            assert!(parse_stylesheet(wrong).is_err(), "{wrong}");
        }
        let (items, errors) =
            parse_stylesheet_as_browser("@page { size: a6; margin: 1px; @top-middle { } }");
        assert_eq!((items.len(), errors.len()), (1, 2));
        let (items, errors) = parse_stylesheet_as_browser("@page :middle { margin: 0 }");
        assert_eq!((items.len(), errors.len()), (0, 1));
    }
}
