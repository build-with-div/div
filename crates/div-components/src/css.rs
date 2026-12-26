//! Inline styles written as CSS declarations.
//!
//! Components set the declarations Tailwind compiles their classes to,
//! property by property, through `Element::set_property`. The values are
//! the computed values in `tests/fidelity/components/reference/pages/reference.css`; where
//! Div has no longhand, the shorthand with the same computed value is
//! used (`grid-row: 1 / span 2` for `row-start-1 row-span-2`).
//!
//! Every element on a shadcn page gets Tailwind's preflight first:
//! `box-sizing: border-box; margin: 0; padding: 0; border: 0 solid`.
//! [`element`] applies the same reset.

use div::typed_style::{parse_literal, RendererStyleValue, StyleProperty, StyleValue};
use div::{current_document, Element, ViewNode};

/// Create `tag` in the current document with shadcn's `data-slot` and
/// Tailwind's preflight reset, then `declarations`.
pub(crate) fn element(tag: &str, slot: &str, declarations: &[(&str, &str)]) -> Element {
    let element = Element::create(&current_document(), tag).expect("create element");
    styled(&element, slot, declarations);
    element
}

/// Give an element a primitive built shadcn's `data-slot` and Tailwind's
/// preflight reset, then `declarations`, as [`element`] does.
pub(crate) fn styled(element: &Element, slot: &str, declarations: &[(&str, &str)]) {
    element
        .set_attribute("data-slot", slot)
        .expect("set data-slot");
    set(
        element,
        &[
            ("box-sizing", "border-box"),
            ("margin", "0"),
            ("padding", "0"),
        ],
    );
    // `border: 0 solid`, leaving the color at its initial `currentcolor`.
    set_border(element, "0");
    set(element, declarations);
}

/// Set each `(property, value)` declaration on `element`.
///
/// The declarations are constants of this crate, so an unknown property or
/// a value Div cannot parse is a bug here and panics with its name.
pub(crate) fn set(element: &Element, declarations: &[(&str, &str)]) {
    for (name, value) in declarations {
        if crate::states::refers_to_variables(value) {
            element
                .set_style(name, value)
                .unwrap_or_else(|error| panic!("`{name}: {value}`: {error}"));
            continue;
        }
        let property = StyleProperty::from_css_name(name)
            .unwrap_or_else(|| panic!("Div has no CSS property `{name}`"));
        let parsed = parse_literal(property, value)
            .unwrap_or_else(|error| panic!("`{name}: {value}` does not parse: {error}"));
        element
            .set_property(property, parsed)
            .unwrap_or_else(|error| panic!("`{name}: {value}`: {error}"));
    }
}

/// Set a color property from a CSS color: a theme [`Token`](crate::Token)
/// or a value built from one ([`with_opacity`]).
pub(crate) fn set_color(element: &Element, name: &str, color: impl AsRef<str>) {
    set(element, &[(name, color.as_ref())]);
}

/// Set a solid border of `width` on all four sides, as Tailwind's `border`
/// class does over preflight's `border-style: solid`. `width` is in whole
/// CSS pixels: Div's `border-*-width` literal is a bare integer, not a
/// length. Div's `border`
/// shorthand literal needs a width, a style and a color, and accepts no
/// `currentcolor`, so the longhands are set instead.
pub(crate) fn set_border(element: &Element, width: &str) {
    for side in ["top", "right", "bottom", "left"] {
        set(
            element,
            &[
                (&format!("border-{side}-width"), width),
                (&format!("border-{side}-style"), "solid"),
            ],
        );
    }
}

div::stylesheet!(preflight {
    .div-text-inherit { color: inherit }
});

/// Preflight's `color: inherit` on a button whose class list names no color,
/// for a page without [`PRESET`](crate::PRESET). State rules outrank it.
pub(crate) fn inherit_color(element: &Element) {
    crate::states::adopt_once("div-text-inherit", &preflight::SHEET);
    element
        .add_class(preflight::classes::div_text_inherit.as_ref())
        .expect("add the class");
}

/// Set all four border colors (`border-color`, which Div has only as
/// longhands).
pub(crate) fn set_border_color(element: &Element, color: impl AsRef<str>) {
    for side in ["top", "right", "bottom", "left"] {
        set_color(element, &format!("border-{side}-color"), color.as_ref());
    }
}

/// Tailwind's opacity modifier (`bg-input/30`):
/// `color-mix(in oklab, <color> <percent>%, transparent)`.
pub(crate) fn with_opacity(color: impl AsRef<str>, percent: u8) -> String {
    format!(
        "color-mix(in oklab, {} {percent}%, transparent)",
        color.as_ref()
    )
}

/// One `box-shadow` layer: `<x> <y> <blur> <spread> rgb(0 0 0 / <alpha>)`.
///
/// Tailwind's shadow utilities also list four transparent `0 0 #0000` layers
/// (rings and inset shadows), which draw nothing and are left out.
pub(crate) fn black_shadow(x: f32, y: f32, blur: f32, spread: f32, alpha: f32) -> String {
    format!("{x}px {y}px {blur}px {spread}px rgb(0 0 0 / {alpha})")
}

/// The `box-shadow` value with `layers`, the first on top.
pub(crate) fn box_shadow(layers: &[String]) -> String {
    if layers.is_empty() {
        "none".to_owned()
    } else {
        layers.join(", ")
    }
}

/// Set `box-shadow` to `layers`, first layer on top.
pub(crate) fn set_box_shadow(element: &Element, layers: Vec<String>) {
    set(element, &[("box-shadow", &box_shadow(&layers))]);
}

/// Set a property Div has no literal for from its typed value.
pub(crate) fn set_typed(element: &Element, property: StyleProperty, value: RendererStyleValue) {
    element
        .set_property(property, StyleValue::Renderer(value))
        .unwrap_or_else(|error| panic!("{property:?}: {error}"));
}

/// Tailwind's `transition-*` classes: `properties` change over 150 ms with
/// its default curve.
pub(crate) fn set_transition(element: &Element, properties: &str) {
    set(
        element,
        &[
            ("transition-property", properties),
            ("transition-timing-function", "cubic-bezier(0.4, 0, 0.2, 1)"),
            ("transition-duration", "150ms"),
        ],
    );
}

/// The properties of Tailwind's `transition-colors`.
pub(crate) const COLORS: &str = "color, background-color, border-color, outline-color, \
     text-decoration-color, fill, stroke, --tw-gradient-from, --tw-gradient-via, --tw-gradient-to";

/// A control followed by the hidden native one that its form reads.
pub(crate) fn with_form_input(control: Element, input: Option<Element>) -> ViewNode {
    match input {
        Some(input) => {
            ViewNode::Fragment(vec![ViewNode::Element(control), ViewNode::Element(input)])
        }
        None => ViewNode::Element(control),
    }
}
