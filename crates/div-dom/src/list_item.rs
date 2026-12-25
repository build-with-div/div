//! The number of a list item (HTML, "The li element", ordinal value).

use div_style::{CounterStyle, Display};

use crate::tree::format_counter;
use crate::{Document, NodeId};

/// HTML's rules for parsing integers.
fn integer(text: &str) -> Option<i32> {
    let text = text.trim_start_matches(|c: char| c.is_ascii_whitespace());
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let end = digits
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(digits.len());
    let value: i64 = digits[..end].parse().ok()?;
    i32::try_from(if negative { -value } else { value }).ok()
}

impl Document {
    fn is_list(&self, node: NodeId) -> bool {
        matches!(self.node(node).local_name(), Some("ol" | "ul" | "menu"))
    }

    fn is_item(&self, node: NodeId) -> bool {
        let data = self.node(node);
        data.local_name() == Some("li") && data.style.display == Display::ListItem
    }

    /// The text of a list item's marker in `style`, without its suffix.
    pub fn list_item_text(&self, item: NodeId, style: CounterStyle) -> String {
        format_counter(self.list_item_ordinal(item), style)
    }

    /// The ordinal value of a list item: its list's `start`, counted on by
    /// each item before it, or a `value` of its own.
    pub fn list_item_ordinal(&self, item: NodeId) -> i32 {
        let parent = self.node(item).parent;
        let mut owner = parent;
        while !owner.is_none() && !self.is_list(owner) {
            owner = self.node(owner).parent;
        }
        if owner.is_none() {
            owner = parent;
        }
        if owner.is_none() {
            return 1;
        }
        let ordered = self.node(owner).local_name() == Some("ol");
        let reversed = ordered && self.attribute(owner, "reversed").is_some();
        let step = if reversed { -1 } else { 1 };
        let start = self
            .attribute(owner, "start")
            .filter(|_| ordered)
            .and_then(integer);
        let mut next = start.unwrap_or_else(|| match reversed {
            true => i32::try_from(self.count_items(owner)).unwrap_or(i32::MAX),
            false => 1,
        });
        self.find_ordinal(owner, item, step, &mut next).unwrap_or(1)
    }

    fn count_items(&self, owner: NodeId) -> usize {
        self.children(owner)
            .map(|child| {
                usize::from(self.is_item(child))
                    + if self.is_list(child) {
                        0
                    } else {
                        self.count_items(child)
                    }
            })
            .sum()
    }

    /// Numbers the items below `parent` that belong to its list, up to `item`.
    fn find_ordinal(&self, parent: NodeId, item: NodeId, step: i32, next: &mut i32) -> Option<i32> {
        for child in self.children(parent) {
            let mut ordinal = *next;
            if self.is_item(child) {
                if let Some(value) = self.attribute(child, "value").and_then(integer) {
                    ordinal = value;
                }
                *next = ordinal.saturating_add(step);
            }
            if child == item {
                return Some(ordinal);
            }
            if !self.is_list(child) {
                if let Some(found) = self.find_ordinal(child, item, step, next) {
                    return Some(found);
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::integer;

    #[test]
    fn integers_follow_the_html_rules() {
        assert_eq!(integer(" 7th"), Some(7));
        assert_eq!(integer("-3"), Some(-3));
        assert_eq!(integer("+4"), Some(4));
        assert_eq!(integer("x4"), None);
        assert_eq!(integer(""), None);
    }
}
