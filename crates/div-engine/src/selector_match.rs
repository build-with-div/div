//! Matching typed selectors against elements (RFC 0001).
//!
//! A complex selector is matched right to left from its subject, and
//! descendant and subsequent sibling combinators backtrack, each no further
//! than it can matter. What pinned
//! Chrome 147 selects on a fixture tree is recorded by
//! tools/qualification/capture_selector_matching_oracle.py, and
//! tests/selector_matching.rs checks the matcher against it. The document
//! root (`ElementTag::Viewport`)
//! plays Blink's document node, so `:root` is its element child, and only
//! authored elements take part: text, generated pseudo-elements and the
//! viewport do not.

mod attribute_match;
mod form_state;

use std::cell::RefCell;
use std::collections::HashMap;

use div_dom::{AttributeNamespace, ElementTag, Namespace};
use div_style::selector::{
    AttributeSelector, Combinator, Compound, PseudoClass, RelativeSelector, Selector, SelectorList,
    SimpleSelector, StyleScope,
};

use crate::sibling_index::SiblingPlace;
use crate::{ControlState, Engine, EngineError, NodeHandle};

/// Why a selector could not be matched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectorMatchError {
    Engine(EngineError),
    /// The pseudo-class depends on state the matcher does not read yet.
    UnsupportedPseudoClass(&'static str),
}

impl From<EngineError> for SelectorMatchError {
    fn from(error: EngineError) -> Self {
        Self::Engine(error)
    }
}

type MatchResult = Result<bool, SelectorMatchError>;

/// What stays the same while one selector is matched.
#[derive(Default)]
struct Known {
    /// What `:scope` matches: the root of the `@scope` rule around the
    /// selector, the element a search starts from, or the root element when
    /// there is neither.
    scope: Option<NodeHandle>,
    /// Whether an element matches a list that holds other lists. Nested
    /// lists ask the same question from many places: without the answers,
    /// `& &` in each of thirty nested rules asks 2^30 times.
    answers: RefCell<Option<Answers>>,
}

type Answers = HashMap<(*const Selector, NodeHandle), bool>;

impl Known {
    fn in_scope(root: NodeHandle) -> Self {
        Self {
            scope: Some(root),
            ..Self::default()
        }
    }

    fn get(&self, key: (*const Selector, NodeHandle)) -> Option<bool> {
        self.answers.borrow().as_ref()?.get(&key).copied()
    }
}

/// Whether the name in a type or attribute selector is the element's or the
/// attribute's `local` name. The parser lowercases the ASCII letters of
/// `selector`, as in an HTML document. An HTML element compares it exactly,
/// so nothing matches a name that kept an uppercase letter there; any other
/// element ignores ASCII case, so `clippath` matches an SVG `clipPath`.
fn name_matches(is_html: bool, selector: &str, local: &str) -> bool {
    if is_html {
        selector == local
    } else {
        selector.eq_ignore_ascii_case(local)
    }
}

impl Engine {
    /// Whether `element` matches `selector`.
    pub fn matches_selector(&self, element: NodeHandle, selector: &Selector) -> MatchResult {
        if !self.is_selector_element(element)? {
            return Ok(false);
        }
        self.match_complex(element, selector, &Known::default())
    }

    /// How far `element` is from the root of the innermost of `scopes`, in
    /// generations, when it is in scope and `selector` matches it there. With
    /// more than one such root the nearest counts (CSS Cascade 6, sections
    /// 2.5 and 2.6). Without scopes it is `u32::MAX`, farther than any root.
    pub(crate) fn match_scoped(
        &self,
        element: NodeHandle,
        selector: &Selector,
        scopes: &[StyleScope],
    ) -> Result<Option<u32>, SelectorMatchError> {
        let Some((innermost, around)) = scopes.split_last() else {
            let matches = self.matches_selector(element, selector)?;
            return Ok(matches.then_some(u32::MAX));
        };
        if !self.is_selector_element(element)? {
            return Ok(None);
        }
        let mut path = vec![element];
        path.extend(self.ancestor_elements(element)?);
        let mut outer: Option<Vec<usize>> = None;
        for scope in around {
            let mut roots = Vec::new();
            for place in 0..path.len() {
                if self.starts_scope(&path, place, scope, outer.as_deref())?
                    && !self.is_past_limit(&path, place, scope)?
                {
                    roots.push(place);
                }
            }
            if roots.is_empty() {
                return Ok(None);
            }
            outer = Some(roots);
        }
        for (place, root) in path.iter().copied().enumerate() {
            if self.starts_scope(&path, place, innermost, outer.as_deref())?
                && self.match_complex(element, selector, &Known::in_scope(root))?
                && !self.is_past_limit(&path, place, innermost)?
            {
                return Ok(Some(place as u32));
            }
        }
        Ok(None)
    }

