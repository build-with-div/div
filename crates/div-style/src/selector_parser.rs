//! Selector text, read at macro time (RFC 0001).
//!
//! [`parse_selector_list`] reads a selector list into [`Selector`]s. It
//! follows CSS Selectors Level 4 and CSS Nesting for the subset RFC 0001
//! supports. Anything outside that subset (pseudo-elements other than a
//! final `::backdrop`, namespaces, unsupported pseudo-classes) is an error,
//! never a selector that silently matches nothing. Like the declaration block parser, this module exists
//! only with the internal `constructor-tokens` feature.

use std::ops::Range;

use crate::selector::{
    AttributeMatcher, AttributeSelector, Combinator, Compound, PseudoClass, PseudoElement,
    RelativeSelector, Selector, SelectorList, SimpleSelector,
};
use crate::Direction;

/// How deep selector lists may be nested, such as `:is(:is(a))`, with those
/// `&` stands for. More than any real sheet has; the parser and the matcher
/// recurse once for each.
pub(crate) const MAX_SELECTOR_NESTING: usize = 32;

/// A selector the parser cannot accept, with its byte range in the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectorError {
    pub message: String,
    pub source: Range<usize>,
    /// The selector is CSS that Div does not implement, not a mistake: a
    /// browser keeps it.
    pub unsupported: bool,
}

/// Parse a selector list.
///
/// With `parent`, the list is the selector of a nested style rule: `&`
/// stands for `:is(<parent>)`, and a selector without `&` is relative to the
/// parent, as if it began with `& ` (or with `&` and its own leading
/// combinator). Without `parent`, `&` and leading combinators are errors.
pub fn parse_selector_list(
    text: &str,
    parent: Option<&SelectorList>,
) -> Result<Vec<Selector>, SelectorError> {
    let mut parser = Parser {
        text,
        offset: 0,
        position: 0,
        parent,
        depth: 0,
        in_has: false,
        forgiving: false,
        scoped: false,
    };
    parser.selector_list()
}

/// The selector `:where(:scope)`: what `&` stands for directly inside
/// `@scope`, and what a selector there is relative to.
pub fn scoping_root() -> SelectorList {
    let simple = |pseudo| Compound {
        simple: vec![SimpleSelector::PseudoClass(pseudo)],
    };
    let of = |subject| Selector {
        subject,
        ancestors: Vec::new(),
        pseudo_element: None,
    };
    let scope = vec![of(simple(PseudoClass::Scope))];
    vec![of(simple(PseudoClass::Where(scope.into())))].into()
}

/// Parse a selector list written directly inside `@scope`, or one of its
/// scoping limits: a selector with neither `&` nor `:scope` is relative to
/// the scoping root.
pub fn parse_scoped_selector_list(text: &str) -> Result<Vec<Selector>, SelectorError> {
    let parent = scoping_root();
    let mut parser = Parser {
        text,
        offset: 0,
        position: 0,
        parent: Some(&parent),
        depth: 0,
        in_has: false,
        forgiving: false,
        scoped: true,
    };
    parser.selector_list()
}

/// Parse a selector list as a browser does: `:is()` and `:where()` drop the
/// arguments they cannot read, and a selector of the list that is CSS Div
/// does not implement is left out alone, since the rule stays valid. The
/// errors say what was left out of the list.
pub fn parse_selector_list_forgiving(
    text: &str,
    parent: Option<&SelectorList>,
) -> Result<(Vec<Selector>, Vec<SelectorError>), SelectorError> {
    parse_forgiving(text, parent, false)
}

/// [`parse_scoped_selector_list`], as a browser does it.
pub fn parse_scoped_selector_list_forgiving(
    text: &str,
) -> Result<(Vec<Selector>, Vec<SelectorError>), SelectorError> {
    parse_forgiving(text, Some(&scoping_root()), true)
}

fn parse_forgiving(
    text: &str,
    parent: Option<&SelectorList>,
    scoped: bool,
) -> Result<(Vec<Selector>, Vec<SelectorError>), SelectorError> {
    let mut selectors = Vec::new();
    let mut dropped = Vec::new();
    for range in split_commas(text) {
        let mut parser = Parser {
            text: &text[..range.end],
            offset: 0,
            position: range.start,
            parent,
            depth: 0,
            in_has: false,
            forgiving: true,
            scoped,
        };
        match parser.selector_list() {
            Ok(list) => selectors.extend(list),
            Err(error) if error.unsupported => dropped.push(error),
            Err(error) => return Err(error),
        }
    }
    Ok((selectors, dropped))
}

/// The stretches between the commas outside strings, escapes and brackets.
fn split_commas(text: &str) -> Vec<Range<usize>> {
    let bytes = text.as_bytes();
    let (mut out, mut start, mut depth, mut index) = (Vec::new(), 0, 0usize, 0);
    let mut quote = None;
    while index < bytes.len() {
        let byte = bytes[index];
        match (quote, byte) {
            (_, b'\\') => index += 1,
            (Some(open), _) => {
                if byte == open {
                    quote = None;
                }
            }
            (None, b'"' | b'\'') => quote = Some(byte),
            (None, b'(' | b'[') => depth += 1,
            (None, b')' | b']') => depth = depth.saturating_sub(1),
            (None, b',') if depth == 0 => {
                out.push(start..index);
                start = index + 1;
            }
            _ => {}
        }
        index += 1;
    }
    out.push(start..text.len());
    out
}

/// Pseudo-classes of Selectors 4, HTML and the other CSS specifications that
/// Div does not implement.
const KNOWN_PSEUDO_CLASSES: &[&str] = &[
    "active-view-transition",
    "active-view-transition-type",
    "buffering",
    "defined",
    "fullscreen",
    "host",
    "host-context",
    "muted",
    "paused",
    "picture-in-picture",
    "playing",
    "seeking",
    "stalled",
    "state",
    "target",
    "target-current",
    "volume-locked",
    "xr-overlay",
];

