//! Parser and code generator for the `view!` macro.
//!
//! Parses a JSX-like syntax tree and emits Rust code that constructs
//! DOM elements via the `divui` crate's API.

use crate::svg_names::Context;
use proc_macro2::{Span, TokenStream, TokenTree};
use quote::{format_ident, quote, quote_spanned};
use syn::ext::IdentExt;
use syn::parse::{Parse, ParseStream};
use syn::{braced, Expr, Ident, LitStr, Token};

use crate::view_attribute::{
    element_statements, parse_directive, parse_event, parse_name, ElementStatements, ListenerFlags,
};
use crate::view_mistakes as mistakes;

pub(crate) fn unknown_property(prop: &str) -> String {
    div_style::advice::unknown_property(prop)
}

/// The longhands a static `style:prop="value"` sets, read as `style!` reads
/// `prop: value`.
pub(crate) fn static_style(prop: &str, value: &str) -> Result<div_style::Longhands, String> {
    div_style::expand_declaration(prop, value)
        .ok_or_else(|| unknown_property(prop))?
        .map_err(|message| div_style::advice::invalid_value(prop, value, &message))
}

/// An expression that builds `value` under `::div::typed_style`.
pub(crate) fn typed_value_tokens(value: &div_style::StyleValue) -> Result<TokenStream, String> {
    use div_style::constructor_tokens::ConstructorTokens;
    value
        .constructor_tokens(&quote!(::div::typed_style))
        .map_err(|error| error.to_string())
}

