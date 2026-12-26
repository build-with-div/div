//! Which siblings an edit of children can restyle.
//!
//! `li:last-child` matches another row when a row is appended, and nothing
//! else does. So each compound of the adopted selectors that reads where its
//! element stands (Selectors 4, section 13, and the combinators of section
//! 15.3 and 15.4) becomes a [`PlaceRule`]: what it reads, which elements it
//! can be about, and whether descendants match through it. An edit marks the
//! elements beside the place it changed, and the rules say how far from the
//! marks a match can change. Every other sibling keeps its style.

use crate::{Engine, NodeHandle};
use div_dom::{ElementTag, NodeId};
use div_style::selector::{Combinator, Compound, PseudoClass, Selector, SimpleSelector};
use std::collections::{HashMap, HashSet};

use crate::rule_cascade::RestyleScope;

/// What an element must have for a compound to match it, as far as its name,
/// classes and ids say.
#[derive(Clone, Default, PartialEq, Eq)]
struct Key {
    tags: Vec<String>,
    classes: Vec<String>,
    ids: Vec<String>,
}

impl Key {
    fn of(compound: &Compound) -> Self {
        Self::default().and(compound)
    }

    fn and(mut self, compound: &Compound) -> Self {
        for simple in &compound.simple {
            let (list, name) = match simple {
                SimpleSelector::Tag(name) => (&mut self.tags, name),
                SimpleSelector::Class(name) => (&mut self.classes, name),
                SimpleSelector::Id(name) => (&mut self.ids, name),
                _ => continue,
            };
            if !list.contains(name) {
                list.push(name.clone());
            }
        }
        self
    }

    fn may_match(&self, engine: &Engine, element: NodeId) -> bool {
        let node = engine.document.node(element);
        self.tags.iter().all(|tag| {
            node.local_name()
                .is_some_and(|local| tag.eq_ignore_ascii_case(local))
        }) && self
            .ids
            .iter()
            .all(|id| engine.document.attribute(element, "id") == Some(id.as_str()))
            && (self.classes.is_empty()
                || engine
                    .document
                    .attribute(element, "class")
                    .is_some_and(|value| {
                        self.classes.iter().all(|class| {
                            value
                                .split([' ', '\t', '\n', '\r', '\x0c'])
                                .any(|token| token == class)
                        })
                    }))
    }
}

/// What a compound reads of the elements beside its own.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reads {
    /// Whether there is one before it.
    First,
    /// Whether there is one after it.
    Last,
    /// How many are before it.
    Index,
    /// How many are after it.
    IndexFromEnd,
    /// This many before it.
    Previous(usize),
    /// Any before it that matches one of [`SiblingRules::earlier`].
    Earlier,
    /// Any of them.
    All,
}

/// A compound that reads where its element stands.
#[derive(PartialEq, Eq)]
struct PlaceRule {
    reads: Reads,
    key: Key,
    /// Whether its element is an ancestor of the one the rule is for.
    subtree: bool,
}

/// Which elements a match of a compound is for: how far a change of it goes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reach {
    /// The compound's own element.
    Element,
    /// Its descendants too.
    Subtree,
    /// Its later siblings, or their descendants.
    Siblings,
}

/// A compound with a `:has()` that reads only what is below its element.
#[derive(PartialEq, Eq)]
struct HasRule {
    key: Key,
    reach: Reach,
}

/// The adopted selectors' [`PlaceRule`]s, and their `:has()`.
#[derive(Default)]
pub(crate) struct SiblingRules {
    has: Vec<HasRule>,
    rules: Vec<PlaceRule>,
    /// What stands before a `~`.
    earlier: Vec<Key>,
    /// Whether an element's siblings read that it is `:empty`.
    pub(crate) empty_is_read_by_siblings: bool,
}

/// Whether the match of the compound depends on its element's siblings.
fn compound_reads_place(compound: &Compound) -> bool {
    compound.simple.iter().any(|simple| match simple {
        SimpleSelector::PseudoClass(pseudo) => match pseudo {
            PseudoClass::FirstChild
            | PseudoClass::LastChild
            | PseudoClass::OnlyChild
            | PseudoClass::NthChild { .. }
            | PseudoClass::NthLastChild { .. }
            | PseudoClass::NthOfType { .. }
            | PseudoClass::NthLastOfType { .. }
            | PseudoClass::OnlyOfType => true,
            PseudoClass::Is(list) | PseudoClass::Where(list) | PseudoClass::Not(list) => {
                list.iter().any(reads_place)
            }
            _ => false,
        },
        _ => false,
    })
}

