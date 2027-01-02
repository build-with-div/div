//! The rule cascade (CSS Cascade 5, section 6).
//!
//! Adopted [`StyleSheet`]s become a [`RuleSet`]. Rules are bucketed by the
//! rightmost compound of each selector (id, then class, then local name,
//! then everything else), so an element tests only the rules its id, classes
//! and name can select.
//!
//! The declarations that match an element are applied in ascending
//! precedence:
//!
//! 1. user-agent normal rules;
//! 2. presentational hints (author origin, before every author rule);
//! 3. author normal rules;
//! 4. the `style` attribute's normal declarations, then the element's own
//!    declarations (`view!`'s `style:` and the typed setters), which rank
//!    with the `style` attribute and override it. A write or removal of one
//!    also takes the property out of the attribute's declarations, important
//!    ones included, because a page has one block for both;
//! 5. author `!important` rules;
//! 6. the `style` attribute's `!important` declarations;
//! 7. user-agent `!important` rules.
//!
//! Within an origin and importance, rules are ordered by layer, then by the
//! specificity of the most specific selector of the rule that matches, then
//! by order of appearance (sheet adoption order, then rule order). Normal
//! layered rules rank below unlayered ones, in layer order; `!important`
//! reverses the layer order. Animations apply above normal declarations and
//! below `!important` ones.
//!
//! Invalidation is coarse. An [`InvalidationIndex`]
//! records, for each class, id, attribute name and state pseudo-class the
//! adopted selectors read, where it occurs: in a subject compound, in a
//! compound an ancestor matches, in a compound a preceding sibling (or one
//! of its ancestors) matches, or inside `:has()`. A change to one element
//! looks its features up and restyles, in that order of reach, the element
//! (and its subtree only if its own style changed), its subtree, its
//! parent's subtree or, for a feature inside `:has()`, the ancestors that a
//! rule with that `:has()` can select. Only a `:has()` that looks at siblings
//! restyles the document. A feature no selector reads restyles nothing.
//!
//! Attribute changes made through the public API restyle at once. State
//! changes (interaction and form state) and the attributes the engine
//! writes itself restyle at the next `update()`, as Blink recalculates style
//! lazily: each element's state bits are compared with the bits its style
//! was last resolved with, so only elements whose state changed are
//! candidates. A restyle compares each element's old and new computed style
//! and marks only the invalidation classes of the properties that changed,
//! so a hover color change repaints without layout. Inserting or removing
//! children restyles the inserted ones; the parent's subtree when a rule
//! depends on siblings, or the document when a rule uses `:has()`. Nothing here runs until a sheet is adopted.
//!
//! A rule inside `@media` applies while its query lists match (Media
//! Queries 4, as Blink's `MediaQueryEvaluator` reads them). The rule set
//! keeps each distinct list stack once, with its result. When the viewport,
//! scale factor, color scheme or reduced-motion preference changes, each is
//! evaluated again, and if any result flipped the document restyles at the
//! next `update()`. Nothing is evaluated while no rule is inside `@media`.

mod buckets;
mod reuse;
pub(crate) use reuse::StoredDeclarations;

use crate::sibling_rules::{self, PlaceMarks, SiblingGap, SiblingRules};
use std::borrow::Cow;
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use div_dom::{ElementTag, Namespace, NodeId};
use div_style::container_query::ContainerQuery;
use div_style::media_query::{
    ColorScheme, ContrastPreference, HoverCapability, MediaQueryListData, MediaValues,
    PointerAccuracy,
};
use div_style::registered_property::PropertyRegistration;
use div_style::selector::{
    Combinator, Compound, PseudoClass, PseudoElement, Selector, SimpleSelector, Specificity,
    StyleScope,
};
use div_style::stylesheet::page_rule::PageRule;
use div_style::stylesheet::{CascadeOrigin, StyleSheet};
use div_style::Direction;
use div_style::{
    AuthoredStyleDeclarations, CanonicalStyleFields, ComputedStyle, CssWideKeyword,
    DroppedDeclaration, InvalidationClass, RendererStyleValue, Style, StyleProperty, StyleValue,
};

use crate::container_queries::ContainerTable;
use crate::css_animations::CompiledKeyframes;
use crate::ink_changes::{differ_in_ink, hover_follows};
use crate::pending_restyles::PendingRestyles;
use crate::selector_match::{is_html_space, SelectorMatchError};
use crate::state_restyle::StateRestyle;
use crate::{Engine, EngineError, NodeHandle};

/// An adopted style sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StyleSheetId(u64);

/// Why a sheet could not be adopted or removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StyleSheetError {
    /// A declaration's value does not fit its property.
    PropertyType {
        property: StyleProperty,
    },
    /// A selector uses a pseudo-class the matcher does not read yet.
    UnsupportedPseudoClass(&'static str),
    /// No adopted sheet has this id.
    UnknownSheet,
    Engine(EngineError),
}

impl std::fmt::Display for StyleSheetError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PropertyType { property } => write!(
                formatter,
                "a `{}` declaration holds a value of another property's type",
                property.metadata().css_name
            ),
            Self::UnsupportedPseudoClass(name) => {
                write!(formatter, "the cascade does not match `:{name}` yet")
            }
            Self::UnknownSheet => formatter.write_str("no adopted style sheet has this id"),
            Self::Engine(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for StyleSheetError {}

impl From<EngineError> for StyleSheetError {
    fn from(error: EngineError) -> Self {
        Self::Engine(error)
    }
}

struct CompiledRule {
    selectors: Vec<(Selector, Specificity)>,
    normal: AuthoredStyleDeclarations,
    important: AuthoredStyleDeclarations,
    /// Index into the sheet's layer names.
    layer: Option<usize>,
    /// The rule's media query lists, outermost first.
    media: Vec<MediaQueryListData>,
    /// Index into the rule set's media table; `None` without `@media`.
    media_slot: Option<u32>,
    /// The rule's container conditions, and their places in the rule set's
    /// container table.
    containers: Vec<ContainerQuery>,
    container_slots: Vec<u32>,
    /// The `@scope` rules around the rule, outermost first.
    scopes: Vec<StyleScope>,
    /// Whether the rule is inside `@starting-style`.
    starting_style: bool,
}

pub(crate) struct AdoptedSheet {
    pub(crate) id: StyleSheetId,
    pub(crate) origin: CascadeOrigin,
    layers: Vec<String>,
    /// Where layers are declared: `StyleSheet::layer_order`.
    layer_order: Vec<(usize, Vec<MediaQueryListData>)>,
    properties: Vec<CompiledRegistration>,
    pages: Vec<CompiledPage>,
    rules: Vec<CompiledRule>,
    keyframes: Vec<CompiledKeyframes>,
    pub(crate) font_faces: Vec<crate::font_face_sheet::SheetFontFace>,
    pub(crate) counter_styles: Vec<crate::counter_style_sheets::SheetCounterStyle>,
}

/// An `@page` rule of an adopted sheet.
struct CompiledPage {
    rule: PageRule,
    layer: Option<usize>,
    media: Vec<MediaQueryListData>,
}

/// An `@property` rule of an adopted sheet.
struct CompiledRegistration {
    rule: PropertyRegistration,
    layer: Option<usize>,
    media: Vec<MediaQueryListData>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct RuleRef {
    sheet: u32,
    rule: u32,
    selector: u32,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct RuleFlags {
    /// Some selector uses `:has()` in a way a change of children anywhere can
    /// affect.
    pub(crate) relational: bool,
    /// Some `:has()` reads only the descendants of its element:
    /// [`Engine::has_anchors`] finds the elements it is asked of.
    pub(crate) has_below: bool,
    /// Whether an attribute or a state matters to earlier siblings:
    /// `:nth-last-child(1 of .a)`.
    pub(crate) counts_later_siblings: bool,
    /// Some selector uses `:empty`.
    pub(crate) empty: bool,
}

/// The state pseudo-classes, each one bit of an element's selector state.
const STATE_PSEUDO_CLASSES: [PseudoClass; 26] = [
    PseudoClass::Hover,
    PseudoClass::Active,
    PseudoClass::Focus,
    PseudoClass::FocusVisible,
    PseudoClass::FocusWithin,
    PseudoClass::Disabled,
    PseudoClass::Enabled,
    PseudoClass::Checked,
    PseudoClass::Indeterminate,
    PseudoClass::PlaceholderShown,
    PseudoClass::ReadOnly,
    PseudoClass::ReadWrite,
    PseudoClass::Required,
    PseudoClass::Open,
    PseudoClass::Modal,
    PseudoClass::PopoverOpen,
    PseudoClass::Optional,
    PseudoClass::Valid,
    PseudoClass::Invalid,
    PseudoClass::UserValid,
    PseudoClass::UserInvalid,
    PseudoClass::InRange,
    PseudoClass::OutOfRange,
    PseudoClass::Default,
    PseudoClass::Dir(Some(Direction::Ltr)),
    PseudoClass::Dir(Some(Direction::Rtl)),
];

/// The states that depend on what is in the element or around it.
fn is_tree_state(pseudo: &PseudoClass) -> bool {
    matches!(
        pseudo,
        PseudoClass::Valid | PseudoClass::Invalid | PseudoClass::Default | PseudoClass::Dir(_)
    )
}

fn state_bit(pseudo: &PseudoClass) -> Option<usize> {
    STATE_PSEUDO_CLASSES
        .iter()
        .position(|state| state == pseudo)
}

/// Where a feature occurs in a selector, as Blink's rule invalidation data
/// tells a subject feature from a descendant, sibling or `:has()` one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Position {
    /// The subject compound: the element itself matches it.
    Subject,
    /// A compound an ancestor matches.
    Ancestor,
    /// A compound a preceding sibling, or an ancestor of one, matches.
    Sibling,
    /// Inside `:has()`: an ancestor or a preceding sibling anchors it.
    Relational,
}

impl Position {
    /// The position of the compound left of `combinator`.
    fn left_of(self, combinator: Combinator) -> Self {
        match (self, combinator) {
            (Self::Relational, _) => Self::Relational,
            (_, Combinator::NextSibling | Combinator::SubsequentSibling) | (Self::Sibling, _) => {
                Self::Sibling
            }
            _ => Self::Ancestor,
        }
    }

    fn bit(self) -> u8 {
        1 << self as u8
    }
}

/// The positions a feature occurs at.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Positions(u8);

impl Positions {
    fn insert(&mut self, position: Position) {
        self.0 |= position.bit();
    }

    fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    fn contains(self, position: Position) -> bool {
        self.0 & position.bit() != 0
    }

    fn without(self, position: Position) -> Self {
        Self(self.0 & !position.bit())
    }

    /// What a change to a feature at these positions restyles.
    fn scope(self) -> Option<RestyleScope> {
        if self.contains(Position::Relational) {
            Some(RestyleScope::Document)
        } else if self.contains(Position::Sibling) {
            Some(RestyleScope::Parent)
        } else if self.contains(Position::Ancestor) {
            Some(RestyleScope::Subtree)
        } else if self.contains(Position::Subject) {
            Some(RestyleScope::Element)
        } else {
            None
        }
    }
}

/// What the difference of two styles of a node invalidates.
#[derive(Clone)]
enum StyleChange {
    None,
    /// The colors of what is there.
    Ink,
    Classes(Vec<InvalidationClass>),
}

/// What a change to one element restyles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum RestyleScope {
    /// The element, and its subtree only if the element's style changes.
    Element,
    /// The element and its descendants.
    Subtree,
    /// The element's parent and the parent's descendants, which hold the
    /// element's later siblings.
    Parent,
    /// The document: a `:has()` anchor can be any ancestor or preceding
    /// sibling.
    Document,
}

/// Each class, id, attribute name and state pseudo-class the adopted
/// selectors read, with the positions it occurs at. Built when a sheet is
/// adopted or removed, from the same selectors the matcher reads.
#[derive(Default)]
pub(crate) struct InvalidationIndex {
    classes: HashMap<String, Positions>,
    ids: HashMap<String, Positions>,
    /// Attribute names, lowercased as `set_attribute` stores them.
    attributes: HashMap<String, Positions>,
    states: [Positions; STATE_PSEUDO_CLASSES.len()],
}

/// The selectors that say what the scoping roots and limits of `scopes` are,
/// as they bear on an element in scope: each root and limit is the element
/// or an ancestor of it.
fn scope_selectors(scopes: &[StyleScope]) -> impl Iterator<Item = Selector> + '_ {
    let lists = scopes
        .iter()
        .flat_map(|scope| scope.start.iter().chain(&scope.end));
    lists.flat_map(|selector| {
        let mut ancestors = vec![(Combinator::Descendant, selector.subject.clone())];
        ancestors.extend(selector.ancestors.iter().cloned());
        let of_ancestor = Selector {
            subject: Compound {
                simple: vec![SimpleSelector::Universal],
            },
            ancestors,
            pseudo_element: None,
        };
        [selector.clone(), of_ancestor]
    })
}

