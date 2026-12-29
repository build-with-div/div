//! The style sheets and the cascade of an SVG file: its `style` elements,
//! presentation attributes and `style` attributes.
//!
//! The file is a document of its own that nothing changes after it is read,
//! so each element is styled once, from the root down.

use div_dom::{AttributeNamespace, Document, Namespace, NodeId};
use div_style::selector::{
    AttributeMatcher, AttributeSelector, Combinator, Compound, PseudoClass, Selector,
    SimpleSelector, Specificity,
};
use div_style::selector_parser::parse_selector_list;
use div_style::{
    apply_to_computed, parse_style_attribute, AuthoredStyleDeclarations, ComputedStyle, Display,
    InlineDeclaration, Length, LengthValue, Overflow, StyleProperty, StyleValue,
};

use super::attributes::{svg_declared_properties, svg_presentation_declarations};

/// The rules of a file's `style` elements, in source order.
#[derive(Default)]
pub(super) struct Sheet {
    rules: Vec<Rule>,
}

struct Rule {
    selectors: Vec<Selector>,
    declarations: Vec<InlineDeclaration>,
}

impl Sheet {
    /// Add the rules of one `style` element. What CSS does not know is
    /// dropped by itself (CSS Syntax 3, section 9). At-rules are dropped
    /// too: `@media` is not read in a file yet.
    pub fn add(&mut self, text: &str) {
        let text = without_comments(text);
        let mut rest = text.trim_start();
        while !rest.is_empty() {
            if let Some(after) = rest
                .strip_prefix("<!--")
                .or_else(|| rest.strip_prefix("-->"))
            {
                rest = after.trim_start();
                continue;
            }
            let end = find(rest, &['{', ';']);
            let is_statement = rest.starts_with('@') && rest[end..].starts_with(';');
            if is_statement {
                rest = rest[end + 1..].trim_start();
                continue;
            }
            let open = find(rest, &['{']);
            let prelude = &rest[..open];
            let block = rest.get(open + 1..).unwrap_or("");
            let close = find(block, &['}']);
            rest = block.get(close + 1..).unwrap_or("").trim_start();
            if prelude.starts_with('@') {
                continue;
            }
            if let Ok(selectors) = parse_selector_list(prelude.trim(), None) {
                self.rules.push(Rule {
                    selectors,
                    declarations: parse_style_attribute(&block[..close]).declarations,
                });
            }
        }
    }

    /// The declarations that apply to `node`, weakest first.
    fn matching(&self, doc: &Document, node: NodeId) -> Vec<&InlineDeclaration> {
        let mut matched: Vec<(Specificity, &Rule)> = self
            .rules
            .iter()
            .filter_map(|rule| {
                rule.selectors
                    .iter()
                    .filter(|selector| matches(doc, node, selector))
                    .map(Selector::specificity)
                    .max()
                    .map(|specificity| (specificity, rule))
            })
            .collect();
        matched.sort_by_key(|(specificity, _)| *specificity);
        matched
            .into_iter()
            .flat_map(|(_, rule)| &rule.declarations)
            .collect()
    }
}

/// The text with each comment replaced by a space.
fn without_comments(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("/*") {
        output.push_str(before);
        output.push(' ');
        rest = after.split_once("*/").map_or("", |(_, after)| after);
    }
    output.push_str(rest);
    output
}

