//! What SVG attributes declare in the cascade: the presentation attributes
//! (SVG 2, section 6.6). The engine applies them to elements in a page, and
//! [`super::image`] to the elements of an SVG file.

use div_style::{
    AuthoredStyleDeclarations, CssWideKeyword, LengthValue, StyleProperty, StyleValue,
    SVG_INHERITED_PROPERTIES, SVG_TRANSFORM_ORIGIN_DECLARED,
};
use div_svg::length::Length as SvgLength;
use div_svg::transform::parse_transform_list;

use super::style::presentation_transform;

/// The presentation attributes any SVG element takes. The attribute has the
/// property's name.
const PRESENTATION_ATTRIBUTES: &[&str] = &[
    "clip-path",
    "clip-rule",
    "color",
    "cursor",
    "direction",
    "display",
    "dominant-baseline",
    "fill",
    "fill-opacity",
    "fill-rule",
    "filter",
    "font-family",
    "font-size",
    "font-size-adjust",
    "font-stretch",
    "font-style",
    "font-variant",
    "font-weight",
    "letter-spacing",
    "marker-end",
    "marker-mid",
    "marker-start",
    "mask-type",
    "opacity",
    "overflow",
    "paint-order",
    "pointer-events",
    "shape-rendering",
    "stop-color",
    "stop-opacity",
    "stroke",
    "stroke-dasharray",
    "stroke-dashoffset",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-miterlimit",
    "stroke-opacity",
    "stroke-width",
    "text-anchor",
    "text-decoration",
    "text-rendering",
    "transform",
    "unicode-bidi",
    "vector-effect",
    "visibility",
    "word-spacing",
    "writing-mode",
];

/// The CSS property a presentation attribute sets on this element.
fn property_name<'a>(element: &str, attribute: &'a str) -> Option<&'a str> {
    let geometry = match attribute {
        "x" | "y" | "width" | "height" => {
            matches!(element, "svg" | "rect" | "image" | "foreignObject" | "use")
        }
        "cx" | "cy" => matches!(element, "circle" | "ellipse"),
        "r" => element == "circle",
        "rx" | "ry" => matches!(element, "rect" | "ellipse"),
        "mask" => return Some("mask-image"),
        _ => PRESENTATION_ATTRIBUTES.contains(&attribute),
    };
    geometry.then_some(attribute)
}

/// The property of an attribute that holds one length.
fn geometry_property(name: &str) -> Option<StyleProperty> {
    matches!(
        name,
        "x" | "y" | "width" | "height" | "cx" | "cy" | "r" | "rx" | "ry"
    )
    .then(|| StyleProperty::from_css_name(name))
    .flatten()
}

/// What a geometry attribute declares. It holds a length, not any value of
/// the property: with other text, keywords included, the attribute has its
/// default, which is `100%` for the size of an `svg` and else zero (SVG 2,
/// section 4.2, "error processing"). A negative size of an `svg` declares
/// nothing; its natural size is zero then.
fn geometry_value(element: &str, property: StyleProperty, text: &str) -> Option<StyleValue> {
    let is_size = matches!(property, StyleProperty::Width | StyleProperty::Height);
    if let Ok(value) = div_style::parse_presentation_attribute(property, text) {
        let is_length = match &value {
            StyleValue::Length(length) => *length != LengthValue::auto(),
            StyleValue::Math(_) => true,
            _ => false,
        };
        if is_length {
            return Some(value);
        }
    }
    let default = if element != "svg" || !is_size {
        LengthValue::px(0.0)
    } else if SvgLength::parse(text).is_some_and(|length| length.value < 0.0) {
        return None;
    } else {
        LengthValue::percent(100.0)
    };
    Some(StyleValue::Length(default))
}

/// What the attribute `name` of an `element` declares, for every property it
/// stands for: `None` where it declares nothing. A value CSS rejects declares
/// nothing, except in a geometry attribute. The list is empty when `name` is
/// not a presentation attribute of this element.
pub fn svg_presentation_declarations(
    element: &str,
    name: &str,
    value: Option<&str>,
) -> Vec<(StyleProperty, Option<StyleValue>)> {
    let Some(name) = property_name(element, name) else {
        return Vec::new();
    };
    let mut declarations = match (value, geometry_property(name)) {
        (None, _) => Vec::new(),
        (Some(text), Some(property)) => geometry_value(element, property, text)
            .map(|value| (property, value))
            .into_iter()
            .collect(),
        (Some(text), None) => parse(name, text).unwrap_or_default(),
    };
    longhands(name)
        .into_iter()
        .map(|property| {
            let index = declarations.iter().position(|(name, _)| *name == property);
            (
                property,
                index.map(|index| declarations.swap_remove(index).1),
            )
        })
        .collect()
}

fn longhands(name: &str) -> Vec<StyleProperty> {
    match div_style::Shorthand::from_css_name(name) {
        Some(shorthand) => shorthand.longhands().to_vec(),
        None => div_style::longhand_named(name).into_iter().collect(),
    }
}

fn parse(name: &str, text: &str) -> Result<div_style::Longhands, String> {
    // The attribute has its own syntax, with numbers for lengths and angles
    // (CSS Transforms 1, section 8).
    if name == "transform" {
        return parse_transform_list(text)
            .map(|matrix| {
                let list = presentation_transform(&matrix);
                vec![(StyleProperty::Transform, StyleValue::Transform(list))]
            })
            .ok_or_else(|| format!("invalid transform `{text}`"));
    }
    if div_style::Shorthand::from_css_name(name).is_none() {
        if let Some(property) = div_style::longhand_named(name) {
            return div_style::parse_presentation_attribute(property, text)
                .map(|value| vec![(property, value)]);
        }
    }
    div_style::expand_declaration(name, text)
        .unwrap_or_else(|| Err(format!("unknown property `{name}`")))
}

/// Which inherited SVG properties, and whether `transform-origin`, a cascade
/// declares ([`div_dom::NodeData::svg_declared`]). `inherit`, and `unset`
/// with it, declare what the element would have anyway.
pub fn svg_declared_properties(declarations: &AuthoredStyleDeclarations) -> u32 {
    let mut mask = 0;
    for contribution in declarations.contributions() {
        if contribution.property() == StyleProperty::TransformOrigin {
            mask |= SVG_TRANSFORM_ORIGIN_DECLARED;
        }
        if matches!(
            contribution.value(),
            StyleValue::Wide(CssWideKeyword::Inherit | CssWideKeyword::Unset)
        ) {
            continue;
        }
        for (bit, property) in SVG_INHERITED_PROPERTIES.iter().enumerate() {
            if contribution.property() == *property {
                mask |= 1 << bit;
            }
        }
    }
    mask
}
