//! What `content` stands for: strings, `attr()`, quotes, counters and
//! pictures.
//!
//! Counters are scoped as CSS Lists 3, section 4 has them: an element takes
//! over the counters of its parent and of its previous sibling, with the
//! values the element before it in tree order left them at. A list item's
//! number is the counter `list-item`, which lists and items keep without
//! being asked (section 4.6).

use div_style::{ComputedStyle, CounterOperation, Display};

use crate::tree::{resolve_generated_items, GeneratedPiece};
use crate::{Document, ElementTag, NodeId};

/// One counter: its name, the element that made it and its value.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Counter {
    pub(crate) name: String,
    creator: NodeId,
    pub(crate) value: i32,
}

/// The counter that lists and their items keep.
const LIST_ITEM: &str = "list-item";

/// The counters in force at one element, outermost first.
type Counters = Vec<Counter>;

impl Document {
    /// What every pseudo-element with `content` holds, in tree order: nothing
    /// for an empty string and for `none`. A list item stands for its
    /// `::marker`, which has no node.
    pub fn generated_contents(&self) -> Vec<(NodeId, Vec<GeneratedPiece>)> {
        let mut texts = Vec::new();
        let mut last = Counters::new();
        let mut quotes = 0;
        self.generated_texts_below(
            self.root(),
            &Counters::new(),
            None,
            &mut last,
            &mut quotes,
            &mut texts,
        );
        texts
    }

    /// `last` holds the counters of the element before this one in tree
    /// order. Returns this element's own.
    fn generated_texts_below(
        &self,
        node: NodeId,
        parent: &Counters,
        sibling: Option<&Counters>,
        last: &mut Counters,
        quotes: &mut usize,
        texts: &mut Vec<(NodeId, Vec<GeneratedPiece>)>,
    ) -> Counters {
        let data = self.node(node);
        let style = &data.style;
        let mut counters = inherited(parent, sibling, last);
        self.count(node, style, &mut counters);
        let content = match data.pseudo_kind {
            Some(_) => (style.content.as_deref())
                .map(|items| (items, data.pseudo_origin, &style.quotes)),
            None if style.has_list_marker() => (style.marker_style.as_deref())
                .and_then(|marker| Some((marker.content.as_deref()?, node, &marker.quotes))),
            None => None,
        };
        if let Some((items, origin, marks)) = content {
            let pieces = resolve_generated_items(
                items,
                (!origin.is_none()).then(|| self.node(origin)),
                &counters,
                self.counter_styles(),
                quotes,
                marks,
            );
            texts.push((node, pieces));
        }
        last.clone_from(&counters);
        let mut previous: Option<Counters> = None;
        for child in self.children(node) {
            let data = self.node(child);
            // A box that is not made counts nothing (section 4.6).
            if data.tag == ElementTag::Text || data.style.display == Display::None {
                continue;
            }
            previous = Some(self.generated_texts_below(
                child,
                &counters,
                previous.as_ref(),
                last,
                quotes,
                texts,
            ));
        }
        counters
    }

    /// `counter-reset`, then `counter-increment`, then `counter-set`.
    fn count(&self, node: NodeId, style: &ComputedStyle, counters: &mut Counters) {
        let names_items =
            |operations: &[CounterOperation]| operations.iter().any(|one| one.name == LIST_ITEM);
        for operation in &style.counter_reset {
            self.instantiate(node, operation, counters);
        }
        if self.is_list(node) && !names_items(&style.counter_reset) {
            let (first, step) = self.list_numbering(node);
            let before = CounterOperation {
                name: LIST_ITEM.to_owned(),
                value: first.saturating_sub(step),
            };
            self.instantiate(node, &before, counters);
        }
        let innermost = |counters: &mut Counters, operation: &CounterOperation| {
            let of_name = |counter: &Counter| counter.name == operation.name;
            if !counters.iter().any(of_name) {
                counters.push(Counter {
                    name: operation.name.clone(),
                    creator: node,
                    value: 0,
                });
            }
            counters.iter().rposition(of_name).expect("just made")
        };
        for operation in &style.counter_increment {
            let at = innermost(counters, operation);
            counters[at].value = counters[at].value.saturating_add(operation.value);
        }
        if style.display == Display::ListItem {
            let mut item = CounterOperation {
                name: LIST_ITEM.to_owned(),
                value: 0,
            };
            if !names_items(&style.counter_increment) {
                let at = innermost(counters, &item);
                item.value = self.list_step(counters[at].creator);
                counters[at].value = counters[at].value.saturating_add(item.value);
            }
            if let Some(value) = self.own_ordinal(node) {
                let at = innermost(counters, &item);
                counters[at].value = value;
            }
        }
        for operation in &style.counter_set {
            let at = innermost(counters, operation);
            counters[at].value = operation.value;
        }
    }

    /// A new counter hides one of the same name from an ancestor, and takes
    /// the place of one from this element or an earlier sibling.
    fn instantiate(&self, node: NodeId, operation: &CounterOperation, counters: &mut Counters) {
        let innermost = counters
            .iter()
            .rposition(|counter| counter.name == operation.name);
        if let Some(at) = innermost {
            let creator = counters[at].creator;
            if creator == node || self.node(creator).parent == self.node(node).parent {
                counters.remove(at);
            }
        }
        counters.push(Counter {
            name: operation.name.clone(),
            creator: node,
            value: operation.value,
        });
    }
}

fn inherited(parent: &Counters, sibling: Option<&Counters>, last: &Counters) -> Counters {
    let mut counters = parent.clone();
    let same = |a: &Counter, b: &Counter| a.name == b.name && a.creator == b.creator;
    for counter in sibling.into_iter().flatten() {
        if !counters.iter().any(|known| same(known, counter)) {
            counters.push(counter.clone());
        }
    }
    for counter in &mut counters {
        if let Some(source) = last.iter().find(|source| same(source, counter)) {
            counter.value = source.value;
        }
    }
    counters
}