/// Where the first of `wanted` is, outside strings and nested brackets, or
/// the end of the text.
fn find(text: &str, wanted: &[char]) -> usize {
    let mut depth = 0_usize;
    let mut quote = None;
    let mut characters = text.char_indices();
    while let Some((index, character)) = characters.next() {
        match (quote, character) {
            (_, '\\') => {
                characters.next();
            }
            (Some(open), _) if character == open => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(character),
            (None, _) if depth == 0 && wanted.contains(&character) => return index,
            (None, '{' | '(' | '[') => depth += 1,
            (None, '}' | ')' | ']') => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    text.len()
}

fn is_element(doc: &Document, node: NodeId) -> bool {
    doc.node(node).namespace == Namespace::Svg
}

fn parent(doc: &Document, node: NodeId) -> Option<NodeId> {
    let parent = doc.node(node).parent;
    (!parent.is_none() && is_element(doc, parent)).then_some(parent)
}

/// Where `node` is among the elements of its parent, and how many there are.
fn position(doc: &Document, node: NodeId) -> (usize, Vec<NodeId>) {
    let siblings: Vec<NodeId> = doc
        .children(doc.node(node).parent)
        .filter(|child| is_element(doc, *child))
        .collect();
    let index = siblings.iter().position(|sibling| *sibling == node);
    (index.unwrap_or(0), siblings)
}

fn matches(doc: &Document, node: NodeId, selector: &Selector) -> bool {
    selector.pseudo_element.is_none()
        && matches_compound(doc, node, &selector.subject)
        && matches_leftwards(doc, node, &selector.ancestors)
}

fn matches_leftwards(doc: &Document, node: NodeId, rest: &[(Combinator, Compound)]) -> bool {
    let Some(((combinator, compound), rest)) = rest.split_first() else {
        return true;
    };
    let here =
        |node: NodeId| matches_compound(doc, node, compound) && matches_leftwards(doc, node, rest);
    match combinator {
        Combinator::Child => parent(doc, node).is_some_and(here),
        Combinator::Descendant => {
            std::iter::successors(parent(doc, node), |node| parent(doc, *node)).any(here)
        }
        Combinator::NextSibling => {
            let (index, siblings) = position(doc, node);
            index > 0 && here(siblings[index - 1])
        }
        Combinator::SubsequentSibling => {
            let (index, siblings) = position(doc, node);
            siblings[..index].iter().rev().copied().any(here)
        }
    }
}

fn matches_compound(doc: &Document, node: NodeId, compound: &Compound) -> bool {
    let data = doc.node(node);
    compound.simple.iter().all(|simple| match simple {
        SimpleSelector::Universal => true,
        SimpleSelector::Tag(name) => data
            .local_name()
            .is_some_and(|local| local.eq_ignore_ascii_case(name)),
        SimpleSelector::Id(id) => data.plain_attribute("id") == Some(id),
        SimpleSelector::Class(class) => data
            .plain_attribute("class")
            .is_some_and(|classes| classes.split_ascii_whitespace().any(|word| word == class)),
        SimpleSelector::Attribute(selector) => matches_attribute(doc, node, selector),
        SimpleSelector::PseudoClass(pseudo) => matches_pseudo_class(doc, node, pseudo),
    })
}

fn matches_attribute(doc: &Document, node: NodeId, selector: &AttributeSelector) -> bool {
    let Some(value) = doc
        .node(node)
        .attributes
        .entries()
        .iter()
        .find(|attribute| {
            attribute.namespace() == AttributeNamespace::None
                && attribute.local_name().eq_ignore_ascii_case(&selector.name)
        })
        .map(|attribute| attribute.value())
    else {
        return false;
    };
    let fold = |text: &str| {
        if selector.case_insensitive {
            text.to_ascii_lowercase()
        } else {
            text.to_owned()
        }
    };
    let value = fold(value);
    // Selectors 4, section 6.2: an empty string is part of no value.
    let part = |text: &str| Some(fold(text)).filter(|text| !text.is_empty());
    match &selector.matcher {
        AttributeMatcher::Present => true,
        AttributeMatcher::Exact(text) => value == fold(text),
        AttributeMatcher::Includes(text) => {
            let text = fold(text);
            value.split_ascii_whitespace().any(|word| word == text)
        }
        AttributeMatcher::DashMatch(text) => value
            .strip_prefix(&fold(text))
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('-')),
        AttributeMatcher::Prefix(text) => part(text).is_some_and(|text| value.starts_with(&text)),
        AttributeMatcher::Suffix(text) => part(text).is_some_and(|text| value.ends_with(&text)),
        AttributeMatcher::Substring(text) => part(text).is_some_and(|text| value.contains(&text)),
    }
}

/// Nothing in an image is hovered, focused or a form control, so only the
/// pseudo-classes about the tree can match.
fn matches_pseudo_class(doc: &Document, node: NodeId, pseudo: &PseudoClass) -> bool {
    let any = |selectors: &[Selector]| {
        selectors
            .iter()
            .any(|selector| matches(doc, node, selector))
    };
    match pseudo {
        PseudoClass::Root | PseudoClass::Scope => parent(doc, node).is_none(),
        PseudoClass::Empty => doc.children(node).next().is_none(),
        PseudoClass::FirstChild => position(doc, node).0 == 0,
        PseudoClass::LastChild => {
            let (index, siblings) = position(doc, node);
            index + 1 == siblings.len()
        }
        PseudoClass::OnlyChild => position(doc, node).1.len() == 1,
        PseudoClass::NthChild { step, offset, of } => {
            let (index, siblings) = position(doc, node);
            let counts = |sibling: NodeId| {
                of.as_ref().map_or(true, |selectors| {
                    selectors
                        .iter()
                        .any(|selector| matches(doc, sibling, selector))
                })
            };
            if !counts(node) {
                return false;
            }
            let earlier = siblings[..index].iter().filter(|node| counts(**node));
            let distance = earlier.count() as i64 + 1 - i64::from(*offset);
            match i64::from(*step) {
                0 => distance == 0,
                step => distance % step == 0 && distance / step >= 0,
            }
        }
        PseudoClass::Is(selectors) | PseudoClass::Where(selectors) => any(selectors),
        PseudoClass::Not(selectors) => !any(selectors),
        _ => false,
    }
}

/// Compute the styles of `node` and everything in it.
pub(super) fn style_tree(doc: &mut Document, root: NodeId, sheet: &Sheet) {
    let mut pending = vec![(root, ComputedStyle::initial())];
    while let Some((node, parent)) = pending.pop() {
        // `rem` is relative to the root element, once that has its size.
        let root_font_size = (node != root).then(|| doc.node(root).style.font_size);
        let (style, declared) = computed_style(doc, node, sheet, &parent, root_font_size);
        pending.extend(doc.children(node).map(|child| (child, style.clone())));
        doc.node_mut(node).svg_declared = declared;
        doc.install_computed_style(node, style);
    }
}

fn computed_style(
    doc: &Document,
    node: NodeId,
    sheet: &Sheet,
    parent: &ComputedStyle,
    root_font_size: Option<f32>,
) -> (ComputedStyle, u32) {
    let data = doc.node(node);
    let element = data.local_name().unwrap_or("");
    let mut style = ComputedStyle::initial();
    style.inherit_properties_from(parent);
    // SVG 2's own style sheet.
    let has_viewport = matches!(
        element,
        "svg" | "symbol" | "image" | "marker" | "pattern" | "foreignObject"
    );
    let mut style = style.derive(|style| {
        style.display = Display::Inline;
        if has_viewport {
            style.overflow_x = Overflow::Hidden;
            style.overflow_y = Overflow::Hidden;
        }
        style.transform_origin = (Length::px(0.0), Length::px(0.0));
    });

    let mut declarations = AuthoredStyleDeclarations::default();
    let mut declare = |property: StyleProperty, value: StyleValue| {
        // The list keeps the later of two declarations. It fails only when
        // memory runs out.
        let _ = declarations.try_set_validated(property, value);
    };
    for attribute in data.attributes.entries() {
        if attribute.namespace() != AttributeNamespace::None {
            continue;
        }
        let value = Some(attribute.value());
        for (property, value) in
            svg_presentation_declarations(element, attribute.local_name(), value)
        {
            if let Some(value) = value {
                declare(property, value);
            }
        }
    }
    let own = data.plain_attribute("style").map(parse_style_attribute);
    let own = own.iter().flat_map(|parsed| &parsed.declarations);
    let rules = sheet.matching(doc, node);
    let written: Vec<&InlineDeclaration> = rules.into_iter().chain(own).collect();
    for important in [false, true] {
        for declaration in &written {
            if declaration.important == important {
                declare(declaration.property, declaration.value.clone());
            }
        }
    }

    // `font-size` first and `color` next: other values are relative to them.
    let order = |property| match property {
        StyleProperty::FontSize => 0,
        StyleProperty::Color => 1,
        _ => 2,
    };
    let mut contributions: Vec<_> = declarations.contributions().iter().collect();
    contributions.sort_by_key(|contribution| order(contribution.property()));
    for contribution in contributions {
        match contribution.value() {
            StyleValue::Wide(keyword) => contribution.project_wide(&mut style, *keyword, parent),
            // A value that does not fit the property leaves it as it was.
            value => {
                let property = contribution.property();
                let root = match property {
                    StyleProperty::FontSize => root_font_size.unwrap_or(16.0),
                    _ => root_font_size.unwrap_or(style.font_size),
                };
                let length = match value {
                    StyleValue::Length(length) if property != StyleProperty::LineHeight => {
                        let length = length.resolve((0.0, 0.0), style.font_size, root);
                        Some(StyleValue::Length(LengthValue::Computed(length)))
                    }
                    _ => None,
                };
                let value = length.as_ref().unwrap_or(value);
                let _ = apply_to_computed(&mut style, property, value, (0.0, 0.0));
            }
        }
    }
    style.resolve_current_color_dependencies();
    let declared = svg_declared_properties(&declarations);
    (style, declared)
}
