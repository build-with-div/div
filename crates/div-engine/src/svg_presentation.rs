//! SVG attributes that act on style and layout: presentation attributes
//! (SVG 2, section 6.6) and the outer `svg`'s natural size (section 8.12).
//!
//! A presentation attribute is a declaration in the author origin below every
//! author rule. The attributes a shape's geometry needs, such as `d` and
//! `points`, are not style; paint reads them.

use div_dom::{Namespace, NodeId, ReplacedContent, ReplacedResourceKind};
use div_style::{
    AuthoredStyleDeclarations, CssWideKeyword, Display, Length, LengthValue, Overflow,
    StyleProperty, StyleValue, SVG_INHERITED_PROPERTIES,
};
use div_svg::length::{Axis, Length as SvgLength, LengthContext, Unit};
use div_svg::viewport::parse_view_box;

use crate::hit_geometry::WorldTransform;
use crate::{Engine, EngineError, InvalidationClass, NodeHandle, SceneRect};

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

/// The natural size an outer `svg` takes from its attributes: `width` and
/// `height` unless they are missing or percentages, and the ratio of the
/// two, or else of `viewBox`.
fn natural_size(
    width: Option<&str>,
    height: Option<&str>,
    view_box: Option<&str>,
    font_size: f32,
    root_font_size: f32,
) -> ReplacedContent {
    let context = LengthContext {
        viewport_width: 0.0,
        viewport_height: 0.0,
        font_size,
        root_font_size,
        x_height: font_size * 0.5,
    };
    let size = |text: Option<&str>, axis| {
        text.and_then(SvgLength::parse)
            .filter(|length| length.unit != Unit::Percent)
            .map(|length| length.resolve(axis, &context).max(0.0))
    };
    let intrinsic_width = size(width, Axis::Horizontal);
    let intrinsic_height = size(height, Axis::Vertical);
    let intrinsic_ratio = match (intrinsic_width, intrinsic_height) {
        (Some(width), Some(height)) => Some((width, height)),
        _ => view_box
            .and_then(parse_view_box)
            .map(|view_box| (view_box.width, view_box.height)),
    }
    .filter(|(width, height)| *width > 0.0 && *height > 0.0);
    ReplacedContent {
        resource: ReplacedResourceKind::InlineSvg,
        intrinsic_width,
        intrinsic_height,
        intrinsic_ratio,
    }
}

impl Engine {
    /// The SVG element a pointer hits inside the outer `svg` `node`, at a
    /// point in the box's own coordinates.
    pub(crate) fn svg_descendant_at(&self, node: NodeId, x: f32, y: f32) -> Option<NodeHandle> {
        let content = self.document.node(node).replaced.as_ref()?;
        if content.resource != ReplacedResourceKind::InlineSvg {
            return None;
        }
        let hit = div_paint::svg_element_at(
            &self.document,
            find_fragment(self.latest_fragment.as_deref()?, node)?,
            div_geometry::PhysicalOffset::zero(),
            x,
            y,
        )?;
        let index = self.node_slots.get(&hit)?;
        Some(self.handle_for_slot(*index))
    }

    /// Give an SVG element just created the user-agent style of its kind:
    /// SVG 2's style sheet hides the overflow of every element that
    /// establishes a viewport.
    pub(crate) fn initialize_svg_element(
        &mut self,
        handle: NodeHandle,
        local_name: &str,
        display: Display,
    ) -> Result<(), EngineError> {
        if matches!(
            local_name,
            "svg" | "symbol" | "image" | "marker" | "pattern" | "foreignObject"
        ) {
            self.set_native_defaults(handle, |style| {
                style.display = display;
                style.overflow_x = Overflow::Hidden;
                style.overflow_y = Overflow::Hidden;
            })?;
        }
        // SVG 2's style sheet: a transform has its origin at the user space's.
        // The outer `svg` keeps the origin of a CSS box.
        if local_name != "svg" {
            self.set_native_defaults(handle, |style| {
                style.transform_origin = (Length::px(0.0), Length::px(0.0));
            })?;
        } else {
            let node = self.resolve(handle)?;
            self.sync_svg_natural_size(node);
        }
        Ok(())
    }

