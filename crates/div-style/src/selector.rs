//! Selectors of typed style rules (RFC 0001).
//!
//! A [`Selector`] is a complex selector stored right to left, starting at
//! the subject compound, as Blink stores it. Each compound keeps its simple
//! selectors in source order, so specificity can be computed exactly as
//! Blink's `CSSSelector::Specificity()` computes it, including repeated
//! simple selectors and its overflow clamping. Selectors are built at
//! compile time by the style macros; nothing parses selector text at run
//! time.

use std::sync::Arc;

pub use crate::Direction;

/// The selectors of a pseudo-class such as `:is()`. Copies share them: a
/// nested rule has its parent's selectors once for each `&`, and these have
/// those of its own parent, so the text of a few lines can stand for
/// billions of selectors.
#[derive(Clone)]
pub struct SelectorList {
    selectors: Arc<[Selector]>,
    specificity: Specificity,
    depth: usize,
    size: usize,
}

impl SelectorList {
    pub fn new(selectors: Vec<Selector>) -> Self {
        Self {
            specificity: Specificity::maximum(&selectors),
            depth: 1 + selectors.iter().map(Selector::depth).max().unwrap_or(0),
            size: selectors
                .iter()
                .fold(0, |size, selector| size.saturating_add(selector.size())),
            selectors: selectors.into(),
        }
    }

    /// How deep lists are nested in this one, itself included.
    pub fn depth(&self) -> usize {
        self.depth
    }

    /// The number of simple selectors the list stands for, with those of the
    /// lists in it wherever they are used.
    pub fn size(&self) -> usize {
        self.size
    }
}

impl std::ops::Deref for SelectorList {
    type Target = [Selector];

    fn deref(&self) -> &[Selector] {
        &self.selectors
    }
}

impl<'a> IntoIterator for &'a SelectorList {
    type Item = &'a Selector;
    type IntoIter = std::slice::Iter<'a, Selector>;

    fn into_iter(self) -> Self::IntoIter {
        self.selectors.iter()
    }
}

impl From<Vec<Selector>> for SelectorList {
    fn from(selectors: Vec<Selector>) -> Self {
        Self::new(selectors)
    }
}

impl std::fmt::Debug for SelectorList {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.selectors.fmt(formatter)
    }
}

impl PartialEq for SelectorList {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.selectors, &other.selectors)
            || (self.size == other.size && self.selectors == other.selectors)
    }
}

impl Eq for SelectorList {}

