//! The number of a list item, and the text of its marker.
//!
//! The HTML Standard, section 4.4.8 "The li element", defines the ordinal
//! value of an item from its list owner's `start` and `reversed` and from
//! `value`; CSS Lists 3 defines the counter styles and their ". " suffix.
//! Chromium 147's numbers are the cases `marker-ordinals` and `marker-type-*`
//! of `tests/fidelity/fixtures/ua-defaults-v1`, and the group `numbers` of
//! `tests/fidelity/fixtures/generated-lists-v1`: there `counter-increment` and
//! `counter-set` of an item change its number when they name `list-item`, and
//! `counter-reset` does not.

use div_style::{ComputedStyle, CounterOperation, Display, ListStyleType};

use std::collections::HashMap;

use crate::tree::text_of_pieces;
use crate::{Document, ElementTag, MarkerContent, MarkerPiece, NodeId};

/// The numbers of the items counted so far, by list owner. Layout and the
/// accessibility tree ask for one item after another, and counting each time
/// from the first would take time quadratic in the length of the list. The
/// node arena forgets them before any node can change.
#[derive(Default)]
pub(crate) struct ItemNumbers(HashMap<NodeId, Count>);

impl ItemNumbers {
    #[inline]
    pub(crate) fn forget(&mut self) {
        if !self.0.is_empty() {
            self.0 = HashMap::new();
        }
    }
}

/// How far the items of one owner are counted.
struct Count {
    values: HashMap<NodeId, i32>,
    last: Option<NodeId>,
    /// The number of `last`, or what the first item has without a `value`.
    found: i32,
    /// The number before the next item's.
    before: i32,
    step: i32,
    ended: bool,
}

/// The counter that lists and their items keep (CSS Lists 3, section 4.6).
pub(crate) const LIST_ITEM: &str = "list-item";

/// What `operations` do to the counter `list-item`.
pub(crate) fn named(operations: &[CounterOperation]) -> Option<i32> {
    let mut all = operations.iter().rev();
    all.find(|one| one.name == LIST_ITEM).map(|one| one.value)
}

/// Whether two styles of an item can give it different numbers.
pub(crate) fn number_differs(before: &ComputedStyle, now: &ComputedStyle) -> bool {
    named(&before.counter_set) != named(&now.counter_set)
        || named(&before.counter_increment) != named(&now.counter_increment)
}

impl Document {
    /// The text of a list item's marker, or `None` for a style that is drawn
    /// as a shape and for `none`. The `content` of its `::marker` comes first.
    pub fn list_marker_text(&self, node: NodeId, kind: ListStyleType) -> Option<String> {
        if let Some(items) = self.node(node).style.marker_content() {
            if items.is_empty() {
                return None;
            }
            if let Some(MarkerContent::Pieces(pieces)) = &self.node(node).marker {
                let texts = pieces.iter().filter_map(|piece| match piece {
                    MarkerPiece::Text(text) => Some(text.as_str()),
                    MarkerPiece::Picture(_) => None,
                });
                return Some(texts.collect());
            }
            // Nobody has resolved the counters of this tree yet.
            let mut all = self.generated_contents().into_iter();
            let own = all.find(|(item, _)| *item == node);
            return Some(own.map_or_else(String::new, |(_, pieces)| text_of_pieces(&pieces)));
        }
        match kind {
            ListStyleType::Disc
            | ListStyleType::Circle
            | ListStyleType::Square
            | ListStyleType::DisclosureOpen
            | ListStyleType::DisclosureClosed => None,
            ListStyleType::String(text) => Some(text.as_str().to_owned()),
            kind => {
                let style = kind.counter_style()?;
                let value = self.list_item_value(node);
                Some(self.counter_styles().marker(style, value))
            }
        }
    }

    /// A list item's ordinal value.
    pub fn list_item_value(&self, node: NodeId) -> i32 {
        let owner = self.list_owner(node);
        let mut numbers = self.nodes.numbers().borrow_mut();
        let count = (numbers.0.entry(owner)).or_insert_with(|| self.start_count(owner));
        loop {
            if let Some(value) = count.values.get(&node) {
                return *value;
            }
            if count.ended {
                return count.found;
            }
            let Some(item) = self.next_item(owner, count.last) else {
                count.ended = true;
                continue;
            };
            let style = &self.node(item).style;
            let value = named(&style.counter_set)
                .or_else(|| self.own_ordinal(item))
                .unwrap_or_else(|| {
                    let step = named(&style.counter_increment).unwrap_or(count.step);
                    count.before.saturating_add(step)
                });
            count.last = Some(item);
            count.found = value;
            count.before = value;
            // Outside a list, an item in another one has that as its owner.
            if self.is_list(owner) || self.node(item).parent == owner {
                count.values.insert(item, value);
            }
        }
    }