    /// What follows from a change of an SVG element's attribute that has no
    /// namespace. `value` is `None` when it was removed.
    pub(crate) fn svg_attribute_changed(
        &mut self,
        handle: NodeHandle,
        name: &str,
        value: Option<&str>,
    ) -> Result<(), EngineError> {
        let node = self.resolve(handle)?;
        let data = self.document.node(node);
        if data.namespace != Namespace::Svg {
            return Ok(());
        }
        let Some(element) = data.local_name().map(str::to_owned) else {
            return Ok(());
        };
        if let Some(property) = property_name(&element, name) {
            self.sync_presentation_attribute(handle, &element, property, value)?;
        }
        if element == "svg" && matches!(name, "width" | "height" | "viewBox") {
            self.sync_svg_natural_size(node);
            self.mark_dirty(InvalidationClass::Intrinsic);
        }
        // Anything else an SVG element reads from its attributes is read by
        // paint. Another element may refer to this one, so the change is not
        // attributed to it alone.
        self.mark_dirty(InvalidationClass::Paint);
        Ok(())
    }

    /// Set or remove the declarations of one presentation attribute. A value
    /// CSS rejects sets nothing, except for a geometry attribute.
    fn sync_presentation_attribute(
        &mut self,
        handle: NodeHandle,
        element: &str,
        property: &str,
        value: Option<&str>,
    ) -> Result<(), EngineError> {
        let parsed = value.map(|text| match geometry_property(property) {
            Some(geometry) => Ok(geometry_value(element, geometry, text)
                .map(|value| (geometry, value))
                .into_iter()
                .collect()),
            None => parse(property, text),
        });
        let declarations = match parsed {
            None => Vec::new(),
            Some(Ok(declarations)) => declarations,
            Some(Err(_)) => Vec::new(),
        };
        for property in longhands(property) {
            match declarations.iter().find(|(name, _)| *name == property) {
                Some((_, value)) => {
                    self.set_attribute_hint(handle, property, value.clone())?;
                }
                None => {
                    self.remove_presentational_hint(handle, property)?;
                }
            }
        }
        Ok(())
    }

    fn sync_svg_natural_size(&mut self, node: NodeId) {
        let content = {
            let data = self.document.node(node);
            let attribute = |name| data.plain_attribute(name);
            natural_size(
                attribute("width"),
                attribute("height"),
                attribute("viewBox"),
                self.css_px(f64::from(data.style.font_size)) as f32,
                16.0,
            )
        };
        self.document.set_replaced_content(node, Some(content));
    }
}

fn longhands(name: &str) -> Vec<StyleProperty> {
    match div_style::Shorthand::from_css_name(name) {
        Some(shorthand) => shorthand.longhands().to_vec(),
        None => div_style::longhand_named(name).into_iter().collect(),
    }
}

fn parse(name: &str, text: &str) -> Result<div_style::Longhands, String> {
    if div_style::Shorthand::from_css_name(name).is_none() {
        if let Some(property) = div_style::longhand_named(name) {
            return div_style::parse_presentation_attribute(property, text)
                .map(|value| vec![(property, value)]);
        }
    }
    div_style::expand_declaration(name, text)
        .unwrap_or_else(|| Err(format!("unknown property `{name}`")))
}

/// Which inherited SVG properties a cascade declares
/// ([`div_dom::NodeData::svg_declared`]). `inherit`, and `unset` with it,
/// declare what the element would have anyway.
pub(crate) fn declared(declarations: &AuthoredStyleDeclarations) -> u32 {
    let mut mask = 0;
    for contribution in declarations.contributions() {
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

impl Engine {
    /// The box of an SVG element inside an outer `svg`, in layout pixels of
    /// the viewport: its fill box, without strokes and markers.
    pub(crate) fn svg_descendant_rect(&self, node: NodeId) -> Option<SceneRect> {
        let is_svg = |node: NodeId| self.document.node(node).namespace == Namespace::Svg;
        if !is_svg(node) {
            return None;
        }
        let mut outer = self.document.node(node).parent;
        while !outer.is_none() && !self.fragment_box_worlds.contains_key(&outer) {
            outer = self.document.node(outer).parent;
        }
        let world = self
            .fragment_box_worlds
            .get(&outer)
            .filter(|_| is_svg(outer))?;
        let fragment = find_fragment(self.latest_fragment.as_deref()?, outer)?;
        let rect = div_paint::svg_element_rect(&self.document, fragment, node)?;
        Some(
            world
                .then(WorldTransform::translate(
                    f64::from(rect.x),
                    f64::from(rect.y),
                ))
                .map_rect(rect.width, rect.height),
        )
    }
}

fn find_fragment(fragment: &div_layout::Fragment, node: NodeId) -> Option<&div_layout::Fragment> {
    if fragment.node_id == node {
        return Some(fragment);
    }
    fragment
        .children
        .iter()
        .find_map(|child| find_fragment(child, node))
}
