//! The number of a list item, and the text of its marker.
//!
//! The HTML Standard, section 4.4.8 "The li element", defines the ordinal
//! value of an item from its list owner's `start` and `reversed` and from
//! `value`; CSS Lists 3 defines the counter styles and their ". " suffix.
//! Chromium 147's numbers are the cases `marker-ordinals` and `marker-type-*`
//! of `tests/fidelity/fixtures/ua-defaults-v1`.

use div_style::{Display, ListStyleType};

use crate::tree::{format_alpha, format_roman};
use crate::{Document, ElementTag, NodeId};

/// `lower-greek` (CSS Counter Styles 3, section 6.2): the 24 letters as an
/// alphabet, without the final sigma. Numbers below one are decimal.
fn lower_greek(value: i32) -> String {
    const LETTERS: [char; 24] = [
        'α', 'β', 'γ', 'δ', 'ε', 'ζ', 'η', 'θ', 'ι', 'κ', 'λ', 'μ', 'ν', 'ξ', 'ο', 'π', 'ρ', 'σ',
        'τ', 'υ', 'φ', 'χ', 'ψ', 'ω',
    ];
    if value < 1 {
        return value.to_string();
    }
    let mut rest = value as usize;
    let mut letters = Vec::new();
    while rest > 0 {
        rest -= 1;
        letters.push(LETTERS[rest % LETTERS.len()]);
        rest /= LETTERS.len();
    }
    letters.iter().rev().collect()
}

impl Document {
    /// The text of a list item's marker, or `None` for a style that is drawn
    /// as a shape and for `none`.
    pub fn list_marker_text(&self, node: NodeId, kind: ListStyleType) -> Option<String> {
        if matches!(
            kind,
            ListStyleType::None
                | ListStyleType::Disc
                | ListStyleType::Circle
                | ListStyleType::Square
                | ListStyleType::DisclosureOpen
                | ListStyleType::DisclosureClosed
        ) {
            return None;
        }
        if let ListStyleType::String(text) = kind {
            return Some(text.as_str().to_owned());
        }
        let value = self.list_item_value(node);
        let number = match kind {
            ListStyleType::DecimalLeadingZero if (-9..=9).contains(&value) => {
                let sign = if value < 0 { "-" } else { "" };
                format!("{sign}0{}", value.unsigned_abs())
            }
            ListStyleType::LowerAlpha => format_alpha(value, false),
            ListStyleType::UpperAlpha => format_alpha(value, true),
            ListStyleType::LowerGreek => lower_greek(value),
            ListStyleType::LowerRoman => format_roman(value, false),
            ListStyleType::UpperRoman => format_roman(value, true),
            _ => value.to_string(),
        };
        Some(number + ". ")
    }

    /// A list item's ordinal value.
    pub fn list_item_value(&self, node: NodeId) -> i32 {
        let owner = self.list_owner(node);
        let ordered = self.node(owner).local_name() == Some("ol");
        let reversed = ordered && self.attribute(owner, "reversed").is_some();
        let start = ordered
            .then(|| self.attribute(owner, "start").and_then(parse_integer))
            .flatten();
        let step = if reversed { -1 } else { 1 };
        let mut next = match start {
            Some(start) => start,
            None if reversed => {
                let mut count = 0;
                self.visit_items(owner, &mut |_| {
                    count += 1;
                    true
                });
                count
            }
            None => 1,
        };
        let mut found = next;
        self.visit_items(owner, &mut |item| {
            let value = (self.node(item).local_name() == Some("li"))
                .then(|| self.attribute(item, "value").and_then(parse_integer))
                .flatten()
                .unwrap_or(next);
            found = value;
            next = value.saturating_add(step);
            item != node
        });
        found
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