/// Whether the match of the selector depends on the siblings of its element
/// or of an ancestor.
pub(crate) fn reads_place(selector: &Selector) -> bool {
    compound_reads_place(&selector.subject)
        || selector
            .ancestors
            .iter()
            .any(|(combinator, compound)| is_sibling(*combinator) || compound_reads_place(compound))
}

fn reads_empty(compound: &Compound) -> bool {
    compound.simple.iter().any(|simple| match simple {
        SimpleSelector::PseudoClass(pseudo) => match pseudo {
            PseudoClass::Empty => true,
            PseudoClass::Is(list) | PseudoClass::Where(list) | PseudoClass::Not(list) => {
                list.iter().any(selector_reads_empty)
            }
            _ => false,
        },
        _ => false,
    })
}

fn selector_reads_empty(selector: &Selector) -> bool {
    reads_empty(&selector.subject)
        || selector
            .ancestors
            .iter()
            .any(|(_, compound)| reads_empty(compound))
}

fn is_sibling(combinator: Combinator) -> bool {
    matches!(
        combinator,
        Combinator::NextSibling | Combinator::SubsequentSibling
    )
}

/// Whether a list in the selector goes up to ancestors, which inside
/// `:has()` can be above its element.
pub(crate) fn holds_ancestors(selector: &Selector) -> bool {
    let compounds = selector.ancestors.iter().map(|(_, compound)| compound);
    compounds.chain([&selector.subject]).any(|compound| {
        compound.simple.iter().any(|simple| match simple {
            SimpleSelector::PseudoClass(
                PseudoClass::Is(list) | PseudoClass::Where(list) | PseudoClass::Not(list),
            ) => list
                .iter()
                .any(|selector| !selector.ancestors.is_empty() || holds_ancestors(selector)),
            _ => false,
        })
    })
}

impl SiblingRules {
    pub(crate) fn add(&mut self, selector: &Selector) {
        self.add_selector(selector, Reach::Element, &Key::default());
    }

    fn push(&mut self, reads: Reads, key: &Key, reach: Reach) {
        let rule = PlaceRule {
            reads,
            key: key.clone(),
            subtree: reach != Reach::Element,
        };
        if !self.rules.contains(&rule) {
            self.rules.push(rule);
        }
    }

    /// `within` is what the element of the selector's subject has besides,
    /// when a pseudo-class of another compound holds the selector.
    fn add_selector(&mut self, selector: &Selector, mut reach: Reach, within: &Key) {
        let compound = |index: usize| match index {
            0 => &selector.subject,
            _ => &selector.ancestors[index - 1].1,
        };
        let before = |index: usize| selector.ancestors.get(index).map(|(way, _)| *way);
        let mut index = 0;
        loop {
            let key = match index {
                0 => within.clone().and(compound(0)),
                _ => Key::of(compound(index)),
            };
            self.add_compound(compound(index), reach, &key);
            // The compounds joined to this one by `+` and `~` are about its
            // siblings. A change to any of them shows here.
            let run = index;
            let (mut next, mut subsequent, mut reads_more) = (false, false, false);
            while let Some(way) = before(index).filter(|way| is_sibling(*way)) {
                match way {
                    Combinator::NextSibling => next = true,
                    _ => subsequent = true,
                }
                index += 1;
                let sibling = compound(index);
                reads_more |= compound_reads_place(sibling);
                self.empty_is_read_by_siblings |= reads_empty(sibling);
                // Its own lists can go up to ancestors and their siblings.
                self.add_compound(sibling, Reach::Siblings, &Key::of(sibling));
            }
            let reads = match (next, subsequent) {
                (false, false) => None,
                (true, false) if !reads_more => Some(Reads::Previous(index - run)),
                (false, true) if !reads_more => {
                    for sibling in run + 1..=index {
                        let key = Key::of(compound(sibling));
                        if !self.earlier.contains(&key) {
                            self.earlier.push(key);
                        }
                    }
                    Some(Reads::Earlier)
                }
                _ => Some(Reads::All),
            };
            if let Some(reads) = reads {
                self.push(reads, &key, reach);
            }
            if before(index).is_none() {
                return;
            }
            reach = Reach::Subtree;
            index += 1;
        }
    }