    /// The count of `owner`'s items before the first.
    fn start_count(&self, owner: NodeId) -> Count {
        let (next, step) = self.list_numbering(owner);
        Count {
            values: HashMap::new(),
            last: None,
            found: next,
            before: next.saturating_sub(step),
            step,
            ended: false,
        }
    }

    /// The number of the first item that `owner` counts, and the step to the
    /// next one.
    pub(crate) fn list_numbering(&self, owner: NodeId) -> (i32, i32) {
        let step = self.list_step(owner);
        let first = match self.list_start(owner) {
            Some(start) => start,
            None if step < 0 => {
                let mut count = 0;
                self.visit_items(owner, &mut |_| {
                    count += 1;
                    true
                });
                count
            }
            None => 1,
        };
        (first, step)
    }

    /// The `start` of a list.
    pub(crate) fn list_start(&self, owner: NodeId) -> Option<i32> {
        (self.node(owner).local_name() == Some("ol"))
            .then(|| self.attribute(owner, "start").and_then(parse_integer))
            .flatten()
    }

    /// The step from one item that `owner` counts to the next.
    pub(crate) fn list_step(&self, owner: NodeId) -> i32 {
        let ordered = self.node(owner).local_name() == Some("ol");
        if ordered && self.attribute(owner, "reversed").is_some() {
            -1
        } else {
            1
        }
    }

    /// The number that an item's `value` attribute gives it.
    pub(crate) fn own_ordinal(&self, item: NodeId) -> Option<i32> {
        (self.node(item).local_name() == Some("li"))
            .then(|| self.attribute(item, "value").and_then(parse_integer))
            .flatten()
    }

    pub(crate) fn is_list(&self, node: NodeId) -> bool {
        matches!(
            self.node(node).local_name(),
            Some("ol" | "ul" | "menu" | "dir")
        )
    }

    /// The nearest list around an item, or its parent when there is none.
    fn list_owner(&self, node: NodeId) -> NodeId {
        let parent = self.node(node).parent;
        let mut ancestor = parent;
        while !ancestor.is_none() {
            if self.is_list(ancestor) {
                return ancestor;
            }
            ancestor = self.node(ancestor).parent;
        }
        parent
    }

    /// Visit the rendered items `owner` numbers, in tree order, until `visit`
    /// returns false.
    pub(crate) fn visit_items(&self, owner: NodeId, visit: &mut dyn FnMut(NodeId) -> bool) {
        let mut last = None;
        while let Some(item) = self.next_item(owner, last) {
            if !visit(item) {
                return;
            }
            last = Some(item);
        }
    }

    /// The first rendered item `owner` numbers behind the item `last` in tree
    /// order, or its first one.
    fn next_item(&self, owner: NodeId, last: Option<NodeId>) -> Option<NodeId> {
        if owner.is_none() {
            return None;
        }
        let mut node = match last {
            Some(last) => self.after(owner, last),
            None => self.node(owner).first_child,
        };
        while !node.is_none() {
            if self.is_rendered(node) && self.node(node).style.display == Display::ListItem {
                return Some(node);
            }
            node = self.after(owner, node);
        }
        None
    }

    fn is_rendered(&self, node: NodeId) -> bool {
        let data = self.node(node);
        data.tag != ElementTag::Text && data.style.display != Display::None
    }

    /// The next node below `owner` in tree order, without the contents of the
    /// lists in it and of what is not rendered.
    fn after(&self, owner: NodeId, node: NodeId) -> NodeId {
        #[cfg(test)]
        tests::STEPS.set(tests::STEPS.get() + 1);
        if self.is_rendered(node) && !self.is_list(node) {
            let child = self.node(node).first_child;
            if !child.is_none() {
                return child;
            }
        }
        let mut at = node;
        while at != owner {
            let data = self.node(at);
            if !data.next_sibling.is_none() {
                return data.next_sibling;
            }
            at = data.parent;
        }
        NodeId::NONE
    }
}