/// Pseudo-elements of CSS Pseudo-Elements 4 and later specifications that
/// Div does not implement. A name that starts with `-webkit-` is valid too
/// (Selectors 4, appendix on legacy syntax).
const KNOWN_PSEUDO_ELEMENTS: &[&str] = &[
    "after",
    "backdrop",
    "before",
    "checkmark",
    "column",
    "cue",
    "details-content",
    "file-selector-button",
    "first-letter",
    "first-line",
    "grammar-error",
    "highlight",
    "marker",
    "part",
    "picker",
    "picker-icon",
    "placeholder",
    "scroll-button",
    "scroll-marker",
    "scroll-marker-group",
    "search-text",
    "selection",
    "slotted",
    "spelling-error",
    "target-text",
    "view-transition",
    "view-transition-group",
    "view-transition-image-pair",
    "view-transition-new",
    "view-transition-old",
];

#[derive(Clone, Copy)]
struct Parser<'a> {
    text: &'a str,
    /// Byte offset of `text` in the macro's source text, for errors.
    offset: usize,
    position: usize,
    parent: Option<&'a SelectorList>,
    /// The lists of pseudo-classes around `text`.
    depth: usize,
    in_has: bool,
    /// `:is()` and `:where()` drop arguments they cannot read.
    forgiving: bool,
    /// Directly inside `@scope`, where a selector with `:scope` in it is not
    /// relative to the scoping root, as one with `&` is not.
    scoped: bool,
}

/// A complex selector as written, left to right, before it is stored right
/// to left.
struct Written {
    leading: Option<Combinator>,
    compounds: Vec<Compound>,
    combinators: Vec<Combinator>,
    has_nesting: bool,
    pseudo_element: Option<PseudoElement>,
}

impl<'a> Parser<'a> {
    fn error<T>(
        &self,
        message: impl Into<String>,
        range: Range<usize>,
    ) -> Result<T, SelectorError> {
        Err(SelectorError {
            message: message.into(),
            source: self.offset + range.start..self.offset + range.end,
            unsupported: false,
        })
    }

    /// An error for CSS that Div does not implement, when `known`.
    fn unsupported<T>(
        &self,
        message: impl Into<String>,
        range: Range<usize>,
        known: bool,
    ) -> Result<T, SelectorError> {
        self.error(message, range).map_err(|error| SelectorError {
            unsupported: known,
            ..error
        })
    }

    /// An error if a list `levels` deep does not fit in here any more.
    fn fits(&self, levels: usize, range: Range<usize>) -> Result<(), SelectorError> {
        if self.depth + levels > MAX_SELECTOR_NESTING {
            return self.unsupported("the selector is nested too deeply", range, true);
        }
        Ok(())
    }

    /// The end of the character at the cursor, for the range of an error.
    fn after_peeked(&self) -> usize {
        self.position + self.peek().map_or(0, char::len_utf8)
    }

    fn peek(&self) -> Option<char> {
        self.text[self.position..].chars().next()
    }

    fn peek_at(&self, skip: usize) -> Option<char> {
        self.text[self.position..].chars().nth(skip)
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.position += c.len_utf8();
        Some(c)
    }

    /// Skip whitespace and comments; whether anything was skipped.
    fn skip_whitespace(&mut self) -> Result<bool, SelectorError> {
        let start = self.position;
        loop {
            match self.peek() {
                Some(c) if is_whitespace(c) => {
                    self.bump();
                }
                Some('/') if self.peek_at(1) == Some('*') => {
                    let open = self.position;
                    match self.text[self.position + 2..].find("*/") {
                        Some(end) => self.position += 2 + end + 2,
                        None => return self.error("unterminated comment", open..self.text.len()),
                    }
                }
                _ => return Ok(self.position != start),
            }
        }
    }

    fn selector_list(&mut self) -> Result<Vec<Selector>, SelectorError> {
        let mut selectors = Vec::new();
        loop {
            let start = self.position;
            let written = self.complex()?;
            selectors.push(self.resolve(written, start)?);
            match self.peek() {
                None => return Ok(selectors),
                Some(',') => {
                    self.bump();
                }
                Some(c) => {
                    let at = self.position;
                    return self.error(
                        format!("unexpected `{c}` in selector"),
                        at..at + c.len_utf8(),
                    );
                }
            }
        }
    }

    /// Store a written complex selector right to left, applying nesting.
    fn resolve(&self, written: Written, start: usize) -> Result<Selector, SelectorError> {
        let range = start..self.position;
        let Written {
            leading,
            mut compounds,
            mut combinators,
            has_nesting,
            pseudo_element,
        } = written;
        match self.parent {
            None => {
                if leading.is_some() {
                    return self.error("a selector cannot start with a combinator here", range);
                }
            }
            Some(parent) => {
                if leading.is_some() || !has_nesting {
                    self.fits(parent.depth(), range)?;
                    // A relative nested selector: `> .a` is `& > .a`, `.a` is `& .a`.
                    compounds.insert(0, nesting_compound(parent));
                    combinators.insert(0, leading.unwrap_or(Combinator::Descendant));
                }
            }
        }
        let subject = compounds.pop().expect("a complex selector has a compound");
        let mut ancestors = Vec::with_capacity(compounds.len());
        while let Some(compound) = compounds.pop() {
            let combinator = combinators.pop().expect("one combinator between compounds");
            ancestors.push((combinator, compound));
        }
        Ok(Selector {
            subject,
            ancestors,
            pseudo_element,
        })
    }