/// The properties no other property's fields are a strict subset of. A
/// shorthand (`border-top`, say) is left out: its longhands account for
/// every change it would, with their own invalidation classes.
pub(crate) fn longhand_properties() -> &'static [StyleProperty] {
    static LONGHANDS: std::sync::OnceLock<Vec<StyleProperty>> = std::sync::OnceLock::new();
    LONGHANDS.get_or_init(|| {
        let all: Vec<(StyleProperty, CanonicalStyleFields)> = (1u16..)
            .map_while(StyleProperty::from_u16)
            .map(|property| (property, CanonicalStyleFields::for_property(property)))
            .collect();
        all.iter()
            // The part of `display` that says `-webkit-box` is no property
            // of its own.
            .filter(|(property, _)| *property != StyleProperty::WebkitBoxDisplay)
            .filter(|(_, fields)| {
                !all.iter().any(|(property, other)| {
                    *property != StyleProperty::WebkitBoxDisplay
                        && !other.is_empty()
                        && *other != *fields
                        && fields.union(*other) == *fields
                })
            })
            .map(|(property, _)| *property)
            .collect()
    })
}

fn class_tokens(value: Option<&str>) -> Vec<&str> {
    value
        .unwrap_or_default()
        .split(is_html_space)
        .filter(|token| !token.is_empty())
        .collect()
}

impl InvalidationIndex {
    fn add_selector(&mut self, selector: &Selector, subject: Position) {
        self.add_compound(&selector.subject, subject);
        let mut position = subject;
        for (combinator, compound) in &selector.ancestors {
            position = position.left_of(*combinator);
            self.add_compound(compound, position);
        }
    }

    fn add_compound(&mut self, compound: &Compound, position: Position) {
        for simple in &compound.simple {
            match simple {
                SimpleSelector::Id(id) => self.ids.entry(id.clone()).or_default().insert(position),
                SimpleSelector::Class(class) => self
                    .classes
                    .entry(class.clone())
                    .or_default()
                    .insert(position),
                SimpleSelector::Attribute(attribute) => self
                    .attributes
                    .entry(attribute.name.to_ascii_lowercase())
                    .or_default()
                    .insert(position),
                SimpleSelector::PseudoClass(pseudo) => match pseudo {
                    PseudoClass::Is(list) | PseudoClass::Where(list) | PseudoClass::Not(list) => {
                        for selector in list {
                            self.add_selector(selector, position);
                        }
                    }
                    // Whether an element matches the `of` list moves its
                    // later siblings' indices.
                    PseudoClass::NthChild { of, .. } => {
                        for selector in of.iter().flatten() {
                            self.add_selector(
                                selector,
                                position.left_of(Combinator::SubsequentSibling),
                            );
                        }
                    }
                    // Here it moves its earlier siblings' indices, which
                    // only the relational scope reaches.
                    PseudoClass::NthLastChild { of, .. } => {
                        for selector in of.iter().flatten() {
                            self.add_selector(selector, Position::Relational);
                        }
                    }
                    PseudoClass::Link => self
                        .attributes
                        .entry("href".to_owned())
                        .or_default()
                        .insert(position),
                    // An element takes the language of its nearest ancestor
                    // with a `lang`.
                    PseudoClass::Lang(_) => {
                        for name in ["lang", "xml:lang"] {
                            let positions = self.attributes.entry(name.to_owned()).or_default();
                            positions.insert(position);
                            positions.insert(position.left_of(Combinator::Descendant));
                        }
                    }
                    PseudoClass::Has(list) => {
                        for relative in list {
                            self.add_selector(&relative.selector, Position::Relational);
                        }
                    }
                    other => {
                        if let Some(bit) = state_bit(other) {
                            self.states[bit].insert(position);
                        }
                    }
                },
                SimpleSelector::Universal | SimpleSelector::Tag(_) => {}
            }
        }
    }

    /// The state bits some selector reads.
    fn state_mask(&self) -> u32 {
        self.states
            .iter()
            .enumerate()
            .filter(|(_, positions)| **positions != Positions::default())
            .fold(0, |mask, (bit, _)| mask | 1 << bit)
    }

    fn state_positions(&self, changed: u32) -> Positions {
        self.states
            .iter()
            .enumerate()
            .filter(|(bit, _)| changed & 1 << bit != 0)
            .fold(Positions::default(), |all, (_, positions)| {
                all.union(*positions)
            })
    }

    /// The positions of the features an attribute change touches: the
    /// attribute itself, and for `class` and `id` each token added or
    /// removed.
    fn attribute_positions(&self, name: &str, old: Option<&str>, new: Option<&str>) -> Positions {
        let mut positions = self.attributes.get(name).copied().unwrap_or_default();
        let lookup =
            |map: &HashMap<String, Positions>, key: &str| map.get(key).copied().unwrap_or_default();
        match name {
            "class" => {
                let (old, new) = (class_tokens(old), class_tokens(new));
                for token in old
                    .iter()
                    .filter(|token| !new.contains(token))
                    .chain(new.iter().filter(|token| !old.contains(token)))
                {
                    positions = positions.union(lookup(&self.classes, token));
                }
            }
            "id" if old != new => {
                for id in [old, new].into_iter().flatten() {
                    positions = positions.union(lookup(&self.ids, id));
                }
            }
            _ => {}
        }
        positions
    }
}

/// The adopted sheets and their derived buckets.
#[derive(Default)]
pub(crate) struct RuleSet {
    reuse: reuse::Reuse,
    pub(crate) sheets: Vec<AdoptedSheet>,
    /// How many of the first sheets are the document's base sheets.
    pub(crate) base_count: usize,
    /// Whether the browser's defaults outside its sheet apply.
    pub(crate) browser_defaults: bool,
    /// Whether controls have a `BrowserControl` from an earlier update.
    pub(crate) browser_controls: bool,
    next_id: u64,
    /// Per sheet, the origin-wide rank of each of its layers.
    pub(crate) layer_ranks: Vec<Vec<u32>>,
    /// Distinct layers per origin: user agent, author.
    layer_counts: [u32; 2],
    buckets: buckets::Index,
    pub(crate) flags: RuleFlags,
    /// What the selectors read of an element's siblings.
    pub(crate) siblings: SiblingRules,
    index: InvalidationIndex,
    /// The state bits some selector reads.
    state_mask: u32,
    /// Per slot, the state bits the element's style was last resolved with.
    state_cache: Vec<Option<u32>>,
    /// Restyles queued for the next `update()`.
    pending: PendingRestyles,
    /// The slots selector restyles resolved, while a test records them.
    restyle_log: Option<Vec<u32>>,
    /// Each distinct stack of media query lists the rules use, and whether
    /// it matched when last evaluated.
    media_table: Vec<(Vec<MediaQueryListData>, bool)>,
    /// The `@container` conditions the rules use, and their answers.
    pub(crate) containers: ContainerTable,
    /// The `@property` registration of each custom property.
    pub(crate) registered: BTreeMap<String, PropertyRegistration>,
    /// The pseudo-elements some rule styles.
    pseudo_elements: Vec<PseudoElement>,
    /// Whether some rule is inside `@starting-style`.
    starting_styles: bool,
}

/// The layers of an origin, each with its sublayers in order.
#[derive(Default)]
struct LayerTree {
    children: Vec<(String, LayerTree)>,
}

impl LayerTree {
    fn declare(&mut self, name: &str) {
        let (first, rest) = match name.split_once('.') {
            Some((first, rest)) => (first, Some(rest)),
            None => (name, None),
        };
        let index = match self.children.iter().position(|(child, _)| child == first) {
            Some(index) => index,
            None => {
                self.children.push((first.to_owned(), LayerTree::default()));
                self.children.len() - 1
            }
        };
        if let Some(rest) = rest {
            self.children[index].1.declare(rest);
        }
    }

    /// Number the layers below this one, sublayers first.
    fn rank(&self, prefix: &str, ranks: &mut HashMap<String, u32>) {
        for (name, tree) in &self.children {
            let full = format!("{prefix}{name}");
            tree.rank(&format!("{full}."), ranks);
            ranks.insert(full, ranks.len() as u32);
        }
    }
}

/// An anonymous layer is one of its own in each sheet, so its name, U+0000
/// and a number, gets the sheet's id.
fn own_layer_name(name: &str, sheet: u64) -> String {
    name.replace('\0', &format!("\0{sheet}:"))
}

/// Where a change can alter which rules match.
pub(crate) enum SelectorChange<'a> {
    /// An attribute of an element, with its old and new values.
    Attribute {
        node: NodeId,
        name: &'a str,
        old: Option<&'a str>,
        new: Option<&'a str>,
    },
    /// The children of `parent`. `placed` came to its place there and has no
    /// style for it yet; `moved` came from another place among them. `left`
    /// is where a child was that went or moved.
    Children {
        parent: NodeId,
        placed: Option<NodeId>,
        moved: Option<NodeId>,
        left: Option<SiblingGap>,
    },
}

/// What several edits of children change for selectors, restyled once when
/// the last one is done.
#[derive(Default)]
pub(crate) struct ChildEdits {
    /// Nodes to restyle with their descendants.
    subtrees: Vec<NodeId>,
    /// Children that came to their place.
    placed: Vec<NodeId>,
    /// The places that changed, by parent.
    marks: Vec<(NodeId, PlaceMarks)>,
    /// Elements around the edits that a `:has()` is asked of.
    anchors: Vec<(NodeId, RestyleScope)>,
    parents: HashMap<NodeId, usize>,
}

impl ChildEdits {
    fn marks_of(&mut self, parent: NodeId) -> &mut PlaceMarks {
        let index = *self.parents.entry(parent).or_insert(self.marks.len());
        if index == self.marks.len() {
            self.marks.push((parent, PlaceMarks::default()));
        }
        &mut self.marks[index].1
    }
}

pub(crate) fn origin_index(origin: CascadeOrigin) -> usize {
    match origin {
        CascadeOrigin::UserAgent => 0,
        CascadeOrigin::Author => 1,
    }
}

fn unsupported_pseudo_class(selector: &Selector) -> Option<&'static str> {
    let compounds =
        std::iter::once(&selector.subject).chain(selector.ancestors.iter().map(|(_, c)| c));
    for simple in compounds.flat_map(|compound| compound.simple.iter()) {
        if let SimpleSelector::PseudoClass(pseudo) = simple {
            let found = match pseudo {
                PseudoClass::Is(list) | PseudoClass::Where(list) | PseudoClass::Not(list) => {
                    list.iter().find_map(unsupported_pseudo_class)
                }
                PseudoClass::NthChild { of: Some(list), .. } => {
                    list.iter().find_map(unsupported_pseudo_class)
                }
                PseudoClass::Has(list) => list
                    .iter()
                    .find_map(|relative| unsupported_pseudo_class(&relative.selector)),
                _ => None,
            };
            if found.is_some() {
                return found;
            }
        }
    }
    None
}