/// HTML's "rules for parsing integers".
fn parse_integer(text: &str) -> Option<i32> {
    let text = text.trim_start_matches(|c: char| c.is_ascii_whitespace());
    let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
    let end = digits
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(digits.len());
    let value: i32 = digits[..end].parse().ok()?;
    Some(if text.starts_with('-') { -value } else { value })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LocalName;
    use std::cell::Cell;

    thread_local! {
        /// The nodes passed on the way from item to item.
        pub(super) static STEPS: Cell<usize> = const { Cell::new(0) };
    }

    fn child(doc: &mut Document, parent: NodeId, name: &str, display: Display) -> NodeId {
        let node = doc.create_node(ElementTag::Div);
        doc.node_mut(node).created_name = Some(LocalName::new(name));
        doc.update_resolved_style(node, |style| style.display = display);
        doc.append_child(parent, node);
        node
    }

    fn list(items: usize) -> (Document, NodeId, Vec<NodeId>) {
        let mut doc = Document::new();
        let root = doc.root();
        let list = child(&mut doc, root, "ol", Display::Block);
        let items = (0..items)
            .map(|_| child(&mut doc, list, "li", Display::ListItem))
            .collect();
        (doc, list, items)
    }

    fn numbers(doc: &Document, items: &[NodeId]) -> Vec<i32> {
        items
            .iter()
            .map(|item| doc.list_item_value(*item))
            .collect()
    }

    #[test]
    fn all_numbers_of_a_list_take_one_walk() {
        const ITEMS: usize = 2_000;
        let (mut doc, list, items) = list(ITEMS);
        for reversed in [false, true] {
            if reversed {
                doc.set_attribute(list, "reversed", "");
            }
            STEPS.set(0);
            let numbers = numbers(&doc, &items);
            let first = if reversed { ITEMS as i32 } else { 1 };
            let step = if reversed { -1 } else { 1 };
            assert!((0..ITEMS as i32).all(|index| numbers[index as usize] == first + step * index));
            // `reversed` counts the items first.
            assert!(STEPS.get() <= 2 * ITEMS, "{} steps", STEPS.get());
        }
    }

    #[test]
    fn numbers_follow_every_change_that_html_counts() {
        // HTML, "The li element": the ordinal value of an li element.
        let (mut doc, list, items) = list(4);
        assert_eq!(numbers(&doc, &items), [1, 2, 3, 4]);
        doc.set_attribute(list, "start", "5");
        assert_eq!(numbers(&doc, &items), [5, 6, 7, 8]);
        doc.set_attribute(items[1], "value", "20");
        assert_eq!(numbers(&doc, &items), [5, 20, 21, 22]);
        doc.update_resolved_style(items[2], |style| style.display = Display::None);
        assert_eq!(doc.list_item_value(items[3]), 21);
        let added = child(&mut doc, list, "li", Display::ListItem);
        assert_eq!(doc.list_item_value(added), 22);
        doc.set_attribute(list, "reversed", "");
        assert_eq!(doc.list_item_value(added), 18);
        doc.node_mut(list).attributes.remove("start");
        assert_eq!(doc.list_item_value(items[0]), 4);
    }

    #[test]
    fn numbers_do_not_depend_on_the_order_they_are_asked_in() {
        let (mut doc, list, items) = list(3);
        let nested = child(&mut doc, items[1], "ul", Display::Block);
        let inner = [(); 2].map(|()| child(&mut doc, nested, "li", Display::ListItem));
        // Without a list, an item counts those below its own parent.
        let root = doc.root();
        let outer = child(&mut doc, root, "div", Display::ListItem);
        let loose = child(&mut doc, outer, "div", Display::ListItem);
        assert_eq!(doc.list_item_value(items[2]), 3);
        assert_eq!(doc.list_item_value(inner[1]), 2);
        assert_eq!(doc.list_item_value(items[0]), 1);
        assert_eq!(doc.list_item_value(loose), 1);
        assert_eq!(doc.list_item_value(outer), 1);
        assert_eq!(doc.list_item_value(inner[0]), 1);
        assert_eq!(doc.list_owner(inner[0]), nested);
        assert_eq!(doc.list_owner(items[0]), list);
    }
}