    /// A complex selector, with an optional leading combinator.
    fn complex(&mut self) -> Result<Written, SelectorError> {
        self.skip_whitespace()?;
        let leading = self.combinator_char();
        if leading.is_some() {
            self.bump();
            self.skip_whitespace()?;
        }
        let mut written = Written {
            leading,
            compounds: Vec::new(),
            combinators: Vec::new(),
            has_nesting: false,
            pseudo_element: None,
        };
        loop {
            let (compound, nesting) = self.compound()?;
            written.has_nesting |= nesting;
            written.compounds.push(compound);
            if self.peek() == Some(':') {
                written.pseudo_element = Some(self.pseudo_element()?);
                self.skip_whitespace()?;
                return match self.peek() {
                    None | Some(',') => Ok(written),
                    Some(_) => {
                        let range = self.position..self.after_peeked();
                        self.error("a pseudo-element must end its selector", range)
                    }
                };
            }
            let had_whitespace = self.skip_whitespace()?;
            let combinator = match self.peek() {
                None | Some(',') => return Ok(written),
                Some(_) => match self.combinator_char() {
                    Some(combinator) => {
                        self.bump();
                        self.skip_whitespace()?;
                        combinator
                    }
                    None if had_whitespace => Combinator::Descendant,
                    None => {
                        let at = self.position;
                        let c = self.peek().unwrap_or(' ');
                        return self.error(
                            format!("unexpected `{c}` in selector"),
                            at..at + c.len_utf8(),
                        );
                    }
                },
            };
            written.combinators.push(combinator);
        }
    }

    fn combinator_char(&self) -> Option<Combinator> {
        match self.peek()? {
            '>' => Some(Combinator::Child),
            '+' => Some(Combinator::NextSibling),
            '~' => Some(Combinator::SubsequentSibling),
            _ => None,
        }
    }

    /// A compound selector and whether it contains `&`.
    fn compound(&mut self) -> Result<(Compound, bool), SelectorError> {
        let start = self.position;
        let mut simple = Vec::new();
        let mut nesting = false;
        loop {
            let at = self.position;
            match self.peek() {
                Some('*') => {
                    self.bump();
                    if self.peek() == Some('|') {
                        return self.error("namespaces are not supported", at..self.position + 1);
                    }
                    if !simple.is_empty() {
                        return self.error(
                            "`*` must come first in a compound selector",
                            at..self.position,
                        );
                    }
                    simple.push(SimpleSelector::Universal);
                }
                Some('|') => return self.error("namespaces are not supported", at..at + 1),
                Some('#') => {
                    self.bump();
                    if !self.starts_ident() {
                        return self.error("expected an ID after `#`", at..self.position);
                    }
                    simple.push(SimpleSelector::Id(self.ident()?));
                }
                Some('.') => {
                    self.bump();
                    if !self.starts_ident() {
                        return self.error("expected a class name after `.`", at..self.position);
                    }
                    simple.push(SimpleSelector::Class(self.ident()?));
                }
                Some('[') => simple.push(SimpleSelector::Attribute(self.attribute()?)),
                // A pseudo-element ends the compound; one alone originates
                // from any element.
                Some(':') if self.at_pseudo_element() => {
                    if simple.is_empty() {
                        simple.push(SimpleSelector::Universal);
                    }
                    break;
                }
                Some(':') => {
                    let (pseudo, inner_nesting) = self.pseudo()?;
                    nesting |= inner_nesting;
                    simple.push(pseudo);
                }
                Some('&') => {
                    self.bump();
                    let Some(parent) = self.parent else {
                        return self
                            .error("`&` is only allowed in a nested rule", at..self.position);
                    };
                    self.fits(parent.depth(), at..self.position)?;
                    nesting = true;
                    simple.push(nesting_simple(parent));
                }
                Some(_) if self.starts_ident() => {
                    let name = self.ident()?;
                    if self.peek() == Some('|') {
                        return self.error("namespaces are not supported", at..self.position + 1);
                    }
                    if !simple.is_empty() {
                        return self.error(
                            format!(
                                "type selector `{name}` must come first in a compound selector"
                            ),
                            at..self.position,
                        );
                    }
                    simple.push(SimpleSelector::Tag(name.to_ascii_lowercase()));
                }
                _ => break,
            }
        }
        if simple.is_empty() {
            let end = self.position + self.peek().map_or(0, char::len_utf8);
            return self.error("expected a selector", start..end);
        }
        Ok((Compound { simple }, nesting))
    }

    fn attribute(&mut self) -> Result<AttributeSelector, SelectorError> {
        let open = self.position;
        self.bump();
        self.skip_whitespace()?;
        if !self.starts_ident() {
            let at = self.position;
            return self.error("expected an attribute name", open..at.max(open + 1));
        }
        let name = self.ident()?.to_ascii_lowercase();
        if self.peek() == Some('|') && self.peek_at(1) != Some('=') {
            return self.error("namespaces are not supported", open..self.position + 1);
        }
        self.skip_whitespace()?;
        let operator = match (self.peek(), self.peek_at(1)) {
            (Some(']'), _) => {
                self.bump();
                return Ok(AttributeSelector {
                    name,
                    matcher: AttributeMatcher::Present,
                    case_insensitive: false,
                });
            }
            (Some('='), _) => {
                self.bump();
                '='
            }
            (Some(c @ ('~' | '|' | '^' | '$' | '*')), Some('=')) => {
                self.bump();
                self.bump();
                c
            }
            _ => {
                let range = open..self.after_peeked();
                return self.error("expected `]` or an attribute matcher", range);
            }
        };
        self.skip_whitespace()?;
        let value = match self.peek() {
            Some(quote @ ('"' | '\'')) => self.string(quote)?,
            _ if self.starts_ident() => self.ident()?,
            _ => {
                let range = open..self.after_peeked();
                return self.error("expected an attribute value", range);
            }
        };
        self.skip_whitespace()?;
        let case_insensitive = if self.starts_ident() {
            let flag_start = self.position;
            let flag = self.ident()?;
            let flag_end = self.position;
            self.skip_whitespace()?;
            if !flag.eq_ignore_ascii_case("i") {
                // Chromium 147 drops `[a=b s]`, so it is an error here too.
                return self.error(
                    format!("unsupported attribute selector flag `{flag}`"),
                    flag_start..flag_end,
                );
            }
            true
        } else {
            false
        };
        if self.peek() != Some(']') {
            return self.error("expected `]`", open..self.after_peeked());
        }
        self.bump();
        let matcher = match operator {
            '=' => AttributeMatcher::Exact(value),
            '~' => AttributeMatcher::Includes(value),
            '|' => AttributeMatcher::DashMatch(value),
            '^' => AttributeMatcher::Prefix(value),
            '$' => AttributeMatcher::Suffix(value),
            _ => AttributeMatcher::Substring(value),
        };
        Ok(AttributeSelector {
            name,
            matcher,
            case_insensitive,
        })
    }

