//! `@page` rules (CSS Paged Media Module Level 3).
//!
//! [`PageRule`] is a rule as an adopted sheet holds it: the pages it is for,
//! the `size` descriptor, the declarations for the page box, and those of
//! each page-margin box.

use crate::css_tokens::{component_values, ComponentValue, Token};
use crate::{Style, StyleProperty};

/// An `@page` rule.
#[derive(Debug, Clone, PartialEq)]
pub struct PageRule {
    /// The pages the rule is for.
    pub selector: PageSelector,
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

/// A page selector (section 4.2): a page name, a pseudo-class, both, or
/// nothing, for every page.
///
/// Chrome 147 reads no more than that: a rule with a list of selectors, or
/// with two pseudo-classes, is left out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageSelector {
    pub name: Option<String>,
    pub pseudo_class: Option<PagePseudoClass>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PagePseudoClass {
    First,
    Left,
    Right,
    /// A page that is empty because a break asked for the other side. There
    /// are none: `break-before: left` starts the next page, as in Chrome 147.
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
}

impl PageSelector {
    pub fn matches(&self, page: &PageKind) -> bool {
        self.name
            .as_ref()
            .is_none_or(|name| page.name.as_ref() == Some(name))
            && self.pseudo_class.is_none_or(|pseudo| match pseudo {
                PagePseudoClass::First => page.first,
                PagePseudoClass::Left => page.left,
                PagePseudoClass::Right => !page.left,
                PagePseudoClass::Blank => false,
            })
    }

    /// What section 4.4 compares in turn: a name, then `:first` or `:blank`,
    /// then `:left` or `:right`.
    pub fn specificity(&self) -> (bool, bool, bool) {
        use PagePseudoClass::{Blank, First, Left, Right};
        (
            self.name.is_some(),
            matches!(self.pseudo_class, Some(First | Blank)),
            matches!(self.pseudo_class, Some(Left | Right)),
        )
    }
}

impl PageRule {
    /// The specificity the rule applies to `page` with, or `None` when it
    /// does not.
    pub fn specificity_for(&self, page: &PageKind) -> Option<(bool, bool, bool)> {
        self.selector
            .matches(page)
            .then(|| self.selector.specificity())
    }

    /// The rule as text: what is between `@page` and `{`, and what the braces
    /// hold.
    #[doc(hidden)]
    pub fn source(&self) -> (&str, &str) {
        (&self.source.0, &self.source.1)
    }

