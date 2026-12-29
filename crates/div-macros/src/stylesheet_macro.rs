//! `stylesheet!`: CSS style rules compiled to a typed `StyleSheet` (RFC 0001).
//!
//! The sheet is read as CSS text by `div-style`'s macro-time sheet parser,
//! which parses selectors with the same selector parser as the rest of the
//! cascade and each value with the runtime `parse_literal`. Every rule is
//! emitted as builder calls on its typed selectors and values, so nothing is
//! parsed at run time.
//!
//! Two forms are accepted:
//!
//! - `stylesheet!(pub cards, "src/cards.css")`. The path is relative to the
//!   crate's `Cargo.toml`, and editing the file rebuilds the crate.
//! - `stylesheet!(pub cards { .card { padding: 8px } })`. The CSS text is
//!   the macro call's own source text, read as `style!` reads its block.
//!
//! The files that `@font-face` rules name become part of the program; see
//! `font_face_tokens`.
//!
//! `stylesheet!(browser, name, "file.css")` reads a sheet written for
//! browsers, such as a third party's, as they do: it leaves out what is wrong
//! or not supported instead of refusing the sheet, and lists it in
//! `name::DROPPED`.
//!
//! Either form defines a module `cards` holding the sheet, as
//! `cards::SHEET: LazyLock<StyleSheet>`, and `cards::classes`, with one
//! `ClassId` constant per class the selectors use, so a misspelt class name
//! does not compile. The sheet is not a `static` named `cards` beside the
//! module: a lowercase static would forbid every `let cards` binding in the
//! enclosing module.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use div_style::constructor_tokens::ConstructorTokens;
use div_style::declaration_block::{BlockDeclaration, BlockTarget};
use div_style::stylesheet_parser::{
    class_names, parse_stylesheet, parse_stylesheet_as_browser, SheetItem, SheetKeyframes,
    SheetRule,
};
use proc_macro2::{Delimiter, Ident, Span, TokenStream, TokenTree};
use quote::quote;
use syn::parse::{ParseStream, Parser};
use syn::{LitStr, Token, Visibility};

use crate::css_place::Place;
use crate::font_face_tokens::font_face_tokens;
use crate::style_macro::{macro_body, strip_line_comments};
use crate::view::{property_tokens, typed_value_tokens};

enum Body {
    File(LitStr),
    Inline(proc_macro2::Group),
}

/// `source` is the macro call's source text, when the compiler has it.
pub(crate) fn expand(input: TokenStream, source: Option<String>) -> TokenStream {
    match expand_sheet(input.clone(), source.clone()) {
        Ok(tokens) => tokens,
        Err(error) => {
            let errors = error.to_compile_error();
            let module = stand_in(input, source.as_deref());
            quote!(#errors #module)
        }
    }
}

/// The module of a sheet that has mistakes: an empty sheet, with the classes
/// that can still be read. Without it every use of the sheet is one more
/// error, which advises to add a crate of the sheet's name.
fn stand_in(input: TokenStream, source: Option<&str>) -> Option<TokenStream> {
    let Header {
        browser,
        vis,
        name,
        body,
    } = parse_header.parse2(input).ok()?;
    let text = match body {
        Body::File(path) => read_sheet(&path).map(|(text, _)| text),
        Body::Inline(group) => inline_text(&group, source),
    }
    .unwrap_or_default();
    let classes =
        class_constants(&selector_classes(&text), Span::call_site(), true).unwrap_or_default();
    let dropped = browser.then(|| {
        quote!(
            pub static DROPPED: &[&str] = &[];
        )
    });
    let root = quote!(::div::typed_style::stylesheet);
    Some(quote! {
        #vis mod #name {
            pub static SHEET: ::std::sync::LazyLock<#root::StyleSheet> =
                ::std::sync::LazyLock::new(|| {
                    #root::StyleSheet::new(#root::CascadeOrigin::Author)
                });
            #dropped
            pub mod classes {
                #![allow(non_upper_case_globals)]
                #(#classes)*
            }
        }
    })
}