    fn add_compound(&mut self, compound: &Compound, reach: Reach, key: &Key) {
        for simple in &compound.simple {
            let SimpleSelector::PseudoClass(pseudo) = simple else {
                continue;
            };
            let reads: &[Reads] = match pseudo {
                PseudoClass::FirstChild => &[Reads::First],
                PseudoClass::LastChild => &[Reads::Last],
                PseudoClass::OnlyChild => &[Reads::First, Reads::Last],
                PseudoClass::NthOfType { .. } => &[Reads::Index],
                PseudoClass::NthLastOfType { .. } => &[Reads::IndexFromEnd],
                PseudoClass::OnlyOfType => &[Reads::Index, Reads::IndexFromEnd],
                PseudoClass::NthChild { of, .. } | PseudoClass::NthLastChild { of, .. } => {
                    let of = of.iter().flatten();
                    let mut reads_more = false;
                    for selector in of {
                        reads_more |= reads_place(selector);
                        self.empty_is_read_by_siblings |= selector_reads_empty(selector);
                        self.add_selector(selector, Reach::Siblings, &Key::default());
                    }
                    match pseudo {
                        _ if reads_more => &[Reads::All],
                        PseudoClass::NthChild { .. } => &[Reads::Index],
                        _ => &[Reads::IndexFromEnd],
                    }
                }
                PseudoClass::Is(list) | PseudoClass::Where(list) | PseudoClass::Not(list) => {
                    for selector in list {
                        self.add_selector(selector, reach, key);
                    }
                    &[]
                }
                PseudoClass::Has(_) => {
                    let rule = HasRule {
                        key: key.clone(),
                        reach,
                    };
                    if !self.has.contains(&rule) {
                        self.has.push(rule);
                    }
                    &[]
                }
                _ => &[],
            };
            for reads in reads {
                self.push(*reads, key, reach);
            }
        }
    }
}

/// Where an element stood or stands: between which two, and whether an
/// element after it may have matched through it.
pub(crate) struct SiblingGap {
    previous: Option<NodeHandle>,
    next: Option<NodeHandle>,
    earlier: bool,
}

/// What several edits did to the places of a parent's children.
#[derive(Default)]
pub(crate) struct PlaceMarks {
    /// Elements that came to another place without a new style.
    moved: Vec<NodeHandle>,
    /// The elements that followed a changed place, and whether none was
    /// before it. The element before some element of the final list, or the
    /// number of those, changed only if the list has a mark at or before it:
    /// what takes a marked element away marks the one after it.
    next: Vec<(NodeHandle, bool)>,
    /// The same towards the start.
    previous: Vec<(NodeHandle, bool)>,
    earlier: bool,
}

impl PlaceMarks {
    pub(crate) fn note_gap(&mut self, gap: &SiblingGap) {
        if let Some(next) = gap.next {
            self.next.push((next, gap.previous.is_none()));
        }
        if let Some(previous) = gap.previous {
            self.previous.push((previous, gap.next.is_none()));
        }
        self.earlier |= gap.earlier;
    }

    pub(crate) fn note_moved(&mut self, element: NodeHandle) {
        self.moved.push(element);
    }
}

impl Engine {
    /// The nearest element beside `node`, in the direction of `step`.
    fn element_beside(
        &self,
        node: NodeId,
        step: impl Fn(&div_dom::NodeData) -> NodeId,
    ) -> Option<NodeHandle> {
        let mut beside = step(self.document.node(node));
        while !beside.is_none() {
            if let Some(handle) = self.element_handle(beside) {
                return Some(handle);
            }
            beside = step(self.document.node(beside));
        }
        None
    }

    /// The handle of an authored element, which selectors count.
    fn element_handle(&self, node: NodeId) -> Option<NodeHandle> {
        self.authored_handle(node)
            .filter(|_| self.document.node(node).tag != ElementTag::Text)
    }

    /// The gap that `node` fills in its parent. `None` if no selector reads
    /// a place, or selectors don't count the node.
    pub(crate) fn sibling_gap(&self, node: NodeId) -> Option<SiblingGap> {
        let siblings = &self.rule_set.siblings;
        if siblings.rules.is_empty() || self.document.node(node).parent.is_none() {
            return None;
        }
        self.element_handle(node)?;
        Some(SiblingGap {
            previous: self.element_beside(node, |node| node.prev_sibling),
            next: self.element_beside(node, |node| node.next_sibling),
            earlier: siblings
                .earlier
                .iter()
                .any(|before| before.may_match(self, node)),
        })
    }

