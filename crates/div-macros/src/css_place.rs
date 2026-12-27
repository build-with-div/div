//! Where in the Rust source an error in a macro's CSS is.
//!
//! The CSS parsers name a byte range of the CSS text. When that text is the
//! macro call's own source, the range is mapped to the tokens the macro was
//! given, so the compiler underlines the declaration and not the whole call.

use proc_macro2::{Delimiter, Ident, Span, TokenStream, TokenTree};
use quote::quote;
use std::ops::Range;

/// The source of a macro's CSS text.
pub(crate) struct Place {
    /// The tokens the text was read from, if it was not a string or a file.
    tokens: Option<TokenStream>,
    /// The whole of it.
    pub(crate) span: Span,
}

impl Place {
    /// CSS in a string literal or a file, which is one token.
    pub(crate) fn whole(span: Span) -> Self {
        Self { tokens: None, span }
    }

    /// CSS written as tokens.
    pub(crate) fn tokens(tokens: TokenStream, span: Span) -> Self {
        Self {
            tokens: Some(tokens),
            span,
        }
    }

    /// An error at `range` of `text`, the CSS of this place. Where the range
    /// has no tokens of its own, `position` is put before the message.
    pub(crate) fn error(
        &self,
        text: &str,
        range: Range<usize>,
        position: &str,
        message: &str,
    ) -> syn::Error {
        let found = self
            .tokens
            .as_ref()
            .and_then(|tokens| spans_in(tokens, text, range));
        match found {
            Some((first, last)) => {
                // The error covers what lies between its first and last token.
                let (first, last) = (Ident::new("a", first), Ident::new("b", last));
                syn::Error::new_spanned(quote!(#first #last), message)
            }
            None => syn::Error::new(self.span, format!("{position}{message}")),
        }
    }
}

/// The spans of the first and the last token that `range` of `text` touches.
/// `None` if `tokens` are not the tokens of `text`.
fn spans_in(tokens: &TokenStream, text: &str, range: Range<usize>) -> Option<(Span, Span)> {
    // The compiler gives tokens it reads from a string no position in it;
    // proc-macro2's own reader does.
    proc_macro2::fallback::force();
    let read = text.parse::<TokenStream>().map(|stream| {
        let mut leaves = Vec::new();
        flatten(stream, &mut leaves);
        leaves
    });
    proc_macro2::fallback::unforce();
    let read = read.ok()?;
    let mut given = Vec::new();
    flatten(tokens.clone(), &mut given);
    let same = read.len() == given.len()
        && read
            .iter()
            .zip(&given)
            .all(|((read, _), (given, _))| read == given);
    if !same {
        return None;
    }
    let places: Vec<Range<usize>> = read.iter().map(|(_, span)| span.byte_range()).collect();
    let first = places.iter().position(|place| place.end > range.start)?;
    let last = places.iter().rposition(|place| place.start < range.end)?;
    (first <= last).then(|| (given[first].1, given[last].1))
}

/// Every token with its text; a group is its two brackets and what is
/// between them.
fn flatten(stream: TokenStream, out: &mut Vec<(String, Span)>) {
    for tree in stream {
        let TokenTree::Group(group) = tree else {
            out.push((tree.to_string(), tree.span()));
            continue;
        };
        let (open, close) = match group.delimiter() {
            Delimiter::Brace => ("{", "}"),
            Delimiter::Bracket => ("[", "]"),
            Delimiter::Parenthesis => ("(", ")"),
            Delimiter::None => ("", ""),
        };
        out.push((open.to_owned(), group.span_open()));
        flatten(group.stream(), out);
        out.push((close.to_owned(), group.span_close()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_is_the_tokens_it_covers() {
        // The tokens stand at other offsets than the text does.
        let source = "stylesheet!(cards { .card { colr: red; width: 1px } })";
        let given: TokenStream = source.parse().unwrap();
        let mut leaves = Vec::new();
        flatten(given, &mut leaves);
        let text = " .card { colr: red; width: 1px } ";
        let inner: TokenStream = {
            let mut trees = source.parse::<TokenStream>().unwrap().into_iter().skip(2);
            let Some(TokenTree::Group(call)) = trees.next() else {
                panic!("a call")
            };
            let Some(TokenTree::Group(sheet)) = call.stream().into_iter().nth(1) else {
                panic!("a sheet")
            };
            sheet.stream()
        };
        let base = inner
            .clone()
            .into_iter()
            .next()
            .unwrap()
            .span()
            .byte_range()
            .start
            - 1;
        let start = text.find("colr").unwrap();
        let end = text.find(';').unwrap();
        let (first, last) = spans_in(&inner, text, start..end).unwrap();
        assert_eq!(first.byte_range().start - base, start);
        assert_eq!(last.byte_range().end - base, end);
        assert!(spans_in(&inner, ".card { }", 0..1).is_none());
    }

    #[test]
    fn a_place_without_tokens_names_the_position() {
        let place = Place::whole(Span::call_site());
        let error = place.error("a", 0..1, "a.css, line 1, column 1: ", "wrong");
        assert_eq!(error.to_string(), "a.css, line 1, column 1: wrong");
    }

    /// The compile errors of a macro call: the message, and the source text
    /// of the first and the last token it underlines.
    fn errors(output: TokenStream) -> Vec<(String, String, String)> {
        let mut found = Vec::new();
        let trees: Vec<TokenTree> = output.into_iter().collect();
        for (index, tree) in trees.iter().enumerate() {
            let TokenTree::Group(group) = tree else {
                continue;
            };
            let call = index >= 2
                && matches!(&trees[index - 2], TokenTree::Ident(name) if *name == "compile_error");
            if call {
                let message: syn::LitStr = syn::parse2(group.stream()).unwrap();
                let text = |span: Span| span.source_text().unwrap_or_default();
                let place = (text(trees[index - 2].span()), text(group.span()));
                found.push((message.value(), place.0, place.1));
            } else {
                found.extend(errors(group.stream()));
            }
        }
        found
    }

    fn input(source: &str) -> TokenStream {
        crate::style_macro::macro_body(source)
            .unwrap()
            .parse()
            .unwrap()
    }

    #[test]
    fn a_sheet_error_underlines_the_declaration() {
        let source = "stylesheet!(cards {\n    .card { colr: red; }\n    \
                      .card { padding: 8 16 }\n    .card:hovr { color: red }\n})";
        let found = errors(crate::stylesheet_macro::expand(
            input(source),
            Some(source.to_owned()),
        ));
        assert_eq!(found.len(), 3, "{found:?}");
        assert!(found[0].0.contains("did you mean `color`?"), "{found:?}");
        assert_eq!((&*found[0].1, &*found[0].2), ("colr", "red"));
        assert!(found[1].0.contains("`8px 16px`"), "{found:?}");
        assert_eq!((&*found[1].1, &*found[1].2), ("padding", "16"));
        assert!(found[2].0.contains("hovr"), "{found:?}");
    }

    #[test]
    fn style_and_css_errors_underline_the_declaration() {
        let source = "style! { color: red; widht: 1px }";
        let found = errors(crate::style_macro::expand(
            input(source),
            Some(source.to_owned()),
        ));
        assert_eq!((&*found[0].1, &*found[0].2), ("widht", "1px"), "{found:?}");
        let source = "css! { color: red; &:hover { widht: 1px } }";
        let found = errors(crate::css_macro::expand(
            input(source),
            Some(source.to_owned()),
        ));
        assert_eq!((&*found[0].1, &*found[0].2), ("widht", "1px"), "{found:?}");
    }

    #[test]
    fn a_wrong_header_says_how_to_write_it() {
        for (source, expected) in [
            ("stylesheet!(\"src/a.css\")", "needs a name first"),
            ("stylesheet!({ .a { color: red } })", "needs a name first"),
            (
                "stylesheet!(theme, theme.css)",
                "in quotes: `stylesheet!(theme, \"src/theme.css\")`",
            ),
            (
                "stylesheet!(theme, \"no-such-file.css\")",
                "the path starts at the folder of the crate's Cargo.toml",
            ),
            (
                "stylesheet!(theme, \"lib.rs\")",
                "did you mean \"src/lib.rs\"?",
            ),
        ] {
            let found = errors(crate::stylesheet_macro::expand(
                input(source),
                Some(source.to_owned()),
            ));
            assert_eq!(found.len(), 1, "{source}: {found:?}");
            assert!(found[0].0.contains(expected), "{source}: {found:?}");
        }
    }
}