/// Whether the selector reads its element's siblings, or any `:has()`.
fn reads_beyond_ancestors(selector: &Selector) -> bool {
    let mut flags = RuleFlags::default();
    add_flags(selector, &mut flags);
    flags.relational
        || flags.empty
        || flags.has_below
        || sibling_rules::holds_ancestors(selector)
        || sibling_rules::reads_place(selector)
}

fn add_flags(selector: &Selector, flags: &mut RuleFlags) {
    let left = selector.ancestors.iter().map(|(_, compound)| compound);
    for simple in left
        .chain([&selector.subject])
        .flat_map(|compound| &compound.simple)
    {
        let SimpleSelector::PseudoClass(pseudo) = simple else {
            continue;
        };
        match pseudo {
            PseudoClass::Has(list) => {
                for relative in list {
                    let below = matches!(
                        relative.combinator,
                        Combinator::Child | Combinator::Descendant
                    );
                    if below && !reads_beyond_ancestors(&relative.selector) {
                        flags.has_below = true;
                    } else {
                        flags.relational = true;
                    }
                    add_flags(&relative.selector, flags);
                }
            }
            PseudoClass::Is(list) | PseudoClass::Where(list) | PseudoClass::Not(list) => {
                for selector in list {
                    add_flags(selector, flags);
                }
            }
            PseudoClass::NthChild { of, .. } | PseudoClass::NthLastChild { of, .. } => {
                flags.counts_later_siblings |=
                    of.is_some() && matches!(pseudo, PseudoClass::NthLastChild { .. });
                for selector in of.iter().flatten() {
                    add_flags(selector, flags);
                }
            }
            PseudoClass::Empty => flags.empty = true,
            _ => {}
        }
    }
}

/// The bucket of a selector's rightmost compound: id, then class, then
/// local name; `None` for the universal bucket.
fn bucket_key(selector: &Selector) -> Option<(u8, &str)> {
    let simple = &selector.subject.simple;
    simple
        .iter()
        .find_map(|s| match s {
            SimpleSelector::Id(id) => Some((0, id.as_str())),
            _ => None,
        })
        .or_else(|| {
            simple.iter().find_map(|s| match s {
                SimpleSelector::Class(class) => Some((1, class.as_str())),
                _ => None,
            })
        })
        .or_else(|| {
            simple.iter().find_map(|s| match s {
                SimpleSelector::Tag(name) => Some((2, name.as_str())),
                _ => None,
            })
        })
}

/// Fold one declaration block into the cascade so far, and return the
/// fields it set. `revert` rolls a declaration back to `origin_base`, the
/// earlier origins, and `revert-layer` to `layer_base`, the earlier layers
/// of its origin. Fields neither holds keep the native source, which plays
/// the user-agent origin's part for engine defaults.
pub(crate) fn fold(
    declarations: &AuthoredStyleDeclarations,
    out: &mut AuthoredStyleDeclarations,
    origin_base: &AuthoredStyleDeclarations,
    layer_base: &AuthoredStyleDeclarations,
) -> Result<CanonicalStyleFields, EngineError> {
    let mut fields = CanonicalStyleFields::EMPTY;
    for contribution in declarations.contributions() {
        let result = match contribution.value() {
            StyleValue::Wide(CssWideKeyword::Revert) => {
                out.try_revert_to(contribution.property(), contribution.fields(), origin_base)
            }
            StyleValue::Wide(CssWideKeyword::RevertLayer) => {
                out.try_revert_to(contribution.property(), contribution.fields(), layer_base)
            }
            _ => out.try_apply_validated(contribution),
        };
        result.map_err(|_| EngineError::AllocationFailure)?;
        fields = fields.union(contribution.fields());
    }
    for declaration in declarations.custom() {
        let name = declaration.name().as_str();
        let result = match declaration.value().wide_keyword() {
            Some(CssWideKeyword::Revert) => out.try_revert_custom_to(name, origin_base),
            Some(CssWideKeyword::RevertLayer) => out.try_revert_custom_to(name, layer_base),
            _ => out.try_set_custom(declaration.clone()).map(|_| ()),
        };
        result.map_err(|_| EngineError::AllocationFailure)?;
    }
    Ok(fields)
}

fn compile_declarations(style: &Style) -> Result<AuthoredStyleDeclarations, StyleSheetError> {
    let mut block = Engine::canonical_declarations(style).map_err(|error| match error {
        EngineError::PropertyType { property } => StyleSheetError::PropertyType { property },
        other => StyleSheetError::Engine(other),
    })?;
    block.shrink_to_fit();
    Ok(block)
}

impl RuleSet {
    /// Whether some rule is for this pseudo-element.
    pub(crate) fn styles_pseudo_element(&self, pseudo: PseudoElement) -> bool {
        self.pseudo_elements.contains(&pseudo)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.sheets.is_empty()
    }

    pub(crate) fn compile(&mut self, sheet: &StyleSheet) -> Result<AdoptedSheet, StyleSheetError> {
        let mut rules = Vec::new();
        for rule in sheet.rules() {
            for selector in rule.selectors() {
                if let Some(name) = unsupported_pseudo_class(selector) {
                    return Err(StyleSheetError::UnsupportedPseudoClass(name));
                }
            }
            rules.push(CompiledRule {
                selectors: rule
                    .selectors()
                    .iter()
                    .map(|selector| (selector.clone(), selector.specificity()))
                    .collect(),
                normal: compile_declarations(rule.declarations())?,
                important: compile_declarations(rule.important())?,
                layer: rule
                    .layer()
                    .map(|name| sheet.layers().iter().position(|layer| layer == name))
                    .map(|index| index.expect("a pushed rule declares its layer")),
                media: rule.media().to_vec(),
                media_slot: None,
                containers: rule.containers().to_vec(),
                container_slots: Vec::new(),
                scopes: rule.scopes().to_vec(),
                starting_style: rule.is_starting_style(),
            });
        }
        let mut keyframes = Vec::new();
        for layered in sheet.keyframes() {
            keyframes.push(CompiledKeyframes {
                name: layered.rule.name().to_owned(),
                frames: layered
                    .rule
                    .frames()
                    .iter()
                    .map(|frame| Ok((frame.offsets.clone(), compile_declarations(&frame.style)?)))
                    .collect::<Result<_, StyleSheetError>>()?,
                layer: layered
                    .layer
                    .as_ref()
                    .and_then(|name| sheet.layers().iter().position(|layer| layer == name)),
                media: layered.media.clone(),
            });
        }
        self.next_id += 1;
        Ok(AdoptedSheet {
            font_faces: sheet
                .font_faces()
                .iter()
                .map(|face| {
                    let layer = face.layer.as_ref();
                    let layer = layer
                        .and_then(|name| sheet.layers().iter().position(|layer| layer == name));
                    crate::font_face_sheet::SheetFontFace::new(face, layer)
                })
                .collect(),
            counter_styles: crate::counter_style_sheets::rules_of(sheet),
            keyframes,
            id: StyleSheetId(self.next_id),
            origin: sheet.origin(),
            layers: sheet
                .layers()
                .iter()
                .map(|name| own_layer_name(name, self.next_id))
                .collect(),
            layer_order: sheet.layer_order().to_vec(),
            pages: sheet
                .pages()
                .iter()
                .map(|page| CompiledPage {
                    rule: page.rule.clone(),
                    layer: page
                        .layer
                        .as_ref()
                        .and_then(|name| sheet.layers().iter().position(|layer| layer == name)),
                    media: page.media.clone(),
                })
                .collect(),
            properties: sheet
                .properties()
                .iter()
                .map(|property| CompiledRegistration {
                    rule: property.rule.clone(),
                    layer: property
                        .layer
                        .as_ref()
                        .and_then(|name| sheet.layers().iter().position(|layer| layer == name)),
                    media: property.media.clone(),
                })
                .collect(),
            rules,
        })
    }

    /// The `@keyframes` rule a name stands for: the last one in cascade
    /// order whose media queries match.
    pub(crate) fn keyframes(&self, name: &str, media: &MediaValues) -> Option<&CompiledKeyframes> {
        let mut found: Option<((usize, u32), &CompiledKeyframes)> = None;
        for (index, sheet) in self.sheets.iter().enumerate() {
            for rule in &sheet.keyframes {
                if rule.name != name || !rule.media.iter().all(|list| list.matches(media)) {
                    continue;
                }
                let rank = (
                    origin_index(sheet.origin),
                    rule.layer
                        .map_or(u32::MAX, |layer| self.layer_ranks[index][layer]),
                );
                if found.as_ref().is_none_or(|(best, _)| rank >= *best) {
                    found = Some((rank, rule));
                }
            }
        }
        found.map(|(_, rule)| rule)
    }

    /// The `@page` rules whose media queries match, by origin, layer and
    /// order. `media` must be the values that the layers are ranked for.
    pub(crate) fn page_rules(&self, media: &MediaValues) -> Vec<PageRule> {
        let mut found = Vec::new();
        for (index, sheet) in self.sheets.iter().enumerate() {
            for page in &sheet.pages {
                if page.media.iter().all(|list| list.matches(media)) {
                    let rank = (
                        origin_index(sheet.origin),
                        page.layer
                            .map_or(u32::MAX, |layer| self.layer_ranks[index][layer]),
                    );
                    found.push((rank, page.rule.clone()));
                }
            }
        }
        found.sort_by_key(|(rank, _)| *rank);
        found.into_iter().map(|(_, rule)| rule).collect()
    }

    /// Whether some adopted selector reads a state.
    pub(crate) fn reads_states(&self) -> bool {
        self.state_mask != 0
    }

    /// Record a slot's state bits and return those recorded before.
    fn cache_state(&mut self, index: u32, bits: u32) -> Option<u32> {
        let index = index as usize;
        if self.state_cache.len() <= index {
            self.state_cache.resize(index + 1, None);
        }
        self.state_cache[index].replace(bits)
    }

    /// How many restyles wait for the next update.
    pub(crate) fn pending_count(&self) -> usize {
        self.pending.len()
    }

    /// The slot's element is new, or new at its place: its state did not
    /// change there.
    pub(crate) fn forget_state(&mut self, index: u32) {
        if let Some(state) = self.state_cache.get_mut(index as usize) {
            *state = None;
        }
    }

    /// Recompute layer ranks, buckets, flags and media results from the
    /// adopted sheets.
    pub(crate) fn rebuild(&mut self, media: &MediaValues) {
        let mut table: Vec<(Vec<MediaQueryListData>, bool)> = Vec::new();
        for sheet in &mut self.sheets {
            for rule in &mut sheet.rules {
                rule.media_slot = (!rule.media.is_empty()).then(|| {
                    let slot = match table.iter().position(|(lists, _)| *lists == rule.media) {
                        Some(slot) => slot,
                        None => {
                            let matches = rule.media.iter().all(|list| list.matches(media));
                            table.push((rule.media.clone(), matches));
                            table.len() - 1
                        }
                    };
                    slot as u32
                });
            }
        }
        self.media_table = table;
        let mut queries: Vec<ContainerQuery> = Vec::new();
        for rule in self.sheets.iter_mut().flat_map(|sheet| &mut sheet.rules) {
            rule.container_slots.clear();
            for query in &rule.containers {
                let slot = queries.iter().position(|other| other == query);
                rule.container_slots
                    .push(slot.unwrap_or(queries.len()) as u32);
                if slot.is_none() {
                    queries.push(query.clone());
                }
            }
        }
        self.containers.set_queries(queries);
        self.rank_layers(media);
        self.register_properties(media);
        self.starting_styles = self
            .sheets
            .iter()
            .flat_map(|sheet| &sheet.rules)
            .any(|rule| rule.starting_style);
        self.pseudo_elements.clear();
        let selectors = self
            .sheets
            .iter()
            .flat_map(|sheet| &sheet.rules)
            .flat_map(|rule| &rule.selectors);
        for pseudo in selectors.filter_map(|(selector, _)| selector.pseudo_element) {
            if !self.pseudo_elements.contains(&pseudo) {
                self.pseudo_elements.push(pseudo);
            }
        }
        self.buckets = buckets::Index::default();
        self.flags = RuleFlags::default();
        self.siblings = SiblingRules::default();
        self.index = InvalidationIndex::default();
        self.state_cache.clear();
        self.pending.clear();
        for (sheet_index, sheet) in self.sheets.iter().enumerate() {
            for (rule_index, rule) in sheet.rules.iter().enumerate() {
                for selector in scope_selectors(&rule.scopes) {
                    add_flags(&selector, &mut self.flags);
                    self.siblings.add(&selector);
                    self.index.add_selector(&selector, Position::Subject);
                }
                for (selector_index, (selector, _)) in rule.selectors.iter().enumerate() {
                    add_flags(selector, &mut self.flags);
                    self.siblings.add(selector);
                    self.index.add_selector(selector, Position::Subject);
                    let reference = RuleRef {
                        sheet: sheet_index as u32,
                        rule: rule_index as u32,
                        selector: selector_index as u32,
                    };
                    self.buckets.add(selector, reference);
                }
            }
        }
        self.state_mask = self.index.state_mask();
    }