/// `.with_custom_property(name, value)` for one custom declaration.
pub(crate) fn custom_declaration_tokens(
    declaration: &div_style::CustomDeclaration,
    root: &TokenStream,
) -> Result<TokenStream, String> {
    use div_style::constructor_tokens::ConstructorTokens;
    let name = declaration
        .name()
        .constructor_tokens(root)
        .map_err(|error| error.to_string())?;
    let value = declaration
        .value()
        .constructor_tokens(root)
        .map_err(|error| error.to_string())?;
    Ok(quote!(.with_custom_property(#name, #value)))
}

/// A `Style` with its declarations in source order. The standard
/// declarations before the first custom one are collected with
/// `from_iter`; every later declaration is appended with
/// `.with_declaration(..)` or `.with_custom_property(..)`.
pub(crate) struct OrderedStyleTokens {
    leading: Vec<TokenStream>,
    calls: Vec<TokenStream>,
}

impl OrderedStyleTokens {
    pub(crate) fn new() -> Self {
        Self {
            leading: Vec::new(),
            calls: Vec::new(),
        }
    }

    /// Add `#root::Declaration { .. }`.
    pub(crate) fn declaration(&mut self, declaration: TokenStream) {
        if self.calls.is_empty() {
            self.leading.push(declaration);
        } else {
            self.calls.push(quote!(.with_declaration(#declaration)));
        }
    }

    /// Add `.with_custom_property(..)`.
    pub(crate) fn custom(&mut self, call: TokenStream) {
        self.calls.push(call);
    }

    pub(crate) fn finish(self, root: &TokenStream) -> TokenStream {
        let Self { leading, calls } = self;
        quote! {
            <#root::Style as ::core::iter::FromIterator<#root::Declaration>>::from_iter([#(#leading),*])
                #(#calls)*
        }
    }
}

pub(crate) fn property_tokens(value: div_style::StyleProperty) -> TokenStream {
    let variant = format_ident!("{}", format!("{value:?}"));
    quote! { ::div::typed_style::StyleProperty::#variant }
}

/// The types of property values that become a `StyleValue` by themselves. A
/// property of another type takes CSS text and whole `StyleValue`s.
const CONVERTED: &[&str] = &[
    "BlockEllipsis",
    "Border",
    "Color",
    "ContentAlignment",
    "CornerRadii",
    "Cursor",
    "Direction",
    "Display",
    "FlexDirection",
    "FlexWrap",
    "FontFamilyList",
    "FontKerning",
    "FontLanguageOverride",
    "FontOpticalSizing",
    "FontPalette",
    "FontShorthand",
    "FontSizeAdjust",
    "FontSmoothing",
    "FontStretch",
    "FontStyleEnum",
    "FontSynthesis",
    "FontSynthesisShorthand",
    "FontVariantAlternates",
    "FontVariantCaps",
    "FontVariantEastAsian",
    "FontVariantEmoji",
    "FontVariantLigatures",
    "FontVariantNumeric",
    "FontVariantPosition",
    "FontVariantShorthand",
    "FontVariationList",
    "FontWeight",
    "Gap",
    "HangingPunctuation",
    "HyphenateCharacter",
    "HyphenationLimits",
    "Hyphens",
    "InitialLetterValue",
    "ItemAlignment",
    "LengthValue",
    "LineBreak",
    "LineClamp",
    "LineHeight",
    "ListStyleType",
    "OpenTypeFeatureList",
    "Overflow",
    "OverflowWrap",
    "PointerEvents",
    "Position",
    "RubyAlign",
    "RubyOverhang",
    "RubyPosition",
    "StyleColor",
    "TabSize",
    "TextAlign",
    "TextAlignLast",
    "TextAutospace",
    "TextBoxEdge",
    "TextBoxShorthand",
    "TextBoxTrim",
    "TextCombineUpright",
    "TextDecorationLine",
    "TextDecorationShorthand",
    "TextDecorationSkipInk",
    "TextDecorationStyle",
    "TextDecorationThickness",
    "TextEmphasisPosition",
    "TextEmphasisShorthand",
    "TextEmphasisStyle",
    "TextJustify",
    "TextOrientation",
    "TextOverflow",
    "TextRendering",
    "TextShadowList",
    "TextSizeAdjust",
    "TextSpacingTrim",
    "TextTransform",
    "TextUnderlinePosition",
    "TextWrapMode",
    "TextWrapShorthand",
    "TextWrapStyle",
    "TransformList",
    "UnicodeBidi",
    "VerticalAlign",
    "WhiteSpaceCollapse",
    "WhiteSpaceShorthand",
    "WordBreak",
    "WritingMode",
];

pub(crate) fn dynamic_type_tokens(value: div_style::StyleProperty) -> TokenStream {
    match value.metadata().rust_type {
        "f32" => quote!(f32),
        "i32" => quote!(i32),
        "Edges<LengthValue>" => {
            quote!(::div::typed_style::Edges<::div::typed_style::LengthValue>)
        }
        // The insets keep a `Length`, but take any `LengthValue`.
        "Length" => quote!(::div::typed_style::LengthValue),
        name if CONVERTED.contains(&name) => {
            let ty = format_ident!("{name}");
            quote!(::div::typed_style::#ty)
        }
        _ => quote!(::div::typed_style::StyleValue),
    }
}

// ─── AST ────────────────────────────────────────────────────────────

/// The full body of a `view! { ... }` invocation.
#[cfg_attr(test, derive(Debug))]
struct ViewBody {
    nodes: Vec<ViewNode>,
}

/// A single node in the view tree.
#[cfg_attr(test, derive(Debug))]
enum ViewNode {
    /// `<tag attrs...>children</tag>` or `<tag attrs... />`
    Element {
        tag: Ident,
        attrs: Vec<Attr>,
        children: Vec<ViewNode>,
        is_component: bool,
    },
    /// `"literal text"`
    Text(LitStr),
    /// `{expression}`
    Dynamic { expr: Expr, span: Span },
}

/// An attribute on an element.
#[cfg_attr(test, derive(Debug))]
pub(crate) enum Attr {
    /// `name="value"` — static string attribute.
    Static {
        name: String,
        value: LitStr,
        span: Span,
    },
    /// `on:eventname=handler_expr` — event handler, with the listener
    /// options of `on:eventname:once:capture:passive`.
    Event {
        name: String,
        options: ListenerFlags,
        handler: Expr,
        span: Span,
    },
    /// `style:prop="value"` — static inline style.
    StyleStatic {
        prop: String,
        value: LitStr,
        span: Span,
    },
    /// `style:prop=expr` — dynamic inline style (expression is a closure).
    StyleDynamic {
        prop: String,
        expr: Expr,
        span: Span,
    },
    /// `class:name=expr` — a class that is there while the value is true.
    Class {
        name: String,
        value: Expr,
        span: Span,
    },
    /// `prop:name=expr` — the live state of a form control.
    Prop {
        name: String,
        value: Expr,
        span: Span,
    },
    /// `ref=expr` — a `NodeRef` or a closure that gets the element.
    Ref { value: Expr, span: Span },
    /// `name` (no value) — boolean attribute.
    Bool { name: String, span: Span },
    /// `name=expr` — expression attribute or component prop.
    Dynamic {
        name: String,
        value: Expr,
        span: Span,
    },
}

// ─── Parsing ────────────────────────────────────────────────────────

impl Parse for ViewBody {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut nodes = Vec::new();
        while !input.is_empty() {
            nodes.push(parse_node(input, None)?);
        }
        Ok(ViewBody { nodes })
    }
}

/// Parse a single view node: element, text literal, or dynamic expression.
/// `cut_value` is the attribute whose value, written without braces, a `>`
/// ended just before.
fn parse_node(input: ParseStream, cut_value: Option<&str>) -> syn::Result<ViewNode> {
    if input.peek(Token![<]) {
        parse_element(input)
    } else if input.peek(LitStr) {
        let lit: LitStr = input.parse()?;
        Ok(ViewNode::Text(lit))
    } else if input.peek(syn::token::Brace) {
        let content;
        let brace = braced!(content in input);
        let span = brace.span.join();
        let tokens: TokenStream = content.parse()?;
        let expr: Expr = syn::parse2(tokens.clone())
            .map_err(|error| mistakes::not_an_expression(&tokens, span, error))?;
        if let Some(error) = mistakes::shows_nothing(&expr, span) {
            return Err(error);
        }
        Ok(ViewNode::Dynamic { expr, span })
    } else {
        Err(mistakes::not_a_node(input, cut_value))
    }
}

/// Parse an element: `<tag attrs...>children</tag>` or `<tag attrs... />`.
fn parse_element(input: ParseStream) -> syn::Result<ViewNode> {
    let _lt: Token![<] = input.parse()?;

    if !input.peek(Ident::peek_any) {
        return Err(mistakes::not_a_tag(input));
    }

    // Tag name (use parse_any to support keywords like `type` used as custom tags)
    let tag: Ident = input.call(Ident::parse_any)?;
    let tag_str = tag.to_string();
    let is_component = tag_str.chars().next().map_or(false, |c| c.is_uppercase());

    // Attributes
    let mut attrs = Vec::new();
    let mut last_attribute = None;
    loop {
        if input.peek(Token![>]) {
            break;
        }
        if input.peek(Token![/]) && input.peek2(Token![>]) {
            break;
        }
        if input.is_empty() {
            return Err(syn::Error::new(
                tag.span(),
                format!("the tag `<{tag}` is never closed; end it with `>` or `/>`"),
            ));
        }
        if !input.peek(Ident::peek_any) {
            return Err(mistakes::not_an_attribute(input, &tag, attrs.is_empty()));
        }
        last_attribute = Some(input.fork());
        attrs.push(parse_attr(input)?);
    }

    // Self-closing `/>` or opening `>`
    if input.peek(Token![/]) {
        input.parse::<Token![/]>()?;
        input.parse::<Token![>]>()?;
        return Ok(ViewNode::Element {
            tag,
            attrs,
            children: Vec::new(),
            is_component,
        });
    }

    // `>` — start children
    input.parse::<Token![>]>()?;

    // Parse children until `</tag>`
    let cut_value = last_attribute.and_then(|attribute| unbraced_name(&attribute));
    let mut children = Vec::new();
    loop {
        if input.peek(Token![<]) && input.peek2(Token![/]) {
            break;
        }
        if input.is_empty() {
            return Err(mistakes::unclosed(&tag));
        }
        let cut_value = cut_value.as_deref().filter(|_| children.is_empty());
        children.push(parse_node(input, cut_value)?);
    }

    // Closing tag `</tag>`
    input.parse::<Token![<]>()?;
    input.parse::<Token![/]>()?;
    if !input.peek(Ident::peek_any) {
        return Err(mistakes::unclosed(&tag));
    }
    let close_tag: Ident = input.call(Ident::parse_any)?;
    if close_tag != tag {
        return Err(mistakes::mismatched(&tag, &close_tag));
    }
    input.parse::<Token![>]>()?;

    Ok(ViewNode::Element {
        tag,
        attrs,
        children,
        is_component,
    })
}

/// The name of the attribute that starts at `input`, if its value is neither
/// in braces nor a string.
fn unbraced_name(input: ParseStream) -> Option<String> {
    let mut name = String::new();
    while !input.is_empty() && !input.peek(Token![=]) {
        name.push_str(&input.parse::<TokenTree>().ok()?.to_string());
    }
    input.parse::<Token![=]>().ok()?;
    let marked = input.peek(LitStr) || input.peek(syn::token::Brace);
    (!marked).then_some(name)
}

/// Parse a single attribute.
fn parse_attr(input: ParseStream) -> syn::Result<Attr> {
    let span = input.span();

    // Attribute name — may be a keyword (e.g. `type`, `for`)
    let first: Ident = input.call(Ident::parse_any)?;
    let first_str = first.to_string();

    // ── on:eventname ────────────────────────────────────────
    if first_str == "on" && input.peek(Token![:]) {
        input.parse::<Token![:]>()?;
        return parse_event(input, span);
    }

    // ── class:name and prop:name ────────────────────────────
    if (first_str == "class" || first_str == "prop") && input.peek(Token![:]) {
        input.parse::<Token![:]>()?;
        return parse_directive(input, span, &first_str);
    }

    // ── style:prop-name ─────────────────────────────────────
    if first_str == "style" && input.peek(Token![:]) {
        input.parse::<Token![:]>()?;
        let prop_str = parse_name(input)?;
        if !input.peek(Token![=]) {
            return Err(mistakes::no_equals(input, "style", &prop_str));
        }
        input.parse::<Token![=]>()?;

        if input.peek(LitStr) {
            let value: LitStr = input.parse()?;
            return Ok(Attr::StyleStatic {
                prop: prop_str,
                value,
                span,
            });
        }
        let expr = parse_attr_value_expr(input)?;
        return Ok(Attr::StyleDynamic {
            prop: prop_str,
            expr,
            span,
        });
    }

    // ── Regular attribute (possibly dash-separated) ─────────
    let mut full_name = first_str;
    if input.peek(Token![-]) && !input.peek2(Token![>]) {
        full_name.push_str(&parse_name(input)?);
    }

    // Has a value?
    if input.peek(Token![=]) {
        input.parse::<Token![=]>()?;
        if input.peek(LitStr) {
            let value: LitStr = input.parse()?;
            return Ok(Attr::Static {
                name: full_name,
                value,
                span,
            });
        }
        let expr = parse_attr_value_expr(input)?;
        if full_name == "ref" {
            return Ok(Attr::Ref { value: expr, span });
        }
        return Ok(Attr::Dynamic {
            name: full_name,
            value: expr,
            span,
        });
    }

    // Boolean attribute (no value)
    Ok(Attr::Bool {
        name: full_name,
        span,
    })
}

/// Parse an attribute value expression.
///
/// Handles three forms:
/// 1. `{expr}` — braced expression (unambiguous)
/// 2. `"string"` — string literal (caller usually handles this first)
/// 3. Bare tokens — collected until a boundary (`>`, `/>`, or next attribute)
///
/// Bare `>` in expressions must be wrapped in braces: `attr={a > b}`.
pub(crate) fn parse_attr_value_expr(input: ParseStream) -> syn::Result<Expr> {
    // Braced expression — parse contents directly
    if input.peek(syn::token::Brace) {
        let content;
        braced!(content in input);
        return content.parse();
    }

    // Collect tokens until boundary
    let mut tokens = TokenStream::new();
    let mut last_joint = false;

    while !input.is_empty() {
        // Stop at `>` (unless part of a compound like `->`)
        if input.peek(Token![>]) && !last_joint {
            break;
        }

        // Stop at `/>` (unless part of compound)
        if input.peek(Token![/]) && !last_joint {
            let fork = input.fork();
            let _ = fork.parse::<Token![/]>();
            if fork.peek(Token![>]) {
                break;
            }
        }

        // Stop at the start of a new attribute
        if !tokens.is_empty() && !last_joint && is_attr_boundary(input) {
            break;
        }

        // Consume one token tree
        let tt: TokenTree = input.parse()?;
        last_joint = matches!(
            &tt,
            TokenTree::Punct(p) if p.spacing() == proc_macro2::Spacing::Joint
        );
        tokens.extend(std::iter::once(tt));
    }

    if tokens.is_empty() {
        return Err(mistakes::no_value(input));
    }

    syn::parse2(tokens.clone()).map_err(|error| mistakes::cut_expression(&tokens, &error))
}

/// Check whether the next tokens look like the start of a new attribute
/// (an identifier followed by `=` or `:`).
fn is_attr_boundary(input: ParseStream) -> bool {
    if !input.peek(Ident::peek_any) {
        return false;
    }
    let fork = input.fork();
    if fork.call(Ident::parse_any).is_err() {
        return false;
    }

    // ident followed by `=` or `:`
    if fork.peek(Token![=]) || fork.peek(Token![:]) {
        return true;
    }

    // Dashed name followed by `=` (e.g. `data-id=...`)
    if fork.peek(Token![-]) {
        while fork.peek(Token![-]) {
            let _ = fork.parse::<Token![-]>();
            if fork.call(Ident::parse_any).is_err() {
                return false;
            }
        }
        if fork.peek(Token![=]) {
            return true;
        }
    }

    false
}

// ─── Code generation ────────────────────────────────────────────────

/// Entry point: parse and generate code for `view! { ... }`.
pub(crate) fn view_macro(input: TokenStream) -> TokenStream {
    match syn::parse2::<ViewBody>(input) {
        Ok(body) => generate(&body),
        Err(err) => {
            // An expression takes one macro call; several errors need a block.
            let errors = err.to_compile_error();
            quote! {{ #errors ::div::ViewNode::Empty }}
        }
    }
}

/// Generate the output token stream for a parsed view body.
fn generate(body: &ViewBody) -> TokenStream {
    match body.nodes.len() {
        0 => quote! { ::div::ViewNode::Empty },
        1 => gen_built_node(&body.nodes[0], Context::Root),
        _ => {
            let items: Vec<_> = body
                .nodes
                .iter()
                .map(|node| gen_built_node(node, Context::Root))
                .collect();
            quote! {
                ::div::ViewNode::Fragment(::std::vec![#(#items),*])
            }
        }
    }
}

/// Generate code for a node without a parent yet: at the top level, or a
/// component's child. An element, or what a component returns, goes to the
/// current scope through `div::__built`, which removes it with the scope if
/// nobody mounts it. Everything below it has a parent.
fn gen_built_node(node: &ViewNode, context: Context) -> TokenStream {
    let view = gen_view_node(node, context);
    match node {
        ViewNode::Element { .. } => quote! { ::div::__built(#view) },
        ViewNode::Text(_) | ViewNode::Dynamic { .. } => view,
    }
}

/// Generate code for a single top-level view node.
fn gen_view_node(node: &ViewNode, context: Context) -> TokenStream {
    match node {
        ViewNode::Element {
            is_component: false,
            tag,
            attrs,
            children,
        } => gen_html_element(tag, attrs, children, context),
        ViewNode::Element {
            is_component: true,
            tag,
            attrs,
            children,
        } => gen_component_node(tag, attrs, children, context),
        ViewNode::Text(lit) => {
            let val = lit.value();
            quote_spanned! {lit.span()=>
                ::div::ViewNode::Text(::std::string::String::from(#val))
            }
        }
        ViewNode::Dynamic { expr, span } => gen_dynamic_view_node(expr, *span),
    }
}

/// Generate code for an HTML element that returns `ViewNode::Element(el)`.
fn gen_html_element(
    tag: &Ident,
    attrs: &[Attr],
    children: &[ViewNode],
    context: Context,
) -> TokenStream {
    let errors = mistakes::check_element(tag, attrs, context);
    // The attributes of a wrong element would only add errors of their own.
    let attrs = if errors.is_empty() { attrs } else { &[] };
    let (create, context) = context.create(&tag.to_string(), tag.span());
    let span = tag.span();
    let failed = format!("`view!` cannot create `<{tag}>`");

    let ElementStatements { before, after } = element_statements(attrs);
    let child_stmts: Vec<_> = children
        .iter()
        .map(|child| gen_child_stmt(child, context))
        .collect();

    quote_spanned! {span=> {
        #errors
        let __doc = ::div::current_document();
        #[allow(unused_variables)]
        let __el = #create.expect(#failed);
        #before
        #(#child_stmts)*
        #after
        ::div::ViewNode::Element(__el)
    }}
}

/// Generate code for a `{expr}` node, which returns a `ViewNode`.
///
/// The expression's type decides what it shows (see `div::__view_child`):
/// text (`ToString`) becomes a DOM Text node, re-run in an effect; any other
/// view (`IntoView`), such as `For(..)` or `Show(..)`, is built once and
/// mounted as itself. A variable moves into a held value the closure
/// borrows, another place is borrowed (so it is text, as before), and any
/// other expression is evaluated by value.
fn gen_dynamic_view_node(expr: &Expr, span: Span) -> TokenStream {
    let (hold, value) = if is_variable(expr) {
        (
            quote_spanned! {span=> let __value = ::div::__view_child::Value::new(#expr); },
            quote_spanned! {span=> __value },
        )
    } else if is_place(expr) {
        (
            TokenStream::new(),
            quote_spanned! {span=> ::div::__view_child::Value::new(&(#expr)) },
        )
    } else {
        (
            TokenStream::new(),
            quote_spanned! {span=> ::div::__view_child::Value::new(#expr) },
        )
    };
    quote_spanned! {span=> {
        #[allow(unused_imports)]
        use ::div::__view_child::traits::*;
        #hold
        (&&::div::__view_child::Child::new(move || (&&&#value).__child_value())).__into_view()
    }}
}

/// A single-segment path: a local variable (or constant).
fn is_variable(expr: &Expr) -> bool {
    match expr {
        Expr::Path(path) => {
            path.qself.is_none()
                && path.path.leading_colon.is_none()
                && path.path.segments.len() == 1
                && path.path.segments[0].arguments.is_none()
        }
        Expr::Paren(inner) => is_variable(&inner.expr),
        _ => false,
    }
}

/// A place expression other than a variable: a path, field, index or deref.
fn is_place(expr: &Expr) -> bool {
    match expr {
        Expr::Path(_) | Expr::Field(_) | Expr::Index(_) => true,
        Expr::Unary(unary) => matches!(unary.op, syn::UnOp::Deref(_)),
        Expr::Paren(inner) => is_place(&inner.expr),
        _ => false,
    }
}

/// Generate a child-appending statement (runs in scope where `__el` is parent).
fn gen_child_stmt(child: &ViewNode, context: Context) -> TokenStream {
    match child {
        ViewNode::Element {
            is_component: false,
            tag,
            attrs,
            children,
        } => gen_child_html_element(tag, attrs, children, context),
        ViewNode::Element {
            is_component: true,
            tag,
            attrs,
            children,
        } => gen_child_component(tag, attrs, children, context),
        ViewNode::Text(lit) => {
            let text = lit.value();
            quote_spanned! {lit.span()=>
                __el.append_text_node(#text).expect("append text node");
            }
        }
        ViewNode::Dynamic { expr, span } => {
            let view = gen_dynamic_view_node(expr, *span);
            quote_spanned! {*span=>
                ::div::mount_view(&__el, #view);
            }
        }
    }
}

/// Generate a child HTML element: create it in its own scope, then append.
fn gen_child_html_element(
    tag: &Ident,
    attrs: &[Attr],
    children: &[ViewNode],
    context: Context,
) -> TokenStream {
    let errors = mistakes::check_element(tag, attrs, context);
    // The attributes of a wrong element would only add errors of their own.
    let attrs = if errors.is_empty() { attrs } else { &[] };
    let (create, context) = context.create(&tag.to_string(), tag.span());
    let span = tag.span();
    let failed = format!("`view!` cannot create `<{tag}>`");

    let ElementStatements { before, after } = element_statements(attrs);
    let child_stmts: Vec<_> = children
        .iter()
        .map(|child| gen_child_stmt(child, context))
        .collect();

    // Inner block defines its own `__el`; outer block appends to parent `__el`.
    quote_spanned! {span=> {
        #errors
        let __child = {
            let __doc = ::div::current_document();
            #[allow(unused_variables)]
        let __el = #create.expect(#failed);
        #before
            #(#child_stmts)*
            #after
            __el
        };
        __el.append_child(&__child).expect("append child element");
    }}
}

/// Generate a component call for a child position.
fn gen_child_component(
    tag: &Ident,
    attrs: &[Attr],
    children: &[ViewNode],
    context: Context,
) -> TokenStream {
    let view_expr = gen_component_call_expr(tag, attrs, children, context);
    quote! {{
        let __child_view = ::div::IntoView::into_view(#view_expr);
        ::div::mount_view(&__el, __child_view);
    }}
}

/// Generate a component invocation that returns `ViewNode`.
fn gen_component_node(
    tag: &Ident,
    attrs: &[Attr],
    children: &[ViewNode],
    context: Context,
) -> TokenStream {
    let call = gen_component_call_expr(tag, attrs, children, context);
    quote! {
        ::div::IntoView::into_view(#call)
    }
}

/// Generate the actual component function call expression.
///
/// Props go through the builder `#[component]` generates:
/// `TagProps::__builder().name(value)..__build()`, so an optional prop
/// may be left out and a given one is its plain value. A prop given twice is
/// a compile error here, since the builder would keep the last value. The
/// props are built in the caller's scope, and the component is then called
/// through `div::__component`, which runs its body in a scope of its own.
/// Children are passed as `div::Children`: a `Children` prop builds them when
/// the component calls `build()`, in the component's scope, and a
/// `Vec<ViewNode>` prop builds them at its setter, in the caller's.
///
/// `on:` attributes are forwarded to the element the component returns (see
/// `div::__forward_listener`). Attributes a component cannot take, `style:`
/// and valueless ones, are compile errors rather than dropped.
fn gen_component_call_expr(
    tag: &Ident,
    attrs: &[Attr],
    children: &[ViewNode],
    context: Context,
) -> TokenStream {
    let props_type = format_ident!("{}Props", tag);
    let tag_str = tag.to_string();

    let mut errors = TokenStream::new();
    let mut listeners = Vec::new();
    let mut given: Vec<&str> = Vec::new();
    // Without these, a wrong prop is only a missing method of a hidden type.
    let mut checks = Vec::new();
    for attr in attrs {
        let (Attr::Dynamic { name, span, .. } | Attr::Static { name, span, .. }) = attr else {
            continue;
        };
        if given.contains(&name.as_str()) {
            let message = format!("the prop `{name}` is given twice on `<{tag_str}>`");
            errors.extend(syn::Error::new(*span, message).to_compile_error());
        } else if name.contains('-') {
            let message = format!(
                "`{name}` cannot be a prop of `<{tag_str}>`, as props have Rust names; give the \
                 component a prop `{}`, or set the attribute on the element it renders",
                name.replace('-', "_")
            );
            errors.extend(syn::Error::new(*span, message).to_compile_error());
        } else {
            given.push(name);
            let message = format!("the component `<{tag_str}>` has no prop `{name}`");
            checks.push(quote_spanned! {*span=>
                const _: () = ::core::assert!(
                    ::div::__props::has(#props_type::__PROPS, #name),
                    #message
                );
            });
        }
    }
    if !errors.is_empty() {
        return quote! {{ #errors ::div::ViewNode::Empty }};
    }
    let setters: Vec<_> = attrs
        .iter()
        .filter_map(|attr| match attr {
            Attr::Dynamic { name, value, span } => {
                let setter = format_ident!("{}", name);
                Some(quote_spanned! {*span=> .#setter(#value) })
            }
            Attr::Static { name, value, span } => {
                let setter = format_ident!("{}", name);
                Some(quote_spanned! {*span=> .#setter(::std::string::ToString::to_string(&#value)) })
            }
            Attr::Event {
                name,
                options,
                handler,
                span,
            } => {
                let options = options.tokens();
                listeners.push(quote_spanned! {*span=>
                    let __view =
                        ::div::__forward_listener(__view, #tag_str, #name, #options, #handler);
                });
                None
            }
            Attr::Ref { value, span } => {
                listeners.push(quote_spanned! {*span=>
                    let __view = ::div::__forward_ref(__view, #tag_str, #value);
                });
                None
            }
            Attr::Class { name, span, .. } => {
                let message = format!(
                    "`class:{name}` does not apply to the component `<{tag_str}>`; give it a prop \
                     for its classes"
                );
                errors.extend(syn::Error::new(*span, message).to_compile_error());
                None
            }
            Attr::Prop { name, span, .. } => {
                let message = format!(
                    "`prop:{name}` does not apply to the component `<{tag_str}>`; it is for the \
                     elements of a view"
                );
                errors.extend(syn::Error::new(*span, message).to_compile_error());
                None
            }
            Attr::StyleStatic { prop, span, .. } | Attr::StyleDynamic { prop, span, .. } => {
                let message = format!(
                    "`style:{prop}` does not apply to the component `<{tag_str}>`; style the element \
                     it renders, or give it a prop"
                );
                errors.extend(syn::Error::new(*span, message).to_compile_error());
                None
            }
            Attr::Bool { name, span } => {
                let message = format!(
                    "the component prop `{name}` on `<{tag_str}>` needs a value, for example \
                     `{name}=true`"
                );
                errors.extend(syn::Error::new(*span, message).to_compile_error());
                None
            }
        })
        .collect();
    if !errors.is_empty() {
        return quote! {{ #errors ::div::ViewNode::Empty }};
    }

    // Children, if any, are the `children` prop.
    let children_setter = if children.is_empty() {
        None
    } else {
        if given.contains(&"children") {
            let message =
                format!("`<{tag_str}>` has children and a `children` prop; give one of them");
            return quote! {{ ::std::compile_error!(#message); ::div::ViewNode::Empty }};
        }
        let child_exprs: Vec<_> = children
            .iter()
            .map(|child| gen_built_node(child, context))
            .collect();
        // Built when the component calls `build()`, or, for a
        // `Vec<ViewNode>` prop, when the setter converts them. The closure
        // borrows rather than moves, so locals stay usable afterwards.
        Some(quote! { .children(::div::Children::new(|| ::std::vec![#(#child_exprs),*])) })
    };

    // The props are built in the caller's scope; the component body runs in
    // a scope of its own (`__component`), so what it provides is its own.
    let call = quote! {{
        #(#checks)*
        let __props = #props_type::__builder() #(#setters)* #children_setter .__build();
        ::div::__component(move || #tag(__props))
    }};
    if listeners.is_empty() {
        return call;
    }
    quote! {{
        let __view = ::div::IntoView::into_view(#call);
        #(#listeners)*
        __view
    }}
}

// ─── Tests ──────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use quote::quote;

    /// Helper: parse a token stream as a ViewBody and assert success.
    fn parse_ok(input: TokenStream) -> ViewBody {
        syn::parse2::<ViewBody>(input).expect("failed to parse view body")
    }

    #[test]
    fn static_styles_read_values_as_style_does() {
        use div_style::StyleProperty as P;
        for (prop, value) in [
            ("border", "1PX solid"),
            ("inset", "1in"),
            ("list-style-type", "none"),
            ("grid-row", "1 / 3"),
        ] {
            let block =
                div_style::declaration_block::parse_declaration_block(&format!("{prop}: {value}"))
                    .unwrap();
            let block: Vec<_> = block
                .iter()
                .map(|one| (one.property().unwrap(), one.value().unwrap().clone()))
                .collect();
            assert_eq!(static_style(prop, value), Ok(block), "{prop}: {value}");
        }
        assert_eq!(
            static_style("list-style-type", "none").unwrap()[0].0,
            P::ListStyleType
        );
        for (prop, value, error) in [
            ("align-items", "left", "invalid literal `left`"),
            ("nonsense", "1", "unknown Div style property `nonsense`"),
        ] {
            let found = static_style(prop, value).unwrap_err();
            assert!(found.contains(error), "{prop}: {value}: {found}");
        }
    }

    #[test]
    fn parse_self_closing_element() {
        let body = parse_ok(quote! { <br /> });
        assert_eq!(body.nodes.len(), 1);
        match &body.nodes[0] {
            ViewNode::Element {
                tag,
                children,
                is_component,
                ..
            } => {
                assert_eq!(tag.to_string(), "br");
                assert!(children.is_empty());
                assert!(!is_component);
            }
            _ => panic!("expected Element"),
        }
    }

    #[test]
    fn parse_element_with_children() {
        let body = parse_ok(quote! { <div><span>"hello"</span></div> });
        assert_eq!(body.nodes.len(), 1);
        match &body.nodes[0] {
            ViewNode::Element { tag, children, .. } => {
                assert_eq!(tag.to_string(), "div");
                assert_eq!(children.len(), 1);
                match &children[0] {
                    ViewNode::Element { tag, children, .. } => {
                        assert_eq!(tag.to_string(), "span");
                        assert_eq!(children.len(), 1);
                        assert!(matches!(&children[0], ViewNode::Text(_)));
                    }
                    _ => panic!("expected child Element"),
                }
            }
            _ => panic!("expected Element"),
        }
    }

    #[test]
    fn parse_static_attributes() {
        let body = parse_ok(quote! { <div class="foo" id="bar" /> });
        match &body.nodes[0] {
            ViewNode::Element { attrs, .. } => {
                assert_eq!(attrs.len(), 2);
                assert!(matches!(&attrs[0], Attr::Static { name, .. } if name == "class"));
                assert!(matches!(&attrs[1], Attr::Static { name, .. } if name == "id"));
            }
            _ => panic!("expected Element"),
        }
    }

    #[test]
    fn parse_boolean_attribute() {
        let body = parse_ok(quote! { <input disabled /> });
        match &body.nodes[0] {
            ViewNode::Element { attrs, .. } => {
                assert_eq!(attrs.len(), 1);
                assert!(matches!(&attrs[0], Attr::Bool { name, .. } if name == "disabled"));
            }
            _ => panic!("expected Element"),
        }
    }

    #[test]
    fn parse_event_handler() {
        let body = parse_ok(quote! { <button on:click=|_| {} /> });
        match &body.nodes[0] {
            ViewNode::Element { attrs, .. } => {
                assert_eq!(attrs.len(), 1);
                assert!(matches!(&attrs[0], Attr::Event { name, .. } if name == "click"));
            }
            _ => panic!("expected Element"),
        }
    }

    #[test]
    fn parse_style_static() {
        let body = parse_ok(quote! { <div style:width="100px" /> });
        match &body.nodes[0] {
            ViewNode::Element { attrs, .. } => {
                assert_eq!(attrs.len(), 1);
                assert!(matches!(&attrs[0], Attr::StyleStatic { prop, .. } if prop == "width"));
            }
            _ => panic!("expected Element"),
        }
    }

    #[test]
    fn parse_style_dynamic() {
        let body = parse_ok(quote! { <div style:opacity=move || { "1" } /> });
        match &body.nodes[0] {
            ViewNode::Element { attrs, .. } => {
                assert_eq!(attrs.len(), 1);
                assert!(matches!(&attrs[0], Attr::StyleDynamic { prop, .. } if prop == "opacity"));
            }
            _ => panic!("expected Element"),
        }
    }

    #[test]
    fn parse_dashed_attribute() {
        let body = parse_ok(quote! { <div data-id="x" /> });
        match &body.nodes[0] {
            ViewNode::Element { attrs, .. } => {
                assert_eq!(attrs.len(), 1);
                assert!(matches!(&attrs[0], Attr::Static { name, .. } if name == "data-id"));
            }
            _ => panic!("expected Element"),
        }
    }

    #[test]
    fn parse_dashed_style_prop() {
        let body = parse_ok(quote! { <div style:background-color="red" /> });
        match &body.nodes[0] {
            ViewNode::Element { attrs, .. } => {
                assert_eq!(attrs.len(), 1);
                assert!(matches!(
                    &attrs[0],
                    Attr::StyleStatic { prop, .. } if prop == "background-color"
                ));
            }
            _ => panic!("expected Element"),
        }
    }

    #[test]
    fn parse_dynamic_child() {
        let body = parse_ok(quote! { <p>{some_expr}</p> });
        match &body.nodes[0] {
            ViewNode::Element { children, .. } => {
                assert_eq!(children.len(), 1);
                assert!(matches!(&children[0], ViewNode::Dynamic { .. }));
            }
            _ => panic!("expected Element"),
        }
    }

    #[test]
    fn parse_mixed_text_and_dynamic() {
        let body = parse_ok(quote! { <p>"Count: " {count}</p> });
        match &body.nodes[0] {
            ViewNode::Element { children, .. } => {
                assert_eq!(children.len(), 2);
                assert!(matches!(&children[0], ViewNode::Text(_)));
                assert!(matches!(&children[1], ViewNode::Dynamic { .. }));
            }
            _ => panic!("expected Element"),
        }
    }

    #[test]
    fn parse_component() {
        let body = parse_ok(quote! { <Counter initial=42 /> });
        match &body.nodes[0] {
            ViewNode::Element {
                tag,
                is_component,
                attrs,
                ..
            } => {
                assert_eq!(tag.to_string(), "Counter");
                assert!(is_component);
                assert_eq!(attrs.len(), 1);
            }
            _ => panic!("expected Element"),
        }
    }

    #[test]
    fn parse_multiple_root_nodes() {
        let body = parse_ok(quote! { <div /><span /> });
        assert_eq!(body.nodes.len(), 2);
    }

    #[test]
    fn parse_empty_element() {
        let body = parse_ok(quote! { <div></div> });
        match &body.nodes[0] {
            ViewNode::Element { children, .. } => {
                assert!(children.is_empty());
            }
            _ => panic!("expected Element"),
        }
    }

    #[test]
    fn parse_deeply_nested() {
        let body = parse_ok(quote! {
            <div>
                <span>
                    <em>"deep"</em>
                </span>
            </div>
        });
        match &body.nodes[0] {
            ViewNode::Element { children, .. } => {
                assert_eq!(children.len(), 1);
                match &children[0] {
                    ViewNode::Element { children, .. } => {
                        assert_eq!(children.len(), 1);
                        match &children[0] {
                            ViewNode::Element { tag, children, .. } => {
                                assert_eq!(tag.to_string(), "em");
                                assert_eq!(children.len(), 1);
                            }
                            _ => panic!("expected em element"),
                        }
                    }
                    _ => panic!("expected span element"),
                }
            }
            _ => panic!("expected div element"),
        }
    }

    #[test]
    fn parse_multiple_attrs() {
        let body = parse_ok(quote! {
            <button on:click=|_| {} class="btn" disabled style:color="red" />
        });
        match &body.nodes[0] {
            ViewNode::Element { attrs, .. } => {
                assert_eq!(attrs.len(), 4);
                assert!(matches!(&attrs[0], Attr::Event { name, .. } if name == "click"));
                assert!(matches!(&attrs[1], Attr::Static { name, .. } if name == "class"));
                assert!(matches!(&attrs[2], Attr::Bool { name, .. } if name == "disabled"));
                assert!(matches!(&attrs[3], Attr::StyleStatic { prop, .. } if prop == "color"));
            }
            _ => panic!("expected Element"),
        }
    }

    #[test]
    fn parse_component_with_children() {
        let body = parse_ok(quote! {
            <Card>
                <h2>"Title"</h2>
            </Card>
        });
        match &body.nodes[0] {
            ViewNode::Element {
                tag,
                is_component,
                children,
                ..
            } => {
                assert_eq!(tag.to_string(), "Card");
                assert!(is_component);
                assert_eq!(children.len(), 1);
            }
            _ => panic!("expected component element"),
        }
    }

    #[test]
    fn parse_event_handler_complex() {
        // Closure with a block body — should parse correctly
        let body = parse_ok(quote! {
            <button on:click=move |_| { some_action() } />
        });
        match &body.nodes[0] {
            ViewNode::Element { attrs, .. } => {
                assert_eq!(attrs.len(), 1);
                assert!(matches!(&attrs[0], Attr::Event { .. }));
            }
            _ => panic!("expected Element"),
        }
    }

    #[test]
    fn parse_braced_attr_value() {
        let body = parse_ok(quote! { <div handler={a > b} /> });
        match &body.nodes[0] {
            ViewNode::Element { attrs, .. } => {
                assert_eq!(attrs.len(), 1);
                assert!(matches!(&attrs[0], Attr::Dynamic { name, .. } if name == "handler"));
            }
            _ => panic!("expected Element"),
        }
    }

    #[test]
    fn codegen_self_closing() {
        let body = parse_ok(quote! { <div /> });
        let output = generate(&body);
        let output_str = output.to_string();
        assert!(
            output_str.contains("create"),
            "expected 'create' in: {}",
            output_str
        );
        assert!(output_str.contains("\"div\""));
    }

    #[test]
    fn codegen_static_attr() {
        let body = parse_ok(quote! { <div class="foo" /> });
        let output = generate(&body);
        let output_str = output.to_string();
        assert!(output_str.contains("set_attribute"));
        assert!(output_str.contains("\"class\""));
        assert!(output_str.contains("\"foo\""));
    }

    #[test]
    fn codegen_event() {
        let body = parse_ok(quote! { <button on:click=|_| {} /> });
        let output = generate(&body);
        let output_str = output.to_string();
        assert!(
            output_str.contains(". on (") || output_str.contains(".on("),
            "expected '.on(' in: {}",
            output_str
        );
        assert!(output_str.contains("\"click\""));
    }

    #[test]
    fn codegen_static_style_is_typed_and_schema_validated() {
        let body = parse_ok(quote! { <div style:padding="8px 16px" /> });
        let output = generate(&body).to_string();
        assert!(output.contains("set_property"));
        for side in ["Top", "Right", "Bottom", "Left"] {
            assert!(output.contains(&format!("StyleProperty :: Padding{side} ")));
        }
        // Parsed once at compile time: the runtime receives constructors.
        assert!(!output.contains("parse_literal"), "{output}");
        assert!(output.contains("StyleValue :: Length"), "{output}");
        assert!(output.contains("Length :: px"), "{output}");
        // 8.0_f32 and 16.0_f32 as bit patterns.
        assert!(output.contains("1090519040u32"), "{output}");
        assert!(output.contains("1098907648u32"), "{output}");
        assert!(!output.contains("set_style"));
    }

    #[test]
    fn codegen_dynamic_style_uses_typed_weak_handle() {
        let body = parse_ok(quote! { <div style:opacity={0.5_f32} /> });
        let output = generate(&body).to_string();
        assert!(output.contains("StyleWrite < f32 >"), "{output}");
        // `Target` holds a `WeakElement`.
        assert!(output.contains("Target :: new (& __el)"), "{output}");
        assert!(!output.contains("as_raw"));
        assert!(!output.contains("from_raw"));
    }

    #[test]
    fn codegen_unknown_property_is_compile_error() {
        let body = parse_ok(quote! { <div style:definitely-unknown="10px" /> });
        assert!(generate(&body).to_string().contains("compile_error"));
    }

    #[test]
    fn codegen_invalid_literal_is_compile_error() {
        let body = parse_ok(quote! { <div style:opacity="opaque-ish" /> });
        assert!(generate(&body).to_string().contains("compile_error"));
    }

    #[test]
    fn codegen_text_child() {
        let body = parse_ok(quote! { <p>"hello"</p> });
        let output = generate(&body);
        let output_str = output.to_string();
        assert!(output_str.contains("append_text_node"));
        assert!(output_str.contains("\"hello\""));
    }

    #[test]
    fn codegen_fragment() {
        let body = parse_ok(quote! { <div /><span /> });
        let output = generate(&body);
        let output_str = output.to_string();
        assert!(output_str.contains("Fragment"));
    }

    #[test]
    fn codegen_dynamic_child_dispatches_on_its_type() {
        // Text or view is decided by `div::__view_child`; the text path
        // there makes a Text node, never a <span> wrapper.
        let body = parse_ok(quote! { <p>{val}</p> });
        let output_str = generate(&body).to_string();
        assert!(output_str.contains("mount_view (& __el"), "{output_str}");
        assert!(
            output_str.contains("__view_child :: Child :: new (move ||"),
            "{output_str}"
        );
        assert!(
            output_str.contains("let __value = :: div :: __view_child :: Value :: new (val)"),
            "{output_str}"
        );
        assert!(output_str.contains("__into_view"), "{output_str}");
        assert!(!output_str.contains("\"span\""), "{output_str}");
    }

    #[test]
    fn codegen_dynamic_child_reads_by_expression_shape() {
        let output = generate(&parse_ok(quote! { <p>{props.title}</p> })).to_string();
        assert!(
            output.contains("Value :: new (& (props . title))"),
            "{output}"
        );
        let output = generate(&parse_ok(quote! { <p>{For(a, b, c)}</p> })).to_string();
        assert!(
            output.contains("Value :: new (For (a , b , c))"),
            "{output}"
        );
        assert!(!output.contains("let __value"), "{output}");
    }

    #[test]
    fn codegen_standalone_dynamic_returns_the_dispatched_view() {
        let body = parse_ok(quote! { {val} });
        let output_str = generate(&body).to_string();
        assert!(output_str.contains("__into_view"), "{output_str}");
        assert!(!output_str.contains("mount_view"), "{output_str}");
    }

    #[test]
    fn codegen_component_forwards_listeners() {
        let body = parse_ok(quote! { <Button label="Go" on:click=|_| {} /> });
        let output = generate(&body).to_string();
        assert!(output.contains("__forward_listener"), "{output}");
        assert!(output.contains("\"Button\" , \"click\""), "{output}");
        assert!(
            output.contains(". label (:: std :: string :: ToString :: to_string (& \"Go\"))"),
            "{output}"
        );
    }

    #[test]
    fn codegen_component_calls_the_props_builder() {
        let body = parse_ok(quote! { <Badge label=name count=3><span>"x"</span></Badge> });
        let output = generate(&body).to_string();
        assert!(
            output.contains("let __props = BadgeProps :: __builder ()"),
            "{output}"
        );
        assert!(output.contains(". label (name)"), "{output}");
        assert!(output.contains(". count (3)"), "{output}");
        assert!(
            output.contains(". children (:: div :: Children :: new (|| :: std :: vec !"),
            "{output}"
        );
        assert!(output.contains(". __build () ;"), "{output}");
        assert!(
            output.contains(":: div :: __component (move || Badge (__props))"),
            "{output}"
        );
    }

    #[test]
    fn codegen_component_rejects_a_prop_given_twice() {
        let body = parse_ok(quote! { <Badge label="a" label=b /> });
        let output = generate(&body).to_string();
        assert!(output.contains("compile_error"), "{output}");
        assert!(
            output.contains("the prop `label` is given twice on `<Badge>`"),
            "{output}"
        );
        let body = parse_ok(quote! { <Card children=items><span /></Card> });
        let output = generate(&body).to_string();
        assert!(
            output.contains("`<Card>` has children and a `children` prop"),
            "{output}"
        );
    }

    #[test]
    fn codegen_component_rejects_style_and_valueless_attributes() {
        let body = parse_ok(quote! { <Button style:color="red" /> });
        let output = generate(&body).to_string();
        assert!(output.contains("compile_error"), "{output}");
        assert!(
            output.contains("does not apply to the component `<Button>`"),
            "{output}"
        );
        let body = parse_ok(quote! { <Button disabled /> });
        let output = generate(&body).to_string();
        assert!(output.contains("needs a value"), "{output}");
        assert!(output.contains("`disabled=true`"), "{output}");
    }

    #[test]
    fn mismatched_close_tag_error() {
        let result = syn::parse2::<ViewBody>(quote! { <div></span> });
        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(err.contains("mismatched"));
    }
}