#[cfg(feature = "constructor-tokens")]
impl crate::constructor_tokens::ConstructorTokens for SelectorList {
    fn constructor_tokens(
        &self,
        root: &crate::constructor_tokens::TokenStream,
    ) -> Result<crate::constructor_tokens::TokenStream, crate::constructor_tokens::Unsupported>
    {
        let list = crate::constructor_tokens::path(root, &["SelectorList", "new"]);
        let selectors = self
            .iter()
            .map(|selector| selector.constructor_tokens(root))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(quote::quote!(#list(::std::vec![#(#selectors),*])))
    }
}

/// How a compound relates to the compound on its right.
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Combinator {
    /// `a b`
    Descendant,
    /// `a > b`
    Child,
    /// `a + b`
    NextSibling,
    /// `a ~ b`
    SubsequentSibling,
}

/// Selectors in a pseudo-class of a selector.
enum Inner<'a> {
    List(&'a SelectorList),
    Selector(&'a Selector),
}

/// A complex selector, right to left.
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selector {
    /// The compound that matches the styled element.
    pub subject: Compound,
    /// The compounds to the subject's left, nearest first. Each combinator
    /// relates its compound to the compound on its right.
    pub ancestors: Vec<(Combinator, Compound)>,
    /// The pseudo-element the selector ends in, if any. The subject is then
    /// its originating element, and the selector styles the pseudo-element,
    /// never the element itself.
    pub pseudo_element: Option<PseudoElement>,
}

/// A pseudo-element a style rule can style.
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PseudoElement {
    /// `::backdrop`, the box below a top-layer element (CSS Position 4).
    Backdrop,
    /// `::before`, a box before the element's content (CSS Pseudo-Elements 4).
    Before,
    /// `::after`, a box after the element's content.
    After,
    /// `::marker`, the marker box of a list item.
    Marker,
    /// `::placeholder`, the hint in an empty text field.
    Placeholder,
    /// `::first-line`, the first formatted line of a block.
    FirstLine,
    /// `::first-letter`, the first letter of a block.
    FirstLetter,
    /// `::selection`.
    Selection,
}

impl PseudoElement {
    const NAMES: [(&'static str, Self); 8] = [
        ("backdrop", Self::Backdrop),
        ("before", Self::Before),
        ("after", Self::After),
        ("marker", Self::Marker),
        ("placeholder", Self::Placeholder),
        ("first-line", Self::FirstLine),
        ("first-letter", Self::FirstLetter),
        ("selection", Self::Selection),
    ];

    /// The pseudo-element with this name, in any case.
    pub fn from_css_name(name: &str) -> Option<Self> {
        Self::NAMES
            .iter()
            .find(|(known, _)| name.eq_ignore_ascii_case(known))
            .map(|(_, pseudo)| *pseudo)
    }

    /// The one a single colon names too, as CSS2 wrote it.
    pub(crate) fn from_css2_name(name: &str) -> Option<Self> {
        Self::from_css_name(name).filter(|pseudo| {
            matches!(
                pseudo,
                Self::Before | Self::After | Self::FirstLine | Self::FirstLetter
            )
        })
    }
}

/// A compound selector: simple selectors in source order. Never empty.
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Compound {
    pub simple: Vec<SimpleSelector>,
}

/// One simple selector.
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SimpleSelector {
    /// `*`
    Universal,
    /// A type selector; the name is ASCII-lowercase.
    Tag(String),
    /// `#id`
    Id(String),
    /// `.class`
    Class(String),
    /// `[name]`, `[name=value]` and the other attribute matchers.
    Attribute(AttributeSelector),
    /// A supported pseudo-class.
    PseudoClass(PseudoClass),
}

/// An attribute selector. The name is ASCII-lowercase, as attribute names
/// in an HTML document are matched.
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttributeSelector {
    pub name: String,
    pub matcher: AttributeMatcher,
    /// The `i` flag: compare ASCII case-insensitively. Chromium 147 drops
    /// a selector with the `s` flag, so there is none.
    pub case_insensitive: bool,
}

/// How an attribute selector compares the attribute's value.
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttributeMatcher {
    /// `[name]`
    Present,
    /// `[name=value]`
    Exact(String),
    /// `[name~=value]`: one of the whitespace-separated words.
    Includes(String),
    /// `[name|=value]`: the value, or the value followed by `-`.
    DashMatch(String),
    /// `[name^=value]`
    Prefix(String),
    /// `[name$=value]`
    Suffix(String),
    /// `[name*=value]`
    Substring(String),
}

/// The pseudo-classes RFC 0001 supports. Any other is a compile error.
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PseudoClass {
    Hover,
    Active,
    Focus,
    FocusVisible,
    FocusWithin,
    Disabled,
    Enabled,
    Checked,
    Indeterminate,
    PlaceholderShown,
    ReadOnly,
    ReadWrite,
    Required,
    Invalid,
    Open,
    Modal,
    /// `:popover-open`: a showing popover.
    PopoverOpen,
    FirstChild,
    LastChild,
    OnlyChild,
    Empty,
    Root,
    /// `:nth-child(An+B)` and `:nth-child(An+B of S)`.
    NthChild {
        step: i32,
        offset: i32,
        of: Option<SelectorList>,
    },
    Is(SelectorList),
    Where(SelectorList),
    Not(SelectorList),
    Has(Vec<RelativeSelector>),
    /// `:nth-last-child(An+B of S)`, counted from the last sibling.
    NthLastChild {
        step: i32,
        offset: i32,
        of: Option<SelectorList>,
    },
    /// `:nth-of-type()`; `:first-of-type` is `:nth-of-type(1)`.
    NthOfType {
        step: i32,
        offset: i32,
    },
    /// `:nth-last-of-type()`; `:last-of-type` is `:nth-last-of-type(1)`.
    NthLastOfType {
        step: i32,
        offset: i32,
    },
    OnlyOfType,
    /// `:any-link` and `:link`: Div keeps no history, so every link is
    /// unvisited.
    Link,
    /// `:visited`: matches nothing, for the same reason.
    Visited,
    Optional,
    Valid,
    /// `:lang()` with its language ranges.
    Lang(Vec<String>),
    /// `:scope`: the root of the `@scope` rule around the selector, or the
    /// root element outside one.
    Scope,
    /// `:user-valid` and `:user-invalid`: like `:valid` and `:invalid`, once
    /// the user has changed the control or tried to submit its form.
    UserValid,
    UserInvalid,
    /// `:in-range` and `:out-of-range`, for a field with `min` or `max`.
    InRange,
    OutOfRange,
    /// `:autofill` and `:-webkit-autofill`: a field that the browser filled
    /// in. Div fills in none.
    Autofill,
    /// `:default`: a form's default button, or a box or option that starts
    /// out checked or selected.
    Default,
    /// `:dir()`. Without a direction its argument is another word, and it
    /// matches nothing.
    Dir(Option<Direction>),
}

/// An argument of `:has()`: a selector and the combinator that relates its
/// leftmost compound to the `:has()` anchor.
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelativeSelector {
    pub combinator: Combinator,
    pub selector: Selector,
}

/// An `@scope` rule: where the rules in it apply (CSS Cascade 6, section
/// 2.5).
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyleScope {
    /// The selectors of the scoping roots. `:scope` in them is the root of
    /// the `@scope` rule around this one.
    pub start: SelectorList,
    /// The selectors of the scoping limits, which are out of scope with all
    /// that is in them. `:scope` is a root that `start` selects.
    pub end: SelectorList,
}

/// A selector's specificity, packed as Blink packs it: ID-like in bits
/// 16..24, class-like in bits 8..16 and type-like in bits 0..8. Comparing
/// packed values orders specificities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Specificity(u32);

impl Specificity {
    const ID: u32 = 0x01_0000;
    const CLASS_LIKE: u32 = 0x00_0100;
    const TAG: u32 = 0x00_0001;
    const ID_MASK: u32 = 0xff_0000;
    const CLASS_MASK: u32 = 0x00_ff00;
    const ELEMENT_MASK: u32 = 0x00_00ff;

    /// The packed value.
    pub const fn packed(self) -> u32 {
        self.0
    }

    /// `(a, b, c)`: ID-like, class-like and type-like counts.
    pub const fn tuple(self) -> (u8, u8, u8) {
        (
            ((self.0 & Self::ID_MASK) >> 16) as u8,
            ((self.0 & Self::CLASS_MASK) >> 8) as u8,
            (self.0 & Self::ELEMENT_MASK) as u8,
        )
    }

    /// The largest specificity in a selector list, or zero for an empty
    /// one, as Blink's `MaximumSpecificity`.
    pub fn maximum(selectors: &[Selector]) -> Self {
        Self(
            selectors
                .iter()
                .map(|selector| selector.specificity().0)
                .max()
                .unwrap_or(0),
        )
    }
}

impl Selector {
    /// The selectors of its pseudo-classes: lists, and the plain ones of
    /// `:has()`.
    fn inner(&self) -> impl Iterator<Item = Inner<'_>> {
        std::iter::once(&self.subject)
            .chain(self.ancestors.iter().map(|(_, compound)| compound))
            .flat_map(|compound| &compound.simple)
            .flat_map(|simple| {
                let (list, relative): (Option<&SelectorList>, &[RelativeSelector]) = match simple {
                    SimpleSelector::PseudoClass(pseudo) => match pseudo {
                        PseudoClass::Is(list)
                        | PseudoClass::Where(list)
                        | PseudoClass::Not(list) => (Some(list), &[]),
                        PseudoClass::NthChild { of, .. } | PseudoClass::NthLastChild { of, .. } => {
                            (of.as_ref(), &[])
                        }
                        PseudoClass::Has(list) => (None, list.as_slice()),
                        _ => (None, &[]),
                    },
                    _ => (None, &[]),
                };
                let relative = relative.iter().map(|one| Inner::Selector(&one.selector));
                list.map(Inner::List).into_iter().chain(relative)
            })
    }

    /// How deep the lists in the selector are nested.
    pub fn depth(&self) -> usize {
        let depths = self.inner().map(|inner| match inner {
            Inner::List(list) => list.depth,
            Inner::Selector(selector) => 1 + selector.depth(),
        });
        depths.max().unwrap_or(0)
    }

    /// The number of simple selectors the selector stands for.
    pub fn size(&self) -> usize {
        let own = self.subject.simple.len()
            + self
                .ancestors
                .iter()
                .map(|(_, compound)| compound.simple.len())
                .sum::<usize>();
        self.inner().fold(own, |size, inner| {
            size.saturating_add(match inner {
                Inner::List(list) => list.size,
                Inner::Selector(selector) => selector.size(),
            })
        })
    }

    /// The specificity, as Blink's `CSSSelector::Specificity()`: the simple
    /// selectors' contributions are added from the subject compound
    /// leftwards, each compound in source order, and a component that would
    /// overflow is clamped to 255.
    pub fn specificity(&self) -> Specificity {
        let mut total: u32 = 0;
        let compounds = std::iter::once(&self.subject).chain(self.ancestors.iter().map(|(_, c)| c));
        for simple in compounds.flat_map(|compound| compound.simple.iter()) {
            let temp = total.wrapping_add(simple.specificity());
            if (temp & Specificity::ID_MASK) < (total & Specificity::ID_MASK) {
                total |= Specificity::ID_MASK;
            } else if (temp & Specificity::CLASS_MASK) < (total & Specificity::CLASS_MASK) {
                total |= Specificity::CLASS_MASK;
            } else if (temp & Specificity::ELEMENT_MASK) < (total & Specificity::ELEMENT_MASK) {
                total |= Specificity::ELEMENT_MASK;
            } else {
                total = temp;
            }
        }
        // A pseudo-element counts as a type selector (Selectors 4, §17).
        if self.pseudo_element.is_some() {
            let temp = total.wrapping_add(Specificity::TAG);
            if (temp & Specificity::ELEMENT_MASK) < (total & Specificity::ELEMENT_MASK) {
                total |= Specificity::ELEMENT_MASK;
            } else {
                total = temp;
            }
        }
        Specificity(total)
    }
}

impl SimpleSelector {
    /// One simple selector's contribution, as Blink's
    /// `CSSSelector::SpecificityForOneSelector()`.
    fn specificity(&self) -> u32 {
        match self {
            Self::Universal => 0,
            Self::Tag(_) => Specificity::TAG,
            Self::Id(_) => Specificity::ID,
            Self::Class(_) | Self::Attribute(_) => Specificity::CLASS_LIKE,
            Self::PseudoClass(pseudo) => match pseudo {
                PseudoClass::Where(_) => 0,
                PseudoClass::Is(list) | PseudoClass::Not(list) => list.specificity.0,
                PseudoClass::Has(list) => list
                    .iter()
                    .map(|relative| relative.selector.specificity().0)
                    .max()
                    .unwrap_or(0),
                // Blink adds without clamping here; the caller clamps.
                PseudoClass::NthChild { of: Some(list), .. }
                | PseudoClass::NthLastChild { of: Some(list), .. } => {
                    Specificity::CLASS_LIKE.wrapping_add(list.specificity.0)
                }
                _ => Specificity::CLASS_LIKE,
            },
        }
    }
}