    /// Whether anything but `@keyframes` and `@font-face` is under `@media`.
    fn reads_media(&self) -> bool {
        !self.media_table.is_empty()
            || self.sheets.iter().any(|sheet| {
                sheet.layer_order.iter().any(|(_, media)| !media.is_empty())
                    || sheet.properties.iter().any(|one| !one.media.is_empty())
                    || (sheet.counter_styles.iter()).any(|one| !one.media.is_empty())
            })
    }

    /// Evaluate every media query list stack again. Whether any result
    /// changed.
    fn evaluate_media(&mut self, media: &MediaValues) -> bool {
        let mut flipped = false;
        for (lists, matches) in &mut self.media_table {
            let now = lists.iter().all(|list| list.matches(media));
            flipped |= now != *matches;
            *matches = now;
        }
        let ranks = std::mem::take(&mut self.layer_ranks);
        self.rank_layers(media);
        let registered = std::mem::take(&mut self.registered);
        self.register_properties(media);
        flipped || ranks != self.layer_ranks || registered != self.registered
    }

    /// The order of each origin's layers (CSS Cascade 5, 6.4.4): a layer
    /// ranks where it is first declared among the layers of its parent, and
    /// a layer's own rules rank above those of its sublayers. A declaration
    /// whose media queries don't match does not count.
    fn rank_layers(&mut self, media: &MediaValues) {
        let mut trees = [LayerTree::default(), LayerTree::default()];
        for sheet in &self.sheets {
            let tree = &mut trees[origin_index(sheet.origin)];
            for (layer, under) in &sheet.layer_order {
                if under.iter().all(|list| list.matches(media)) {
                    tree.declare(&sheet.layers[*layer]);
                }
            }
        }
        let ranks = trees.map(|tree| {
            let mut ranks = HashMap::new();
            tree.rank("", &mut ranks);
            ranks
        });
        self.layer_ranks = self
            .sheets
            .iter()
            .map(|sheet| {
                let ranks = &ranks[origin_index(sheet.origin)];
                // A layer without a rank is declared nowhere that applies,
                // so none of its rules do.
                let rank = |name| ranks.get(name).copied().unwrap_or(0);
                sheet.layers.iter().map(rank).collect()
            })
            .collect();
        self.layer_counts = [ranks[0].len() as u32, ranks[1].len() as u32];
    }

    /// The last `@property` rule of each name, in cascade order.
    fn register_properties(&mut self, media: &MediaValues) {
        self.reuse.clear();
        let mut found: BTreeMap<&str, ((usize, u32), &PropertyRegistration)> = BTreeMap::new();
        for (index, sheet) in self.sheets.iter().enumerate() {
            for property in &sheet.properties {
                if !property.media.iter().all(|list| list.matches(media)) {
                    continue;
                }
                let layer = property.layer;
                let rank = (
                    origin_index(sheet.origin),
                    layer.map_or(u32::MAX, |layer| self.layer_ranks[index][layer]),
                );
                let name = property.rule.name.as_str();
                if found.get(name).is_none_or(|(best, _)| rank >= *best) {
                    found.insert(name, (rank, &property.rule));
                }
            }
        }
        self.registered = found
            .into_iter()
            .map(|(name, (_, rule))| (name.to_owned(), rule.clone()))
            .collect();
    }

    /// Whether the rule's media queries match, or it has none.
    fn media_applies(&self, rule: &CompiledRule) -> bool {
        rule.media_slot
            .is_none_or(|slot| self.media_table[slot as usize].1)
    }

    /// Normal layered rules rank below unlayered ones, in layer order;
    /// `!important` reverses that order.
    fn layer_rank(&self, sheet: u32, rule: &CompiledRule, important: bool) -> u32 {
        let count = self.layer_counts[origin_index(self.sheets[sheet as usize].origin)];
        match (rule.layer, important) {
            (Some(layer), false) => self.layer_ranks[sheet as usize][layer],
            (None, false) => count,
            (Some(layer), true) => count - self.layer_ranks[sheet as usize][layer],
            (None, true) => 0,
        }
    }
}

/// A matched rule and the specificity of its most specific matching
/// selector.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Matched {
    sheet: u32,
    rule: u32,
    specificity: Specificity,
    /// How far the scoping root is, which that selector matched under;
    /// `u32::MAX` outside `@scope`. Nearer wins after specificity (CSS
    /// Cascade 6, section 2.6).
    proximity: u32,
}

/// An element's parsed `style` attribute.
#[derive(Debug, Clone, Default)]
pub(crate) struct StyleAttribute {
    normal: AuthoredStyleDeclarations,
    important: AuthoredStyleDeclarations,
    dropped: Vec<DroppedDeclaration>,
    /// A setter took declarations out, so the attribute's text says more than
    /// what applies. Assigning the same text again is then a change.
    rewritten: bool,
}

impl StyleAttribute {
    fn parse(
        text: &str,
        values: &mut div_style::SharedDeclarationValues,
    ) -> Result<Self, EngineError> {
        let parsed = div_style::parse_style_attribute(text);
        let mut attribute = StyleAttribute {
            dropped: parsed.dropped,
            ..StyleAttribute::default()
        };
        for declaration in parsed.declarations {
            if !crate::custom_properties::is_cascade_value(&declaration.value)
                && !values.repeats(declaration.property, &declaration.value)
                && !div_style::value_matches_property(declaration.property, &declaration.value)
            {
                return Err(EngineError::PropertyType {
                    property: declaration.property,
                });
            }
            let target = if declaration.important {
                &mut attribute.important
            } else {
                &mut attribute.normal
            };
            values
                .try_add(target, declaration.property, declaration.value)
                .map_err(|_| EngineError::AllocationFailure)?;
        }
        for declaration in parsed.custom {
            let target = if declaration.important {
                &mut attribute.important
            } else {
                &mut attribute.normal
            };
            target
                .try_set_custom(declaration.declaration)
                .map_err(|_| EngineError::AllocationFailure)?;
        }
        attribute.normal.shrink_to_fit();
        attribute.important.shrink_to_fit();
        Ok(attribute)
    }

    /// Take the declarations of `properties` and `custom` out, of either
    /// importance. Returns whether there were any.
    fn remove(&mut self, properties: &[StyleProperty], custom: &[&str]) -> bool {
        let mut removed = false;
        for block in [&mut self.normal, &mut self.important] {
            for &property in properties {
                removed |= block.remove(property);
            }
            for name in custom {
                removed |= block.remove_custom(name);
            }
        }
        self.rewritten |= removed;
        removed
    }
}

/// The element's own declarations and its `style` attribute's, as they were
/// before [`Engine::replace_inline_block`].
pub(crate) struct PreviousInlineBlock {
    authored: StoredDeclarations,
    attribute: Option<Option<Arc<StyleAttribute>>>,
}

/// An element's cascaded declarations, and the fields `!important`
/// declarations own, which animations must not override.
pub(crate) struct Cascaded<'a> {
    pub(crate) declarations: Cow<'a, AuthoredStyleDeclarations>,
    pub(crate) important: CanonicalStyleFields,
    /// Whether an author sets this control's background or border.
    pub(crate) author_frame: bool,
}

impl Engine {
    /// Adopt a sheet. Its rules apply after the sheets adopted before it of
    /// the same origin, and the document is restyled. On error nothing
    /// changes.
    pub fn adopt_style_sheet(
        &mut self,
        sheet: &StyleSheet,
    ) -> Result<StyleSheetId, StyleSheetError> {
        let adopted = self.rule_set.compile(sheet)?;
        let id = adopted.id;
        self.rule_set
            .sheets
            .try_reserve(1)
            .map_err(|_| EngineError::AllocationFailure)?;
        self.rule_set.sheets.push(adopted);
        let media = self.media_values();
        self.rule_set.rebuild(&media);
        self.sync_counter_styles();
        if let Err(error) = self
            .sync_font_faces()
            .and_then(|()| self.restyle_document_for_rules())
        {
            let failed = self.rule_set.sheets.pop();
            self.rule_set.rebuild(&media);
            self.sync_counter_styles();
            self.release_font_faces(&failed.map_or_else(Vec::new, |sheet| sheet.font_faces))?;
            return Err(error.into());
        }
        Ok(id)
    }

    /// Remove an adopted sheet and restyle the document.
    pub fn remove_style_sheet(&mut self, id: StyleSheetId) -> Result<(), StyleSheetError> {
        let position = self
            .rule_set
            .sheets
            .iter()
            .position(|sheet| sheet.id == id)
            .ok_or(StyleSheetError::UnknownSheet)?;
        let removed = self.rule_set.sheets.remove(position);
        let media = self.media_values();
        self.rule_set.rebuild(&media);
        if let Err(error) = self.restyle_document_for_rules() {
            self.rule_set.sheets.insert(position, removed);
            self.rule_set.rebuild(&media);
            return Err(error.into());
        }
        self.sync_counter_styles();
        self.release_font_faces(&removed.font_faces)?;
        Ok(())
    }

    /// Set a presentational hint, a declaration that ranks in the author
    /// origin below every author rule, as an SVG presentation attribute
    /// does.
    #[doc(hidden)]
    pub fn set_presentational_hint(
        &mut self,
        handle: NodeHandle,
        property: StyleProperty,
        value: StyleValue,
    ) -> Result<(), EngineError> {
        let node = self.resolve(handle)?;
        if !div_style::value_matches_property(property, &value) {
            return Err(EngineError::PropertyType { property });
        }
        let mut candidate = self.slots[handle.index as usize]
            .presentational_hints
            .editable();
        if !candidate
            .try_set_validated(property, value)
            .map_err(|_| EngineError::AllocationFailure)?
        {
            return Ok(());
        }
        self.replace_presentational_hints(handle, node, candidate)
    }

    /// Remove a presentational hint. Returns false if none was set.
    #[doc(hidden)]
    pub fn remove_presentational_hint(
        &mut self,
        handle: NodeHandle,
        property: StyleProperty,
    ) -> Result<bool, EngineError> {
        let node = self.resolve(handle)?;
        let mut candidate = self.slots[handle.index as usize]
            .presentational_hints
            .editable();
        if !candidate.remove(property) {
            return Ok(false);
        }
        self.replace_presentational_hints(handle, node, candidate)?;
        Ok(true)
    }

