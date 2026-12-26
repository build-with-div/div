//! The number of a list item, and the text of its marker.
//!
//! The HTML Standard, section 4.4.8 "The li element", defines the ordinal
//! value of an item from its list owner's `start` and `reversed` and from
//! `value`; CSS Lists 3 defines the counter styles and their ". " suffix.
//! Chromium 147's numbers are the cases `marker-ordinals` and `marker-type-*`
//! of `tests/fidelity/fixtures/ua-defaults-v1`.

use div_style::{Display, ListStyleType};

use crate::tree::text_of_pieces;
use crate::{Document, ElementTag, NodeId};

impl Document {
    /// The text of a list item's marker, or `None` for a style that is drawn
    /// as a shape and for `none`. The `content` of its `::marker` comes first.
    pub fn list_marker_text(&self, node: NodeId, kind: ListStyleType) -> Option<String> {
        if let Some(items) = self.node(node).style.marker_content() {
            if items.is_empty() {
                return None;
            }
            if let Some(text) = &self.node(node).marker_text {
                return Some(text.clone());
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
        let (mut next, step) = self.list_numbering(owner);
        let mut found = next;
        self.visit_items(owner, &mut |item| {
            let value = self.own_ordinal(item).unwrap_or(next);
            found = value;
            next = value.saturating_add(step);
            item != node
        });
        found
    }

    /// The number of the first item that `owner` counts, and the step to the
    /// next one.
    pub(crate) fn list_numbering(&self, owner: NodeId) -> (i32, i32) {
        let ordered = self.node(owner).local_name() == Some("ol");
        let step = self.list_step(owner);
        let start = ordered
            .then(|| self.attribute(owner, "start").and_then(parse_integer))
            .flatten();
        let first = match start {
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
        if owner.is_none() {
            return;
        }
        let mut node = self.node(owner).first_child;
        while !node.is_none() {
            let data = self.node(node);
            let rendered = data.tag != ElementTag::Text && data.style.display != Display::None;
            if rendered && data.style.display == Display::ListItem && !visit(node) {
                return;
            }
            let mut next = if rendered && !self.is_list(node) {
                data.first_child
            } else {
                NodeId::NONE
            };
            let mut at = node;
            while next.is_none() && at != owner {
                next = self.node(at).next_sibling;
                if next.is_none() {
                    at = self.node(at).parent;
                }
            }
            if at == owner {
                return;
            }
            node = next;
        }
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
