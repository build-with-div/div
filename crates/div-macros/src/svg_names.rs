//! Which namespace an element in `view!` is created in, as the HTML parser
//! decides it.
//!
//! Inside `<svg>`, elements are SVG elements; inside `<foreignObject>`,
//! `<desc>` and `<title>`, they are HTML again (HTML Standard, 13.2.6,
//! "HTML integration point"). A `view!` cannot see where it will be mounted, so
//! at its root a name that only SVG has makes an SVG element: a component can
//! return a `<path>` for the `<svg>` that holds it.

use proc_macro2::{Span, TokenStream};
use quote::quote_spanned;

/// What the elements at one place in a `view!` are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Context {
    /// The root of a `view!`, inside an unknown parent.
    Root,
    Html,
    Svg,
}

/// SVG's names with capital letters, which an HTML parser restores (HTML
/// Standard, 13.2.6.5, "adjust SVG tag names").
const MIXED_CASE: &[&str] = &[
    "altGlyph",
    "altGlyphDef",
    "altGlyphItem",
    "animateColor",
    "animateMotion",
    "animateTransform",
    "clipPath",
    "feBlend",
    "feColorMatrix",
    "feComponentTransfer",
    "feComposite",
    "feConvolveMatrix",
    "feDiffuseLighting",
    "feDisplacementMap",
    "feDistantLight",
    "feDropShadow",
    "feFlood",
    "feFuncA",
    "feFuncB",
    "feFuncG",
    "feFuncR",
    "feGaussianBlur",
    "feImage",
    "feMerge",
    "feMergeNode",
    "feMorphology",
    "feOffset",
    "fePointLight",
    "feSpecularLighting",
    "feSpotLight",
    "feTile",
    "feTurbulence",
    "foreignObject",
    "glyphRef",
    "linearGradient",
    "radialGradient",
    "textPath",
];

/// The lowercase names SVG has and HTML does not.
const SVG_ONLY: &[&str] = &[
    "animate", "circle", "defs", "desc", "ellipse", "filter", "g", "image", "line", "marker",
    "mask", "metadata", "mpath", "path", "pattern", "polygon", "polyline", "rect", "set", "stop",
    "svg", "switch", "symbol", "text", "tspan", "use", "view",
];

/// The spelling of an SVG name that has capitals.
fn mixed_case(name: &str) -> Option<&'static str> {
    MIXED_CASE
        .iter()
        .find(|known| known.eq_ignore_ascii_case(name))
        .copied()
}

impl Context {
    /// Whether `name` is an HTML element here, not an SVG one.
    pub(crate) fn is_html(self, name: &str) -> bool {
        !self.is_svg(name, mixed_case(name))
    }

    fn is_svg(self, name: &str, mixed: Option<&str>) -> bool {
        match self {
            Context::Svg => true,
            Context::Html => name == "svg",
            Context::Root => {
                SVG_ONLY.contains(&name) || mixed.is_some_and(|name| name != "foreignObject")
            }
        }
    }

    /// The expression that creates `name` here, and what its children are.
    /// `foreignObject` outside an `svg` stays the native viewport
    /// `Element::create` makes.
    pub(crate) fn create(self, name: &str, span: Span) -> (TokenStream, Context) {
        let mixed = mixed_case(name);
        if !self.is_svg(name, mixed) {
            return (
                quote_spanned! {span=> ::div::Element::create(&__doc, #name) },
                Context::Html,
            );
        }
        let name = mixed.unwrap_or(name);
        let children = match name {
            "foreignObject" | "desc" | "title" => Context::Html,
            _ => Context::Svg,
        };
        (
            quote_spanned! {span=>
                ::div::Element::create_ns(&__doc, ::div::Namespace::Svg, #name)
            },
            children,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn created(context: Context, name: &str) -> (String, Context) {
        let (tokens, children) = context.create(name, Span::call_site());
        (tokens.to_string().replace(' ', ""), children)
    }

    #[test]
    fn elements_follow_the_namespace_they_are_in() {
        let svg = |name: &str| {
            format!("::div::Element::create_ns(&__doc,::div::Namespace::Svg,\"{name}\")")
        };
        let html = |name: &str| format!("::div::Element::create(&__doc,\"{name}\")");
        for (context, name, expected) in [
            (Context::Html, "svg", (svg("svg"), Context::Svg)),
            (Context::Svg, "a", (svg("a"), Context::Svg)),
            (Context::Svg, "clippath", (svg("clipPath"), Context::Svg)),
            (
                Context::Svg,
                "foreignObject",
                (svg("foreignObject"), Context::Html),
            ),
            (Context::Html, "a", (html("a"), Context::Html)),
            (Context::Root, "a", (html("a"), Context::Html)),
            (Context::Root, "path", (svg("path"), Context::Svg)),
            (
                Context::Root,
                "linearGradient",
                (svg("linearGradient"), Context::Svg),
            ),
            (
                Context::Root,
                "foreignObject",
                (html("foreignObject"), Context::Html),
            ),
        ] {
            assert_eq!(created(context, name), expected, "{name} in {context:?}");
        }
    }
}