    /// Whether the element in `place` of `path`, which goes up from the one
    /// that is matched, is a root of `scope`. It is in scope of the `@scope`
    /// rule around, whose roots are in the places `outer`.
    fn starts_scope(
        &self,
        path: &[NodeHandle],
        place: usize,
        scope: &StyleScope,
        outer: Option<&[usize]>,
    ) -> MatchResult {
        let Some(outer) = outer else {
            return self.match_any_complex(path[place], &scope.start, &Known::default());
        };
        for above in outer.iter().filter(|above| **above >= place) {
            let known = Known::in_scope(path[*above]);
            if self.match_any_complex(path[place], &scope.start, &known)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether a limit of `scope` is between the root in `place` and the
    /// first element of `path`, or is one of the two.
    fn is_past_limit(&self, path: &[NodeHandle], place: usize, scope: &StyleScope) -> MatchResult {
        let known = Known::in_scope(path[place]);
        for between in &path[..=place] {
            if self.match_any_complex(*between, &scope.end, &known)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether `element` matches any selector of `list`.
    pub fn matches_selector_list(&self, element: NodeHandle, list: &[Selector]) -> MatchResult {
        self.matches_scoped_selector_list(element, list, None)
    }

    /// Whether `element` matches any selector of `list`, where `:scope` means
    /// the element `scope`, or the root element without one.
    pub fn matches_scoped_selector_list(
        &self,
        element: NodeHandle,
        list: &[Selector],
        scope: Option<NodeHandle>,
    ) -> MatchResult {
        if !self.is_selector_element(element)? {
            return Ok(false);
        }
        for selector in list {
            let known = Known {
                scope,
                ..Known::default()
            };
            if self.match_complex(element, selector, &known)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether `element` matches a state pseudo-class; false for anything
    /// that is not a selector element.
    pub(crate) fn matches_state_pseudo_class(
        &self,
        element: NodeHandle,
        pseudo: &PseudoClass,
    ) -> bool {
        matches!(self.is_selector_element(element), Ok(true))
            && matches!(
                self.match_pseudo(element, pseudo, &Known::default()),
                Ok(true)
            )
    }

    fn is_selector_element(&self, handle: NodeHandle) -> Result<bool, EngineError> {
        Ok(self.is_authored_element(handle)? && self.element_tag(handle)? != ElementTag::Viewport)
    }

    fn is_html_element(&self, handle: NodeHandle) -> Result<bool, EngineError> {
        Ok(self.namespace(handle)? == Some(Namespace::Html))
    }

    fn match_complex(
        &self,
        element: NodeHandle,
        selector: &Selector,
        known: &Known,
    ) -> MatchResult {
        if !self.match_compound(element, &selector.subject, known)? {
            return Ok(false);
        }
        self.match_leftwards(element, &selector.ancestors, None, known)
    }

    /// Match the compounds left of the one `element` matched and, with an
    /// `anchor`, its relation to the leftmost one, as `:has()` needs.
    ///
    /// Only the last descendant and the last subsequent sibling combinator
    /// have to go on after a failure. What is left of a descendant one asks
    /// for ancestors alone or their siblings, and a further ancestor has no
    /// other ones than the nearer. The same holds for the siblings before a
    /// further sibling, and all siblings have the same ancestors.
    fn match_leftwards(
        &self,
        element: NodeHandle,
        rest: &[(Combinator, Compound)],
        anchor: Option<(NodeHandle, Combinator)>,
        known: &Known,
    ) -> MatchResult {
        let (mut element, mut next) = (element, 0);
        // Where a combinator goes on from, and its index in `rest`.
        let mut ancestor: Option<(NodeHandle, usize)> = None;
        let mut sibling: Option<(SiblingPlace, usize, usize)> = None;
        loop {
            let mut candidate = None;
            match rest.get(next).map(|(combinator, _)| combinator) {
                None => match anchor {
                    Some((anchor, combinator)) if !self.related(anchor, element, combinator)? => {}
                    _ => return Ok(true),
                },
                Some(Combinator::Child) => {
                    sibling = None;
                    candidate = self.parent_element(element)?;
                }
                Some(Combinator::Descendant) => {
                    sibling = None;
                    ancestor = Some((element, next));
                }
                Some(Combinator::NextSibling) => {
                    candidate = self.sibling_place(element)?.before().next();
                }
                Some(Combinator::SubsequentSibling) => {
                    sibling = Some((self.sibling_place(element)?, 0, next));
                }
            }
            loop {
                if let Some(found) = candidate {
                    if self.match_compound(found, &rest[next].1, known)? {
                        element = found;
                        next += 1;
                        break;
                    }
                }
                if let Some((place, passed, index)) = &mut sibling {
                    candidate = place.before().nth(*passed);
                    *passed += 1;
                    next = *index;
                    if candidate.is_none() {
                        sibling = None;
                    }
                } else if let Some((from, index)) = ancestor {
                    candidate = self.parent_element(from)?;
                    ancestor = candidate.map(|found| (found, index));
                    next = index;
                } else {
                    return Ok(false);
                }
            }
        }
    }

    fn match_compound(
        &self,
        element: NodeHandle,
        compound: &Compound,
        known: &Known,
    ) -> MatchResult {
        for simple in &compound.simple {
            if !self.match_simple(element, simple, known)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn match_simple(
        &self,
        element: NodeHandle,
        simple: &SimpleSelector,
        known: &Known,
    ) -> MatchResult {
        Ok(match simple {
            SimpleSelector::Universal => true,
            SimpleSelector::Tag(name) => {
                let is_html = self.is_html_element(element)?;
                self.local_name(element)?
                    .is_some_and(|local| name_matches(is_html, name, local))
            }
            SimpleSelector::Id(id) => {
                self.attribute_ns(element, AttributeNamespace::None, "id")? == Some(id.as_str())
            }
            SimpleSelector::Class(class) => self
                .attribute_ns(element, AttributeNamespace::None, "class")?
                .is_some_and(|classes| classes.split(is_html_space).any(|token| token == class)),
            SimpleSelector::Attribute(attribute) => self.match_attribute(element, attribute)?,
            SimpleSelector::PseudoClass(pseudo) => {
                return self.match_pseudo(element, pseudo, known)
            }
        })
    }

    fn match_attribute(
        &self,
        element: NodeHandle,
        selector: &AttributeSelector,
    ) -> Result<bool, EngineError> {
        let data = self.document.node(self.resolve(element)?);
        let is_html = data.namespace == Namespace::Html;
        // The first attribute whose name matches decides, even when an SVG
        // element has both `viewBox` and `viewbox`. The parser takes no
        // namespace, so an attribute with one, as `xlink:href`, never matches.
        let Some(attribute) = data.attributes.entries().iter().find(|attribute| {
            attribute.namespace() == AttributeNamespace::None
                && name_matches(is_html, &selector.name, attribute.local_name())
        }) else {
            return Ok(false);
        };
        let value = attribute.value();
        let insensitive =
            selector.case_insensitive || is_legacy_case_insensitive_attribute(&selector.name);
        Ok(attribute_match::attribute_value_matches(
            &selector.matcher,
            value,
            insensitive,
        ))
    }

    fn match_pseudo(
        &self,
        element: NodeHandle,
        pseudo: &PseudoClass,
        known: &Known,
    ) -> MatchResult {
        Ok(match pseudo {
            PseudoClass::Is(list) | PseudoClass::Where(list) => {
                self.match_any_complex(element, list, known)?
            }
            PseudoClass::Not(list) => !self.match_any_complex(element, list, known)?,
            PseudoClass::Has(list) => self.match_has(element, list, known)?,
            PseudoClass::FirstChild => self.sibling_place(element)?.before().len() == 0,
            PseudoClass::LastChild => self.sibling_place(element)?.after().len() == 0,
            PseudoClass::OnlyChild => {
                let place = self.sibling_place(element)?;
                place.before().len() == 0 && place.after().len() == 0
            }
            PseudoClass::NthChild { step, offset, of } => {
                if let Some(list) = of {
                    if !self.match_any_complex(element, list, known)? {
                        return Ok(false);
                    }
                }
                let place = self.sibling_place(element)?;
                let index = 1 + self.count_matching(place.before(), of.as_ref(), known)?;
                nth_matches(i64::from(*step), i64::from(*offset), index)
            }
            PseudoClass::NthLastChild { step, offset, of } => {
                if let Some(list) = of {
                    if !self.match_any_complex(element, list, known)? {
                        return Ok(false);
                    }
                }
                let place = self.sibling_place(element)?;
                let index = 1 + self.count_matching(place.after(), of.as_ref(), known)?;
                nth_matches(i64::from(*step), i64::from(*offset), index)
            }
            PseudoClass::NthOfType { step, offset } => {
                let (before, _) = self.siblings_of_type(&self.sibling_place(element)?)?;
                nth_matches(i64::from(*step), i64::from(*offset), 1 + before as i64)
            }
            PseudoClass::NthLastOfType { step, offset } => {
                let (_, after) = self.siblings_of_type(&self.sibling_place(element)?)?;
                nth_matches(i64::from(*step), i64::from(*offset), 1 + after as i64)
            }
            PseudoClass::OnlyOfType => {
                self.siblings_of_type(&self.sibling_place(element)?)? == (0, 0)
            }
            PseudoClass::Link => self.is_link(element),
            PseudoClass::Visited | PseudoClass::Autofill => false,
            PseudoClass::Lang(ranges) => match self.element_language(element)? {
                Some(language) => ranges
                    .iter()
                    .any(|range| language_matches(range, &language)),
                None => false,
            },
            PseudoClass::Empty => self.is_empty_element(element)?,
            PseudoClass::Root => self.is_root_element(element)?,
            PseudoClass::Scope => match known.scope {
                Some(scope) => scope == element,
                None => self.is_root_element(element)?,
            },
            PseudoClass::Dir(direction) => match direction {
                Some(direction) => self.directionality(element)? == *direction,
                None => false,
            },
            PseudoClass::UserValid => self.user_validity(element)? == Some(true),
            PseudoClass::UserInvalid => self.user_validity(element)? == Some(false),
            PseudoClass::InRange => self.is_in_range(element)? == Some(true),
            PseudoClass::OutOfRange => self.is_in_range(element)? == Some(false),
            PseudoClass::Default => self.is_default_control(element)?,
            PseudoClass::Hover => self.is_hovered(element)?,
            PseudoClass::Active => self.is_active(element)?,
            PseudoClass::Focus => self.focused_in_window() == Some(element),
            PseudoClass::FocusVisible => {
                self.focused_in_window() == Some(element) && self.focus_visible()
            }
            // Blink sets the focus-within flag on the focused element and its
            // flat-tree ancestors.
            PseudoClass::FocusWithin => self.matches_focus_within(element)?,
            PseudoClass::Disabled => {
                can_be_disabled(self.element_tag(element)?)
                    && self.is_effectively_disabled(element)?
            }
            PseudoClass::Enabled => {
                can_be_disabled(self.element_tag(element)?)
                    && !self.is_effectively_disabled(element)?
            }
            PseudoClass::Checked => self.is_checked(element)?,
            PseudoClass::Indeterminate => self.is_indeterminate(element)?,
            PseudoClass::PlaceholderShown => self.is_placeholder_shown(element)?,
            PseudoClass::ReadOnly => {
                self.is_html_element(element)? && !self.is_read_write(element)?
            }
            PseudoClass::ReadWrite => self.is_read_write(element)?,
            PseudoClass::Required => self.is_required(element)?,
            PseudoClass::Optional => {
                let form_control = self.input_type(element)?.is_some()
                    || matches!(
                        self.element_tag(element)?,
                        ElementTag::Select | ElementTag::TextArea
                    );
                form_control && !self.is_required(element)?
            }
            PseudoClass::Valid => self.constraint_validity(element)? == Some(true),
            PseudoClass::Invalid => self.constraint_validity(element)? == Some(false),
            // HTML's `:open`: a `details` or `dialog` with `open`, or a
            // select or input whose picker is open.
            PseudoClass::Open => {
                self.is_picker_open(element)
                    || self.is_html_element(element)?
                        && (self.element_tag(element)? == ElementTag::Details
                            || self.is_dialog(element)?)
                        && self.attribute(element, "open")?.is_some()
            }
            // A modal dialog (`dialog.rs`). The modal root of
            // `set_modal_root` is not one.
            PseudoClass::Modal => self.is_modal_dialog(element)?,
            // A showing popover (`popover.rs`).
            PseudoClass::PopoverOpen => self.is_popover_showing(element)?,
        })
    }

    /// Whether `element` matches a selector in a pseudo-class's list. One of
    /// a pseudo-element matches no element; only `&` puts one in a list (CSS
    /// Nesting 1, section 3).
    fn match_any_complex(
        &self,
        element: NodeHandle,
        list: &SelectorList,
        known: &Known,
    ) -> MatchResult {
        let question = (list.depth() > 1).then_some((list.as_ptr(), element));
        if let Some(answer) = question.and_then(|key| known.get(key)) {
            return Ok(answer);
        }
        let mut matches = false;
        for selector in list {
            if selector.pseudo_element.is_none() && self.match_complex(element, selector, known)? {
                matches = true;
                break;
            }
        }
        if let Some(key) = question {
            let mut answers = known.answers.borrow_mut();
            answers.get_or_insert_default().insert(key, matches);
        }
        Ok(matches)
    }

    /// How many of `siblings` match the `of` list, or all of them without one.
    fn count_matching(
        &self,
        siblings: impl ExactSizeIterator<Item = NodeHandle>,
        of: Option<&SelectorList>,
        known: &Known,
    ) -> Result<i64, SelectorMatchError> {
        let Some(list) = of else {
            return Ok(siblings.len() as i64);
        };
        let mut count = 0;
        for sibling in siblings {
            count += i64::from(self.match_any_complex(sibling, list, known)?);
        }
        Ok(count)
    }

    /// The nearest `lang` attribute (HTML, "the lang and xml:lang
    /// attributes"). `None` when no ancestor has one.
    fn element_language(&self, element: NodeHandle) -> Result<Option<String>, EngineError> {
        let mut current = Some(element);
        while let Some(handle) = current {
            for name in ["xml:lang", "lang"] {
                if let Some(value) = self.attribute(handle, name)? {
                    return Ok(Some(value.to_owned()));
                }
            }
            current = self.parent_element(handle)?;
        }
        Ok(None)
    }

    /// Whether a control, or a form or fieldset with its controls, satisfies
    /// its constraints. `None` for an element that neither `:valid` nor
    /// `:invalid` matches (HTML, "pseudo-classes").
    fn constraint_validity(&self, element: NodeHandle) -> Result<Option<bool>, EngineError> {
        if !self.is_html_element(element)? {
            return Ok(None);
        }
        match self.element_tag(element)? {
            ElementTag::Form => Ok(Some(self.invalid_controls(element)?.is_empty())),
            ElementTag::Fieldset => {
                for descendant in self.descendant_elements(element)? {
                    if self.control(descendant).is_some()
                        && self.will_validate(descendant)?
                        && !self.validity(descendant)?.valid()
                    {
                        return Ok(Some(false));
                    }
                }
                Ok(Some(true))
            }
            _ if self.control(element).is_some() && self.will_validate(element)? => {
                Ok(Some(self.validity(element)?.valid()))
            }
            _ => Ok(None),
        }
    }

    /// `:has()`: some element in the relation each relative selector's
    /// combinator names, relative to `anchor`, matches it.
    fn match_has(
        &self,
        anchor: NodeHandle,
        list: &[RelativeSelector],
        known: &Known,
    ) -> MatchResult {
        for relative in list {
            if self.match_relative(anchor, relative, known)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether an element that `relative` can reach from `anchor` matches it.
    ///
    /// Its combinators, read from the anchor on, say where to look: those of
    /// siblings before the first of a child or descendant lead to siblings of
    /// the anchor, and the rest stays below these. Looking further would take
    /// a list of rows the square of its length.
    fn match_relative(
        &self,
        anchor: NodeHandle,
        relative: &RelativeSelector,
        known: &Known,
    ) -> MatchResult {
        let of_siblings = |combinator: &Combinator| {
            matches!(
                combinator,
                Combinator::NextSibling | Combinator::SubsequentSibling
            )
        };
        let combinators: Vec<Combinator> = std::iter::once(relative.combinator)
            .chain(relative.selector.ancestors.iter().rev().map(|one| one.0))
            .collect();
        let down = combinators
            .iter()
            .position(|combinator| !of_siblings(combinator))
            .unwrap_or(combinators.len());
        let (across, down) = combinators.split_at(down);
        let starts = if across.is_empty() {
            vec![anchor]
        } else {
            let place = self.sibling_place(anchor)?;
            let after = place.after().skip(across.len() - 1);
            if across.contains(&Combinator::SubsequentSibling) {
                after.collect()
            } else {
                after.take(1).collect()
            }
        };
        // Children alone, when nothing leads further down.
        let children =
            down.first() == Some(&Combinator::Child) && down[1..].iter().all(of_siblings);
        for start in starts {
            let candidates = if down.is_empty() {
                vec![start]
            } else if children {
                self.child_elements(start)?
            } else {
                self.descendant_elements(start)?
            };
            for candidate in candidates {
                // The anchor is one more compound on the left, which only
                // itself matches.
                if self.match_compound(candidate, &relative.selector.subject, known)?
                    && self.match_leftwards(
                        candidate,
                        &relative.selector.ancestors,
                        Some((anchor, relative.combinator)),
                        known,
                    )?
                {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// Whether `element` stands in `combinator`'s relation to `anchor`.
    fn related(
        &self,
        anchor: NodeHandle,
        element: NodeHandle,
        combinator: Combinator,
    ) -> MatchResult {
        Ok(match combinator {
            Combinator::Child => self.parent_element(element)? == Some(anchor),
            Combinator::Descendant => self.ancestor_elements(element)?.contains(&anchor),
            Combinator::NextSibling => self.sibling_place(element)?.before().next() == Some(anchor),
            Combinator::SubsequentSibling => self
                .sibling_place(element)?
                .before()
                .any(|sibling| sibling == anchor),
        })
    }

    fn parent_element(&self, element: NodeHandle) -> Result<Option<NodeHandle>, EngineError> {
        match self.parent(element)? {
            Some(parent) if self.is_selector_element(parent)? => Ok(Some(parent)),
            _ => Ok(None),
        }
    }

    fn ancestor_elements(&self, element: NodeHandle) -> Result<Vec<NodeHandle>, EngineError> {
        let mut ancestors = Vec::new();
        let mut current = self.parent_element(element)?;
        while let Some(ancestor) = current {
            ancestors.push(ancestor);
            current = self.parent_element(ancestor)?;
        }
        Ok(ancestors)
    }

    pub(crate) fn child_elements(
        &self,
        element: NodeHandle,
    ) -> Result<Vec<NodeHandle>, EngineError> {
        let mut children = Vec::new();
        for child in self.children(element)? {
            if self.is_selector_element(child)? {
                children.push(child);
            }
        }
        Ok(children)
    }

    fn descendant_elements(&self, element: NodeHandle) -> Result<Vec<NodeHandle>, EngineError> {
        let mut descendants = Vec::new();
        let mut stack = self.child_elements(element)?;
        stack.reverse();
        while let Some(next) = stack.pop() {
            descendants.push(next);
            let mut children = self.child_elements(next)?;
            children.reverse();
            stack.extend(children);
        }
        Ok(descendants)
    }

    fn is_root_element(&self, element: NodeHandle) -> Result<bool, EngineError> {
        Ok(match self.parent(element)? {
            Some(parent) => self.element_tag(parent)? == ElementTag::Viewport,
            None => false,
        })
    }

    /// `:empty`: no element children and no text, as Blink, which counts a
    /// text node of any length, whitespace included, except an empty one.
    fn is_empty_element(&self, element: NodeHandle) -> Result<bool, EngineError> {
        for child in self.children(element)? {
            if !self.is_authored_element(child)? {
                if self.element_tag(child)? == ElementTag::Text
                    && self.text_data(child).is_ok_and(|text| !text.is_empty())
                {
                    return Ok(false);
                }
            } else if self.is_selector_element(child)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

impl Engine {
    pub(crate) fn input_type(
        &self,
        element: NodeHandle,
    ) -> Result<Option<&'static str>, EngineError> {
        Ok(form_state::input_type(
            self.element_tag(element)?,
            self.attribute(element, "type")?,
        ))
    }

    pub(crate) fn control(&self, element: NodeHandle) -> Option<&ControlState> {
        self.controls.get(&element.index)
    }

    fn is_checked(&self, element: NodeHandle) -> Result<bool, EngineError> {
        form_state::appears_checked(
            self.input_type(element)?,
            self.element_tag(element)?,
            self.control(element),
            || self.option_selectedness(element),
        )
    }

    fn is_indeterminate(&self, element: NodeHandle) -> Result<bool, EngineError> {
        form_state::appears_indeterminate(
            self.input_type(element)?,
            self.element_tag(element)?,
            self.control(element),
            self.attribute(element, "value")?.is_some(),
            || self.radio_group_members(element),
            |member| self.control(member),
        )
    }

    fn is_placeholder_shown(&self, element: NodeHandle) -> Result<bool, EngineError> {
        Ok(form_state::placeholder_shown(
            self.input_type(element)?,
            self.element_tag(element)?,
            self.attribute(element, "placeholder")?.is_some(),
            self.control(element),
        ))
    }

    fn is_read_write(&self, element: NodeHandle) -> Result<bool, EngineError> {
        let tag = self.element_tag(element)?;
        // Any element but a control is one when it is an editing host or in
        // one (HTML 4.16.3).
        if !matches!(tag, ElementTag::Input | ElementTag::TextArea) {
            return Ok(self.is_html_element(element)? && self.is_editable_element(element)?);
        }
        form_state::read_write(
            self.input_type(element)?,
            tag,
            self.attribute(element, "readonly")?.is_some(),
            || self.is_effectively_disabled(element),
        )
    }

    fn is_required(&self, element: NodeHandle) -> Result<bool, EngineError> {
        Ok(form_state::required(
            self.input_type(element)?,
            self.element_tag(element)?,
            self.attribute(element, "required")?.is_some(),
        ))
    }

    pub(crate) fn option_selectedness(&self, option: NodeHandle) -> Result<bool, EngineError> {
        form_state::option_selectedness(
            option,
            self.option_select(option)?,
            self.control(option),
            |select| self.selected_options(select),
        )
    }

    pub(crate) fn selected_options(
        &self,
        select: NodeHandle,
    ) -> Result<Vec<NodeHandle>, EngineError> {
        form_state::selected_options(
            self.list_of_options(select)?,
            |option| self.control(option),
            self.attribute(select, "multiple")?.is_some(),
            self.control(select),
            self.is_drop_down(select),
            || self.first_enabled_option(select),
        )
    }

    pub(crate) fn first_enabled_option(
        &self,
        select: NodeHandle,
    ) -> Result<Option<NodeHandle>, EngineError> {
        form_state::first_enabled_option(
            select,
            |node| self.first_child(node),
            |node| self.next_sibling(node),
            |node| self.element_tag(node),
            |node| self.is_effectively_disabled(node),
        )
    }

    pub(crate) fn option_select(
        &self,
        option: NodeHandle,
    ) -> Result<Option<NodeHandle>, EngineError> {
        form_state::option_select(
            option,
            |node| self.parent(node),
            |node| self.element_tag(node),
        )
    }

    pub(crate) fn list_of_options(
        &self,
        select: NodeHandle,
    ) -> Result<Vec<NodeHandle>, EngineError> {
        form_state::list_of_options(
            select,
            |node| self.children(node),
            |node| self.element_tag(node),
        )
    }
}

/// The input types Blink knows; any other value is `text`.
const INPUT_TYPES: &[&str] = &[
    "text",
    "search",
    "email",
    "password",
    "tel",
    "url",
    "number",
    "date",
    "datetime-local",
    "month",
    "time",
    "week",
    "hidden",
    "checkbox",
    "radio",
    "range",
    "color",
    "file",
    "button",
    "submit",
    "reset",
    "image",
];

/// Blink's `TextFieldInputType` subclasses. Of these, `focus-visible-matrix-v1`
/// records text, search, email, password and number showing focus after a
/// click in Chromium 147, as text fields do.
pub(crate) const TEXT_FIELD_TYPES: &[&str] = &[
    "text", "search", "email", "password", "tel", "url", "number",
];

/// Blink's `BaseTemporalInputType` subclasses.
const TEMPORAL_TYPES: &[&str] = &["date", "datetime-local", "month", "time", "week"];

/// The elements that `:disabled` and `:enabled` apply to.
fn can_be_disabled(tag: ElementTag) -> bool {
    matches!(
        tag,
        ElementTag::Button
            | ElementTag::Input
            | ElementTag::Select
            | ElementTag::TextArea
            | ElementTag::OptGroup
            | ElementTag::Option
            | ElementTag::Fieldset
    )
}

/// Extended filtering of RFC 4647, as Selectors 4 uses it for `:lang()`.
fn language_matches(range: &str, language: &str) -> bool {
    if range.is_empty() || language.is_empty() {
        return range.is_empty() && language.is_empty();
    }
    let mut tags = language.split('-');
    let mut ranges = range.split('-');
    let (first, tag) = (ranges.next().unwrap_or(""), tags.next().unwrap_or(""));
    if first != "*" && !first.eq_ignore_ascii_case(tag) {
        return false;
    }
    'ranges: for wanted in ranges {
        if wanted == "*" {
            continue;
        }
        for tag in tags.by_ref() {
            if tag.eq_ignore_ascii_case(wanted) {
                continue 'ranges;
            }
            // A singleton starts an extension, which is not skipped.
            if tag.len() == 1 {
                return false;
            }
        }
        return false;
    }
    true
}

/// Whether the 1-based `index` is `step × n + offset` for some n ≥ 0.
fn nth_matches(step: i64, offset: i64, index: i64) -> bool {
    if step == 0 {
        return index == offset;
    }
    let difference = index - offset;
    difference % step == 0 && difference / step >= 0
}

pub(crate) fn is_html_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0C')
}

/// The attributes whose values attribute selectors compare ASCII
/// case-insensitively in HTML documents: the HTML Standard's list, in its
/// order (§4.16.2, "Case-sensitivity of selectors").
fn is_legacy_case_insensitive_attribute(name: &str) -> bool {
    matches!(
        name,
        "accept"
            | "accept-charset"
            | "align"
            | "alink"
            | "axis"
            | "bgcolor"
            | "charset"
            | "checked"
            | "clear"
            | "codetype"
            | "color"
            | "compact"
            | "declare"
            | "defer"
            | "dir"
            | "direction"
            | "disabled"
            | "enctype"
            | "face"
            | "frame"
            | "hreflang"
            | "http-equiv"
            | "lang"
            | "language"
            | "link"
            | "media"
            | "method"
            | "multiple"
            | "nohref"
            | "noresize"
            | "noshade"
            | "nowrap"
            | "readonly"
            | "rel"
            | "rev"
            | "rules"
            | "scope"
            | "scrolling"
            | "selected"
            | "shape"
            | "target"
            | "text"
            | "type"
            | "valign"
            | "valuetype"
            | "vlink"
    )
}

#[cfg(test)]
mod tests {
    use super::nth_matches;

    #[test]
    fn nth_formula() {
        // 2n+1: 1, 3, 5
        assert!(nth_matches(2, 1, 1) && nth_matches(2, 1, 3) && !nth_matches(2, 1, 2));
        // -n+3: 1, 2, 3
        assert!(nth_matches(-1, 3, 3) && nth_matches(-1, 3, 1) && !nth_matches(-1, 3, 4));
        // 3: only 3
        assert!(nth_matches(0, 3, 3) && !nth_matches(0, 3, 6));
        // n: every index
        assert!(nth_matches(1, 0, 1) && nth_matches(1, 0, 7));
        // 2n-1 = 2n+1 over n >= 0 plus index -1, so 1, 3, ...
        assert!(nth_matches(2, -1, 1) && !nth_matches(2, -1, 2));
    }
}