    /// Whether a pseudo-element starts here: `::`, or `:` and one of the
    /// four names CSS2 has.
    fn at_pseudo_element(&self) -> bool {
        if self.peek() != Some(':') {
            return false;
        }
        if self.peek_at(1) == Some(':') {
            return true;
        }
        let name: String = self.text[self.position + 1..]
            .chars()
            .take_while(|c| c.is_ascii_alphabetic() || *c == '-')
            .collect();
        PseudoElement::from_css2_name(&name).is_some()
    }

    /// A pseudo-element after its compound.
    fn pseudo_element(&mut self) -> Result<PseudoElement, SelectorError> {
        let start = self.position;
        self.bump();
        if self.peek() == Some(':') {
            self.bump();
        }
        let name = if self.starts_ident() {
            self.ident()?
        } else {
            String::new()
        };
        if let Some(pseudo) = PseudoElement::from_css_name(&name) {
            return Ok(pseudo);
        }
        let lower = name.to_ascii_lowercase();
        let known =
            lower.starts_with("-webkit-") || KNOWN_PSEUDO_ELEMENTS.contains(&lower.as_str());
        if known && self.peek() == Some('(') {
            self.position = self.matching_paren()? + 1;
        }
        self.unsupported(
            format!("pseudo-elements are not supported (`::{name}`)"),
            start..self.position,
            known,
        )
    }

    /// A pseudo-class and whether its arguments contain `&`.
    fn pseudo(&mut self) -> Result<(SimpleSelector, bool), SelectorError> {
        let start = self.position;
        self.bump();
        if !self.starts_ident() {
            return self.error(
                "expected a pseudo-class name after `:`",
                start..self.position,
            );
        }
        let name = self.ident()?.to_ascii_lowercase();
        if self.peek() != Some('(') {
            let pseudo = match name.as_str() {
                "hover" => PseudoClass::Hover,
                "active" => PseudoClass::Active,
                "focus" => PseudoClass::Focus,
                "focus-visible" => PseudoClass::FocusVisible,
                "focus-within" => PseudoClass::FocusWithin,
                "disabled" => PseudoClass::Disabled,
                "enabled" => PseudoClass::Enabled,
                "checked" => PseudoClass::Checked,
                "indeterminate" => PseudoClass::Indeterminate,
                "placeholder-shown" => PseudoClass::PlaceholderShown,
                "read-only" => PseudoClass::ReadOnly,
                "read-write" => PseudoClass::ReadWrite,
                "required" => PseudoClass::Required,
                "invalid" => PseudoClass::Invalid,
                "open" => PseudoClass::Open,
                "modal" => PseudoClass::Modal,
                "popover-open" => PseudoClass::PopoverOpen,
                "first-child" => PseudoClass::FirstChild,
                "last-child" => PseudoClass::LastChild,
                "only-child" => PseudoClass::OnlyChild,
                "empty" => PseudoClass::Empty,
                "root" => PseudoClass::Root,
                "scope" => {
                    let scope = SimpleSelector::PseudoClass(PseudoClass::Scope);
                    return Ok((scope, self.scoped));
                }
                "user-valid" => PseudoClass::UserValid,
                "user-invalid" => PseudoClass::UserInvalid,
                "in-range" => PseudoClass::InRange,
                "out-of-range" => PseudoClass::OutOfRange,
                "default" => PseudoClass::Default,
                "first-of-type" => PseudoClass::NthOfType { step: 0, offset: 1 },
                "last-of-type" => PseudoClass::NthLastOfType { step: 0, offset: 1 },
                "only-of-type" => PseudoClass::OnlyOfType,
                "link" | "any-link" | "-webkit-any-link" => PseudoClass::Link,
                "visited" => PseudoClass::Visited,
                "autofill" | "-webkit-autofill" => PseudoClass::Autofill,
                "optional" => PseudoClass::Optional,
                "valid" => PseudoClass::Valid,
                _ => {
                    let known = KNOWN_PSEUDO_CLASSES.contains(&name.as_str());
                    return self.unsupported(
                        format!("unsupported pseudo-class `:{name}`"),
                        start..self.position,
                        known,
                    );
                }
            };
            return Ok((SimpleSelector::PseudoClass(pseudo), false));
        }
        let open = self.position;
        self.fits(1, start..open)?;
        let close = self.matching_paren()?;
        let inner = Parser {
            text: &self.text[..close],
            offset: self.offset,
            position: open + 1,
            parent: self.parent,
            depth: self.depth + 1,
            in_has: self.in_has,
            forgiving: self.forgiving,
            scoped: self.scoped,
        };
        self.position = close + 1;
        let range = start..self.position;
        let (pseudo, nesting) = match name.as_str() {
            "is" => {
                let (list, nesting) = inner.argument_list(&name, range.clone())?;
                (PseudoClass::Is(list.into()), nesting)
            }
            "where" => {
                let (list, nesting) = inner.argument_list(&name, range.clone())?;
                (PseudoClass::Where(list.into()), nesting)
            }
            "not" => {
                let (list, nesting) = inner.argument_list(&name, range.clone())?;
                (PseudoClass::Not(list.into()), nesting)
            }
            "has" => {
                if self.in_has {
                    return self.error("`:has()` cannot contain `:has()`", range);
                }
                let (list, nesting) = inner.relative_list(range.clone())?;
                (PseudoClass::Has(list), nesting)
            }
            "nth-child" => inner.nth_child(&name, range.clone())?,
            "nth-last-child" => match inner.nth_child(&name, range.clone())? {
                (PseudoClass::NthChild { step, offset, of }, nesting) => {
                    (PseudoClass::NthLastChild { step, offset, of }, nesting)
                }
                other => other,
            },
            "nth-of-type" | "nth-last-of-type" => {
                let formula = &inner.text[inner.position..];
                let Some((step, offset)) = parse_an_plus_b(formula) else {
                    return self.error(
                        format!("invalid `:{name}()` argument `{}`", formula.trim()),
                        range,
                    );
                };
                let pseudo = if name == "nth-of-type" {
                    PseudoClass::NthOfType { step, offset }
                } else {
                    PseudoClass::NthLastOfType { step, offset }
                };
                (pseudo, false)
            }
            "lang" => (PseudoClass::Lang(inner.languages(range.clone())?), false),
            "dir" => (inner.direction(range.clone())?, false),
            _ => {
                let known = KNOWN_PSEUDO_CLASSES.contains(&name.as_str());
                return self.unsupported(
                    format!("unsupported pseudo-class `:{name}()`"),
                    range,
                    known,
                );
            }
        };
        Ok((SimpleSelector::PseudoClass(pseudo), nesting))
    }