    /// A rule that `stylesheet!` has read before, from [`Self::source`].
    #[doc(hidden)]
    pub fn from_source(selector: &str, block: &str) -> Self {
        let text = format!("@page {selector} {{{block}}}");
        crate::stylesheet_parser::parse_stylesheet_as_browser(&text)
            .0
            .into_iter()
            .find_map(|item| match item {
                crate::stylesheet_parser::SheetItem::Page(page) => Some(page.rule),
                _ => None,
            })
            .unwrap_or_else(|| Self {
                selector: PageSelector::default(),
                size: None,
                style: Style::default(),
                important: Style::default(),
                margin_boxes: Vec::new(),
                source: (selector.to_owned(), block.to_owned()),
            })
    }
}

/// Read the selector of an `@page` rule; empty text is every page.
pub(crate) fn parse_page_selector(text: &str) -> Result<PageSelector, String> {
    let text = text.trim();
    page_selector(&component_values(text)).ok_or_else(|| {
        format!(
            "`{text}` is not a page selector: a page name, `:first`, `:left`, `:right` or \
             `:blank`, or a name with one of them, and no list, as in Chrome 147"
        )
    })
}

fn page_selector(mut values: &[ComponentValue]) -> Option<PageSelector> {
    let mut selector = PageSelector::default();
    if let Some(name) = values.first().and_then(ComponentValue::ident) {
        if name.eq_ignore_ascii_case("auto") {
            return None;
        }
        selector.name = Some(name.to_owned());
        values = &values[1..];
    }
    if let [ComponentValue::Token(Token::Colon), name, rest @ ..] = values {
        selector.pseudo_class = Some(match name.ident()?.to_ascii_lowercase().as_str() {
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
#[derive(Debug, Clone, PartialEq)]
pub enum PageSize {
    /// The paper's size.
    Auto,
    /// The paper's size, turned if need be.
    Orientation(PageOrientation),
    /// The width and height of a named size, in CSS pixels.
    Named(f64, f64),
    /// The declarations of a `width` and a `height`, whose font-relative
    /// units are of the page's font, and viewport units of the paper.
    Lengths(Style),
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
    /// The page's width and height for paper of this size, in CSS pixels;
    /// `None` for lengths, which need a style to be computed.
    pub fn used(&self, paper: (f64, f64)) -> Option<(f64, f64)> {
        match self {
            Self::Auto => Some(paper),
            Self::Orientation(orientation) => Some(orientation.turn(paper)),
            Self::Named(width, height) => Some((*width, *height)),
            Self::Lengths(_) => None,
        }
    }

    /// Read `auto | <length [0,∞]>{1,2} | [ <page-size> || [ portrait |
    /// landscape ] ]`.
    pub fn from_css(text: &str) -> Option<Self> {
        let values = component_values(text.trim());
        let words: Option<Vec<_>> = values
            .iter()
            .filter(|value| !value.is_whitespace())
            .map(|value| Some(value.ident()?.to_ascii_lowercase()))
            .collect();
        let Some(words) = words else {
            return lengths(text, &values);
        };
        match words.as_slice() {
            [word] if word == "auto" => Some(Self::Auto),
            [word] => match PageOrientation::from_css(word) {
                Some(orientation) => Some(Self::Orientation(orientation)),
                None => named_size(word).map(|(width, height)| Self::Named(width, height)),
            },
            [first, second] => {
                let (size, orientation) = match PageOrientation::from_css(first) {
                    Some(orientation) => (named_size(second)?, orientation),
                    None => (named_size(first)?, PageOrientation::from_css(second)?),
                };
                let (width, height) = orientation.turn(size);
                Some(Self::Named(width, height))
            }
            _ => None,
        }
    }
}

/// One length for both sides, or the width and the height. The declarations
/// of `width` and `height` read them, without the percentages and keywords
/// that those take and `size` does not.
fn lengths(text: &str, values: &[ComponentValue]) -> Option<PageSize> {
    fn is_length(value: &ComponentValue) -> bool {
        match value {
            ComponentValue::Token(Token::Percentage(_) | Token::Ident(_)) => false,
            ComponentValue::Token(_) => true,
            ComponentValue::Function(_, inner) | ComponentValue::Block(_, inner) => {
                inner.iter().all(is_length)
            }
        }
    }
    if !values.iter().all(is_length) {
        return None;
    }
    let (width, height) = match split_at_spaces(text.trim()).as_slice() {
        [both] => (*both, *both),
        [width, height] => (*width, *height),
        _ => return None,
    };
    let declared = |property, text: &str| {
        let value = crate::parse_value(property, text).ok()?;
        Some(crate::Declaration { property, value })
    };
    Some(PageSize::Lengths(
        Style::default()
            .with_declaration(declared(StyleProperty::Width, width)?)
            .with_declaration(declared(StyleProperty::Height, height)?),
    ))
}

/// The parts of `text` between spaces that are not in parentheses.
fn split_at_spaces(text: &str) -> Vec<&str> {
    let (mut parts, mut start, mut depth) = (Vec::new(), 0, 0);
    for (at, character) in text.char_indices() {
        match character {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ if depth == 0 && character.is_ascii_whitespace() => {
                parts.push(&text[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&text[start..]);
    parts.retain(|part| !part.is_empty());
    parts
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

    /// The margins the box is in: `Some(true)` for the left one, `Some(false)`
    /// for the right one, and in the same way for the upper and lower one. A
    /// corner is in two.
    pub fn sides(self) -> (Option<bool>, Option<bool>) {
        match self {
            Self::TopLeftCorner => (Some(true), Some(true)),
            Self::TopLeft | Self::TopCenter | Self::TopRight => (None, Some(true)),
            Self::TopRightCorner => (Some(false), Some(true)),
            Self::RightTop | Self::RightMiddle | Self::RightBottom => (Some(false), None),
            Self::BottomRightCorner => (Some(false), Some(false)),
            Self::BottomRight | Self::BottomCenter | Self::BottomLeft => (None, Some(false)),
            Self::BottomLeftCorner => (Some(true), Some(false)),
            Self::LeftBottom | Self::LeftMiddle | Self::LeftTop => (Some(true), None),
        }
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
        let named = |text: &str| match PageSize::from_css(text) {
            Some(PageSize::Named(width, height)) => (width, height),
            other => panic!("{text}: {other:?}"),
        };
        assert_eq!(named("letter"), (816.0, 1056.0));
        assert_eq!(named("Letter landscape"), (1056.0, 816.0));
        assert_eq!(named("landscape ledger"), (1632.0, 1056.0));
        assert_eq!(named("A4"), (210.0 * MILLIMETRE, 297.0 * MILLIMETRE));
        assert_eq!(PageSize::from_css("auto"), Some(PageSize::Auto));
        let turned = PageSize::from_css("landscape").unwrap();
        assert_eq!(turned.used((600.0, 800.0)), Some((800.0, 600.0)));
        for lengths in [
            "8.5in 11in",
            "10cm",
            "20em",
            "calc(3in + 1in) 3in",
            "50vw 0",
        ] {
            let Some(PageSize::Lengths(style)) = PageSize::from_css(lengths) else {
                panic!("{lengths}");
            };
            assert_eq!(style.declarations().len(), 2, "{lengths}");
        }
        for wrong in [
            "",
            "-1in",
            "a4 a5",
            "10px auto",
            "50%",
            "calc(10px + 5%)",
            "a6",
            "1in 2in 3in",
            "10",
        ] {
            assert_eq!(PageSize::from_css(wrong), None, "{wrong}");
        }
    }

    /// CSS Paged Media 3, sections 4.2 and 4.4, as far as Chrome 147 reads
    /// selectors (the `rules-` cases of `tests/fidelity/fixtures/print-v1`).
    #[test]
    fn selectors_match_and_rank() {
        let read = |text| parse_page_selector(text).unwrap();
        let page = PageKind {
            name: Some("toc".into()),
            first: true,
            left: false,
        };
        assert_eq!(read("toc:first").specificity(), (true, true, false));
        assert_eq!(read(":LEFT").specificity(), (false, false, true));
        assert!(read("").matches(&page));
        assert!(read("toc").matches(&page));
        assert!(read("toc:first").matches(&page));
        assert!(read(":right").matches(&page));
        assert!(!read("TOC").matches(&page));
        assert!(!read("toc:left").matches(&page));
        assert!(!read(":blank").matches(&page));
        for wrong in [
            "auto",
            "a b",
            "a :first",
            ":middle",
            ":first,",
            "#a",
            ": left",
            "a, b",
            ":first:left",
        ] {
            assert!(parse_page_selector(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_rule_holds_its_size_declarations_and_margin_boxes() {
        let rule = page(
            "@page cover:first { size: A5 !important; margin: 1in 2in; \
             @top-left { content: 'x'; color: red !important } \
             @bottom-center { content: counter(page) } }",
        );
        assert_eq!(rule.selector.name.as_deref(), Some("cover"));
        assert!(matches!(rule.size, Some((PageSize::Named(..), true))));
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
            "@page :first, :left { margin: 0 }",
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
        // The rule in the block takes the text up to the next `;` with it.
        let nested = "@page { div { color: red } margin-left: 1px; margin-top: 2px }";
        let (items, _) = parse_stylesheet_as_browser(nested);
        let [SheetItem::Page(page)] = items.as_slice() else {
            panic!("{items:?}");
        };
        let kept = page.rule.style.declarations();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].property, StyleProperty::MarginTop);
    }
}