    /// [`Engine::set_presentational_hint`] for a parsed attribute, whose value
    /// may also be a CSS-wide keyword or have a `var()`.
    pub(crate) fn set_attribute_hint(
        &mut self,
        handle: NodeHandle,
        property: StyleProperty,
        value: StyleValue,
    ) -> Result<(), EngineError> {
        if !crate::custom_properties::is_cascade_value(&value) {
            return self.set_presentational_hint(handle, property, value);
        }
        let node = self.resolve(handle)?;
        let mut candidate = self.slots[handle.index as usize]
            .presentational_hints
            .editable();
        if !candidate
            .try_set_validated(property, value)
            .map_err(|_| EngineError::AllocationFailure)?
        {
            return Ok(());
        }
        self.replace_presentational_hints(handle, node, candidate)
    }

    fn replace_presentational_hints(
        &mut self,
        handle: NodeHandle,
        node: NodeId,
        candidate: AuthoredStyleDeclarations,
    ) -> Result<(), EngineError> {
        let previous = std::mem::replace(
            &mut self.slots[handle.index as usize].presentational_hints,
            self.rule_set.reuse.store(candidate),
        );
        if let Err(error) = self.publish_native_cascade(node) {
            self.slots[handle.index as usize].presentational_hints = previous;
            return Err(error);
        }
        self.dirty.hit_test = true;
        self.mark_dirty(InvalidationClass::Subtree);
        Ok(())
    }

    /// Parse and apply the element's `style` attribute, or clear it with
    /// `None`. Declarations Div cannot use are dropped, as Chromium drops
    /// them, and kept for [`Engine::dropped_style_declarations`].
    pub(crate) fn sync_style_attribute(
        &mut self,
        handle: NodeHandle,
        node: NodeId,
        value: Option<&str>,
    ) -> Result<(), EngineError> {
        let candidate = value
            .map(|text| self.rule_set.reuse.attribute(text))
            .transpose()?;
        let previous = std::mem::replace(
            &mut self.slots[handle.index as usize].style_attribute,
            candidate,
        );
        if previous.is_none() && self.slots[handle.index as usize].style_attribute.is_none() {
            return Ok(());
        }
        if let Err(error) = self.publish_native_cascade(node) {
            self.slots[handle.index as usize].style_attribute = previous;
            return Err(error);
        }
        self.dirty.hit_test = true;
        self.mark_dirty(InvalidationClass::Subtree);
        Ok(())
    }

    /// The `style` attribute without the declarations of `properties` and
    /// `custom`, or `None` if it has none of them. `setProperty` and
    /// `removeProperty` edit the block the attribute was parsed into: a new
    /// value replaces an `!important` one too.
    pub(crate) fn style_attribute_without(
        &self,
        handle: NodeHandle,
        properties: &[StyleProperty],
        custom: &[&str],
    ) -> Option<Arc<StyleAttribute>> {
        let attribute = self.slots[handle.index as usize].style_attribute.as_ref()?;
        let mut candidate = attribute.clone();
        Arc::make_mut(&mut candidate)
            .remove(properties, custom)
            .then_some(candidate)
    }

    /// Store the element's own declarations and, if a write edited it, its
    /// `style` attribute's.
    pub(crate) fn replace_inline_block(
        &mut self,
        handle: NodeHandle,
        authored: AuthoredStyleDeclarations,
        attribute: Option<Arc<StyleAttribute>>,
    ) -> PreviousInlineBlock {
        let authored = self.rule_set.reuse.store(authored);
        let slot = &mut self.slots[handle.index as usize];
        PreviousInlineBlock {
            authored: std::mem::replace(&mut slot.authored, authored),
            attribute: attribute.map(|edited| slot.style_attribute.replace(edited)),
        }
    }

    pub(crate) fn restore_inline_block(
        &mut self,
        handle: NodeHandle,
        previous: PreviousInlineBlock,
    ) {
        let slot = &mut self.slots[handle.index as usize];
        slot.authored = previous.authored;
        if let Some(attribute) = previous.attribute {
            slot.style_attribute = attribute;
        }
    }

    /// Whether setters took declarations out of the `style` attribute since
    /// its text was assigned.
    pub(crate) fn style_attribute_is_rewritten(&self, handle: NodeHandle) -> bool {
        self.slots[handle.index as usize]
            .style_attribute
            .as_ref()
            .is_some_and(|attribute| attribute.rewritten)
    }

    /// The declarations the element's `style` attribute dropped, in source
    /// order, each with the reason. Chromium drops the same declarations
    /// silently, except where Div lacks a property or value Chromium has.
    pub fn dropped_style_declarations(
        &self,
        handle: NodeHandle,
    ) -> Result<&[DroppedDeclaration], EngineError> {
        self.resolve(handle)?;
        Ok(self.slots[handle.index as usize]
            .style_attribute
            .as_ref()
            .map_or(&[], |attribute| &attribute.dropped))
    }

    pub(crate) fn restyle_document_for_rules(&mut self) -> Result<(), EngineError> {
        self.state_restyle = StateRestyle::Settled;
        self.publish_native_cascade(self.document.root())?;
        self.note_css_keyframes_change();
        self.dirty.hit_test = true;
        self.mark_dirty(InvalidationClass::Subtree);
        Ok(())
    }

    /// Restyle what a change to an attribute or to children can affect.
    /// Nothing happens without adopted sheets.
    pub(crate) fn restyle_for_selectors(
        &mut self,
        change: SelectorChange,
    ) -> Result<(), EngineError> {
        if self.rule_set.is_empty() {
            return Ok(());
        }
        // A wait covers the whole tree, so also what `:has()` asks of it.
        let (SelectorChange::Attribute { node, .. }
        | SelectorChange::Children { parent: node, .. }) = change;
        if self.styles_wait(node) {
            return Ok(());
        }
        match change {
            SelectorChange::Attribute { node, name, .. } if self.is_html_hint(node, name) => {
                self.publish_native_cascade(node)?;
                self.dirty.hit_test = true;
                self.mark_dirty(InvalidationClass::Subtree);
                Ok(())
            }
            SelectorChange::Attribute {
                node,
                name,
                old,
                new,
            } => {
                let positions = self.rule_set.index.attribute_positions(name, old, new);
                let mut candidates = Vec::new();
                self.add_candidates(node, positions, &mut candidates);
                if candidates.is_empty() {
                    return Ok(());
                }
                self.restyle_scoped(candidates)?;
                self.note_backdrop_changes()
            }
            SelectorChange::Children {
                parent,
                placed,
                moved,
                left,
            } => {
                let mut edits = self.child_edits.take();
                let waits = edits.is_some();
                self.note_child_edit(edits.get_or_insert_default(), parent, placed, moved, left);
                if waits {
                    self.child_edits = edits;
                    return Ok(());
                }
                self.restyle_child_edits(edits.unwrap_or_default())
            }
        }
    }

    /// What a change of a feature of `node` restyles, which selectors read
    /// at `positions`.
    fn add_candidates(
        &self,
        node: NodeId,
        mut positions: Positions,
        candidates: &mut Vec<(NodeId, RestyleScope)>,
    ) {
        let flags = &self.rule_set.flags;
        if positions.contains(Position::Relational)
            && !flags.relational
            && !flags.counts_later_siblings
        {
            self.has_anchors(node, candidates);
            positions = positions.without(Position::Relational);
        }
        candidates.extend(positions.scope().map(|scope| (node, scope)));
    }

    fn note_child_edit(
        &self,
        edits: &mut ChildEdits,
        parent: NodeId,
        placed: Option<NodeId>,
        moved: Option<NodeId>,
        left: Option<SiblingGap>,
    ) {
        let flags = &self.rule_set.flags;
        edits.placed.extend(placed);
        // A child that alone fills its parent, or the last one that went,
        // changes whether the parent matches `:empty`.
        let emptiness = flags.empty && self.is_empty_without(parent, placed.or(moved));
        if !flags.relational {
            self.has_anchors(parent, &mut edits.anchors);
        }
        let subtree = if flags.relational {
            Some(self.document.root())
        } else if emptiness {
            // `:empty + p` reads the parent from its sibling.
            let above = self.document.node(parent).parent;
            let read = self.rule_set.siblings.empty_is_read_by_siblings;
            Some(if read && !above.is_none() {
                above
            } else {
                parent
            })
        } else {
            None
        };
        if let Some(root) = subtree.filter(|root| !edits.subtrees.contains(root)) {
            edits.subtrees.push(root);
        }
        let fills = placed.or(moved).and_then(|node| self.sibling_gap(node));
        if left.is_some() || fills.is_some() {
            let moved = moved
                .filter(|_| fills.is_some())
                .and_then(|node| self.node_slots.get(&node))
                .map(|index| self.handle_for_slot(*index));
            let marks = edits.marks_of(parent);
            left.iter()
                .chain(&fills)
                .for_each(|gap| marks.note_gap(gap));
            if let Some(moved) = moved {
                marks.note_moved(moved);
            }
        }
    }

    /// Whether `parent` has no children but `child` and empty text.
    fn is_empty_without(&self, parent: NodeId, child: Option<NodeId>) -> bool {
        self.document
            .children(parent)
            .filter(|node| Some(*node) != child)
            .all(|node| {
                let node = self.document.node(node);
                node.pseudo_kind.is_some()
                    || node.tag == ElementTag::Text
                        && node.text.as_deref().is_none_or(str::is_empty)
            })
    }

    /// Run several edits of children and restyle once after the last. No
    /// code of the app runs in between, so no style is read too early.
    pub(crate) fn edit_children(
        &mut self,
        edit: impl FnOnce(&mut Self) -> Result<(), EngineError>,
    ) -> Result<(), EngineError> {
        debug_assert!(self.child_edits.is_none(), "one group of edits at a time");
        self.child_edits = Some(ChildEdits::default());
        let edited = edit(self);
        let edits = self.child_edits.take().unwrap_or_default();
        self.restyle_child_edits(edits)?;
        edited
    }

    fn restyle_child_edits(&mut self, edits: ChildEdits) -> Result<(), EngineError> {
        let ChildEdits {
            mut subtrees,
            mut placed,
            marks,
            parents: _,
            anchors,
        } = edits;
        // A node that several edits placed, or that a later one removed.
        subtrees.retain(|node| self.node_slots.contains_key(node));
        let mut seen = HashSet::new();
        placed.retain(|node| self.node_slots.contains_key(node) && seen.insert(*node));
        // The marks and anchors cover what depends on the placed nodes.
        if self.rule_set.state_mask != 0 {
            let mut stack = placed.clone();
            while let Some(node) = stack.pop() {
                if let Some(index) = self.node_slots.get(&node) {
                    self.rule_set.forget_state(*index);
                }
                stack.extend(self.document.children(node));
            }
        }
        if subtrees.contains(&self.document.root()) {
            self.restyle_document_for_rules()?;
            // What is left is in detached trees.
            subtrees = vec![self.document.root()];
        }
        let above: HashSet<NodeId> = subtrees.iter().copied().collect();
        let document_is_done = above.contains(&self.document.root());
        let mut roots: Vec<NodeId> = Vec::new();
        if !document_is_done {
            let inner = |root: &NodeId| !self.strictly_within_any(*root, &above);
            roots.extend(subtrees.iter().copied().filter(inner));
        }
        placed.retain(|node| !self.within_any(*node, &above));
        roots.append(&mut placed);
        if !roots.is_empty() {
            let updates = self.prepare_native_cascade_roots(&roots)?;
            self.publish_prepared_native_cascade(updates);
            self.dirty.hit_test = true;
            self.mark_dirty(InvalidationClass::Subtree);
        }
        let done: HashSet<NodeId> = above.into_iter().chain(roots).collect();
        let mut candidates = anchors;
        candidates.retain(|(node, _)| self.node_slots.contains_key(node));
        for (parent, marks) in &marks {
            if self.node_slots.contains_key(parent) && !self.within_any(*parent, &done) {
                self.siblings_to_restyle(*parent, marks, &mut candidates);
            }
        }
        candidates.retain(|(node, scope)| {
            *scope == RestyleScope::Parent || !self.within_any(*node, &done)
        });
        self.restyle_scoped(candidates)
    }