    /// `:dir()` with one identifier. One that is not a direction is valid and
    /// matches nothing (Selectors 4, section 7.1).
    fn direction(mut self, range: Range<usize>) -> Result<PseudoClass, SelectorError> {
        self.skip_whitespace()?;
        if self.starts_ident() {
            let name = self.ident()?.to_ascii_lowercase();
            self.skip_whitespace()?;
            if self.peek().is_none() {
                return Ok(PseudoClass::Dir(match name.as_str() {
                    "ltr" => Some(Direction::Ltr),
                    "rtl" => Some(Direction::Rtl),
                    _ => None,
                }));
            }
        }
        self.error("`:dir()` needs `ltr` or `rtl`", range)
    }

    /// The language ranges of `:lang()`: identifiers and strings.
    fn languages(mut self, range: Range<usize>) -> Result<Vec<String>, SelectorError> {
        let mut out = Vec::new();
        loop {
            self.skip_whitespace()?;
            let name = match self.peek() {
                Some(quote @ ('"' | '\'')) => self.string(quote)?,
                _ if self.starts_ident() => self.ident()?,
                _ => return self.error("`:lang()` needs languages, such as `en`", range),
            };
            out.push(name);
            self.skip_whitespace()?;
            match self.bump() {
                None => return Ok(out),
                Some(',') => {}
                Some(_) => return self.error("`:lang()` needs languages, such as `en`", range),
            }
        }
    }

    /// The selector list argument of `:is()`, `:where()` or `:not()`, and
    /// whether it contains `&`.
    fn argument_list(
        mut self,
        name: &str,
        range: Range<usize>,
    ) -> Result<(Vec<Selector>, bool), SelectorError> {
        if self.forgiving && matches!(name, "is" | "where") {
            let start = self.position;
            let (mut selectors, mut nesting) = (Vec::new(), false);
            for part in split_commas(&self.text[start..]) {
                let one = Parser {
                    text: &self.text[..start + part.end],
                    position: start + part.start,
                    ..self
                };
                // The `not` form of this function reads one argument.
                if let Ok((list, nested)) = one.argument_list("not", range.clone()) {
                    selectors.extend(list);
                    nesting |= nested;
                }
            }
            return Ok((selectors, nesting));
        }
        self.skip_whitespace()?;
        if self.peek().is_none() {
            return self.error(format!("`:{name}()` needs a selector"), range);
        }
        // Inside a function the arguments are not relative to the parent:
        // `&` still stands for it, but `.a` means `.a`.
        let mut selectors = Vec::new();
        let mut nesting = false;
        loop {
            let start = self.position;
            let written = self.complex()?;
            if written.pseudo_element.is_some() {
                return self.error(
                    format!("`:{name}()` cannot contain a pseudo-element"),
                    start..self.position,
                );
            }
            if written.leading.is_some() {
                return self.error(
                    "a selector cannot start with a combinator here",
                    start..self.position,
                );
            }
            nesting |= written.has_nesting;
            let unnested = Parser {
                parent: None,
                ..self
            };
            selectors.push(unnested.resolve(written, start)?);
            match self.peek() {
                None => return Ok((selectors, nesting)),
                Some(',') => {
                    self.bump();
                }
                Some(c) => {
                    let at = self.position;
                    return self.error(
                        format!("unexpected `{c}` in selector"),
                        at..at + c.len_utf8(),
                    );
                }
            }
        }
    }

