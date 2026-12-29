//! Style sheet text, read at macro time (RFC 0001).
//!
//! [`parse_stylesheet`] reads the CSS of `stylesheet!` into rules and layer
//! statements, in source order. It follows CSS Syntax Level 3 for the shape
//! of rules and blocks and CSS Nesting for nested style rules, and accepts
//! the subset of CSS the cascade supports:
//!
//! - style rules, with nested style rules (`&` and implicit nesting);
//! - `@layer`, with sublayers, dotted names and anonymous layers;
//! - `@media`, `@supports`, `@container`, `@scope` and `@starting-style`;
//!   these and `@layer` blocks nest in each other and in style rules;
//! - `@property`, `@keyframes`, `@font-face` and `@counter-style`;
//! - `@page` with its margin boxes.
//!
//! [`parse_stylesheet`] makes anything else an error that names the
//! construct, never a rule that silently applies nothing.
//! [`parse_stylesheet_as_browser`] leaves such things out as a browser does,
//! and reports them.

use std::ops::Range;

use crate::container_query::{parse_container_condition, ContainerQuery};
use crate::counter_names::styles::CounterStyleRule;
use crate::declaration_block::css_newlines::{ends_string, escape_end};
use crate::declaration_block::{
    parse_declaration, strip_comments, trimmed_range, BlockDeclaration, BlockTarget,
};
use crate::font_face_rule::FontFaceRule;
use crate::media_query::{parse_media_query_list, MediaQueryListData};
use crate::registered_property::PropertyRegistration;
use crate::selector::{
    PseudoClass, RelativeSelector, Selector, SelectorList, SimpleSelector, StyleScope,
};
use crate::selector_parser::{
    parse_scoped_selector_list, parse_scoped_selector_list_forgiving, parse_selector_list,
    parse_selector_list_forgiving, scoping_root, SelectorError,
};
use crate::stylesheet::page_rule::{
    parse_page_selector, MarginBox, MarginBoxRule, PageRule, PageSize,
};
use crate::stylesheet::{LayeredCounterStyle, LayeredFontFace, LayeredPage, LayeredProperty};

/// One style rule of the sheet, with nesting already resolved: its selectors
/// are complete, and its declarations are the ones written directly in its
/// block before the next nested rule, or after one.
#[derive(Debug, Clone, PartialEq)]
pub struct SheetRule {
    pub selectors: Vec<Selector>,
    pub declarations: Vec<BlockDeclaration>,
    pub layer: Option<String>,
    /// The query lists of the `@media` rules around the rule, outermost
    /// first. The rule applies while every one matches.
    pub media: Vec<MediaQueryListData>,
    /// The `@container` conditions around the rule, outermost first.
    pub containers: Vec<ContainerQuery>,
    /// The `@scope` rules around the rule, outermost first.
    pub scopes: Vec<StyleScope>,
    /// Whether the rule is inside `@starting-style`.
    pub starting_style: bool,
}

/// A statement of the sheet, in source order.
#[derive(Debug, Clone, PartialEq)]
pub enum SheetItem {
    /// Declares layers in order, as `@layer a, b;` does. The name of a layer
    /// in another one starts with the outer one's and a dot; that of an
    /// anonymous one is U+0000 and a number.
    Layers {
        names: Vec<String>,
        media: Vec<MediaQueryListData>,
    },
    Rule(SheetRule),
    Keyframes(SheetKeyframes),
    FontFace(LayeredFontFace),
    Property(LayeredProperty),
    CounterStyle(LayeredCounterStyle),
    Page(LayeredPage),
}

/// An `@keyframes` rule.
#[derive(Debug, Clone, PartialEq)]
pub struct SheetKeyframes {
    pub name: String,
    /// Each block's offsets and declarations.
    pub frames: Vec<(Vec<f64>, Vec<BlockDeclaration>)>,
    pub layer: Option<String>,
    pub media: Vec<MediaQueryListData>,
}

/// Something the sheet cannot accept, with its byte range in the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetError {
    pub message: String,
    pub source: Range<usize>,
    /// Valid CSS that Div does not implement, rather than a mistake.
    pub unsupported: bool,
}

/// Parse a style sheet. Every error is reported, not only the first.
pub fn parse_stylesheet(text: &str) -> Result<Vec<SheetItem>, Vec<SheetError>> {
    let cleaned = match strip_comments(text) {
        Ok(cleaned) => cleaned,
        Err(error) => {
            return Err(vec![SheetError {
                message: error.message,
                source: error.source,
                unsupported: false,
            }])
        }
    };
    let (items, errors) = parse(&cleaned, false);
    if errors.is_empty() {
        Ok(items)
    } else {
        Err(errors)
    }
}

/// Parse a style sheet as a browser does (CSS Syntax 3, section 5): a
/// declaration, selector or rule that is wrong is left out and the rest
/// applies. The errors say what was left out.
pub fn parse_stylesheet_as_browser(text: &str) -> (Vec<SheetItem>, Vec<SheetError>) {
    parse(&blank_comments(text), true)
}

fn parse(text: &str, browser: bool) -> (Vec<SheetItem>, Vec<SheetError>) {
    let mut parser = SheetParser {
        text,
        browser,
        items: Vec::new(),
        errors: Vec::new(),
        layers: Vec::new(),
        anonymous: 0,
        depth: 0,
        expanded: 0,
    };
    parser.top_level(0..text.len(), &Scope::default());
    (parser.items, parser.errors)
}

/// Every class name the rules' selectors use, in order of first appearance,
/// including those inside `:is()`, `:where()`, `:not()`, `:has()` and
/// `:nth-child(of ...)`.
pub fn class_names(items: &[SheetItem]) -> Vec<String> {
    let mut names = Vec::new();
    for item in items {
        if let SheetItem::Rule(rule) = item {
            let scopes = rule.scopes.iter();
            for selector in scopes
                .flat_map(|scope| scope.start.iter().chain(&scope.end))
                .chain(&rule.selectors)
            {
                selector_classes(selector, &mut names);
            }
        }
    }
    names
}

fn selector_classes(selector: &Selector, names: &mut Vec<String>) {
    let compounds = std::iter::once(&selector.subject)
        .chain(selector.ancestors.iter().map(|(_, compound)| compound));
    // Ancestors are stored right to left; report classes left to right.
    let mut compounds: Vec<_> = compounds.collect();
    compounds.reverse();
    for compound in compounds {
        for simple in &compound.simple {
            match simple {
                SimpleSelector::Class(name) => {
                    if !names.contains(name) {
                        names.push(name.clone());
                    }
                }
                SimpleSelector::PseudoClass(pseudo) => pseudo_classes(pseudo, names),
                _ => {}
            }
        }
    }
}

fn pseudo_classes(pseudo: &PseudoClass, names: &mut Vec<String>) {
    match pseudo {
        PseudoClass::Is(list) | PseudoClass::Where(list) | PseudoClass::Not(list) => {
            for selector in list {
                selector_classes(selector, names);
            }
        }
        PseudoClass::NthChild { of: Some(list), .. }
        | PseudoClass::NthLastChild { of: Some(list), .. } => {
            for selector in list {
                selector_classes(selector, names);
            }
        }
        PseudoClass::Has(list) => {
            for RelativeSelector { selector, .. } in list {
                selector_classes(selector, names);
            }
        }
        _ => {}
    }
}

/// One item of a list of rules or of a block's contents.
enum Item {
    /// `@name prelude;` or `@name prelude { block }`.
    AtRule {
        name: String,
        whole: Range<usize>,
        prelude: Range<usize>,
        block: Option<Range<usize>>,
    },
    /// `prelude { block }`.
    Qualified {
        prelude: Range<usize>,
        block: Range<usize>,
    },
    /// Text up to the next top-level `;` that opens no block.
    Declaration(Range<usize>),
}

/// What surrounds a rule: its cascade layer and the conditions it is under.
#[derive(Debug, Clone, Default)]
struct Scope {
    layer: Option<String>,
    media: Vec<MediaQueryListData>,
    containers: Vec<ContainerQuery>,
    scopes: Vec<StyleScope>,
    starting_style: bool,
    /// Directly inside `@scope`, not in a style rule there.
    in_scope: bool,
}