    /// The marker attributes the engine writes on elements for its own state.
    /// Chromium has none of them, so [`Engine::attributes`] leaves them out;
    /// `get_attribute` and selectors still see them. Every `data-divui-`
    /// name that `write_engine_attribute` writes must be listed here.
    pub(crate) const ENGINE_MARKER_ATTRIBUTES: [&'static str; 5] = [
        "data-divui-focused",
        "data-divui-selection-anchor",
        "data-divui-selection-focus",
        "data-divui-composition-start",
        "data-divui-composition-end",
    ];

    /// Write an attribute the engine keeps itself: a control's `value`, the
    /// `open` and `selected` it reflects, and its `data-divui-` markers.
    /// `None` removes it. Rules that read the attribute restyle at the next
    /// `update()`.
    pub(crate) fn write_engine_attribute(&mut self, node: NodeId, name: &str, value: Option<&str>) {
        debug_assert!(
            !name.starts_with("data-divui-") || Self::ENGINE_MARKER_ATTRIBUTES.contains(&name),
            "engine marker {name} is missing from ENGINE_MARKER_ATTRIBUTES"
        );
        let old = match value {
            Some(value) => {
                let old = self.document.attribute(node, name).map(str::to_owned);
                if old.as_deref() == Some(value) {
                    return;
                }
                self.document.set_attribute(node, name, value);
                old
            }
            None => match self.document.node_mut(node).attributes.remove(name) {
                Some(old) => Some(old),
                None => return,
            },
        };
        if self.rule_set.is_empty() {
            return;
        }
        let scope = self
            .rule_set
            .index
            .attribute_positions(name, old.as_deref(), value)
            .scope();
        if let Some(scope) = scope {
            self.rule_set.pending.push((node, scope));
            self.state_restyle = StateRestyle::Any;
            self.dirty.ink = true;
        }
    }

    /// What media queries are evaluated against: the viewport in CSS pixels,
    /// the device scale factor, the color scheme and the reduced-motion
    /// preference, and whether the platform reports a desktop mouse.
    pub(crate) fn media_values(&self) -> MediaValues {
        let (width, height) = self.printing.unwrap_or(self.viewport.logical_size());
        let mut values = MediaValues::screen(width, height, self.viewport.device_scale_factor());
        values.print = self.printing.is_some();
        values.color_scheme = self.used_color_scheme();
        values.contrast = self.contrast;
        values.reduced_transparency = self.reduced_transparency;
        if let Some(forced) = self.user_palette() {
            values.forced_colors = true;
            values.contrast = forced.contrast();
        }
        values.reduced_motion = self.reduced_motion;
        if !self.document.mouse_available() {
            values.hover = HoverCapability::None;
            values.pointer = PointerAccuracy::None;
            values.any_hover = false;
            values.any_hover_none = true;
            values.any_pointer_fine = false;
            values.any_pointer_none = true;
        }
        values
    }

    /// An input of media queries changed. If any rule's result flipped, the
    /// document restyles at the next `update()`.
    pub(crate) fn note_media_change(&mut self) {
        // It fails only if memory runs out while styles are computed, which
        // the next update does again.
        let _ = self.sync_font_faces();
        if self
            .rule_set
            .sheets
            .iter()
            .any(|sheet| sheet.keyframes.iter().any(|rule| !rule.media.is_empty()))
        {
            self.note_css_keyframes_change();
            self.dirty.compositing = true;
            self.dirty_generations.compositing += 1;
        }
        if !self.rule_set.reads_media() {
            return;
        }
        let media = self.media_values();
        let flipped = self.rule_set.evaluate_media(&media);
        self.sync_counter_styles();
        if flipped {
            let root = self.document.root();
            self.rule_set.pending.push((root, RestyleScope::Document));
            self.state_restyle = StateRestyle::Any;
            // Bump the generation too: a frame loop that compares generations
            // must see the flip before anything else asks for a frame.
            self.dirty.ink = true;
            self.dirty_generations.paint += 1;
        }
    }

    /// The scheme in use: the one the user's own colours belong to, else the
    /// one the user prefers.
    pub(crate) fn used_color_scheme(&self) -> ColorScheme {
        self.user_palette()
            .and_then(div_style::ForcedColors::color_scheme)
            .unwrap_or(self.color_scheme)
    }

    /// The user's own colours, while they are in use.
    pub fn forced_colors(&self) -> Option<div_style::ForcedColors> {
        self.document.forced_colors
    }

    /// Use the user's own colours in place of the page's, or stop doing so:
    /// `forced-colors: active` (CSS Color Adjustment 1, section 3).
    pub fn set_forced_colors(&mut self, colors: Option<div_style::ForcedColors>) {
        if self.document.forced_colors == colors {
            return;
        }
        self.document.forced_colors = colors;
        self.note_media_change();
        // A keyframe can name a system colour.
        self.note_css_keyframes_change();
        self.evaluate_match_media_lists();
        // Every system colour changed, and with it what every element shows.
        self.restyle_the_document_later();
    }

    /// Compute every style again at the next update.
    pub(crate) fn restyle_the_document_later(&mut self) {
        let root = self.document.root();
        self.rule_set.pending.push((root, RestyleScope::Document));
        self.state_restyle = StateRestyle::Any;
        self.mark_dirty(InvalidationClass::Paint);
    }

    /// Set the contrast `prefers-contrast` media queries see. While the
    /// user's own colours are in use it follows from them.
    pub fn set_prefers_contrast(&mut self, contrast: ContrastPreference) {
        if self.contrast != contrast {
            self.contrast = contrast;
            self.note_media_change();
            self.evaluate_match_media_lists();
        }
    }

    /// Set what `prefers-reduced-transparency` media queries see.
    pub fn set_prefers_reduced_transparency(&mut self, reduced: bool) {
        if self.reduced_transparency != reduced {
            self.reduced_transparency = reduced;
            self.note_media_change();
            self.evaluate_match_media_lists();
        }
    }

    /// The color scheme media queries see as `prefers-color-scheme`.
    pub fn color_scheme(&self) -> ColorScheme {
        self.color_scheme
    }

    /// Set the color scheme media queries see. Rules whose
    /// `prefers-color-scheme` result changes apply at the next `update()`, as
    /// do the colors of elements whose `color-scheme` follows the user.
    pub fn set_color_scheme(&mut self, scheme: ColorScheme) {
        if self.color_scheme != scheme {
            self.color_scheme = scheme;
            self.note_media_change();
            self.note_preferred_scheme_change();
        }
    }

    /// The user now prefers light or dark. Elements whose `color-scheme`
    /// allows both use the other one (CSS Color Adjustment 1, section 2.2), and
    /// with it the other colours of `light-dark()`, of the system colours and
    /// of the browser's own look. They restyle at the next `update()`.
    fn note_preferred_scheme_change(&mut self) {
        let mut follows = false;
        let mut stack = vec![self.document.root()];
        while let Some(node) = stack.pop() {
            let scheme = self.document.node(node).style.color_scheme;
            if scheme.is_dark(true) != scheme.is_dark(false) {
                // What is inside restyles with it.
                self.rule_set.pending.push((node, RestyleScope::Subtree));
                follows = true;
            } else {
                stack.extend(self.document.children(node));
            }
        }
        if follows {
            self.state_restyle = StateRestyle::Any;
            // A frame loop that compares generations must see the change
            // before anything else asks for a frame.
            self.dirty.ink = true;
            self.dirty_generations.paint += 1;
        }
    }

    /// Whether some rule asks for the direction of an element, which can
    /// come from its text.
    pub(crate) fn rules_read_direction(&self) -> bool {
        self.rules_read_state(|pseudo| matches!(pseudo, PseudoClass::Dir(_)))
    }

    /// Whether some rule asks for a state that a new element can change in
    /// the elements around it, as a form's `:invalid`.
    pub(crate) fn rules_read_tree_state(&self) -> bool {
        self.rules_read_state(is_tree_state)
    }

    fn rules_read_state(&self, which: impl Fn(&PseudoClass) -> bool) -> bool {
        let states = STATE_PSEUDO_CLASSES.iter().enumerate();
        self.rule_set.state_mask != 0
            && states
                .filter(|(bit, _)| self.rule_set.state_mask & 1 << bit != 0)
                .any(|(_, pseudo)| which(pseudo))
    }

    /// Interaction or form state changed. Elements whose state bits changed
    /// restyle at the next `update()`.
    pub(crate) fn note_selector_state_change(&mut self) {
        self.tree_answers.forget();
        if self.rule_set.state_mask != 0 {
            self.state_restyle = StateRestyle::Any;
            self.dirty.ink = true;
        }
    }

    /// The element's state bits that some adopted selector reads.
    pub(crate) fn selector_state_bits(&self, handle: NodeHandle) -> u32 {
        let mask = self.rule_set.state_mask;
        let mut bits = 0;
        for (bit, pseudo) in STATE_PSEUDO_CLASSES.iter().enumerate() {
            if mask & 1 << bit != 0 && self.matches_state_pseudo_class(handle, pseudo) {
                bits |= 1 << bit;
            }
        }
        bits
    }

    /// Fails a test in which the style of `node` was made for other states
    /// than it has.
    pub(crate) fn assert_state_is_known(&self, node: NodeId) {
        let Some(&index) = self.node_slots.get(&node) else {
            return;
        };
        if self.document.node(node).tag == ElementTag::Text {
            return;
        }
        let known = self.rule_set.state_cache.get(index as usize);
        let bits = self.selector_state_bits(self.handle_for_slot(index));
        assert_eq!(
            known.copied().flatten(),
            Some(bits),
            "the state of {node:?} changed unseen"
        );
    }

    /// Record the state bits a slot's style is being resolved with. If they
    /// are new, the next state restyle would find no change here, so what
    /// else depends on them (`:disabled ~ label`) is queued for it.
    pub(crate) fn note_resolved_selector_state(&mut self, index: u32) {
        if self.rule_set.state_mask != 0 {
            let bits = self.selector_state_bits(self.handle_for_slot(index));
            let old = self.rule_set.cache_state(index, bits);
            let changed = old.map_or(0, |old| old ^ bits);
            if changed != 0 {
                self.queue_state_dependents(index, changed);
            }
        }
        if let Some(log) = &mut self.rule_set.restyle_log {
            log.push(index);
        }
    }

    /// Queue what depends on the changed state bits of a slot's element,
    /// besides the element, which is being resolved. Nothing outside a
    /// detached tree depends on it, and all of the tree is resolved when it
    /// is placed.
    fn queue_state_dependents(&mut self, index: u32, changed: u32) {
        let Some(node) = self.slots[index as usize].node else {
            return;
        };
        if !self.node_is_connected(node) {
            return;
        }
        let positions = self.rule_set.index.state_positions(changed);
        let mut candidates = Vec::new();
        self.add_candidates(node, positions, &mut candidates);
        candidates.retain(|candidate| *candidate != (node, RestyleScope::Element));
        if !candidates.is_empty() {
            self.rule_set.pending.extend(candidates);
            self.state_restyle = StateRestyle::Any;
            self.dirty.ink = true;
        }
    }

    pub(crate) fn apply_pending_selector_restyle(&mut self) -> Result<(), EngineError> {
        if !self.state_restyle.is_pending() {
            return Ok(());
        }
        let _answers = self.tree_answers.keep();
        let mut candidates = self.rule_set.pending.take();
        let mut current = Vec::new();
        let mask = self.rule_set.state_mask;
        if mask != 0 {
            for node in self.nodes_to_compare(&self.state_restyle)? {
                if let Some(index) = self.node_slots.get(&node).copied() {
                    let bits = self.selector_state_bits(self.handle_for_slot(index));
                    let cached = self.rule_set.state_cache.get(index as usize);
                    // `None`: not resolved since the sheets changed.
                    let old = cached.copied().flatten();
                    let changed = old.map_or(mask, |old| old ^ bits);
                    if changed != 0 {
                        let positions = self.rule_set.index.state_positions(changed);
                        self.add_candidates(node, positions, &mut candidates);
                    }
                    if old != Some(bits) {
                        current.push((index, bits));
                    }
                }
            }
        }
        // The candidates cover what depends on the changes, so resolving them
        // finds no new state.
        for (index, bits) in current {
            self.rule_set.cache_state(index, bits);
        }
        self.restyle_scoped(candidates)?;
        self.note_backdrop_changes()?;
        self.state_restyle = StateRestyle::Settled;
        Ok(())
    }