fn expand_sheet(input: TokenStream, source: Option<String>) -> syn::Result<TokenStream> {
    let Header {
        browser,
        vis,
        name,
        body,
    } = parse_header.parse2(input)?;
    let (text, place, origin, rebuild, folder, file) = match body {
        Body::File(path) => {
            let (text, full_path) = read_sheet(&path)?;
            let folder = full_path.parent().map(PathBuf::from).unwrap_or_default();
            let full = full_path.to_string_lossy().into_owned();
            let rebuild = quote!(
                const _: &[u8] = ::core::include_bytes!(#full);
            );
            // Nothing, but for `div dev`: see `divui`'s `live_css_macro.rs`.
            let file = quote!(::div::__stylesheet_file!(SHEET, #full, #path, #browser););
            (
                text,
                Place::whole(path.span()),
                path.value(),
                Some(rebuild),
                folder,
                Some(file),
            )
        }
        Body::Inline(group) => {
            let text = inline_text(&group, source.as_deref())?;
            let folder = std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default();
            let origin = String::from("the sheet");
            let place = Place::tokens(group.stream(), group.span());
            (text, place, origin, None, PathBuf::from(folder), None)
        }
    };
    let span = place.span;
    let mut dropped = Vec::new();
    let parsed = if browser {
        let (items, errors) = parse_stylesheet_as_browser(&text);
        dropped.extend(
            div_style::sheet_report(&text, errors)
                .items
                .iter()
                .map(|item| format!("{origin}, {item}")),
        );
        Ok(items)
    } else {
        parse_stylesheet(&text)
    };
    let items = parsed.map_err(|errors| {
        let mut combined: Option<syn::Error> = None;
        for error in errors {
            let (line, column) = line_column(&text, error.source.start);
            let position = format!("{origin}, line {line}, column {column}: ");
            let error = place.error(&text, error.source, &position, &error.message);
            match &mut combined {
                Some(combined) => combined.combine(error),
                None => combined = Some(error),
            }
        }
        combined.expect("a failed parse reports an error")
    })?;

    let root = quote!(::div::typed_style);
    let selector_root = quote!(::div::typed_style::selector);
    let media_root = quote!(::div::typed_style::media_query);
    let mut statements = Vec::with_capacity(items.len());
    for item in &items {
        statements.push(match item {
            SheetItem::Layers { names, media } if media.is_empty() => {
                quote!(sheet.declare_layers([#(#names),*]);)
            }
            SheetItem::Layers { names, media } => {
                let media = media
                    .constructor_tokens(&media_root)
                    .map_err(|error| syn::Error::new(span, error.to_string()))?;
                quote!(sheet.declare_layers_in([#(#names),*], &#media);)
            }
            SheetItem::Property(property) => {
                let property = registration_tokens(property, &root, &media_root)
                    .map_err(|message| syn::Error::new(span, message))?;
                quote!(sheet.push_property(#property);)
            }
            SheetItem::CounterStyle(style) => {
                let style = counter_style_tokens(style, &root, &media_root)
                    .map_err(|message| syn::Error::new(span, message))?;
                quote!(sheet.push_counter_style(#style);)
            }
            SheetItem::Page(page) => {
                let page = page_tokens(page, &root, &media_root)
                    .map_err(|message| syn::Error::new(span, message))?;
                quote!(sheet.push_page(#page);)
            }
            SheetItem::Rule(rule) => {
                let rule = rule_tokens(rule, &text, &root, &selector_root, &media_root)
                    .map_err(|message| syn::Error::new(span, message))?;
                quote!(sheet.push(#rule);)
            }
            SheetItem::Keyframes(rule) => {
                let rule = keyframes_tokens(rule, &text, &root, &media_root)
                    .map_err(|message| syn::Error::new(span, message))?;
                quote!(sheet.push_layered_keyframes(#rule);)
            }
            SheetItem::FontFace(face) => {
                let face = match font_face_tokens(face, &folder, &root, &media_root) {
                    Ok(face) => face,
                    Err(message) if browser => {
                        dropped.push(format!("{origin}: {message}"));
                        continue;
                    }
                    Err(message) => {
                        return Err(syn::Error::new(span, format!("{origin}: {message}")))
                    }
                };
                quote!(sheet.push_layered_font_face(#face);)
            }
        });
    }

    let classes = class_constants(&class_names(&items), span, browser)?;
    let dropped = browser.then(|| {
        quote!(
            /// What a browser-mode sheet left out, with its place and the reason.
            pub static DROPPED: &[&str] = &[#(#dropped),*];
        )
    });
    Ok(quote! {
        #vis mod #name {
            #rebuild
            /// The style sheet, built on first use.
            pub static SHEET: ::std::sync::LazyLock<#root::stylesheet::StyleSheet> =
                ::std::sync::LazyLock::new(|| {
                    let mut sheet = #root::stylesheet::StyleSheet::new(
                        #root::stylesheet::CascadeOrigin::Author,
                    );
                    __append_to(&mut sheet);
                    sheet
                });
            // Div's user-agent rules come from several files but share a
            // single sheet. Keep the constructor local to the caller.
            pub(super) fn __append_to(sheet: &mut #root::stylesheet::StyleSheet) {
                #file
                #(#statements)*
            }
            #dropped
            /// The classes this sheet's selectors use.
            pub mod classes {
                #![allow(non_upper_case_globals)]
                #(#classes)*
            }
        }
    })
}

/// The classes in the selectors of a sheet that does not parse: every `.name`
/// between the block or statement before a `{` and that `{`.
fn selector_classes(text: &str) -> Vec<String> {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, comment)) = rest.split_once("/*") {
        plain.push_str(before);
        rest = comment.split_once("*/").map_or("", |(_, after)| after);
    }
    plain.push_str(rest);

    let mut names = Vec::new();
    for (brace, _) in plain.match_indices('{') {
        let before = plain[..brace].rsplit(['{', '}', ';']).next();
        let selector = before.unwrap_or_default().trim_start();
        if selector.starts_with('@') {
            continue;
        }
        for part in selector.split('.').skip(1) {
            let mut name = String::new();
            let mut characters = part.chars();
            while let Some(character) = characters.next() {
                match character {
                    '\\' => name.extend(characters.next()),
                    '-' | '_' => name.push(character),
                    _ if character.is_alphanumeric() => name.push(character),
                    _ => break,
                }
            }
            if !name.is_empty() && !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names
}

struct Header {
    /// `stylesheet!(browser, name, ...)`: read the sheet as a browser does.
    browser: bool,
    vis: Visibility,
    name: Ident,
    body: Body,
}

fn parse_header(input: ParseStream) -> syn::Result<Header> {
    let ahead = input.fork();
    let browser = ahead.parse::<Ident>().is_ok_and(|word| word == "browser")
        && ahead.parse::<Token![,]>().is_ok()
        && !ahead.peek(LitStr);
    if browser {
        input.parse::<Ident>()?;
        input.parse::<Token![,]>()?;
    }
    let vis: Visibility = input.parse()?;
    if !input.peek(syn::Ident) {
        return Err(input.error(
            "the style sheet needs a name first: `stylesheet!(theme, \"src/theme.css\")` or \
             `stylesheet!(theme { .. })`; the sheet is then `theme::SHEET`",
        ));
    }
    let name: Ident = input.parse()?;
    let body = if input.peek(Token![,]) {
        input.parse::<Token![,]>()?;
        if !input.peek(LitStr) {
            return Err(input.error(format!(
                "the path of the CSS file goes in quotes: `stylesheet!({name}, \"src/{name}.css\")`"
            )));
        }
        let path: LitStr = input.parse()?;
        input.parse::<Option<Token![,]>>()?;
        Body::File(path)
    } else {
        match input.parse::<TokenTree>()? {
            TokenTree::Group(group) if group.delimiter() == Delimiter::Brace => Body::Inline(group),
            other => {
                return Err(syn::Error::new(
                    other.span(),
                    "expected `stylesheet!(name, \"file.css\")` or `stylesheet!(name { ... })`",
                ))
            }
        }
    };
    if !input.is_empty() {
        return Err(input.error("unexpected tokens after the style sheet"));
    }
    Ok(Header {
        browser,
        vis,
        name,
        body,
    })
}

fn read_sheet(path: &LitStr) -> syn::Result<(String, PathBuf)> {
    let manifest = std::env::var_os("CARGO_MANIFEST_DIR").ok_or_else(|| {
        syn::Error::new(
            path.span(),
            "stylesheet! needs CARGO_MANIFEST_DIR to find the file",
        )
    })?;
    let root = PathBuf::from(manifest);
    let full_path = root.join(path.value());
    let text = std::fs::read_to_string(&full_path)
        .map_err(|error| syn::Error::new(path.span(), unreadable_file(&root, path, &error)))?;
    Ok((text, full_path))
}

/// Why the file `path` names cannot be read, and the path that was meant if
/// the file is in the crate's `src`.
fn unreadable_file(root: &Path, path: &LitStr, error: &std::io::Error) -> String {
    let written = path.value();
    let message = format!("cannot read `{}`: {error}", root.join(&written).display());
    let relative = written.trim_start_matches("./").trim_start_matches("../");
    let meant = [format!("src/{relative}"), relative.to_owned()]
        .into_iter()
        .find(|other| *other != written && root.join(other).is_file());
    match meant {
        Some(meant) => format!("{message}; did you mean \"{meant}\"?"),
        None => format!("{message}; the path starts at the folder of the crate's Cargo.toml"),
    }
}

/// The CSS between the braces of `stylesheet!(name { ... })`, from the
/// call's source text, checked as `style!` checks its block.
fn inline_text(group: &proc_macro2::Group, source: Option<&str>) -> syn::Result<String> {
    let unreadable = || {
        syn::Error::new(
            group.span(),
            "stylesheet! cannot read this sheet's CSS text from the source, which happens \
             inside another macro; put the CSS in a file: stylesheet!(name, \"file.css\")",
        )
    };
    let body = source.and_then(macro_body).ok_or_else(unreadable)?;
    // The visibility and the name hold no braces, so the first `{` opens
    // the sheet.
    let open = body.find('{').ok_or_else(unreadable)?;
    let inner = body[open + 1..]
        .trim_end()
        .strip_suffix('}')
        .ok_or_else(unreadable)?;
    let inner = strip_line_comments(inner);
    let relexed: TokenStream = inner.parse().map_err(|_| unreadable())?;
    if relexed.to_string() != group.stream().to_string() {
        return Err(unreadable());
    }
    Ok(inner)
}

fn keyframes_tokens(
    rule: &SheetKeyframes,
    text: &str,
    root: &TokenStream,
    media_root: &TokenStream,
) -> Result<TokenStream, String> {
    let name = &rule.name;
    let mut tokens = quote!(#root::KeyframesRule::new(#name));
    for (offsets, declarations) in &rule.frames {
        let declarations: Vec<_> = declarations.iter().collect();
        let style = style_tokens(&declarations, text, root)?;
        tokens = quote!(#tokens.with_keyframe([#(#offsets),*], #style));
    }
    let layer = match &rule.layer {
        Some(layer) => quote!(::core::option::Option::Some(#layer.into())),
        None => quote!(::core::option::Option::None),
    };
    let media = rule
        .media
        .constructor_tokens(media_root)
        .map_err(|error| error.to_string())?;
    Ok(quote!(#root::stylesheet::LayeredKeyframes {
        rule: #tokens,
        layer: #layer,
        media: #media,
    }))
}

fn registration_tokens(
    property: &div_style::stylesheet::LayeredProperty,
    root: &TokenStream,
    media_root: &TokenStream,
) -> Result<TokenStream, String> {
    let rule = property
        .rule
        .constructor_tokens(&quote!(#root::registered_property))
        .map_err(|error| error.to_string())?;
    let layer = match &property.layer {
        Some(layer) => quote!(::core::option::Option::Some(#layer.into())),
        None => quote!(::core::option::Option::None),
    };
    let media = property
        .media
        .constructor_tokens(media_root)
        .map_err(|error| error.to_string())?;
    Ok(quote!(#root::stylesheet::LayeredProperty {
        rule: #rule,
        layer: #layer,
        media: #media,
    }))
}

/// The rule is read again from its descriptors when the sheet is built.
fn counter_style_tokens(
    style: &div_style::stylesheet::LayeredCounterStyle,
    root: &TokenStream,
    media_root: &TokenStream,
) -> Result<TokenStream, String> {
    let (prelude, descriptors) = style.rule.source();
    let descriptors = descriptors
        .iter()
        .map(|(name, value)| quote!((#name, #value)));
    let layer = match &style.layer {
        Some(layer) => quote!(::core::option::Option::Some(#layer.into())),
        None => quote!(::core::option::Option::None),
    };
    let media = style
        .media
        .constructor_tokens(media_root)
        .map_err(|error| error.to_string())?;
    Ok(quote!(#root::stylesheet::LayeredCounterStyle {
        rule: #root::counter_names::styles::CounterStyleRule::from_descriptors(
            #prelude,
            &[#(#descriptors),*],
        )
        .expect("the rule was read when the program was compiled"),
        layer: #layer,
        media: #media,
    }))
}

/// The `@page` rule is read again from its text when the sheet is built.
fn page_tokens(
    page: &div_style::stylesheet::LayeredPage,
    root: &TokenStream,
    media_root: &TokenStream,
) -> Result<TokenStream, String> {
    let (selectors, block) = page.rule.source();
    let layer = match &page.layer {
        Some(layer) => quote!(::core::option::Option::Some(#layer.into())),
        None => quote!(::core::option::Option::None),
    };
    let media = page
        .media
        .constructor_tokens(media_root)
        .map_err(|error| error.to_string())?;
    Ok(quote!(#root::stylesheet::LayeredPage {
        rule: #root::stylesheet::page_rule::PageRule::from_source(#selectors, #block),
        layer: #layer,
        media: #media,
    }))
}

pub(crate) fn rule_tokens(
    rule: &SheetRule,
    text: &str,
    root: &TokenStream,
    selector_root: &TokenStream,
    media_root: &TokenStream,
) -> Result<TokenStream, String> {
    let selectors = rule
        .selectors
        .constructor_tokens(selector_root)
        .map_err(|error| error.to_string())?;
    let (important, normal): (Vec<_>, Vec<_>) = rule
        .declarations
        .iter()
        .partition(|declaration| declaration.important);
    let normal = style_tokens(&normal, text, root)?;
    let mut tokens = quote!(#root::stylesheet::StyleRule::new(#selectors, #normal));
    if !important.is_empty() {
        let important = style_tokens(&important, text, root)?;
        tokens = quote!(#tokens.with_important(#important));
    }
    if let Some(layer) = &rule.layer {
        tokens = quote!(#tokens.in_layer(#layer));
    }
    for media in &rule.media {
        let media = media
            .constructor_tokens(media_root)
            .map_err(|error| error.to_string())?;
        tokens = quote!(#tokens.with_media(#media));
    }
    for query in &rule.containers {
        let query = query
            .constructor_tokens(&quote!(#root::container_query))
            .map_err(|error| error.to_string())?;
        tokens = quote!(#tokens.with_container(#query));
    }
    for scope in &rule.scopes {
        let scope = scope
            .constructor_tokens(selector_root)
            .map_err(|error| error.to_string())?;
        tokens = quote!(#tokens.with_scope(#scope));
    }
    if rule.starting_style {
        tokens = quote!(#tokens.as_starting_style());
    }
    Ok(tokens)
}

fn style_tokens(
    declarations: &[&BlockDeclaration],
    text: &str,
    root: &TokenStream,
) -> Result<TokenStream, String> {
    let mut style = crate::view::OrderedStyleTokens::new();
    for declaration in declarations {
        let css = || text[declaration.source.clone()].trim();
        match &declaration.target {
            BlockTarget::Property(property, value) => {
                let property = property_tokens(*property);
                let value =
                    typed_value_tokens(value).map_err(|error| format!("`{}`: {error}", css()))?;
                style
                    .declaration(quote!(#root::Declaration { property: #property, value: #value }));
            }
            BlockTarget::Custom(declaration) => style.custom(
                crate::view::custom_declaration_tokens(declaration, root)
                    .map_err(|error| format!("`{}`: {error}", css()))?,
            ),
        }
    }
    Ok(style.finish(root))
}

/// With `browser`, a class without a name of its own gets no constant.
fn class_constants(names: &[String], span: Span, browser: bool) -> syn::Result<Vec<TokenStream>> {
    let mut seen: BTreeMap<String, &str> = BTreeMap::new();
    let mut constants = Vec::with_capacity(names.len());
    for name in names {
        let mangled = class_ident(name);
        if browser && mangled.as_ref().is_none_or(|name| seen.contains_key(name)) {
            continue;
        }
        let mangled = mangled
            .ok_or_else(|| syn::Error::new(span, format!("class `{name}` has no Rust name")))?;
        if let Some(other) = seen.insert(mangled.clone(), name) {
            return Err(syn::Error::new(
                span,
                format!("classes `{other}` and `{name}` both become `classes::{mangled}`"),
            ));
        }
        let ident = ident(&mangled);
        let doc = format!("`.{name}`");
        constants.push(quote! {
            #[doc = #doc]
            pub const #ident: ::div::typed_style::stylesheet::ClassId =
                ::div::typed_style::stylesheet::ClassId::__from_sheet(#name);
        });
    }
    Ok(constants)
}

/// The Rust name of a class's constant. ASCII letters, digits and `_` stay;
/// `-` becomes `_`; any other character `c` becomes `_u<hex of c>_`; a
/// leading digit gets a leading `_`. So `hover:bg-muted` is
/// `hover_u3a_bg_muted` and `w-1/2` is `w_1_u2f_2`. `None` for a name with
/// no identifier (`-`).
pub(crate) fn class_ident(name: &str) -> Option<String> {
    let mut out = String::with_capacity(name.len());
    for (index, character) in name.chars().enumerate() {
        match character {
            'a'..='z' | 'A'..='Z' | '_' => out.push(character),
            '0'..='9' => {
                if index == 0 {
                    out.push('_');
                }
                out.push(character);
            }
            '-' => out.push('_'),
            _ => out.push_str(&format!("_u{:x}_", u32::from(character))),
        }
    }
    (!out.is_empty() && out != "_").then_some(out)
}

/// An identifier for `name`, raw when `name` is a keyword. The keywords
/// that cannot be raw get a trailing `_`.
fn ident(name: &str) -> Ident {
    match name {
        "self" | "Self" | "super" | "crate" => Ident::new(&format!("{name}_"), Span::call_site()),
        _ if syn::parse_str::<Ident>(name).is_ok() => Ident::new(name, Span::call_site()),
        _ => Ident::new_raw(name, Span::call_site()),
    }
}

pub(crate) fn line_column(text: &str, offset: usize) -> (usize, usize) {
    let before = &text[..offset.min(text.len())];
    let line = before.matches('\n').count() + 1;
    let column = before
        .rsplit('\n')
        .next()
        .map_or(0, |line| line.chars().count())
        + 1;
    (line, column)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_names_mangle_stably() {
        assert_eq!(class_ident("card").as_deref(), Some("card"));
        assert_eq!(class_ident("card-title").as_deref(), Some("card_title"));
        assert_eq!(
            class_ident("hover:bg-muted").as_deref(),
            Some("hover_u3a_bg_muted")
        );
        assert_eq!(
            class_ident("data-[state=open]:p-2").as_deref(),
            Some("data__u5b_state_u3d_open_u5d__u3a_p_2")
        );
        assert_eq!(class_ident("w-1/2").as_deref(), Some("w_1_u2f_2"));
        assert_eq!(class_ident("2xl").as_deref(), Some("_2xl"));
        assert_eq!(class_ident("é").as_deref(), Some("_ue9_"));
        assert_eq!(class_ident("-"), None);
    }

    #[test]
    fn keywords_become_raw_identifiers() {
        assert_eq!(ident("type").to_string(), "r#type");
        assert_eq!(ident("self").to_string(), "self_");
        assert_eq!(ident("card").to_string(), "card");
    }

    #[test]
    fn colliding_class_names_are_an_error() {
        let names = vec!["a-b".to_owned(), "a_b".to_owned()];
        let error = class_constants(&names, Span::call_site(), false).expect_err("collision");
        assert!(error.to_string().contains("`a-b` and `a_b`"));
    }

    #[test]
    fn a_sheet_that_does_not_parse_keeps_its_classes() {
        let sheet = "/* .no { } */ .card, .card:hover > .card-title { colr: red; width: 1.5px }\n\
                     @import url(a.css); @media (width > 1.5em) { p.wide .hover\\:on { x } }";
        assert_eq!(
            selector_classes(sheet),
            ["card", "card-title", "wide", "hover:on"]
        );
        assert!(selector_classes("a { b: .c }").is_empty());
    }

    #[test]
    fn errors_name_their_line_and_column() {
        assert_eq!(line_column("a\nbc", 3), (2, 2));
        assert_eq!(line_column("abc", 0), (1, 1));
    }
}
