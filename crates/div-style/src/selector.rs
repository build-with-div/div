//! Selectors of typed style rules (RFC 0001).
//!
//! A [`Selector`] is a complex selector stored subject first, in the order
//! in which Selectors 4 §17.3 matches it: the rightmost compound, then one
//! combinator at a time to the left. Each compound keeps its simple
//! selectors in source order; the `specificity` module counts them.
//! Selectors are built at compile time by the style macros; nothing parses
//! selector text at run time.

use std::sync::Arc;

mod specificity;
mod specificity_value;

pub use crate::Direction;
pub use specificity_value::Specificity;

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

/// One complex selector (Selectors 4 §3.1): compound selectors joined by
/// combinators, optionally ending in a pseudo-element.
///
/// It is kept from right to left. [`subject`](Self::subject) is the last
/// compound as written, the one the matched element itself must satisfy;
/// [`ancestors`](Self::ancestors) holds the compounds to its left, nearest
/// first, each with the combinator that joins it to the compound on its
/// right. That is the order in which Selectors 4 §17.3 matches a complex
/// selector against an element: the rightmost compound first, then, through
/// the rightmost remaining combinator, the elements related to the one
/// already matched, until no compound is left. For `ul > li.item + a:hover`
/// the subject is `a:hover`, and the ancestors are `li.item` (next-sibling
/// combinator) and then `ul` (child combinator).
///
/// A selector that ends in a pseudo-element matches that pseudo-element,
/// named in [`pseudo_element`](Self::pseudo_element), while its compounds
/// match the pseudo-element's originating element (Selectors 4 §3.1,
/// §3.6.2, §17.4).
///
/// Its specificity is that of Selectors 4 §15; see
/// [`specificity`](Self::specificity).
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selector {
    /// The rightmost compound selector. Without a pseudo-element it holds the
    /// conditions on the subject of the selector, the element it is about
    /// (Selectors 4 §3.1). With a pseudo-element, the §3.1 subject is the
    /// pseudo-element itself, and this compound selects its originating
    /// element (§3.6.2, §17.4); when no compound is written before the
    /// pseudo-element, it is `*`, which §3.6.2 assumes in that case.
    pub subject: Compound,
    /// The compound selectors left of [`subject`](Self::subject), nearest
    /// first, each paired with the combinator (Selectors 4 §14) between it and
    /// the compound on its right: entry 0 is joined to the subject, entry 1 to
    /// entry 0, and so on, so the leftmost compound as written comes last.
    /// Despite the name, compounds reached through a sibling combinator
    /// (§14.3, §14.4) are kept here too. Empty when the selector is one
    /// compound.
    pub ancestors: Vec<(Combinator, Compound)>,
    /// The pseudo-element the selector ends in, if any (Selectors 4 §3.6).
    /// The compounds match its originating element (§3.6.2, §17.4); the
    /// pseudo-element names which of that element's pseudo-elements a rule
    /// styles. It counts as a type selector in the specificity (§15).
    ///
    /// At most one is kept, and it must end the selector. That is a
    /// restriction of Div's selector parser, not a Selectors 4 rule:
    /// Selectors 4 allows certain pseudo-classes after a pseudo-element
    /// (§3.6.3) and sub-pseudo-elements such as `::before::marker` (§3.6.4).
    /// Div rejects such selectors.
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
    /// `:scope`: the root of the `@scope` rule around the selector, the
    /// element a search starts from, or the root element without either.
    Scope,
    /// `:user-valid` and `:user-invalid`: like `:valid` and `:invalid`, once
    /// the user has changed the control or tried to submit its form.
    UserValid,
    UserInvalid,
    /// `:in-range` and `:out-of-range`, for a field with `min` or `max`.
    InRange,
    OutOfRange,
    /// `:autofill`, also with its older prefix: a field that the browser filled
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

    pub fn specificity(&self) -> Specificity {
        specificity::of_selector(self)
    }
}
