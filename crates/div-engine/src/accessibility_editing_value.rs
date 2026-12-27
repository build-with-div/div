//! The rendered value of an HTML editing host, not its accessible name.

use crate::aria::Semantics;
use crate::page_selection::editable_attribute;
use crate::page_text::authored_children;
use div_dom::{ElementTag, NodeId};
use div_style::{Display, Visibility};

impl Semantics<'_> {
    pub(super) fn editing_host_value(&self, root: NodeId) -> Option<String> {
        // Native inputs and textareas use their control state, including its
        // password masking, even when an author sets contenteditable on them.
        if self.native_control(root).is_some()
            || editable_attribute(self.document, root) != Some(true)
        {
            return None;
        }
        // HTML's rendered text collection distinguishes literal line breaks
        // (<br>) from required breaks at the boundaries of block boxes.
        enum Step {
            Enter(NodeId),
            Break(u8),
            Tab,
        }
        let mut pending = Vec::new();
        pending.extend(authored_children(self.document, root).map(Step::Enter));
        pending.reverse();
        let mut value = String::new();
        let mut breaks = 0;
        let push = |value: &mut String, breaks: &mut u8, text: &str| {
            if !text.is_empty() {
                if !value.is_empty() {
                    for _ in 0..*breaks {
                        value.push('\n');
                    }
                }
                *breaks = 0;
                value.push_str(text);
            }
        };
        while let Some(step) = pending.pop() {
            let node = match step {
                Step::Break(lines) => {
                    breaks = breaks.max(lines);
                    continue;
                }
                Step::Tab => {
                    push(&mut value, &mut breaks, "\t");
                    continue;
                }
                Step::Enter(node) => node,
            };
            let data = self.document.node(node);
            if data.style.display == Display::None
                || data.replaced.is_some()
                || self.native_control(node).is_some()
            {
                continue;
            }
            let visible = data.style.visibility == Visibility::Visible;
            match data.tag {
                ElementTag::Text => {
                    if visible {
                        if let Some(text) = self.texts.get(&node) {
                            push(&mut value, &mut breaks, text);
                        }
                    }
                    continue;
                }
                ElementTag::Break => {
                    if visible {
                        push(&mut value, &mut breaks, "\n");
                    }
                    continue;
                }
                _ => {}
            }
            if visible {
                let lines = match data.style.display {
                    _ if data.local_name() == Some("p") => 2,
                    Display::TableCaption | Display::TableRow => 1,
                    display if display.is_block_level() => 1,
                    _ => 0,
                };
                if lines != 0 {
                    breaks = breaks.max(lines);
                    pending.push(Step::Break(lines));
                }
                if data.style.display == Display::TableCell
                    && std::iter::successors(
                        (!data.next_sibling.is_none()).then_some(data.next_sibling),
                        |sibling| {
                            let next = self.document.node(*sibling).next_sibling;
                            (!next.is_none()).then_some(next)
                        },
                    )
                    .any(|sibling| self.document.node(sibling).style.display == Display::TableCell)
                {
                    pending.push(Step::Tab);
                }
            }
            let start = pending.len();
            pending.extend(authored_children(self.document, node).map(Step::Enter));
            pending[start..].reverse();
        }
        (!value.is_empty()).then_some(value)
    }
}