    /// The elements that match by a `:has()` what is at or below `node`: a
    /// change there can alter the match of these and no others, unless
    /// `RuleFlags::relational` is set.
    pub(crate) fn has_anchors(&self, node: NodeId, anchors: &mut Vec<(NodeId, RestyleScope)>) {
        if self.rule_set.siblings.has.is_empty() {
            return;
        }
        let mut around = node;
        while !around.is_none() {
            for rule in &self.rule_set.siblings.has {
                if !rule.key.may_match(self, around) {
                    continue;
                }
                let scope = match rule.reach {
                    Reach::Element => RestyleScope::Element,
                    Reach::Subtree => RestyleScope::Subtree,
                    Reach::Siblings => RestyleScope::Parent,
                };
                if !anchors.contains(&(around, scope)) {
                    anchors.push((around, scope));
                }
            }
            around = self.document.node(around).parent;
        }
    }

    /// The children of `parent` that may match other selectors after the
    /// edits that made `marks`.
    pub(crate) fn siblings_to_restyle(
        &self,
        parent: NodeId,
        marks: &PlaceMarks,
        candidates: &mut Vec<(NodeId, RestyleScope)>,
    ) {
        let child = |handle: NodeHandle| {
            self.resolve(handle)
                .ok()
                .filter(|node| self.document.node(*node).parent == parent)
        };
        let live = |marks: &[(NodeHandle, bool)]| -> Vec<(NodeId, bool)> {
            let nodes = marks
                .iter()
                .filter_map(|(mark, end)| Some((child(*mark)?, *end)));
            nodes.collect()
        };
        let (next, previous) = (live(&marks.next), live(&marks.previous));
        let moved: Vec<NodeId> = marks.moved.iter().filter_map(|node| child(*node)).collect();
        // The outermost marks. Only several need a walk over the children.
        let outermost = |marks: &[(NodeId, bool)], from_end: bool| match marks {
            [] => None,
            [(node, _)] => Some(*node),
            _ => {
                let marked: HashSet<NodeId> = marks.iter().map(|(node, _)| *node).collect();
                let data = self.document.node(parent);
                let mut node = if from_end {
                    data.last_child
                } else {
                    data.first_child
                };
                while !node.is_none() && !marked.contains(&node) {
                    let data = self.document.node(node);
                    node = if from_end {
                        data.prev_sibling
                    } else {
                        data.next_sibling
                    };
                }
                (!node.is_none()).then_some(node)
            }
        };
        let (first, last) = (outermost(&next, false), outermost(&previous, true));
        let mut scopes: HashMap<NodeId, bool> = HashMap::new();
        let mut order = Vec::new();
        for rule in &self.rule_set.siblings.rules {
            let mut found = |node: NodeId| {
                if self.element_handle(node).is_none() || !rule.key.may_match(self, node) {
                    return;
                }
                match scopes.entry(node) {
                    std::collections::hash_map::Entry::Occupied(mut known) => {
                        *known.get_mut() |= rule.subtree;
                    }
                    std::collections::hash_map::Entry::Vacant(new) => {
                        new.insert(rule.subtree);
                        order.push(node);
                    }
                }
            };
            moved.iter().copied().for_each(&mut found);
            let mut walk = |from: Option<NodeId>, back: bool| {
                let mut node = from.unwrap_or(NodeId::NONE);
                while !node.is_none() {
                    found(node);
                    let data = self.document.node(node);
                    node = if back {
                        data.prev_sibling
                    } else {
                        data.next_sibling
                    };
                }
            };
            match rule.reads {
                Reads::First => {
                    let ends = next.iter().filter(|(_, end)| *end);
                    ends.for_each(|(node, _)| found(*node));
                }
                Reads::Last => {
                    let ends = previous.iter().filter(|(_, end)| *end);
                    ends.for_each(|(node, _)| found(*node));
                }
                Reads::Previous(depth) => {
                    for (mark, _) in &next {
                        let mut node = Some(*mark);
                        for _ in 0..depth {
                            let Some(element) = node else { break };
                            found(element);
                            node = self
                                .element_beside(element, |node| node.next_sibling)
                                .and_then(|handle| self.resolve(handle).ok());
                        }
                    }
                }
                Reads::Earlier if !marks.earlier => {}
                Reads::Index | Reads::Earlier => walk(first, false),
                Reads::IndexFromEnd => walk(last, true),
                Reads::All if next.is_empty() && previous.is_empty() => {}
                Reads::All => {
                    let first = self.document.node(parent).first_child;
                    walk((!first.is_none()).then_some(first), false);
                }
            }
        }
        candidates.extend(order.into_iter().map(|node| {
            let scope = if scopes[&node] {
                RestyleScope::Subtree
            } else {
                RestyleScope::Element
            };
            (node, scope)
        }));
    }
}