    /// Restyle these elements at the next `update()`.
    pub(crate) fn restyle_elements_later(&mut self, nodes: Vec<NodeId>) {
        if nodes.is_empty() {
            return;
        }
        self.state_restyle = StateRestyle::Any;
        let elements = nodes.into_iter().map(|node| (node, RestyleScope::Element));
        self.rule_set.pending.extend(elements);
    }

    /// Restyle each candidate element to its scope. An element-scoped
    /// candidate is resolved alone first and takes its subtree along only if
    /// its own style changed. The invalidation classes marked are those of
    /// the properties whose computed values changed.
    pub(crate) fn restyle_scoped(
        &mut self,
        candidates: Vec<(NodeId, RestyleScope)>,
    ) -> Result<(), EngineError> {
        if candidates.is_empty() {
            return Ok(());
        }
        let document_root = self.document.root();
        let mut roots: Vec<NodeId> = Vec::new();
        let mut elements: Vec<NodeId> = Vec::new();
        for (node, scope) in candidates {
            match scope {
                RestyleScope::Document => {
                    roots = vec![document_root];
                    elements.clear();
                    break;
                }
                RestyleScope::Parent => {
                    let parent = self.document.node(node).parent;
                    roots.push(if parent.is_none() { node } else { parent });
                }
                RestyleScope::Subtree => roots.push(node),
                RestyleScope::Element => elements.push(node),
            }
        }
        let single = roots.is_empty() && elements.len() == 1;
        let mut leaf = None;
        let mut known: HashSet<NodeId> = roots.iter().copied().collect();
        let mut kept = Vec::new();
        let places = self.sibling_index.keep();
        for node in elements {
            if self.within_any(node, &known) {
                continue;
            }
            let Some(update) = self.prepare_native_cascade_element(node)? else {
                continue;
            };
            let animated_base_changed = self.slots[update.index as usize]
                .animation_base_style
                .as_ref()
                .is_some_and(|base| Some(base) != update.base.as_ref());
            if update.style != *update.old_style(self)
                || animated_base_changed
                || self.has_box_rules(node)?
            {
                if single && self.single_restyle_leaf(node) {
                    leaf = Some(update);
                }
                roots.push(node);
                known.insert(node);
            } else {
                kept.push(update.index);
            }
        }
        drop(places);
        for index in kept {
            self.note_resolved_selector_state(index);
        }
        let mut seen = HashSet::new();
        roots.retain(|root| seen.insert(*root) && !self.strictly_within_any(*root, &known));
        if roots.is_empty() {
            return Ok(());
        }
        let updates = match leaf {
            Some(update) => crate::authored_source::CascadeUpdates::One(update),
            None => self.prepare_native_cascade_roots(&roots)?,
        };
        let changed: Vec<_> = updates
            .iter()
            .map(|update| {
                let change = self.shared_change(update.old_style(self), &update.style);
                (update.node, change)
            })
            .collect();
        self.publish_prepared_native_cascade(updates);
        for (node, change) in changed {
            match change {
                StyleChange::None => {}
                StyleChange::Ink => self.mark_ink_dirty(node),
                StyleChange::Classes(classes) => {
                    self.dirty.hit_test = true;
                    for class in classes {
                        self.mark_dirty_node(class, node);
                    }
                }
            }
        }
        Ok(())
    }

    /// Whether `node` is one of `roots` or a descendant of one.
    fn within_any(&self, node: NodeId, roots: &HashSet<NodeId>) -> bool {
        roots.contains(&node) || self.strictly_within_any(node, roots)
    }

    /// Whether `node` is a descendant of one of `roots`.
    fn strictly_within_any(&self, node: NodeId, roots: &HashSet<NodeId>) -> bool {
        let mut current = self.document.node(node).parent;
        while !current.is_none() {
            if roots.contains(&current) {
                return true;
            }
            current = self.document.node(current).parent;
        }
        false
    }

    /// What the properties whose computed values differ invalidate. To find
    /// a difference the properties do not account for (a pseudo-element
    /// style, say), the changed properties' new values are written into
    /// copies of both styles, which must then be equal; otherwise the change
    /// is `Subtree`.
    fn style_change(&self, old: &ComputedStyle, new: &ComputedStyle) -> StyleChange {
        if old == new {
            return StyleChange::None;
        }
        if differ_in_ink(old, new) {
            return StyleChange::Ink;
        }
        let subtree = || StyleChange::Classes(vec![InvalidationClass::Subtree]);
        let viewport = self.css_viewport();
        let mut classes = Vec::new();
        let (mut from_old, mut from_new) = (old.clone(), new.clone());
        for &property in longhand_properties() {
            let value = div_style::value_from_computed(new, property);
            if div_style::value_from_computed(old, property) == value {
                continue;
            }
            let class = property.metadata().invalidation;
            if !classes.contains(&class) {
                classes.push(class);
            }
            if hover_follows(property) && !classes.contains(&InvalidationClass::Composite) {
                // As it follows a transform.
                classes.push(InvalidationClass::Composite);
            }
            for style in [&mut from_old, &mut from_new] {
                if div_style::apply_to_computed(style, property, &value, viewport).is_err() {
                    return subtree();
                }
            }
        }
        from_old.resolve_current_color_dependencies();
        from_new.resolve_current_color_dependencies();
        // The lines drawn on the text, its ancestors' included, are no
        // property's value.
        if from_old.decorations != from_new.decorations {
            if !classes.contains(&InvalidationClass::Paint) {
                classes.push(InvalidationClass::Paint);
            }
            from_old.update_derived(|style| style.decorations = from_new.decorations.clone());
        }
        if from_old != from_new || classes.is_empty() {
            return subtree();
        }
        StyleChange::Classes(classes)
    }

    /// Start recording the elements selector restyles resolve, for restyle
    /// scope tests. [`Engine::take_selector_restyles`] returns them.
    #[doc(hidden)]
    pub fn record_selector_restyles(&mut self) {
        self.rule_set.restyle_log = Some(Vec::new());
    }

    /// The elements selector restyles resolved since recording started or
    /// since the last call, in the order they were resolved.
    #[doc(hidden)]
    pub fn take_selector_restyles(&mut self) -> Vec<NodeHandle> {
        let log = match &mut self.rule_set.restyle_log {
            Some(log) => std::mem::take(log),
            None => Vec::new(),
        };
        log.into_iter()
            .map(|index| self.handle_for_slot(index))
            .collect()
    }

    /// The rules whose selectors match `handle`'s element, or with
    /// `pseudo_element` its pseudo-element of that kind. Those inside
    /// `@starting-style` are left out unless `starting` is set.
    fn matched_rules(
        &self,
        handle: NodeHandle,
        pseudo_element: Option<PseudoElement>,
        starting: bool,
    ) -> Result<Vec<Matched>, EngineError> {
        let mut matched: Vec<Matched> = Vec::new();
        self.visit_rule_matches(handle, pseudo_element, starting, &mut |candidate| {
            if let Some(existing) = matched
                .iter_mut()
                .find(|m| m.sheet == candidate.sheet && m.rule == candidate.rule)
            {
                if (candidate.specificity, Reverse(candidate.proximity))
                    > (existing.specificity, Reverse(existing.proximity))
                {
                    *existing = candidate;
                }
            } else {
                matched.push(candidate);
            }
        })?;
        Ok(matched)
    }

    // Visit every selector in the original bucket order, including
    // duplicates. A generated-box query needs no list or specificity
    // comparison, but must still see errors in the remaining selectors.
    fn visit_rule_matches(
        &self,
        handle: NodeHandle,
        pseudo_element: Option<PseudoElement>,
        starting: bool,
        found: &mut dyn FnMut(Matched),
    ) -> Result<(), EngineError> {
        let rules = &self.rule_set;
        let node = self.resolve(handle)?;
        let data = self.document.node(node);
        let Some(buckets) = rules.buckets.get(pseudo_element) else {
            return Ok(());
        };
        let is_html = data.namespace == Namespace::Html;
        let mut visit = |entries: &[RuleRef]| -> Result<(), EngineError> {
            for reference in entries {
                let rule = &rules.sheets[reference.sheet as usize].rules[reference.rule as usize];
                if !rules.media_applies(rule) || (rule.starting_style && !starting) {
                    continue;
                }
                // The user-agent sheet is HTML's: `p` or `[hidden]` in it says
                // nothing about an SVG element.
                let origin = rules.sheets[reference.sheet as usize].origin;
                if !is_html && origin == CascadeOrigin::UserAgent {
                    continue;
                }
                let (selector, specificity) = &rule.selectors[reference.selector as usize];
                if selector.pseudo_element != pseudo_element
                    || !self.containers_match(node, pseudo_element.is_some(), &rule.container_slots)
                {
                    continue;
                }
                let proximity = match self.match_scoped(handle, selector, &rule.scopes) {
                    Ok(Some(proximity)) => proximity,
                    Ok(None) => continue,
                    Err(SelectorMatchError::Engine(error)) => return Err(error),
                    // Adoption rejects selectors the matcher cannot read.
                    Err(SelectorMatchError::UnsupportedPseudoClass(_)) => continue,
                };
                found(Matched {
                    sheet: reference.sheet,
                    rule: reference.rule,
                    specificity: *specificity,
                    proximity,
                });
            }
            Ok(())
        };
        visit(&buckets.universal)?;
        if let Some(entries) = data
            .plain_attribute("id")
            .and_then(|id| buckets.by_id.get(id))
        {
            visit(entries)?;
        }
        if let Some(classes) = data.plain_attribute("class") {
            for class in classes
                .split(is_html_space)
                .filter(|token| !token.is_empty())
            {
                if let Some(entries) = buckets.by_class.get(class) {
                    visit(entries)?;
                }
            }
        }
        if let Some(name) = data.local_name() {
            // Type selectors are kept in lowercase, and match the names of
            // elements outside the HTML namespace in any case.
            let entries = if is_html {
                buckets.by_tag.get(name)
            } else {
                buckets.by_tag.get(&name.to_ascii_lowercase())
            };
            if let Some(entries) = entries {
                visit(entries)?;
            }
        }
        Ok(())
    }

    /// Whether any matching rule can require a generated box.
    pub(crate) fn matches_pseudo_element(
        &self,
        handle: NodeHandle,
        pseudo: PseudoElement,
    ) -> Result<bool, EngineError> {
        let mut needs_box = false;
        self.visit_rule_matches(handle, Some(pseudo), false, &mut |m| {
            needs_box |= !self.rule_set.sheets[m.sheet as usize].rules[m.rule as usize].box_reset();
        })?;
        Ok(needs_box)
    }

    /// `base`, then what the rules for this pseudo-element of `handle`'s
    /// element declare, with `declared` between the normal and the important
    /// declarations. `revert` goes back to `base`, the user agent's. `None`
    /// when no rule matches.
    pub(crate) fn pseudo_element_declarations(
        &self,
        handle: NodeHandle,
        pseudo: PseudoElement,
        base: AuthoredStyleDeclarations,
        declared: Option<&AuthoredStyleDeclarations>,
    ) -> Result<Option<AuthoredStyleDeclarations>, EngineError> {
        Ok(self
            .cascade_pseudo_element(handle, pseudo, base, declared, false)?
            .map(|(declarations, _)| declarations))
    }