    /// The relative selector list argument of `:has()`, and whether it
    /// contains `&`.
    fn relative_list(
        mut self,
        range: Range<usize>,
    ) -> Result<(Vec<RelativeSelector>, bool), SelectorError> {
        self.in_has = true;
        self.skip_whitespace()?;
        if self.peek().is_none() {
            return self.error("`:has()` needs a selector", range);
        }
        let mut selectors = Vec::new();
        let mut nesting = false;
        loop {
            let start = self.position;
            let written = self.complex()?;
            if written.pseudo_element.is_some() {
                return self.error(
                    "`:has()` cannot contain a pseudo-element",
                    start..self.position,
                );
            }
            nesting |= written.has_nesting;
            let combinator = written.leading.unwrap_or(Combinator::Descendant);
            let unnested = Parser {
                parent: None,
                ..self
            };
            let selector = unnested.resolve(
                Written {
                    leading: None,
                    ..written
                },
                start,
            )?;
            selectors.push(RelativeSelector {
                combinator,
                selector,
            });
            match self.peek() {
                None => return Ok((selectors, nesting)),
                Some(',') => {
                    self.bump();
                }
                Some(c) => {
                    let at = self.position;
                    return self.error(
                        format!("unexpected `{c}` in selector"),
                        at..at + c.len_utf8(),
                    );
                }
            }
        }
    }

    /// `An+B` and `An+B of S`, and whether `S` contains `&`.
    fn nth_child(
        mut self,
        name: &str,
        range: Range<usize>,
    ) -> Result<(PseudoClass, bool), SelectorError> {
        let rest = &self.text[self.position..];
        let (formula, of) = match find_of(rest) {
            Some((formula_end, of_start)) => (&rest[..formula_end], Some(self.position + of_start)),
            None => (rest, None),
        };
        let Some((step, offset)) = parse_an_plus_b(formula) else {
            return self.error(
                format!("invalid `:{name}()` argument `{}`", formula.trim()),
                range,
            );
        };
        let (of, nesting) = match of {
            None => (None, false),
            Some(of_start) => {
                self.position = of_start;
                let (list, nesting) = self.argument_list(name, range)?;
                (Some(list.into()), nesting)
            }
        };
        Ok((PseudoClass::NthChild { step, offset, of }, nesting))
    }

    /// The byte index of the `)` that closes the `(` at the cursor.
    fn matching_paren(&self) -> Result<usize, SelectorError> {
        let open = self.position;
        let bytes = self.text.as_bytes();
        let mut depth = 0usize;
        let mut index = open;
        let mut quote: Option<u8> = None;
        while index < bytes.len() {
            let byte = bytes[index];
            match quote {
                Some(q) => {
                    if byte == b'\\' {
                        index += 1;
                    } else if byte == q {
                        quote = None;
                    }
                }
                None => match byte {
                    b'\\' => index += 1,
                    b'"' | b'\'' => quote = Some(byte),
                    b'(' => depth += 1,
                    b')' => {
                        depth -= 1;
                        if depth == 0 {
                            return Ok(index);
                        }
                    }
                    _ => {}
                },
            }
            index += 1;
        }
        self.error("unclosed `(`", open..self.text.len())
    }

    /// Whether an identifier starts at the cursor (CSS Syntax 4.3.9).
    fn starts_ident(&self) -> bool {
        let rest = &self.text[self.position..];
        let mut chars = rest.chars();
        match chars.next() {
            Some('-') => match chars.next() {
                Some('-') => true,
                Some('\\') => !matches!(chars.next(), None | Some('\n')),
                Some(c) => is_ident_start(c),
                None => false,
            },
            Some('\\') => !matches!(chars.next(), None | Some('\n')),
            Some(c) => is_ident_start(c),
            None => false,
        }
    }

    /// An identifier, with escapes resolved (CSS Syntax 4.3.11).
    fn ident(&mut self) -> Result<String, SelectorError> {
        let mut name = String::new();
        loop {
            match self.peek() {
                Some(c) if is_ident_char(c) => {
                    name.push(c);
                    self.bump();
                }
                Some('\\') if !matches!(self.peek_at(1), None | Some('\n')) => {
                    self.bump();
                    name.push(self.escape());
                }
                _ => return Ok(name),
            }
        }
    }

    /// The character an escape stands for; the cursor is after the `\`.
    fn escape(&mut self) -> char {
        let mut hex = String::new();
        while hex.len() < 6 {
            match self.peek() {
                Some(c) if c.is_ascii_hexdigit() => {
                    hex.push(c);
                    self.bump();
                }
                _ => break,
            }
        }
        if hex.is_empty() {
            return self.bump().unwrap_or('\u{FFFD}');
        }
        if matches!(self.peek(), Some(c) if is_whitespace(c)) {
            self.bump();
        }
        let value = u32::from_str_radix(&hex, 16).unwrap_or(0);
        match char::from_u32(value) {
            Some(c) if value != 0 => c,
            _ => '\u{FFFD}',
        }
    }

    /// A quoted string, with escapes resolved; the cursor is at the quote.
    fn string(&mut self, quote: char) -> Result<String, SelectorError> {
        let open = self.position;
        self.bump();
        let mut value = String::new();
        loop {
            match self.bump() {
                Some(c) if c == quote => return Ok(value),
                Some('\n') | None => return self.error("unterminated string", open..self.position),
                Some('\\') => match self.peek() {
                    None => {}
                    Some('\n') => {
                        self.bump();
                    }
                    Some(_) => value.push(self.escape()),
                },
                Some(c) => value.push(c),
            }
        }
    }
}

/// `&` as a simple selector: `:is(<parent>)`, which has the parent list's
/// largest specificity, as Blink gives `&`.
/// The selector-specificity-v1 capture and `nesting-list` in cascade-v1
/// record it.
fn nesting_simple(parent: &SelectorList) -> SimpleSelector {
    SimpleSelector::PseudoClass(PseudoClass::Is(parent.clone()))
}

fn nesting_compound(parent: &SelectorList) -> Compound {
    Compound {
        simple: vec![nesting_simple(parent)],
    }
}

fn is_whitespace(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0C')
}

fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || !c.is_ascii()
}

fn is_ident_char(c: char) -> bool {
    is_ident_start(c) || c.is_ascii_digit() || c == '-'
}