struct SheetParser<'a> {
    text: &'a str,
    /// Read as a browser does: leave out what is wrong and keep the rest.
    browser: bool,
    items: Vec<SheetItem>,
    errors: Vec<SheetError>,
    /// The layers declared so far, each with the media queries around it.
    layers: Vec<(String, Vec<MediaQueryListData>)>,
    anonymous: u32,
    /// The blocks around the one being read.
    depth: usize,
    /// The simple selectors the rules read so far stand for.
    expanded: usize,
}

/// How deep rules may be nested, as conditional groups, layers and style
/// rules. More than any real sheet has; the parser recurses once for each.
const MAX_RULE_NESTING: usize = 32;

/// How many simple selectors the rules of a sheet may stand for beyond the
/// number of its bytes, with the parent's in place of each `&`. Matching and
/// indexing a rule goes through them all, and a few nested lines can stand
/// for billions. Ten selectors in each of five nested rules are 100,000.
const MAX_NESTED_SELECTORS: usize = 1 << 21;

impl SheetParser<'_> {
    /// The text is not CSS, or CSS gives it no meaning: a browser drops it.
    fn error(&mut self, message: impl Into<String>, source: Range<usize>) {
        self.errors.push(SheetError {
            message: message.into(),
            source,
            unsupported: false,
        });
    }

    /// Valid CSS that Div does not implement: a browser keeps it.
    fn unsupported(&mut self, message: impl Into<String>, source: Range<usize>) {
        self.errors.push(SheetError {
            message: message.into(),
            source,
            unsupported: true,
        });
    }

    fn snippet(&self, range: &Range<usize>) -> String {
        snippet(self.text, range)
    }

    /// The rules of a sheet, or of a conditional group or layer block at the
    /// top level.
    fn top_level(&mut self, range: Range<usize>, scope: &Scope) {
        for item in self.items_in(range, true) {
            match item {
                Item::AtRule {
                    name,
                    whole,
                    prelude,
                    block,
                } => self.at_rule(&name, whole, prelude, block, scope, None),
                Item::Qualified { prelude, block } => self.style_rule(prelude, block, scope, None),
                Item::Declaration(range) => {
                    let snippet = self.snippet(&range);
                    self.error(
                        format!("`{snippet}`: a declaration outside a style rule"),
                        range,
                    );
                }
            }
        }
    }

    /// The contents of a conditional group or layer block: rules, or inside
    /// a style rule also declarations of `selectors`.
    fn group(&mut self, block: Range<usize>, scope: &Scope, selectors: Option<&SelectorList>) {
        if self.depth == MAX_RULE_NESTING {
            return self.unsupported("the rules are nested too deeply", block);
        }
        self.depth += 1;
        match selectors {
            Some(selectors) => self.style_block(block, selectors, scope),
            None => self.top_level(block, scope),
        }
        self.depth -= 1;
    }

    /// An at-rule; `selectors` are those of the style rule it is nested in.
    fn at_rule(
        &mut self,
        name: &str,
        whole: Range<usize>,
        prelude: Range<usize>,
        block: Option<Range<usize>>,
        scope: &Scope,
        selectors: Option<&SelectorList>,
    ) {
        let lowercase = name.to_ascii_lowercase();
        let group = matches!(
            lowercase.as_str(),
            "layer" | "media" | "supports" | "container" | "scope" | "starting-style"
        );
        // Directly in `@scope` there is no style rule around, and Chrome 147
        // reads rules alone in a group (`selectors-cascade-v1`).
        let selectors = selectors.filter(|_| !scope.in_scope);
        if selectors.is_some() && !group {
            // CSS Nesting allows no other rule there.
            let message = format!("`@{name}` inside a style rule is not supported");
            return self.error(message, whole);
        }
        match lowercase.as_str() {
            "layer" => self.layer_rule(whole, prelude, block, scope, selectors),
            "media" => {
                let Some(block) = block else {
                    return self.error("`@media` needs a block", whole);
                };
                let parsed = parse_media_query_list(&self.text[prelude.clone()]);
                if !parsed.problems.is_empty() {
                    let source = trimmed_range(self.text, prelude);
                    for problem in parsed.problems {
                        let unsupported = problem.contains("not supported");
                        self.errors.push(SheetError {
                            message: format!("`@media`: {problem}"),
                            source: source.clone(),
                            unsupported,
                        });
                    }
                    // A browser keeps the rule, with `not all` for a query
                    // it cannot read.
                    if !self.browser {
                        return;
                    }
                }
                let mut scope = scope.clone();
                scope.media.push(parsed.list);
                self.group(block, &scope, selectors);
            }
            "supports" => {
                let Some(block) = block else {
                    return self.error("`@supports` needs a block", whole);
                };
                match crate::supports::evaluate(&self.text[prelude]) {
                    Ok(true) => self.group(block, scope, selectors),
                    Ok(false) => {}
                    Err(message) => self.error(message, whole),
                }
            }
            "container" => {
                let Some(block) = block else {
                    return self.error("`@container` needs a block", whole);
                };
                match parse_container_condition(&self.text[prelude.clone()]) {
                    Ok((query, problems)) => {
                        let source = trimmed_range(self.text, prelude);
                        let failed = !problems.is_empty();
                        for problem in problems {
                            self.unsupported(format!("`@container`: {problem}"), source.clone());
                        }
                        if failed && !self.browser {
                            return;
                        }
                        let mut scope = scope.clone();
                        scope.containers.push(query);
                        self.group(block, &scope, selectors);
                    }
                    Err(message) => self.error(message, whole),
                }
            }
            "scope" => {
                let Some(block) = block else {
                    return self.error("`@scope` needs a block", whole);
                };
                if let Some(limits) = self.scope_prelude(prelude, scope, selectors) {
                    let mut scope = scope.clone();
                    scope.scopes.push(limits);
                    scope.in_scope = true;
                    self.group(block, &scope, Some(&scoping_root()));
                }
            }
            // CSS Transitions 2, section 2.3.
            "starting-style" => match block {
                Some(block) if self.text[prelude].trim().is_empty() => {
                    let mut scope = scope.clone();
                    scope.starting_style = true;
                    self.group(block, &scope, selectors);
                }
                _ => self.error(
                    "`@starting-style` needs a block, and nothing before it",
                    whole,
                ),
            },
            "property" => match block {
                Some(block) => self.property_rule(whole, prelude, block, scope),
                None => self.error("`@property` needs a block", whole),
            },
            "keyframes" | "-webkit-keyframes" => match block {
                Some(block) => self.keyframes_rule(whole, prelude, block, scope),
                None => self.error("`@keyframes` needs a block", whole),
            },
            "position-try" => match block {
                Some(block) => self.position_try_rule(whole, prelude, block, scope),
                None => self.error("`@position-try` needs a block", whole),
            },
            "font-face" => match block {
                Some(block) if self.text[prelude].trim().is_empty() => {
                    self.font_face_rule(whole, block, scope)
                }
                _ => self.error("`@font-face` needs a block, and nothing before it", whole),
            },
            "counter-style" => match block {
                Some(block) => self.counter_style_rule(whole, prelude, block, scope),
                None => self.error("`@counter-style` needs a block", whole),
            },
            "page" => match block {
                Some(block) => self.page_rule(prelude, block, scope),
                None => self.error("`@page` needs a block", whole),
            },
            // The encoding was settled before the text became a string.
            "charset" => {}
            "import" => self.unsupported(
                "`@import` is not supported in a style sheet; adopt the other sheet before this one",
                whole,
            ),
            "namespace"
            | "font-feature-values" | "font-palette-values"
            | "view-transition" | "function" | "custom-media" => self.unsupported(
                format!("`@{name}` is not supported in a style sheet"),
                whole,
            ),
            _ => self.error(
                format!("`@{name}` is not supported in a style sheet: CSS has no such rule"),
                whole,
            ),
        }
    }

    /// `(<scope-start>)? [to (<scope-end>)]?`. Without a start, the root is
    /// the parent of the `<style>` element, and a sheet that a document
    /// adopts has none: in Chrome 147 its rules match nothing
    /// (`selectors-cascade-v1`), so the rule is an error here.
    fn scope_prelude(
        &mut self,
        prelude: Range<usize>,
        scope: &Scope,
        parent: Option<&SelectorList>,
    ) -> Option<StyleScope> {
        let source = trimmed_range(self.text, prelude);
        let wrong = "`@scope` takes `(<selectors>)`, `to (<selectors>)`, or both in that order";
        let (start, rest) = match self.parenthesized(source.clone()) {
            Some((inside, rest)) => (Some(inside), rest),
            None => (None, source.clone()),
        };
        let keyword = self.text[rest.clone()].get(..2);
        let end = if rest.is_empty() {
            None
        } else if keyword.is_some_and(|word| word.eq_ignore_ascii_case("to")) {
            let after = trimmed_range(self.text, rest.start + 2..rest.end);
            match self.parenthesized(after) {
                // `to(` is the start of a function.
                Some((inside, end)) if end.is_empty() && inside.start > rest.start + 3 => {
                    Some(inside)
                }
                _ => {
                    self.error(wrong, source);
                    return None;
                }
            }
        } else {
            self.error(wrong, source);
            return None;
        };
        let Some(start) = start else {
            self.error(
                "`@scope` needs a root here, as in `@scope (.card)`: without one it applies to nothing",
                source,
            );
            return None;
        };
        // In another `@scope`, `&` is that one's root in Chrome 147, also
        // inside a style rule there (`selectors-cascade-v1`).
        let root = scoping_root();
        let parent = if scope.scopes.is_empty() {
            parent
        } else {
            Some(&root)
        };
        let start = self.scope_selectors(start, parent, scope.in_scope)?;
        let end = match end {
            Some(range) => {
                let reported = self.errors.len();
                let end = self.scope_selectors(range, None, true)?;
                // Without one of its limits the scope would be too large.
                if self.errors.len() > reported {
                    return None;
                }
                end
            }
            None => Vec::new().into(),
        };
        Some(StyleScope { start, end })
    }

    /// What is inside the parentheses that `range` starts with, and what
    /// comes after them.
    fn parenthesized(&self, range: Range<usize>) -> Option<(Range<usize>, Range<usize>)> {
        let bytes = self.text.as_bytes();
        if range.is_empty() || bytes[range.start] != b'(' {
            return None;
        }
        let (mut depth, mut quote, mut at) = (0usize, None, range.start);
        while at < range.end {
            match (bytes[at], quote) {
                (b'\\', _) => at += 1,
                (byte, Some(open)) => {
                    if byte == open {
                        quote = None;
                    }
                }
                (byte @ (b'"' | b'\''), None) => quote = Some(byte),
                (b'(' | b'[', None) => depth += 1,
                (b')' | b']', None) => {
                    depth = depth.checked_sub(1)?;
                    if depth == 0 {
                        let rest = trimmed_range(self.text, at + 1..range.end);
                        return Some((range.start + 1..at, rest));
                    }
                }
                _ => {}
            }
            at += 1;
        }
        None
    }

    /// The selectors of a scoping root or limit. One that can't be read
    /// makes the whole `@scope` rule invalid.
    fn scope_selectors(
        &mut self,
        range: Range<usize>,
        parent: Option<&SelectorList>,
        scoped: bool,
    ) -> Option<SelectorList> {
        let (list, errors) = match self.read_selectors(&range, parent, scoped) {
            Ok((list, dropped)) => (Some(list), dropped),
            Err(error) => (None, vec![error]),
        };
        for error in errors {
            self.errors.push(SheetError {
                message: format!("`@scope`: {}", error.message),
                source: range.clone(),
                unsupported: error.unsupported,
            });
        }
        let list = list.filter(|list| !list.is_empty())?;
        if list.iter().any(|one| one.pseudo_element.is_some()) {
            self.error("`@scope` cannot start or end at a pseudo-element", range);
            return None;
        }
        Some(list.into())
    }

    /// The selectors in `range`, and what a browser reads there and Div does
    /// not, which is an error unless the sheet is read as a browser does.
    fn read_selectors(
        &self,
        range: &Range<usize>,
        parent: Option<&SelectorList>,
        scoped: bool,
    ) -> Result<(Vec<Selector>, Vec<SelectorError>), SelectorError> {
        let text = &self.text[range.clone()];
        match (self.browser, scoped) {
            (true, true) => parse_scoped_selector_list_forgiving(text),
            (true, false) => parse_selector_list_forgiving(text, parent),
            (false, true) => parse_scoped_selector_list(text).map(|list| (list, Vec::new())),
            (false, false) => parse_selector_list(text, parent).map(|list| (list, Vec::new())),
        }
    }

    /// `@layer a, b.c;`, `@layer a { }` and `@layer { }`. A name inside
    /// another layer is that layer's sublayer.
    fn layer_rule(
        &mut self,
        whole: Range<usize>,
        prelude: Range<usize>,
        block: Option<Range<usize>>,

        scope: &Scope,
        selectors: Option<&SelectorList>,
    ) {
        let names = self.text[prelude].trim().to_owned();
        let full = |name: &str| match &scope.layer {
            Some(outer) => format!("{outer}.{name}"),
            None => name.to_owned(),
        };
        match block {
            None if selectors.is_some() => {
                self.error("a `@layer` statement cannot be inside a style rule", whole)
            }
            None => {
                let mut layers = Vec::new();
                for name in names.split(',').map(str::trim) {
                    if let Err(message) = layer_name(name) {
                        return self.error(message, whole);
                    }
                    layers.push(full(name));
                }
                self.declare_layers(layers, &scope.media);
            }
            Some(block) => {
                let name = if names.is_empty() {
                    self.anonymous += 1;
                    // No CSS identifier holds U+0000, so no name can equal it.
                    format!("\0{}", self.anonymous)
                } else if let Err(message) = layer_name(&names) {
                    return self.error(message, whole);
                } else {
                    names
                };
                let scope = Scope {
                    layer: Some(full(&name)),
                    ..scope.clone()
                };
                self.declare_layers(scope.layer.clone().into_iter().collect(), &scope.media);
                self.group(block, &scope, selectors);
            }
        }
    }

    /// Record layers in order, unless an earlier statement already did.
    fn declare_layers(&mut self, names: Vec<String>, media: &[MediaQueryListData]) {
        let mut added = Vec::new();
        for name in names {
            let known = self
                .layers
                .iter()
                .any(|(other, under)| *other == name && (under.is_empty() || under == media));
            if !known {
                self.layers.push((name.clone(), media.to_vec()));
                added.push(name);
            }
        }
        if !added.is_empty() {
            self.items.push(SheetItem::Layers {
                names: added,
                media: media.to_vec(),
            });
        }
    }

    /// The `name: value` pairs of an at-rule that holds descriptors.
    fn descriptors(
        &mut self,
        block: Range<usize>,
        rule: &str,
    ) -> Vec<(Range<usize>, String, String)> {
        let mut out = Vec::new();
        for item in self.items_in(block, false) {
            let range = match item {
                Item::Declaration(range) => trimmed_range(self.text, range),
                Item::Qualified { prelude, .. } => {
                    self.error(format!("a rule inside `{rule}` has no meaning"), prelude);
                    continue;
                }
                Item::AtRule { whole, .. } => {
                    self.error(format!("an at-rule inside `{rule}` has no meaning"), whole);
                    continue;
                }
            };
            let text = &self.text[range.clone()];
            match text.split_once(':') {
                Some((name, value)) => {
                    out.push((range, name.trim().to_owned(), value.trim().to_owned()))
                }
                None => {
                    let message = format!("`{text}` is not a declaration");
                    self.error(message, range);
                }
            }
        }
        out
    }

    /// An `@property` rule. A descriptor of another name is ignored, and a
    /// rule without a valid syntax, `inherits` or initial value is dropped
    /// (CSS Properties and Values API 1, section 3).
    fn property_rule(
        &mut self,
        whole: Range<usize>,
        prelude: Range<usize>,
        block: Range<usize>,
        scope: &Scope,
    ) {
        let descriptors: Vec<_> = self
            .descriptors(block, "@property")
            .into_iter()
            .map(|(_, name, value)| (name, value))
            .collect();
        match PropertyRegistration::new(&self.text[prelude], &descriptors) {
            Ok(rule) => self.items.push(SheetItem::Property(LayeredProperty {
                rule,
                layer: scope.layer.clone(),
                media: scope.media.clone(),
            })),
            Err(message) => self.error(message, whole),
        }
    }

    /// An `@counter-style` rule. A descriptor that is not valid is ignored,
    /// and a rule without the symbols its system needs is dropped (CSS Counter
    /// Styles 3, section 3).
    fn counter_style_rule(
        &mut self,
        whole: Range<usize>,
        prelude: Range<usize>,
        block: Range<usize>,
        scope: &Scope,
    ) {
        let mut rule = match CounterStyleRule::new(&self.text[prelude]) {
            Ok(rule) => rule,
            Err(message) => return self.error(message, whole),
        };
        let errors = self.errors.len();
        for (range, name, value) in self.descriptors(block, "@counter-style") {
            if let Err(message) = rule.set_descriptor(&name, &value) {
                self.error(message, range);
            }
        }
        if self.errors.len() > errors && !self.browser {
            return;
        }
        match rule.check() {
            Ok(()) => self
                .items
                .push(SheetItem::CounterStyle(LayeredCounterStyle {
                    rule,
                    layer: scope.layer.clone(),
                    media: scope.media.clone(),
                })),
            Err(message) => self.error(message, whole),
        }
    }

    /// An `@font-face` rule's descriptors.
    fn font_face_rule(&mut self, whole: Range<usize>, block: Range<usize>, scope: &Scope) {
        let errors = self.errors.len();
        let mut rule = FontFaceRule::default();
        for (range, name, value) in self.descriptors(block, "@font-face") {
            if let Err(message) = rule.set_descriptor(&name, &value) {
                self.error(message, range);
            }
        }
        if self.errors.len() > errors && !self.browser {
            return;
        }
        match rule.check() {
            Ok(()) => self.items.push(SheetItem::FontFace(LayeredFontFace {
                rule,
                layer: scope.layer.clone(),
                media: scope.media.clone(),
            })),
            Err(message) => self.error(message, whole),
        }
    }

    /// An `@page` rule: declarations for the page box, the `size` descriptor
    /// and the margin boxes (CSS Paged Media 3).
    fn page_rule(&mut self, prelude: Range<usize>, block: Range<usize>, scope: &Scope) {
        let selector = match parse_page_selector(&self.text[prelude.clone()]) {
            Ok(selector) => selector,
            Err(message) => return self.error(message, trimmed_range(self.text, prelude)),
        };
        let source = (
            self.text[prelude].trim().to_owned(),
            self.text[block.clone()].trim().to_owned(),
        );
        let errors = self.errors.len();
        let mut size = None;
        let mut declarations = Vec::new();
        let mut margin_boxes = Vec::new();
        // A rule in the block is no declaration: what comes before the next
        // `;` is left out with it (CSS Syntax 3).
        let mut after_a_rule = false;
        for item in self.items_in(block, false) {
            match item {
                Item::Declaration(_) if std::mem::take(&mut after_a_rule) => {}
                Item::Declaration(range) => {
                    let range = trimmed_range(self.text, range);
                    let text = &self.text[range.clone()];
                    let (name, value) = text.split_once(':').unwrap_or((text, ""));
                    match name.trim().to_ascii_lowercase().as_str() {
                        "size" => {
                            let (value, important) = without_important(value);
                            match PageSize::from_css(value) {
                                // A later normal value doesn't replace an
                                // important one.
                                Some(read) => {
                                    if important || !matches!(size, Some((_, true))) {
                                        size = Some((read, important));
                                    }
                                }
                                None => {
                                    let message = format!("`{}` is not a page size", value.trim());
                                    self.error(message, range);
                                }
                            }
                        }
                        "page-orientation" | "marks" | "bleed" => {
                            let message = format!("`{}` is not supported in `@page`", name.trim());
                            self.unsupported(message, range);
                        }
                        _ => declarations.extend(self.declarations(range)),
                    }
                }
                Item::Qualified { prelude, .. } => {
                    after_a_rule = true;
                    self.error("a rule inside `@page` has no meaning", prelude);
                }
                Item::AtRule {
                    name, whole, block, ..
                } => match (MarginBox::from_css_name(&name), block) {
                    (Some(name), Some(block)) => {
                        let mut declarations = Vec::new();
                        for item in self.items_in(block, false) {
                            match item {
                                Item::Declaration(range) => {
                                    declarations.extend(self.declarations(range))
                                }
                                Item::Qualified { prelude: whole, .. }
                                | Item::AtRule { whole, .. } => self.error(
                                    format!("a rule inside `@{}` has no meaning", name.css_name()),
                                    whole,
                                ),
                            }
                        }
                        let (style, important) = crate::stylesheet_ingest::styles(declarations);
                        margin_boxes.push(MarginBoxRule {
                            name,
                            style,
                            important,
                        });
                    }
                    (Some(name), None) => {
                        self.error(format!("`@{}` needs a block", name.css_name()), whole)
                    }
                    (None, _) => {
                        self.error(format!("`@{name}` is not a margin box of a page"), whole)
                    }
                },
            }
        }
        if self.errors.len() > errors && !self.browser {
            return;
        }
        let (style, important) = crate::stylesheet_ingest::styles(declarations);
        self.items.push(SheetItem::Page(LayeredPage {
            rule: PageRule {
                selector,
                size,
                style,
                important,
                margin_boxes,
                source,
            },
            layer: scope.layer.clone(),
            media: scope.media.clone(),
        }));
    }

    /// The declarations of one `;`-terminated stretch of a block.
    fn declarations(&mut self, range: Range<usize>) -> Vec<BlockDeclaration> {
        let source = trimmed_range(self.text, range);
        if !self.browser {
            return match parse_declaration(self.text, source) {
                Ok(parsed) => parsed,
                Err(error) => {
                    self.error(error.message, error.source);
                    Vec::new()
                }
            };
        }
        let parsed = crate::parse_style_attribute(&self.text[source.clone()]);
        for dropped in parsed.dropped {
            self.error(
                format!("`{}`: {}", dropped.text, dropped.reason),
                source.clone(),
            );
        }
        let block = |target, important| BlockDeclaration {
            target,
            important,
            source: source.clone(),
        };
        let custom = parsed
            .custom
            .into_iter()
            .map(|one| block(BlockTarget::Custom(one.declaration), one.important));
        let typed = parsed.declarations.into_iter().map(|one| {
            block(
                BlockTarget::Property(one.property, one.value),
                one.important,
            )
        });
        custom.chain(typed).collect()
    }

    /// A `@position-try` rule: one block of declarations for the insets,
    /// margins, sizes, self-alignment and anchor of a box (CSS Anchor
    /// Positioning 1, section 5.2). `!important` makes one invalid.
    fn position_try_rule(
        &mut self,
        whole: Range<usize>,
        prelude: Range<usize>,
        block: Range<usize>,
        scope: &Scope,
    ) {
        let Some(name) = crate::anchor_positioning::parse_rule_name(&self.text[prelude]) else {
            return self.error("`@position-try` needs a name such as `--below`", whole);
        };
        let name = crate::position_try_rule_name(name);
        let mut declarations = Vec::new();
        for item in self.items_in(block, false) {
            match item {
                Item::Declaration(range) => {
                    let parsed = self.declarations(range.clone());
                    for one in parsed {
                        if one.important || !fits_position_try(&one.target) {
                            self.error(
                                "`@position-try` takes insets, margins, sizes, `align-self`, \
                                 `justify-self`, `position-anchor` and `position-area`",
                                range.clone(),
                            );
                        } else {
                            declarations.push(one);
                        }
                    }
                }
                Item::Qualified { prelude, .. } => {
                    self.error("a rule inside `@position-try` has no meaning", prelude)
                }
                Item::AtRule { whole, .. } => {
                    self.error("an at-rule inside `@position-try` has no meaning", whole)
                }
            }
        }
        self.items.push(SheetItem::Keyframes(SheetKeyframes {
            name,
            frames: vec![(vec![0.0], declarations)],
            layer: scope.layer.clone(),
            media: scope.media.clone(),
        }));
    }

    /// An `@keyframes` rule's blocks. `!important` has no meaning in a
    /// keyframe, and CSS Animations ignores such a declaration.
    fn keyframes_rule(
        &mut self,
        whole: Range<usize>,
        prelude: Range<usize>,
        block: Range<usize>,
        scope: &Scope,
    ) {
        let name = match crate::parse_keyframes_name(self.text[prelude].trim()) {
            Ok(name) => name,
            Err(message) => return self.error(message, whole),
        };
        let mut frames = Vec::new();
        for item in self.items_in(block, false) {
            let Item::Qualified { prelude, block } = item else {
                self.error(
                    "`@keyframes` holds only keyframe blocks, such as `50% { }`",
                    whole.clone(),
                );
                continue;
            };
            let offsets = match crate::parse_keyframe_selectors(&self.text[prelude.clone()]) {
                Ok(offsets) => offsets,
                Err(message) => {
                    self.error(message, prelude);
                    continue;
                }
            };
            let mut declarations = Vec::new();
            for item in self.items_in(block, false) {
                match item {
                    Item::Declaration(range) => {
                        let parsed = self.declarations(range);
                        declarations.extend(parsed.into_iter().filter(|one| !one.important));
                    }
                    Item::Qualified { prelude, .. } => {
                        self.error("a rule inside a keyframe has no meaning", prelude)
                    }
                    Item::AtRule { whole, .. } => {
                        self.error("an at-rule inside a keyframe has no meaning", whole)
                    }
                }
            }
            frames.push((offsets, declarations));
        }
        self.items.push(SheetItem::Keyframes(SheetKeyframes {
            name,
            frames,
            layer: scope.layer.clone(),
            media: scope.media.clone(),
        }));
    }

    /// A style rule's block: its declarations, and its nested rules, which
    /// follow it in order of appearance. Declarations after a nested rule
    /// form a rule of their own with the same selectors, after that nested
    /// rule, as CSS Nesting's nested declarations rules do.
    ///
    /// A conditional group rule or layer block nested in it is a block of the
    /// same kind, with the same selectors, under one more condition.
    fn style_block(&mut self, range: Range<usize>, selectors: &SelectorList, scope: &Scope) {
        let mut declarations = Vec::new();
        for item in self.items_in(range, false) {
            match item {
                Item::Declaration(range) => declarations.extend(self.declarations(range)),
                Item::Qualified { prelude, block } => {
                    self.push_rule(selectors, std::mem::take(&mut declarations), scope);
                    self.style_rule(prelude, block, scope, Some(selectors));
                }
                Item::AtRule {
                    name,
                    whole,
                    prelude,
                    block,
                } => {
                    self.push_rule(selectors, std::mem::take(&mut declarations), scope);
                    self.at_rule(&name, whole, prelude, block, scope, Some(selectors));
                }
            }
        }
        self.push_rule(selectors, declarations, scope);
    }

    /// A style rule, in another with the selectors `parent` or not.
    fn style_rule(
        &mut self,
        prelude: Range<usize>,
        block: Range<usize>,
        scope: &Scope,
        parent: Option<&SelectorList>,
    ) {
        if let Some(selectors) = self.selectors(prelude, parent, scope.in_scope) {
            let inner = Scope {
                in_scope: false,
                ..scope.clone()
            };
            if parent.is_some() {
                self.group(block, &inner, Some(&selectors));
            } else {
                // In no other rule, it is no level of nesting.
                self.style_block(block, &selectors, &inner);
            }
        }
    }

    fn push_rule(
        &mut self,
        selectors: &SelectorList,
        declarations: Vec<BlockDeclaration>,
        scope: &Scope,
    ) {
        if declarations.is_empty() || selectors.is_empty() {
            return;
        }
        // Without nesting there are never more selectors than text.
        let scopes = scope.scopes.iter();
        let size = scopes
            .map(|scope| scope.start.size().saturating_add(scope.end.size()))
            .fold(self.expanded, usize::saturating_add)
            .saturating_add(selectors.size());
        if size > self.text.len() + MAX_NESTED_SELECTORS {
            return self.unsupported(
                "the selectors of the nested rules stand for too many selectors",
                declarations[0].source.clone(),
            );
        }
        self.expanded = size;
        self.items.push(SheetItem::Rule(SheetRule {
            selectors: selectors.to_vec(),
            declarations,
            layer: scope.layer.clone(),
            media: scope.media.clone(),
            containers: scope.containers.clone(),
            scopes: scope.scopes.clone(),
            starting_style: scope.starting_style,
        }));
    }

    /// The selectors of a rule in a style rule with the selectors `parent`,
    /// or, with `scoped`, directly in `@scope`. Those that could be read, once
    /// the others are reported.
    fn selectors(
        &mut self,
        prelude: Range<usize>,
        parent: Option<&SelectorList>,
        scoped: bool,
    ) -> Option<SelectorList> {
        let text = &self.text[prelude.clone()];
        let (selectors, errors) = match self.read_selectors(&prelude, parent, scoped) {
            Ok((selectors, dropped)) => (Some(selectors), dropped),
            Err(error) => (None, vec![error]),
        };
        for error in errors {
            let start = prelude.start + error.source.start.min(text.len());
            let end = prelude.start + error.source.end.min(text.len());
            self.errors.push(SheetError {
                message: error.message,
                source: start..end,
                unsupported: error.unsupported,
            });
        }
        selectors.map(SelectorList::new)
    }

    /// Split `range` into items. An unbalanced closing bracket, or a block
    /// left open, is an error; a browser reads on, and the end of the sheet
    /// closes a block. With `top`, a `;` does not end a style rule's
    /// selector, as at the top level of a browser's sheet.
    fn items_in(&mut self, range: Range<usize>, top: bool) -> Vec<Item> {
        let bytes = self.text.as_bytes();
        let mut items = Vec::new();
        let mut index = range.start;
        while index < range.end {
            let byte = bytes[index];
            if byte.is_ascii_whitespace() || (byte == b';' && !(top && self.browser)) {
                index += 1;
                if byte == b';' && top {
                    // `sheet-semicolons-v1`.
                    let message = "a `;` between rules: a browser leaves out the rule after it";
                    self.error(message, index - 1..index);
                }
                continue;
            }
            // HTML comment marks between rules are ignored (CSS Syntax 5.4.1).
            if top && self.browser {
                let rest = &self.text[index..range.end];
                if let Some(mark) = ["<!--", "-->"].iter().find(|mark| rest.starts_with(**mark)) {
                    index += mark.len();
                    continue;
                }
            }
            let start = index;
            let at_name = (byte == b'@').then(|| {
                let name_end = self.text[start + 1..range.end]
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
                    .map_or(range.end, |offset| start + 1 + offset);
                (self.text[start + 1..name_end].to_owned(), name_end)
            });
            let scan_from = at_name.as_ref().map_or(start, |(_, end)| *end);
            // A custom property's value may hold `{}` blocks, so its
            // declaration ends only at a top-level `;`, as in Chromium.
            let stops = if at_name.is_none()
                && !(top && self.browser)
                && starts_custom_declaration(&self.text[start..range.end])
            {
                Stops::Semicolon
            } else if top && self.browser && at_name.is_none() {
                Stops::Brace
            } else {
                Stops::Both
            };
            match self.next_stop(scan_from, range.end, stops) {
                Err(position) => {
                    self.error(
                        format!("`{}` has no opening bracket", byte_char(bytes[position])),
                        position..position + 1,
                    );
                    return items;
                }
                Ok((stop, b'{')) => {
                    let close = match self.matching_brace(stop, range.end) {
                        Some(close) => close,
                        None if self.browser => range.end,
                        None => {
                            self.error("a block is never closed", stop..range.end);
                            return items;
                        }
                    };
                    let prelude = scan_from..stop;
                    let block = stop + 1..close;
                    let end = (close + 1).min(range.end);
                    items.push(match at_name {
                        Some((name, _)) => Item::AtRule {
                            name,
                            whole: start..end,
                            prelude,
                            block: Some(block),
                        },
                        None => Item::Qualified {
                            prelude: start..stop,
                            block,
                        },
                    });
                    index = end;
                }
                Ok((stop, _)) => {
                    items.push(match at_name {
                        Some((name, _)) => Item::AtRule {
                            name,
                            whole: start..stop,
                            prelude: scan_from..stop,
                            block: None,
                        },
                        None => Item::Declaration(start..stop),
                    });
                    index = stop + 1;
                }
            }
        }
        items
    }

    /// The first of `stops` at or after `from`, outside strings and
    /// brackets, or `end` (reported as `;`). `Err` holds the position of a
    /// closing bracket with no opening one, which a browser reads over.
    fn next_stop(&self, from: usize, end: usize, stops: Stops) -> Result<(usize, u8), usize> {
        let bytes = self.text.as_bytes();
        let mut depth: Vec<u8> = Vec::new();
        let mut quote = None;
        let mut index = from;
        while index < end {
            let byte = bytes[index];
            if let Some(open) = quote {
                if byte == b'\\' {
                    index = escape_end(bytes, index);
                } else if byte == open || (self.browser && ends_string(byte)) {
                    quote = None;
                }
            } else {
                match byte {
                    b'\\' => index = escape_end(bytes, index),
                    b'"' | b'\'' => quote = Some(byte),
                    b'(' => depth.push(b')'),
                    b'[' => depth.push(b']'),
                    b'{' if stops == Stops::Semicolon || !depth.is_empty() => depth.push(b'}'),
                    b')' | b']' | b'}' => {
                        if depth.last() == Some(&byte) {
                            depth.pop();
                        } else if !self.browser {
                            return Err(index);
                        }
                    }
                    b'{' if depth.is_empty() => return Ok((index, byte)),
                    b';' if depth.is_empty() && stops != Stops::Brace => return Ok((index, byte)),
                    _ => {}
                }
            }
            index += 1;
        }
        Ok((end, b';'))
    }

    /// The `}` that closes the `{` at `open`, before `end`.
    fn matching_brace(&self, open: usize, end: usize) -> Option<usize> {
        let bytes = self.text.as_bytes();
        let mut depth = 0usize;
        let mut quote = None;
        let mut index = open;
        while index < end {
            let byte = bytes[index];
            if let Some(quote_byte) = quote {
                if byte == b'\\' {
                    index = escape_end(bytes, index);
                } else if byte == quote_byte || (self.browser && ends_string(byte)) {
                    quote = None;
                }
            } else {
                match byte {
                    b'\\' => index = escape_end(bytes, index),
                    b'"' | b'\'' => quote = Some(byte),
                    b'{' => depth += 1,
                    b'}' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(index);
                        }
                    }
                    _ => {}
                }
            }
            index += 1;
        }
        None
    }
}

