//! `@font-face` in `stylesheet!`: the font files become part of the program.
//!
//! A `url()` is relative to the sheet's file, as in CSS, or to the crate's
//! folder for a sheet written in the macro call. Each file is embedded with
//! `include_bytes!`, so a changed font rebuilds the crate and a missing one
//! does not compile.

use std::path::Path;

use div_style::constructor_tokens::ConstructorTokens;
use div_style::font_face_rule::{FontFaceSource, FontFaceStyle};
use div_style::stylesheet::LayeredFontFace;
use proc_macro2::{Literal, TokenStream};
use quote::quote;

pub(crate) fn font_face_tokens(
    face: &LayeredFontFace,
    folder: &Path,
    root: &TokenStream,
    media_root: &TokenStream,
) -> Result<TokenStream, String> {
    let module = quote!(#root::font_face_rule);
    let rule = &face.rule;
    let family = &rule.family;
    let sources = rule
        .sources
        .iter()
        .map(|source| source_tokens(source, folder, &module))
        .collect::<Result<Vec<_>, _>>()?;
    let weight = option(rule.weight.map(|(min, max)| quote!((#min, #max))));
    let stretch = option(rule.stretch.map(|(min, max)| quote!((#min, #max))));
    let style = option(rule.style.map(|style| match style {
        FontFaceStyle::Normal => quote!(#module::FontFaceStyle::Normal),
        FontFaceStyle::Italic => quote!(#module::FontFaceStyle::Italic),
        FontFaceStyle::Oblique(min, max) => quote!(#module::FontFaceStyle::Oblique(#min, #max)),
    }));
    let ranges = rule
        .unicode_ranges
        .iter()
        .map(|(start, end)| quote!((#start, #end)));
    let features = rule.features.iter().map(|(tag, value)| {
        let tag = Literal::byte_string(tag);
        quote!((*#tag, #value))
    });
    let variations = rule.variations.iter().map(|(tag, value)| {
        let tag = Literal::byte_string(tag);
        quote!((*#tag, #value))
    });
    let number = |value: Option<f32>| option(value.map(|value| quote!(#value)));
    let ascent = number(rule.ascent_override);
    let descent = number(rule.descent_override);
    let line_gap = number(rule.line_gap_override);
    let size_adjust = number(rule.size_adjust);
    let layer = option(face.layer.as_ref().map(|layer| quote!(#layer.into())));
    let media = face
        .media
        .constructor_tokens(media_root)
        .map_err(|error| error.to_string())?;
    Ok(quote!(#root::stylesheet::LayeredFontFace {
        rule: #module::FontFaceRule {
            family: #family.into(),
            sources: ::std::vec![#(#sources),*],
            weight: #weight,
            stretch: #stretch,
            style: #style,
            unicode_ranges: ::std::vec![#(#ranges),*],
            features: ::std::vec![#(#features),*],
            variations: ::std::vec![#(#variations),*],
            ascent_override: #ascent,
            descent_override: #descent,
            line_gap_override: #line_gap,
            size_adjust: #size_adjust,
        },
        layer: #layer,
        media: #media,
    }))
}

fn option(value: Option<TokenStream>) -> TokenStream {
    match value {
        Some(value) => quote!(::core::option::Option::Some(#value)),
        None => quote!(::core::option::Option::None),
    }
}

fn source_tokens(
    source: &FontFaceSource,
    folder: &Path,
    module: &TokenStream,
) -> Result<TokenStream, String> {
    let url = match source {
        FontFaceSource::Local(name) => {
            return Ok(quote!(#module::FontFaceSource::Local(#name.into())))
        }
        FontFaceSource::Data(_) => return Err("a parsed sheet holds no font data".into()),
        FontFaceSource::Url(url) => url,
    };
    let path = file_path(url)?;
    let file = folder.join(&path);
    if !file.is_file() {
        return Err(format!(
            "`url({url})` in `@font-face`: there is no file `{}`",
            file.display()
        ));
    }
    let file = file.to_string_lossy().into_owned();
    Ok(quote!(#module::FontFaceSource::Data(
        ::std::borrow::Cow::Borrowed(::core::include_bytes!(#file))
    )))
}

/// The relative path a `url()` names, without its query and fragment.
fn file_path(url: &str) -> Result<String, String> {
    let path = url.split(['?', '#']).next().unwrap_or_default();
    if path.starts_with('/') {
        return Err(format!(
            "`url({url})` in `@font-face` starts at a server's root; write the path from the \
             sheet's folder"
        ));
    }
    // A scheme is letters before the first colon, and a drive has only one.
    if let Some((scheme, _)) = path.split_once(':') {
        if !scheme.contains(['/', '.']) {
            return Err(format!(
                "`url({url})` in `@font-face`: Div puts fonts into the program and does not \
                 fetch `{scheme}:` addresses; add the font file to the app and name its path"
            ));
        }
    }
    percent_decoded(path).ok_or_else(|| format!("`url({url})` in `@font-face` is not a path"))
}

fn percent_decoded(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let [first, tail @ ..] = rest {
        rest = tail;
        if *first == b'%' {
            let digits = tail
                .get(..2)
                .and_then(|hex| std::str::from_utf8(hex).ok())?;
            bytes.push(u8::from_str_radix(digits, 16).ok()?);
            rest = &tail[2..];
        } else {
            bytes.push(*first);
        }
    }
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_name_files_beside_the_sheet() {
        assert_eq!(
            file_path("fonts/A%20B.woff2?v=1#iefix").unwrap(),
            "fonts/A B.woff2"
        );
        assert_eq!(file_path("../a.ttf").unwrap(), "../a.ttf");
        assert!(file_path("https://a.test/b.woff2")
            .unwrap_err()
            .contains("`https:`"));
        assert!(file_path("data:font/woff2;base64,AA")
            .unwrap_err()
            .contains("`data:`"));
        assert!(file_path("/a.woff2").unwrap_err().contains("server's root"));
        assert!(file_path("%zz").is_err());
    }

    #[test]
    fn a_missing_font_does_not_compile() {
        let source = FontFaceSource::Url("no-such-font.woff2".into());
        let error = source_tokens(&source, Path::new("no-such-folder"), &quote!(m)).unwrap_err();
        assert!(error.contains("there is no file"), "{error}");
        assert!(error.contains("no-such-font.woff2"), "{error}");
    }
}