    /// A carried pseudo's declarations and the fields owned by important rules.
    pub(crate) fn cascade_pseudo_element(
        &self,
        handle: NodeHandle,
        pseudo: PseudoElement,
        base: AuthoredStyleDeclarations,
        declared: Option<&AuthoredStyleDeclarations>,
        starting: bool,
    ) -> Result<Option<(AuthoredStyleDeclarations, CanonicalStyleFields)>, EngineError> {
        let rules = &self.rule_set;
        let mut matched = self.matched_rules(handle, Some(pseudo), starting)?;
        if matched.is_empty() {
            return Ok(None);
        }
        let none = AuthoredStyleDeclarations::default();
        let mut out = base.clone();
        let mut important_fields = CanonicalStyleFields::EMPTY;
        for important in [false, true] {
            // The user agent's rules come first, and last when important.
            matched.sort_by_key(|m| {
                let sheet = &rules.sheets[m.sheet as usize];
                let rule = &sheet.rules[m.rule as usize];
                (
                    (sheet.origin == CascadeOrigin::Author) != important,
                    rules.layer_rank(m.sheet, rule, important),
                    m.specificity,
                    Reverse(m.proximity),
                    m.sheet,
                    m.rule,
                )
            });
            for m in &matched {
                let rule = &rules.sheets[m.sheet as usize].rules[m.rule as usize];
                let declarations = if important {
                    &rule.important
                } else {
                    &rule.normal
                };
                let fields = fold(declarations, &mut out, &base, &none)?;
                if important {
                    important_fields = important_fields.union(fields);
                }
            }
            if let (Some(declared), false) = (declared, important) {
                fold(declared, &mut out, &base, &none)?;
            }
        }
        Ok(Some((out, important_fields)))
    }

    /// Whether a rule inside `@starting-style` matches `handle`'s element or,
    /// with `pseudo_element`, its pseudo-element of that kind.
    pub(crate) fn has_starting_style(
        &self,
        handle: NodeHandle,
        pseudo_element: Option<PseudoElement>,
    ) -> Result<bool, EngineError> {
        Ok(self.rule_set.starting_styles
            && self
                .matched_rules(handle, pseudo_element, true)?
                .iter()
                .any(|m| {
                    self.rule_set.sheets[m.sheet as usize].rules[m.rule as usize].starting_style
                }))
    }

    /// The declarations the cascade gives the element in `index`'s slot,
    /// before animations.
    pub(crate) fn cascaded_declarations(&self, index: u32) -> Result<Cascaded<'_>, EngineError> {
        self.cascaded_declarations_with(index, false)
    }

    /// The same, with `starting` also those inside `@starting-style`.
    pub(crate) fn cascaded_declarations_with(
        &self,
        index: u32,
        starting: bool,
    ) -> Result<Cascaded<'_>, EngineError> {
        let slot = &self.slots[index as usize];
        if self.rule_set.is_empty()
            && slot.presentational_hints.contributions().is_empty()
            && slot.style_attribute.is_none()
        {
            return Ok(Cascaded {
                declarations: Cow::Borrowed(&slot.authored),
                important: CanonicalStyleFields::EMPTY,
                author_frame: false,
            });
        }
        let mut matched = if self.rule_set.is_empty() {
            Vec::new()
        } else {
            match slot.node.and_then(|node| self.generated_box(node)) {
                Some((origin, pseudo)) => {
                    let origin = self.handle_for_slot(self.node_slots[&origin]);
                    self.matched_rules(origin, Some(pseudo), starting)?
                }
                None => self.matched_rules(self.handle_for_slot(index), None, starting)?,
            }
        };
        if self.paper_palette.is_some() {
            self.leave_out_forced_colors(&mut matched);
        }
        let mut cascaded = self.cascade_matched(index, &matched)?;
        let count = matched.len();
        if self.document.forced_colors.is_some() {
            self.leave_out_forced_colors(&mut matched);
        }
        if matched.len() < count {
            let kept = self.cascade_matched(index, &matched)?;
            let declarations = cascaded.declarations.to_mut();
            declarations.set_kept(kept.declarations.into_owned());
        }
        Ok(cascaded)
    }

    /// Take out the user agent's rules that apply only because the user's own
    /// colours are in use, except those that say something about
    /// `forced-color-adjust`: an element that keeps the page's colours does
    /// not have them (`forced-colors-v1`).
    fn leave_out_forced_colors(&self, matched: &mut Vec<Matched>) {
        let mut values = self.media_values();
        values.forced_colors = false;
        matched.retain(|m| {
            let sheet = &self.rule_set.sheets[m.sheet as usize];
            let rule = &sheet.rules[m.rule as usize];
            let mut own = rule.normal.contributions().iter();
            sheet.origin != CascadeOrigin::UserAgent
                || rule.media.iter().all(|list| list.matches(&values))
                || own.any(|own| own.property() == StyleProperty::ForcedColorAdjust)
        });
    }

    /// The cascade of the rules `matched` with the slot's own declarations.
    fn cascade_matched(
        &self,
        index: u32,
        matched: &[Matched],
    ) -> Result<Cascaded<'_>, EngineError> {
        let slot = &self.slots[index as usize];
        let rules = &self.rule_set;
        let ordered = |origin: CascadeOrigin, important: bool| {
            let mut list: Vec<&Matched> = matched
                .iter()
                .filter(|m| rules.sheets[m.sheet as usize].origin == origin)
                .collect();
            list.sort_by_key(|m| {
                let rule = &rules.sheets[m.sheet as usize].rules[m.rule as usize];
                (
                    rules.layer_rank(m.sheet, rule, important),
                    m.specificity,
                    Reverse(m.proximity),
                    m.sheet,
                    m.rule,
                )
            });
            list
        };
        let author_frame = self.controls.contains_key(&index) && {
            let sets_frame = crate::browser_controls::sets_frame;
            sets_frame(&slot.authored)
                || slot.style_attribute.as_ref().is_some_and(|attribute| {
                    sets_frame(&attribute.normal) || sets_frame(&attribute.important)
                })
                || matched.iter().any(|m| {
                    let sheet = &rules.sheets[m.sheet as usize];
                    let rule = &sheet.rules[m.rule as usize];
                    sheet.origin == CascadeOrigin::Author
                        && (sets_frame(&rule.normal) || sets_frame(&rule.important))
                })
        };
        let mut out = AuthoredStyleDeclarations::default();
        let mut important = CanonicalStyleFields::EMPTY;
        let rule = |m: &Matched| &rules.sheets[m.sheet as usize].rules[m.rule as usize];
        // `revert` rolls a declaration back to the earlier origins and
        // `revert-layer` to the earlier layers. Their snapshots are taken
        // only when some matched declaration uses one.
        let rollback = matched.iter().any(|m| {
            let rule = rule(m);
            rule.normal.has_revert() || rule.important.has_revert()
        }) || slot.style_attribute.as_ref().is_some_and(|attribute| {
            attribute.normal.has_revert() || attribute.important.has_revert()
        }) || slot.authored.has_revert();
        let none = AuthoredStyleDeclarations::default();
        let snapshot = |out: &AuthoredStyleDeclarations| rollback.then(|| out.clone());
        for m in ordered(CascadeOrigin::UserAgent, false) {
            fold(&rule(m).normal, &mut out, &none, &none)?;
        }
        let forced = self.document.forced_colors.is_some();
        let adjust = slot.node.filter(|_| forced);
        if let Some(adjust) = adjust.and_then(|node| self.svg_color_adjust(node)) {
            out.try_set_validated(
                StyleProperty::ForcedColorAdjust,
                StyleValue::Renderer(RendererStyleValue::ForcedColorAdjust(adjust)),
            )
            .map_err(|_| EngineError::AllocationFailure)?;
        }
        let user_agent = (rollback || forced).then(|| out.clone());
        let origin_base = user_agent.as_ref().unwrap_or(&none);
        fold(
            &slot.presentational_hints,
            &mut out,
            origin_base,
            origin_base,
        )?;
        if let Some(hints) = self.html_hints(self.resolve(self.handle_for_slot(index))?)? {
            fold(&hints, &mut out, origin_base, origin_base)?;
        }
        let mut layer: Option<(u32, Option<AuthoredStyleDeclarations>)> = None;
        for m in ordered(CascadeOrigin::Author, false) {
            let rank = rules.layer_rank(m.sheet, rule(m), false);
            if layer.as_ref().map(|(current, _)| *current) != Some(rank) {
                layer = Some((rank, snapshot(&out)));
            }
            let layer_base = layer.as_ref().and_then(|(_, base)| base.as_ref());
            fold(
                &rule(m).normal,
                &mut out,
                origin_base,
                layer_base.unwrap_or(&none),
            )?;
        }
        if let Some(attribute) = &slot.style_attribute {
            let layer_base = snapshot(&out);
            fold(
                &attribute.normal,
                &mut out,
                origin_base,
                layer_base.as_ref().unwrap_or(&none),
            )?;
        }
        let layer_base = snapshot(&out);
        fold(
            &slot.authored,
            &mut out,
            origin_base,
            layer_base.as_ref().unwrap_or(&none),
        )?;
        let mut layer: Option<(u32, Option<AuthoredStyleDeclarations>)> = None;
        for m in ordered(CascadeOrigin::Author, true) {
            let rank = rules.layer_rank(m.sheet, rule(m), true);
            if layer.as_ref().map(|(current, _)| *current) != Some(rank) {
                layer = Some((rank, snapshot(&out)));
            }
            let layer_base = layer.as_ref().and_then(|(_, base)| base.as_ref());
            important = important.union(fold(
                &rule(m).important,
                &mut out,
                origin_base,
                layer_base.unwrap_or(&none),
            )?);
        }
        if let Some(attribute) = &slot.style_attribute {
            let layer_base = snapshot(&out);
            important = important.union(fold(
                &attribute.important,
                &mut out,
                origin_base,
                layer_base.as_ref().unwrap_or(&none),
            )?);
        }
        for m in ordered(CascadeOrigin::UserAgent, true) {
            important = important.union(fold(&rule(m).important, &mut out, &none, &none)?);
        }
        if forced {
            out.set_user_agent(user_agent.unwrap_or_default());
        }
        Ok(Cascaded {
            declarations: Cow::Owned(out),
            important,
            author_frame,
        })
    }
}

#[cfg(test)]
mod selector_walk_tests {
    use super::*;
    use crate::ViewportMetrics;
    use div_dom::ElementTag;

    #[test]
    fn duplicate_class_and_multiple_buckets_use_the_best_match_per_rule() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(80., 80., 1.).unwrap()).unwrap();
        let node = engine.create_element(ElementTag::Div).unwrap();
        engine.set_attribute(node, "id", "card").unwrap();
        engine.set_attribute(node, "class", "box box").unwrap();
        engine.append_child(engine.root(), node).unwrap();
        let sheet = StyleSheet::parse(
            "*, .box, #card, div { width: 22px }
             .box, div { height: 33px }
             #card { color: red }
             .box::before, #card::before { content: 'label' }
             .other::after {content: 'absent'}",
        )
        .unwrap();
        engine.adopt_style_sheet(&sheet).unwrap();
        let last = engine.rule_set.sheets.len() - 1;
        let matches: Vec<_> = engine
            .matched_rules(node, None, false)
            .unwrap()
            .into_iter()
            .filter(|r| r.sheet as usize == last)
            .collect();
        assert_eq!(matches.len(), 3);
        let best = |rule| matches.iter().find(|r| r.rule == rule).unwrap().specificity;
        assert!(best(0) == best(2));
        assert!(best(0) > best(1));
        assert!(engine
            .matches_pseudo_element(node, PseudoElement::Before)
            .unwrap());
        assert!(!engine
            .matches_pseudo_element(node, PseudoElement::After)
            .unwrap());
        engine.set_attribute(node, "id", "other").unwrap();
        engine.set_attribute(node, "class", "other").unwrap();
        assert!(!engine
            .matches_pseudo_element(node, PseudoElement::Before)
            .unwrap());
        assert!(engine
            .matches_pseudo_element(node, PseudoElement::After)
            .unwrap());
    }
}