/// Which tokens end an item.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stops {
    Both,
    /// A custom property's value, which may hold blocks.
    Semicolon,
    /// A style rule's selector at the top level of a sheet.
    Brace,
}

/// The first line of `range`, cut to 60 bytes. The ends move outwards to
/// whole characters.
pub(crate) fn snippet(text: &str, range: &Range<usize>) -> String {
    let start = floor_char_boundary(text, range.start);
    let end = (range.end..text.len()).find(|&end| text.is_char_boundary(end));
    let text = text[start..end.unwrap_or(text.len()).max(start)].trim();
    let first_line = text.lines().next().unwrap_or_default();
    if first_line.len() > 60 {
        format!("{}...", &first_line[..floor_char_boundary(first_line, 60)])
    } else {
        first_line.to_owned()
    }
}

/// `text` with its comments made spaces, so that offsets stay valid. A
/// comment that is never closed runs to the end.
fn blank_comments(text: &str) -> String {
    let mut bytes = text.as_bytes().to_vec();
    let mut index = 0;
    let mut quote = None;
    while index < bytes.len() {
        let byte = bytes[index];
        match quote {
            _ if byte == b'\\' => index = escape_end(&bytes, index),
            Some(open) => {
                if byte == open || ends_string(byte) {
                    quote = None;
                }
            }
            None if byte == b'"' || byte == b'\'' => quote = Some(byte),
            None if byte == b'/' && bytes.get(index + 1) == Some(&b'*') => {
                let end = text[index + 2..]
                    .find("*/")
                    .map_or(text.len(), |length| index + 2 + length + 2);
                bytes[index..end].fill(b' ');
                index = end;
                continue;
            }
            None => {}
        }
        index += 1;
    }
    String::from_utf8(bytes).unwrap_or_else(|_| text.to_owned())
}