/// The end of the `An+B` part and the start of the selector list in
/// `An+B of S`, when the argument has an `of`.
fn find_of(text: &str) -> Option<(usize, usize)> {
    let lower = text.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut search = 0;
    while let Some(found) = lower[search..].find("of") {
        let at = search + found;
        let before_ok = at > 0 && is_whitespace(bytes[at - 1] as char);
        let after_ok = bytes.get(at + 2).is_some_and(|b| is_whitespace(*b as char));
        if before_ok && after_ok {
            return Some((at, at + 2));
        }
        search = at + 2;
    }
    None
}

/// `odd`, `even`, `B`, `An`, `An+B` and `An-B`, with the whitespace CSS
/// Syntax's An+B grammar allows: around the sign before `B`, and nowhere
/// else.
fn parse_an_plus_b(text: &str) -> Option<(i32, i32)> {
    let text = text.trim_matches(is_whitespace);
    let lower = text.to_ascii_lowercase();
    match lower.as_str() {
        "odd" => return Some((2, 1)),
        "even" => return Some((2, 0)),
        _ => {}
    }
    let Some(n) = lower.find('n') else {
        return parse_integer(&lower, true).map(|b| (0, b));
    };
    let step = match &lower[..n] {
        "" | "+" => 1,
        "-" => -1,
        prefix => parse_integer(prefix, true)?,
    };
    let rest = lower[n + 1..].trim_start_matches(is_whitespace);
    if rest.is_empty() {
        return Some((step, 0));
    }
    let (sign, digits) = match rest.as_bytes()[0] {
        b'+' => (1, &rest[1..]),
        b'-' => (-1, &rest[1..]),
        _ => return None,
    };
    let digits = digits.trim_start_matches(is_whitespace);
    let offset = parse_integer(digits, false)?;
    Some((step, sign * offset))
}

