//! The text of each text node as the page shows it: white space collapsed
//! the way CSS Text 3 describes, and `text-transform` applied.
//!
//! This needs computed style only, so it also covers text that layout has
//! clipped or scrolled away.

use div_dom::{Document, ElementTag, NodeId};
use div_style::{Display, Float, WhiteSpaceCollapse};
use std::collections::HashMap;

/// One inline formatting context.
struct Flow {
    /// A space here would follow a space or start a line.
    after_space: bool,
    /// The text whose last character is a space that the line's end removes.
    trailing: Option<NodeId>,
}

impl Flow {
    fn new() -> Self {
        Self {
            after_space: true,
            trailing: None,
        }
    }

    fn end_line(&mut self, texts: &mut HashMap<NodeId, String>) {
        if let Some(node) = self.trailing.take() {
            if let Some(text) = texts.get_mut(&node) {
                text.pop();
                if text.is_empty() {
                    texts.remove(&node);
                }
            }
        }
        self.after_space = true;
    }
}

/// How an element's box stands in the line around it.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// Its content belongs to the line.
    Inline,
    /// One unbreakable object in the line.
    Atomic,
    /// It ends the line before it and starts a new one after it.
    Block,
    /// Out of the line altogether.
    Outside,
}

fn kind(document: &Document, node: NodeId) -> Kind {
    let data = document.node(node);
    if data.style.is_out_of_flow() || data.style.float != Float::None {
        return Kind::Outside;
    }
    let in_flex_or_grid = !data.parent.is_none()
        && matches!(
            document.node(data.parent).style.display,
            Display::Flex | Display::InlineFlex | Display::Grid | Display::InlineGrid
        );
    match data.style.display {
        Display::Contents => Kind::Inline,
        _ if in_flex_or_grid => Kind::Block,
        Display::Inline
            if data.replaced.is_some() || data.form_control.is_some() || is_replaced(data.tag) =>
        {
            Kind::Atomic
        }
        Display::Inline => Kind::Inline,
        Display::InlineBlock | Display::InlineFlex | Display::InlineGrid | Display::InlineTable => {
            Kind::Atomic
        }
        _ => Kind::Block,
    }
}

fn is_replaced(tag: ElementTag) -> bool {
    matches!(
        tag,
        ElementTag::Image
            | ElementTag::Canvas
            | ElementTag::Svg
            | ElementTag::IFrame
            | ElementTag::Object
            | ElementTag::Embed
            | ElementTag::Audio
            | ElementTag::Video
    )
}

/// Whether the element puts its content on lines of its own, for the space
/// between two pieces of a name.
pub(crate) fn separates_words(document: &Document, node: NodeId) -> bool {
    matches!(kind(document, node), Kind::Block | Kind::Atomic)
        && !is_replaced(document.node(node).tag)
        && !(document.node(node).form_control.is_some()
            && document.node(node).style.display.is_inline_level())
}

pub(crate) fn rendered_texts(document: &Document, order: &[NodeId]) -> HashMap<NodeId, String> {
    let mut texts = HashMap::new();
    let Some(root) = order.first() else {
        return texts;
    };
    enum Step {
        Enter(NodeId),
        Leave(Kind),
    }
    let mut flows = vec![Flow::new()];
    let mut stack = vec![Step::Enter(*root)];
    while let Some(step) = stack.pop() {
        let node = match step {
            Step::Enter(node) => node,
            Step::Leave(kind) => {
                if let Some(mut flow) = flows.pop() {
                    flow.end_line(&mut texts);
                }
                if let (Kind::Block, Some(flow)) = (kind, flows.last_mut()) {
                    flow.end_line(&mut texts);
                }
                continue;
            }
        };
        let data = document.node(node);
        if data.style.display == Display::None {
            continue;
        }
        let Some(flow) = flows.last_mut() else {
            continue;
        };
        match data.tag {
            ElementTag::Text => {
                let source = data.text.as_deref().unwrap_or("");
                let shown = div_text::transform::apply_text_transform(
                    source,
                    data.style.text_transform,
                    data.style.locale.as_deref(),
                );
                add_text(
                    node,
                    &shown,
                    data.style.white_space_collapse,
                    flow,
                    &mut texts,
                );
                continue;
            }
            ElementTag::Break => {
                flow.end_line(&mut texts);
                continue;
            }
            _ => {}
        }
        let kind = kind(document, node);
        match kind {
            Kind::Inline => {}
            Kind::Atomic => {
                flow.trailing = None;
                flow.after_space = false;
            }
            Kind::Block => flow.end_line(&mut texts),
            Kind::Outside => {}
        }
        if kind != Kind::Inline {
            flows.push(Flow::new());
            stack.push(Step::Leave(kind));
        }
        let start = stack.len();
        stack.extend(document.children(node).map(Step::Enter));
        stack[start..].reverse();
    }
    texts
}

fn add_text(
    node: NodeId,
    source: &str,
    collapse: WhiteSpaceCollapse,
    flow: &mut Flow,
    texts: &mut HashMap<NodeId, String>,
) {
    if source.is_empty() {
        return;
    }
    if matches!(
        collapse,
        WhiteSpaceCollapse::Preserve | WhiteSpaceCollapse::BreakSpaces
    ) {
        flow.trailing = None;
        flow.after_space = source.ends_with('\n');
        texts.insert(node, source.to_owned());
        return;
    }
    let mut text = String::with_capacity(source.len());
    for character in source.chars() {
        match character {
            '\n' if collapse == WhiteSpaceCollapse::PreserveBreaks => {
                if text.ends_with(' ') {
                    text.pop();
                }
                text.push('\n');
                flow.after_space = true;
            }
            ' ' | '\t' | '\n' | '\r' | '\u{c}' => {
                if !flow.after_space {
                    text.push(' ');
                    flow.after_space = true;
                }
            }
            character => {
                text.push(character);
                flow.after_space = false;
            }
        }
    }
    if text.is_empty() {
        return;
    }
    flow.trailing = text.ends_with(' ').then_some(node);
    texts.insert(node, text);
}