/// A descriptor's value without its `!important`, and whether it had one.
fn without_important(value: &str) -> (&str, bool) {
    let value = value.trim();
    match value.rsplit_once('!') {
        Some((before, word)) if word.trim().eq_ignore_ascii_case("important") => {
            (before.trim_end(), true)
        }
        _ => (value, false),
    }
}

/// Whether `text` starts with a custom property name and its colon.
fn starts_custom_declaration(text: &str) -> bool {
    let Some(rest) = text.strip_prefix("--") else {
        return false;
    };
    let name_end = rest
        .find(|c: char| !(c.is_alphanumeric() || c == '-' || c == '_' || !c.is_ascii()))
        .unwrap_or(rest.len());
    rest[name_end..].trim_start().starts_with(':')
}

fn byte_char(byte: u8) -> char {
    byte as char
}

pub(crate) fn floor_char_boundary(text: &str, index: usize) -> usize {
    (0..=index.min(text.len()))
        .rev()
        .find(|&index| text.is_char_boundary(index))
        .unwrap_or(0)
}

/// A layer name is CSS identifiers with dots between them.
fn layer_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("`@layer` needs a layer name".to_owned());
    }
    let identifier = |name: &str| {
        // The CSS-wide keywords are reserved (CSS Cascade 5, 6.4.1).
        if ["initial", "inherit", "unset", "revert", "revert-layer"]
            .iter()
            .any(|word| word.eq_ignore_ascii_case(name))
        {
            return false;
        }
        let mut chars = name.chars();
        let Some(first) = chars.next() else {
            return false;
        };
        let starts = first.is_ascii_alphabetic()
            || first == '_'
            || !first.is_ascii()
            || (first == '-' && name.len() > 1);
        starts && chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || !c.is_ascii())
    };
    if name.split('.').all(identifier) {
        Ok(())
    } else {
        Err(format!("`{name}` is not a layer name"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::StyleProperty;

    fn rules(text: &str) -> Vec<SheetItem> {
        parse_stylesheet(text).unwrap_or_else(|errors| panic!("{errors:?}"))
    }

    #[test]
    fn a_name_with_no_css_lookup_is_an_error() {
        for name in crate::INTERNAL_CSS_NAMES {
            let errors = parse_stylesheet(&format!(".a {{ {name}: 1; }}")).unwrap_err();
            assert_eq!(errors.len(), 1, "{name}");
            assert!(errors[0].message.contains(name), "{name}: {errors:?}");
        }
    }

    fn rule(item: &SheetItem) -> &SheetRule {
        match item {
            SheetItem::Rule(rule) => rule,
            other => panic!("expected a rule, not {other:?}"),
        }
    }

    fn message(text: &str) -> String {
        let errors = parse_stylesheet(text).expect_err(text);
        errors[0].message.clone()
    }

    #[test]
    fn rules_keep_source_order_and_importance() {
        let items = rules(".a { color: red; opacity: 0.5 !important } #b, p { display: flex }");
        assert_eq!(items.len(), 2);
        let first = rule(&items[0]);
        assert_eq!(first.selectors, parse_selector_list(".a", None).unwrap());
        assert_eq!(first.declarations.len(), 2);
        assert_eq!(first.declarations[0].property(), Some(StyleProperty::Color));
        assert!(!first.declarations[0].important);
        assert!(first.declarations[1].important);
        assert_eq!(rule(&items[1]).selectors.len(), 2);
    }

    #[test]
    fn nested_rules_follow_their_parent_and_split_its_declarations() {
        let items = rules(
            ".card { color: red; &:hover { color: blue } .title { opacity: 0.5 } display: flex }",
        );
        assert_eq!(items.len(), 4);
        let parent = parse_selector_list(".card", None).unwrap();
        assert_eq!(rule(&items[0]).selectors, parent);
        assert_eq!(
            rule(&items[1]).selectors,
            parse_selector_list("&:hover", Some(&parent.clone().into())).unwrap()
        );
        assert_eq!(
            rule(&items[2]).selectors,
            parse_selector_list(".title", Some(&parent.clone().into())).unwrap()
        );
        // Declarations after a nested rule form their own rule, after it.
        assert_eq!(rule(&items[3]).selectors, parent);
        assert_eq!(
            rule(&items[3]).declarations[0].property(),
            Some(StyleProperty::Display)
        );
    }

    #[test]
    fn layers_are_declared_and_assigned() {
        let items =
            rules("@layer base, theme; @layer theme { .a { color: red } } .b { color: blue }");
        assert_eq!(
            items[0],
            SheetItem::Layers {
                names: vec!["base".to_owned(), "theme".to_owned()],
                media: vec![],
            }
        );
        assert_eq!(rule(&items[1]).layer.as_deref(), Some("theme"));
        assert_eq!(rule(&items[2]).layer, None);
    }

    #[test]
    fn custom_declarations_may_hold_blocks() {
        let items = rules(".a { --f: {a:b}; color: red }");
        assert_eq!(items.len(), 1);
        let declarations = &rule(&items[0]).declarations;
        assert_eq!(declarations.len(), 2);
        assert_eq!(declarations[0].property(), None);
        assert_eq!(declarations[1].property(), Some(StyleProperty::Color));
    }

    #[test]
    fn comments_and_strings_do_not_split_rules() {
        let items = rules(
            "/* a } comment */ [data-x=\"}{;\"] { font-family: \"a;b\" } /* ; */ .c { color: red }",
        );
        assert_eq!(items.len(), 2);
    }

    fn media(text: &str) -> MediaQueryListData {
        let parsed = parse_media_query_list(text);
        assert!(parsed.problems.is_empty(), "{:?}", parsed.problems);
        parsed.list
    }

    #[test]
    fn media_rules_wrap_rules_at_every_level() {
        let items = rules(
            "@layer base; \
             @media (min-width: 600px) { .a { color: red } @media print { .b { color: blue } } } \
             @layer base { @media screen { .c { color: red } } } \
             .d { color: red; @media (hover) { opacity: 0.5; .e { color: blue } } display: flex }",
        );
        let wide = media("(min-width: 600px)");
        assert_eq!(rule(&items[1]).media, vec![wide.clone()]);
        assert_eq!(rule(&items[1]).layer, None);
        assert_eq!(rule(&items[2]).media, vec![wide, media("print")]);
        assert_eq!(rule(&items[3]).media, vec![media("screen")]);
        assert_eq!(rule(&items[3]).layer.as_deref(), Some("base"));
        let parent = parse_selector_list(".d", None).unwrap();
        let hover = media("(hover)");
        // Declarations directly in a nested `@media` keep the parent's
        // selectors, in source order around it.
        assert_eq!(rule(&items[4]).selectors, parent);
        assert!(rule(&items[4]).media.is_empty());
        assert_eq!(rule(&items[5]).selectors, parent);
        assert_eq!(rule(&items[5]).media, vec![hover.clone()]);
        assert_eq!(
            rule(&items[5]).declarations[0].property(),
            Some(StyleProperty::Opacity)
        );
        assert_eq!(
            rule(&items[6]).selectors,
            parse_selector_list(".e", Some(&parent.clone().into())).unwrap()
        );
        assert_eq!(rule(&items[6]).media, vec![hover]);
        assert_eq!(rule(&items[7]).selectors, parent);
        assert!(rule(&items[7]).media.is_empty());
        assert_eq!(items.len(), 8);
    }

    #[test]
    fn starting_styles_nest_both_ways() {
        let items = rules(
            "@starting-style { .a { color: red } } \
             .b { color: red; @starting-style { color: blue; &:hover { color: red } } opacity: 0 } \
             @media print { @starting-style { .c { color: red } } }",
        );
        let starting: Vec<bool> = items.iter().map(|item| rule(item).starting_style).collect();
        assert_eq!(starting, [true, false, true, true, false, true]);
        assert_eq!(rule(&items[1]).selectors, rule(&items[2]).selectors);
        assert_eq!(rule(&items[5]).media.len(), 1);
        assert!(message("@starting-style;").contains("needs a block"));
        assert!(message("@starting-style x { }").contains("nothing before it"));
    }

    #[test]
    fn media_queries_chromium_would_void_are_errors() {
        assert!(message("@media screen and { }").contains("not a valid media query"));
        assert!(message("@media (min-width: 100) { }").contains("not a valid media feature"));
        assert!(message("@media (scan) { }").contains("not supported yet"));
        assert!(message("@media (foo: bar) { }").contains("not a valid media feature"));
        assert!(message("@media tv { }").contains("not a media type"));
        assert!(message("@media screen;").contains("needs a block"));
    }

    #[test]
    fn font_faces_keep_their_layer_and_media() {
        let items = rules(
            "@layer a { @media print { @font-face { /* c */ font-family: \"A B\"; \
             src: local(C), url(\"d.woff2\") format(\"woff2\"); font-weight: 100 900 } } }",
        );
        let Some(SheetItem::FontFace(face)) = items.last() else {
            panic!("expected a font face, not {items:?}");
        };
        assert_eq!(face.rule.family, "A B");
        assert_eq!(face.rule.sources.len(), 2);
        assert_eq!(face.rule.weight, Some((100.0, 900.0)));
        assert_eq!(face.layer.as_deref(), Some("a"));
        assert_eq!(face.media.len(), 1);
    }

    #[test]
    fn unsupported_constructs_are_errors() {
        assert!(message("@supports display: grid { }").contains("@supports"));
        assert!(message("@import url(a.css);").contains("@import"));
        assert!(message("@nonsense { }").contains("no such rule"));
        assert!(message("@container { }").contains("needs a name or a condition"));
        assert!(message("@property --a { syntax: \"*\" }").contains("inherits"));
        assert!(message("@font-face { font-family: x }").contains("needs a `src`"));
        assert!(message("@font-face { src: url(a) }").contains("needs a `font-family`"));
        assert!(message("@font-face { font-nonsense: 1 }").contains("not a descriptor"));
        assert!(message("@font-face x { }").contains("nothing before it"));
        assert!(message("@font-face { .a { } }").contains("inside `@font-face`"));
        assert!(message("@layer a..b;").contains("not a layer name"));
        assert!(message(".a { @font-face { } }").contains("inside a style rule"));
        assert!(message("color: red;").contains("outside a style rule"));
        assert!(message(".a { };.b { }").contains("leaves out the rule after it"));
        assert!(message("@media print { ; }").contains("leaves out the rule after it"));
        assert!(message(".a { content: 'x\ny' }").contains("end of its line"));
        assert!(message("@supports (({)) { }").contains("no opening bracket"));
        assert!(message(".a { color: red").contains("never closed"));
        assert!(message(".a { color: red } }").contains("no opening bracket"));
        assert!(message(".a { colr: red }").contains("colr"));
    }

    // CSS Cascade 6, section 2.5: what is written directly in `@scope` is
    // about the scoping root with no specificity of its own.
    #[test]
    fn scopes_wrap_rules_and_declarations() {
        let items = rules(
            "@scope (.card, #main) to (> .content) { color: red; img { opacity: 1 } \
             :scope { opacity: 0 } > p { opacity: 1 } & + a { opacity: 1 } \
             @media (width > 1px) { b { opacity: 1 } } @keyframes k { from { opacity: 0 } } }",
        );
        let specificities: Vec<_> = items
            .iter()
            .filter_map(|item| match item {
                SheetItem::Rule(rule) => Some(rule.selectors[0].specificity().tuple()),
                _ => None,
            })
            .collect();
        assert_eq!(
            specificities,
            [
                (0, 0, 0),
                (0, 0, 1),
                (0, 1, 0),
                (0, 0, 1),
                (0, 0, 1),
                (0, 0, 1)
            ]
        );
        assert!(matches!(items.last(), Some(SheetItem::Keyframes(_))));
        let scope = &rule(&items[1]).scopes[0];
        assert_eq!((scope.start.len(), scope.end.len()), (2, 1));
        assert_eq!(rule(&items[1]).selectors[0].ancestors.len(), 1);
        assert!(rule(&items[2]).selectors[0].ancestors.is_empty());
        assert_eq!(rule(&items[5]).media.len(), 1);
        assert_eq!(class_names(&items), ["card", "content"]);
        let nested = rules(".a { @scope (.b) { .c { opacity: 1 } } }");
        assert_eq!(rule(&nested[0]).scopes[0].start[0].ancestors.len(), 1);
    }

    // Which preludes Chrome 147 reads is in `selectors-cascade-v1`.
    #[test]
    fn scope_preludes_are_read_as_a_whole() {
        for valid in ["(.a)", "(.a, #b) to (> .c)", "( .a )TO ( & )"] {
            let items = rules(&format!("@scope {valid} {{ b {{ opacity: 1 }} }}"));
            assert_eq!(items.len(), 1, "{valid}");
        }
        for (invalid, reason) in [
            ("(.a)to(.b)", "in that order"),
            ("(.a) (.b)", "in that order"),
            ("(.a, ..b)", "`@scope`"),
            ("(.a::before)", "pseudo-element"),
            ("", "needs a root"),
            ("to (.b)", "needs a root"),
        ] {
            let text = format!("@scope {invalid} {{ b {{ opacity: 1 }} }}");
            assert!(message(&text).contains(reason), "{invalid}");
            assert!(parse_stylesheet_as_browser(&text).0.is_empty(), "{invalid}");
        }
    }

    // `:fullscreen` is a selector that Chrome 147 reads and Div does not.
    #[test]
    fn a_browser_drops_a_scoping_root_it_cannot_read_but_no_limit() {
        let read = |prelude: &str| {
            let text = format!("@scope {prelude} {{ b {{ opacity: 1 }} }}");
            let (items, errors) = parse_stylesheet_as_browser(&text);
            let roots = items.first().map(|item| rule(item).scopes[0].start.len());
            (roots, errors.len())
        };
        assert_eq!(read("(.a, :fullscreen)"), (Some(1), 1));
        assert_eq!(read("(:is(.a, :nope))"), (Some(1), 0));
        assert_eq!(read("(:fullscreen)"), (None, 1));
        assert_eq!(read("(.a) to (.b, :fullscreen)"), (None, 1));
        assert!(message("@scope (.a, :fullscreen) { b { opacity: 1 } }").contains("fullscreen"));
    }

    // Chrome 147 (`selectors-cascade-v1`): a declaration directly in `@scope`
    // applies to the root, but not one in a group there.
    #[test]
    fn a_group_directly_in_a_scope_holds_rules_alone() {
        let sheet = "@scope (.a) { @media all { opacity: .6 } }";
        assert!(message(sheet).contains("outside a style rule"));
        let items = rules("@scope (.a) { @media all { & { opacity: 1 } > i { opacity: 1 } } }");
        let root = &rule(&items[0]).selectors[0];
        assert!(root.ancestors.is_empty() && root.specificity().tuple() == (0, 0, 0));
        assert_eq!(rule(&items[1]).selectors[0].ancestors.len(), 1);
        let nested = rules("@scope (.a) { .x { @media all { opacity: 1 } } }");
        assert_eq!(rule(&nested[0]).media.len(), 1);
    }

    #[test]
    fn starting_style_marks_its_rules() {
        let items = rules(
            "@starting-style { .a { opacity: 0 } } \
             .b { opacity: 1; @starting-style { opacity: 0; &:hover { opacity: 0 } } }",
        );
        let starting: Vec<_> = items.iter().map(|item| rule(item).starting_style).collect();
        assert_eq!(starting, [true, false, true, true]);
        assert!(message("@starting-style x { }").contains("nothing before it"));
    }

    #[test]
    fn every_error_is_reported() {
        let errors = parse_stylesheet(".a { colr: red } @supports x { } .b { opacity: x }")
            .expect_err("three errors");
        assert_eq!(errors.len(), 3);
    }

    #[test]
    fn class_names_are_listed_once_in_order() {
        let items = rules(
            ".b .a { color: red } .a:is(.c, :not(.d)):has(> .e) { color: blue } \
             :nth-child(2 of .f) { color: red }",
        );
        assert_eq!(class_names(&items), ["b", "a", "c", "d", "e", "f"]);
    }

    // CSS Cascade 5, section 6.4: nested, dotted and anonymous layers.
    #[test]
    fn layers_nest() {
        let items = rules(
            "@layer a { @layer b { .x { color: red } } } @layer a.b, c; \
             @layer { .y { color: red } } @layer { .z { color: red } } \
             .w { @layer d { color: red } }",
        );
        let layers: Vec<_> = items
            .iter()
            .filter_map(|item| match item {
                SheetItem::Rule(rule) => rule.layer.as_deref(),
                _ => None,
            })
            .collect();
        assert_eq!(layers, ["a.b", "\u{0}1", "\u{0}2", "d"]);
        let declared: Vec<_> = items
            .iter()
            .filter_map(|item| match item {
                SheetItem::Layers { names, .. } => Some(names.join(" ")),
                _ => None,
            })
            .collect();
        assert_eq!(declared, ["a", "a.b", "c", "\u{0}1", "\u{0}2", "d"]);
    }

    #[test]
    fn supports_and_container_rules_wrap_rules() {
        let items = rules(
            "@supports (display: grid) { .a { color: red } } \
             @supports (display: nothing) { .b { color: red } } \
             .c { @container card (width > 300px) { color: red; &:hover { color: blue } } }",
        );
        assert_eq!(items.len(), 3);
        assert!(rule(&items[0]).containers.is_empty());
        assert_eq!(rule(&items[1]).containers[0].name.as_deref(), Some("card"));
        assert_eq!(rule(&items[2]).containers.len(), 1);
    }

    // CSS Syntax 3, sections 5.4 and 9: what error recovery keeps.
    #[test]
    fn a_browser_drops_only_what_is_wrong() {
        let (items, errors) = parse_stylesheet_as_browser(
            "@charset \"utf-8\"; <!-- .a { colr: red; color: red; *zoom: 1; opacity: .5 } --> \
             .b, :nonsense { color: red } \
             x; .c { color: red } \
             @nonsense { .d { color: red } } @view-transition { navigation: auto } \
             .e { COLOR: Red; font-family: \"a;b}\" } ) .f { color: red } \
             .g { .h { color: red } color: blue; & > { } } /* open",
        );
        let parsed = |text: &str| parse_selector_list(text, None).unwrap();
        assert_eq!(rule(&items[0]).selectors, parsed(".a"));
        assert_eq!(rule(&items[0]).declarations.len(), 2);
        assert_eq!(rule(&items[1]).selectors, parsed(".e"));
        assert_eq!(rule(&items[1]).declarations.len(), 2);
        assert_eq!(rule(&items[3]).selectors, parsed(".g"));
        assert_eq!(items.len(), 4);
        let unsupported = errors.iter().filter(|error| error.unsupported).count();
        assert_eq!(unsupported, 1, "{errors:?}");
        // `colr`, `*zoom`, `.b`, `x; .c`, `@nonsense`, `) .f`, `& >`.
        assert_eq!(errors.len() - 1, 7, "{errors:?}");
        // The end of the sheet closes what is open.
        let (items, errors) = parse_stylesheet_as_browser("@media print { .a { color: red");
        assert_eq!((items.len(), errors.len()), (1, 0));
    }
}

/// Whether `@position-try` takes the declaration (CSS Anchor Positioning 1,
/// section 5.2).
fn fits_position_try(target: &BlockTarget) -> bool {
    use crate::StyleProperty as P;
    let BlockTarget::Property(property, _) = target else {
        return false;
    };
    let name = property.metadata().css_name;
    name.starts_with("margin")
        || name.starts_with("inset")
        || matches!(
            property,
            P::Top
                | P::Right
                | P::Bottom
                | P::Left
                | P::Width
                | P::Height
                | P::MinWidth
                | P::MinHeight
                | P::MaxWidth
                | P::MaxHeight
                | P::AlignSelf
                | P::JustifySelf
                | P::PositionAnchor
                | P::PositionArea
        )
        || matches!(
            name,
            "inline-size"
                | "block-size"
                | "min-inline-size"
                | "min-block-size"
                | "max-inline-size"
                | "max-block-size"
        )
}