fn parse_integer(text: &str, signed: bool) -> Option<i32> {
    let digits = if signed {
        text.strip_prefix('+')
            .or_else(|| text.strip_prefix('-').map(|_| text))
            .unwrap_or(text)
    } else {
        text
    };
    let unsigned = digits.strip_prefix('-').unwrap_or(digits);
    if unsigned.is_empty() || !unsigned.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if !signed && digits.starts_with('-') {
        return None;
    }
    digits
        .parse::<i64>()
        .ok()
        .map(|v| v.clamp(i32::MIN as i64, i32::MAX as i64) as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selector::Specificity;

    fn one(text: &str) -> Selector {
        let mut list = parse_selector_list(text, None).unwrap_or_else(|e| panic!("{text}: {e:?}"));
        assert_eq!(list.len(), 1, "{text}");
        list.remove(0)
    }

    fn spec(text: &str) -> (u8, u8, u8) {
        Specificity::maximum(&parse_selector_list(text, None).unwrap()).tuple()
    }

    fn error(text: &str) -> String {
        parse_selector_list(text, None).unwrap_err().message
    }

    #[test]
    fn complex_selectors_are_stored_right_to_left() {
        let selector = one("ul > li.item + a:hover");
        assert_eq!(
            selector.subject.simple,
            vec![
                SimpleSelector::Tag("a".into()),
                SimpleSelector::PseudoClass(PseudoClass::Hover)
            ]
        );
        assert_eq!(selector.ancestors.len(), 2);
        assert_eq!(selector.ancestors[0].0, Combinator::NextSibling);
        assert_eq!(selector.ancestors[1].0, Combinator::Child);
        assert_eq!(
            selector.ancestors[1].1.simple,
            vec![SimpleSelector::Tag("ul".into())]
        );
    }

    #[test]
    fn escaped_class_names_resolve() {
        let selector = one(r".hover\:bg-muted.w-1\/2.data-\[state\=open\]\:p-2.\32xl");
        assert_eq!(
            selector.subject.simple,
            vec![
                SimpleSelector::Class("hover:bg-muted".into()),
                SimpleSelector::Class("w-1/2".into()),
                SimpleSelector::Class("data-[state=open]:p-2".into()),
                SimpleSelector::Class("2xl".into()),
            ]
        );
    }

    #[test]
    fn attribute_selectors() {
        let selector = one(r#"[data-state="open"][aria-x~=b i][DIR|='ltr' I][href]"#);
        assert_eq!(
            selector.subject.simple,
            vec![
                SimpleSelector::Attribute(AttributeSelector {
                    name: "data-state".into(),
                    matcher: AttributeMatcher::Exact("open".into()),
                    case_insensitive: false,
                }),
                SimpleSelector::Attribute(AttributeSelector {
                    name: "aria-x".into(),
                    matcher: AttributeMatcher::Includes("b".into()),
                    case_insensitive: true,
                }),
                SimpleSelector::Attribute(AttributeSelector {
                    name: "dir".into(),
                    matcher: AttributeMatcher::DashMatch("ltr".into()),
                    case_insensitive: true,
                }),
                SimpleSelector::Attribute(AttributeSelector {
                    name: "href".into(),
                    matcher: AttributeMatcher::Present,
                    case_insensitive: false,
                }),
            ]
        );
    }

    #[test]
    fn an_plus_b() {
        for (text, expected) in [
            ("odd", (2, 1)),
            ("EVEN", (2, 0)),
            ("3", (0, 3)),
            ("-3", (0, -3)),
            ("n", (1, 0)),
            ("-n+3", (-1, 3)),
            ("+n", (1, 0)),
            ("2n+1", (2, 1)),
            ("2n + 1", (2, 1)),
            ("2n- 1", (2, -1)),
            (" 3n -2 ", (3, -2)),
        ] {
            assert_eq!(parse_an_plus_b(text), Some(expected), "{text}");
        }
        for text in ["", "2 n", "n+", "2n+-1", "x", "2n1", "- n"] {
            assert_eq!(parse_an_plus_b(text), None, "{text}");
        }
    }

    #[test]
    fn specificity_follows_blink() {
        assert_eq!(spec("*"), (0, 0, 0));
        assert_eq!(spec("div"), (0, 0, 1));
        assert_eq!(spec(".a.a"), (0, 2, 0));
        assert_eq!(spec(":hover:hover"), (0, 2, 0));
        assert_eq!(spec("#x .b:hover"), (1, 2, 0));
        assert_eq!(spec(":where(#a) .b"), (0, 1, 0));
        assert_eq!(spec(":is(.a, #b) div"), (1, 0, 1));
        assert_eq!(spec("span:not(.x):nth-child(2n+1 of .y)"), (0, 3, 1));
        assert_eq!(spec(":has(> .q #r)"), (1, 1, 0));
        assert_eq!(spec(".a, #b"), (1, 0, 0));
        let many = ".c".repeat(300);
        assert_eq!(spec(&many), (0, 255, 0));
    }

    #[test]
    fn nesting() {
        let parent = parse_selector_list(".a, #b", None).unwrap();
        let nested = |text: &str| {
            Specificity::maximum(&parse_selector_list(text, Some(&parent.clone().into())).unwrap())
                .tuple()
        };
        assert_eq!(nested(".c"), (1, 1, 0));
        assert_eq!(nested("&:hover"), (1, 1, 0));
        assert_eq!(nested("> .c"), (1, 1, 0));
        assert_eq!(nested(".c &"), (1, 1, 0));
        assert_eq!(nested(":is(.c)"), (1, 1, 0));
        // `&` inside `:is()` makes the selector absolute: no implicit `& `.
        assert_eq!(nested(":is(&) .c"), (1, 1, 0));
        let absolute = &parse_selector_list(":not(&) .c", Some(&parent.clone().into())).unwrap()[0];
        assert_eq!(absolute.ancestors.len(), 1);
        let relative = &parse_selector_list("> .c", Some(&parent.clone().into())).unwrap()[0];
        assert_eq!(relative.ancestors[0].0, Combinator::Child);
        let explicit = &parse_selector_list(".c &", Some(&parent.clone().into())).unwrap()[0];
        assert_eq!(explicit.subject, nesting_compound(&parent.clone().into()));
    }

    #[test]
    fn a_final_backdrop_is_the_selectors_pseudo_element() {
        let selector = one("dialog.a::backdrop");
        assert_eq!(selector.pseudo_element, Some(PseudoElement::Backdrop));
        assert_eq!(selector.subject.simple.len(), 2);
        assert_eq!(
            one("::BACKDROP").subject.simple,
            vec![SimpleSelector::Universal]
        );
        assert_eq!(one("dialog").pseudo_element, None);
        assert_eq!(spec("dialog::backdrop"), (0, 0, 2));
        assert_eq!(spec(".a::backdrop"), (0, 1, 1));
        let list = parse_selector_list("dialog::backdrop, .b", None).unwrap();
        assert_eq!(list[1].pseudo_element, None);
        assert!(error("dialog::backdrop .a").contains("must end"));
        assert!(error(":is(dialog::backdrop)").contains("pseudo-element"));
        assert!(error(":has(dialog::backdrop)").contains("pseudo-element"));
    }

    #[test]
    fn four_pseudo_elements_take_a_single_colon() {
        for (name, pseudo) in [
            ("before", PseudoElement::Before),
            ("after", PseudoElement::After),
            ("first-line", PseudoElement::FirstLine),
            ("first-letter", PseudoElement::FirstLetter),
        ] {
            for text in [format!("p::{name}"), format!("p.a:hover:{name}")] {
                assert_eq!(one(&text).pseudo_element, Some(pseudo), "{text}");
            }
        }
        assert_eq!(one("::marker").pseudo_element, Some(PseudoElement::Marker));
        assert_eq!(
            one("p::selection").pseudo_element,
            Some(PseudoElement::Selection)
        );
        let list = parse_selector_list("a:before, input::PLACEHOLDER", None).unwrap();
        assert_eq!(list[1].pseudo_element, Some(PseudoElement::Placeholder));
    }

    #[test]
    fn unsupported_selectors_are_errors() {
        assert!(error("p::target-text").contains("pseudo-elements"));
        assert!(error("p:selection").contains("unsupported pseudo-class"));
        assert!(error("p:marker").contains("unsupported pseudo-class"));
        assert!(error("a:target").contains("unsupported pseudo-class `:target`"));
        assert!(error(":nth-of-type(2 of a)").contains("invalid `:nth-of-type()`"));
        assert!(error("svg|a").contains("namespaces"));
        assert!(error("&.a").contains("nested rule"));
        assert!(error("> a").contains("combinator"));
        assert!(error(":has(:has(a))").contains("cannot contain"));
        assert!(error(":is()").contains("needs a selector"));
        assert!(error("a,").contains("expected a selector"));
        assert!(error("a$").contains("unexpected"));
        assert!(error("[x=]").contains("attribute value"));
        assert!(error("[x=y s]").contains("flag `s`"));
        assert!(error(".1a").contains("class name"));
    }

    // Selectors 4, sections 4.2 and 16: `:is()` takes a forgiving list, a
    // plain list and `:not()` do not.
    #[test]
    fn a_forgiving_list_drops_what_it_cannot_read() {
        let read = |text: &str| parse_selector_list_forgiving(text, None);
        let (list, dropped) = read(".a:is(.b, :nonsense, 1), .c").unwrap();
        assert_eq!(list, parse_selector_list(".a:is(.b), .c", None).unwrap());
        assert!(dropped.is_empty());
        assert!(read(".a, :nonsense").is_err());
        assert!(read(".a:not(:nonsense)").is_err());
        // Valid CSS that Div lacks leaves the rest of the rule alone.
        let (list, dropped) = read(".a, .b::-webkit-scrollbar, .c:target").unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(dropped.len(), 2);
    }
}
