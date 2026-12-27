//! `css!`: a CSS block with a class of its own, compiled to a
//! `div::ScopedStyle` (RFC 0001).
//!
//! The block is the body of one rule, read by the same sheet parser as
//! `stylesheet!`: the macro puts it in `.class { ... }`, so `&` is that
//! class, and nested rules and `@media` work as they do in a sheet. The class
//! name is a hash of the block's text, so it is the same in every build and
//! crate, and two equal blocks are one style.

use div_style::stylesheet_parser::{class_names, parse_stylesheet, SheetItem};
use proc_macro2::TokenStream;
use quote::quote;

use crate::style_macro::css_text;
use crate::stylesheet_macro::{line_column, rule_tokens};

/// `source` is the macro call's source text, when the compiler has it.
pub(crate) fn expand(input: TokenStream, source: Option<String>) -> TokenStream {
    let (text, place) = match css_text(&input, source, "css!") {
        Ok(found) => found,
        Err(error) => return error.to_compile_error(),
    };
    let class = class_name(&text);
    let open = format!(".{class} {{");
    let sheet = format!("{open}{text}\n}}");
    let error = |message: String| syn::Error::new(place.span, message).to_compile_error();
    let items = match parse_stylesheet(&sheet) {
        Ok(items) => items,
        Err(errors) => {
            let errors = errors.into_iter().map(|one| {
                let start = one.source.start.saturating_sub(open.len());
                let end = one.source.end.saturating_sub(open.len());
                let (line, column) = line_column(&text, start);
                let position = format!("css!, line {line}, column {column}: ");
                place
                    .error(&text, start..end, &position, &one.message)
                    .to_compile_error()
            });
            return quote!({ #(#errors)* ::div::ScopedStyle::__new("", || ::core::unreachable!()) });
        }
    };
    let root = quote!(::div::typed_style);
    let mut rules = Vec::with_capacity(items.len());
    for item in &items {
        let SheetItem::Rule(rule) = item else {
            return error("css!: `@layer`, `@keyframes`, `@property` and `@font-face` belong in `stylesheet!`".into());
        };
        // A `}` too many would end the scope and start a rule for the page.
        if !class_names(std::slice::from_ref(item)).contains(&class) {
            return error(
                "css!: a rule leaves the block's scope: a `}` closes the block early, or a \
                 selector does not use `&`"
                    .into(),
            );
        }
        match rule_tokens(
            rule,
            &sheet,
            &root,
            &quote!(::div::typed_style::selector),
            &quote!(::div::typed_style::media_query),
        ) {
            Ok(rule) => rules.push(quote!(sheet.push(#rule);)),
            Err(message) => return error(message),
        }
    }
    quote! {
        ::div::ScopedStyle::__new(#class, || {
            #[allow(unused_mut)]
            let mut sheet = #root::stylesheet::StyleSheet::new(
                #root::stylesheet::CascadeOrigin::Author,
            );
            #(#rules)*
            sheet
        })
    }
}

/// `css-` and a 64-bit FNV-1a hash of the text, with every run of white
/// space read as one space, in base 36.
fn class_name(text: &str) -> String {
    let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in normalized.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let mut digits = Vec::new();
    while hash > 0 {
        digits.push(char::from_digit((hash % 36) as u32, 36).expect("a base-36 digit"));
        hash /= 36;
    }
    let digits: String = digits.into_iter().rev().collect();
    format!("css-{digits}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(css: &str) -> String {
        expand(quote!(#css), None).to_string()
    }

    #[test]
    fn the_class_follows_the_text_and_not_its_layout() {
        assert_eq!(
            class_name("color: red;\n    padding: 1px"),
            class_name(" color: red; padding: 1px ")
        );
        assert_ne!(class_name("color: red"), class_name("color: blue"));
        // The 64-bit FNV-1a offset basis, 14695981039346656037, in base 36: a
        // class must be the same in every build.
        assert_eq!(class_name(""), "css-33niihzj4ux45");
    }

    #[test]
    fn a_block_cannot_style_what_is_outside_it() {
        assert!(message("color: red } .page { color: blue").contains("leaves the block's scope"));
        assert!(message("&:hover { color: blue } .icon { color: red }").contains("ScopedStyle"));
        assert!(!message("&:hover { color: blue } .icon { color: red }").contains("compile_error"));
    }

    #[test]
    fn errors_name_the_line_in_the_block() {
        let found = message("color: red;\ncolour: blue");
        assert!(found.contains("css!, line 2, column 1"), "{found}");
    }
}
