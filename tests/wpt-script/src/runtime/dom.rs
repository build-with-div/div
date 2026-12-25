//! The DOM and CSSOM surfaces of the generated tests, on the public `divui`
//! API. A value or member without an exact `divui` call stops the subtest.

use super::{Host, Res, Rt, Throw, Value};
use div::typed_style::parse_literal;
use div::typed_style::stylesheet::StyleSheet;
use div::{Element, StyleProperty};

fn dom_error(surface: &str, error: impl std::fmt::Debug) -> Throw {
    Throw::unsupported(format!("{surface} ({error:?})"))
}

impl Rt {
    /// Adopt a page's `<style>`.
    pub fn adopt(&self, sheet: &StyleSheet) -> Result<(), Throw> {
        self.document()
            .adopt_stylesheet(sheet)
            .map(|_| ())
            .map_err(|error| dom_error("markup:<style>", error))
    }

    /// `document.createElement(name)`: an HTML document lowercases the name.
    pub(super) fn create_element(&self, name: &Value) -> Result<Element, Throw> {
        let name = self.to_string(name)?.to_ascii_lowercase();
        Element::create(self.document(), &name)
            .map_err(|error| dom_error(&format!("document.createElement({name})"), error))
    }

    /// A member of `document`.
    pub(super) fn document_member(&self, key: &str) -> Res {
        match key {
            "body" => Ok(Value::Host(Host::Element(self.document().body()))),
            "createElement" => Ok(Value::function("createElement", |rt, _, args| {
                let name = args.into_iter().next().unwrap_or_default();
                Ok(Value::Host(Host::Element(rt.create_element(&name)?)))
            })),
            "getElementById" => Ok(Value::function("getElementById", |rt, _, args| {
                let id = rt.to_string(&args.into_iter().next().unwrap_or_default())?;
                let found = rt
                    .document()
                    .element_by_id(&id)
                    .map_err(|error| dom_error("document.getElementById", error))?;
                Ok(found.map_or(Value::Null, |element| Value::Host(Host::Element(element))))
            })),
            other => Err(Throw::unsupported(format!("surface:document.{other}"))),
        }
    }

    /// A member of an element.
    pub(super) fn element_member(&self, element: &Element, key: &str) -> Res {
        let element = element.clone();
        match key {
            "style" => Ok(Value::Host(Host::Style(element))),
            "addEventListener" => Ok(Value::function("addEventListener", move |rt, _, args| {
                rt.add_event_listener(&element, args)
            })),
            "remove" => Ok(Value::function("remove", move |_, _, _| {
                element
                    .remove()
                    .map_err(|error| dom_error("element.remove", error))?;
                Ok(Value::Undefined)
            })),
            "getAttribute" => Ok(Value::function("getAttribute", move |rt, _, args| {
                let name = rt.to_string(&args.first().cloned().unwrap_or_default())?;
                Ok(element
                    .get_attribute(&name.to_ascii_lowercase())
                    .map_err(|error| dom_error("element.getAttribute", error))?
                    .map_or(Value::Null, |value| Value::str(&value)))
            })),
            "setAttribute" => Ok(Value::function("setAttribute", move |rt, _, args| {
                let name = rt.to_string(&args.first().cloned().unwrap_or_default())?;
                let value = rt.to_string(&args.get(1).cloned().unwrap_or_default())?;
                element
                    .set_attribute(&name.to_ascii_lowercase(), &value)
                    .map_err(|error| dom_error("element.setAttribute", error))?;
                Ok(Value::Undefined)
            })),
            "removeAttribute" => Ok(Value::function("removeAttribute", move |rt, _, args| {
                let name = rt.to_string(&args.first().cloned().unwrap_or_default())?;
                element
                    .remove_attribute(&name.to_ascii_lowercase())
                    .map_err(|error| dom_error("element.removeAttribute", error))?;
                Ok(Value::Undefined)
            })),
            "appendChild" => Ok(Value::function("appendChild", move |_, _, args| {
                let Some(Value::Host(Host::Element(child))) = args.into_iter().next() else {
                    return Err(Throw::unsupported("surface:appendChild(non-element)"));
                };
                element
                    .append_child(&child)
                    .map_err(|error| dom_error("element.appendChild", error))?;
                Ok(Value::Host(Host::Element(child)))
            })),
            other => self
                .canvas_element_member(&element, other)
                .unwrap_or_else(|| Err(Throw::unsupported(format!("surface:element.{other}")))),
        }
    }

    /// `element.style.<key> = value`. A value `parse_literal` does not take
    /// is reported: CSSOM would ignore an invalid one, but this cannot tell
    /// an invalid value from a valid one Div does not parse yet.
    pub(super) fn set_style(
        &self,
        element: &Element,
        key: &str,
        value: &Value,
    ) -> Result<(), Throw> {
        let property = match key {
            "width" => StyleProperty::Width,
            "height" => StyleProperty::Height,
            "padding" => StyleProperty::Padding,
            "paddingLeft" => StyleProperty::PaddingLeft,
            "paddingTop" => StyleProperty::PaddingTop,
            "display" => StyleProperty::Display,
            "boxSizing" => StyleProperty::BoxSizing,
            "border" => StyleProperty::Border,
            "left" => StyleProperty::Left,
            "top" => StyleProperty::Top,
            "writingMode" => StyleProperty::WritingMode,
            "color" => StyleProperty::Color,
            other => return Err(Throw::unsupported(format!("surface:.style.{other}="))),
        };
        let text = self.to_string(value)?;
        let parsed = parse_literal(property, &text)
            .map_err(|_| Throw::unsupported(format!("style-value:{key}={text}")))?;
        element
            .set_property(property, parsed)
            .map_err(|error| dom_error("element.style", error))
    }
}

/// `getComputedStyle(element)`, of which only `getPropertyValue("width")`
/// and `getPropertyValue("height")` are translated: the resolved value of a
/// rendered element's size is its used content-box size (CSSOM "resolved
/// value"). Read from layout here only where that is exact: no borders, no
/// padding, `content-box` sizing and a whole number of pixels.
pub(super) fn computed_style_declaration(element: Element) -> Value {
    let get = move |_: &Rt, _: Value, args: Vec<Value>| -> Res {
        let property = match args.first() {
            Some(Value::Str(name)) => name.to_ascii_lowercase(),
            _ => return Err(Throw::unsupported("surface:getPropertyValue(non-string)")),
        };
        if property != "width" && property != "height" {
            return Err(Throw::unsupported(format!(
                "surface:getComputedStyle.{property}"
            )));
        }
        let style = element
            .computed_style()
            .map_err(|error| dom_error("getComputedStyle", error))?;
        // A side whose style is `none` or `hidden` has no border width.
        let no_border = |side_style: &div::typed_style::BorderStyle, width: &i32| {
            matches!(
                side_style,
                div::typed_style::BorderStyle::None | div::typed_style::BorderStyle::Hidden
            ) || *width == 0
        };
        let undecorated = no_border(style.border_left_style(), style.border_left_width())
            && no_border(style.border_right_style(), style.border_right_width())
            && no_border(style.border_top_style(), style.border_top_width())
            && no_border(style.border_bottom_style(), style.border_bottom_width())
            && [
                style.padding_left(),
                style.padding_right(),
                style.padding_top(),
                style.padding_bottom(),
            ]
            .iter()
            .all(|padding| padding.is_fixed() && padding.value() == 0.0)
            && matches!(style.box_sizing(), div::typed_style::BoxSizing::ContentBox);
        if !undecorated {
            return Err(Throw::unsupported("getComputedStyle:box-decorations"));
        }
        let Some(rect) = element
            .bounding_rect()
            .map_err(|error| dom_error("getComputedStyle", error))?
        else {
            return Err(Throw::unsupported("getComputedStyle:not-rendered"));
        };
        let size = if property == "width" {
            rect.width
        } else {
            rect.height
        };
        if size.fract() != 0.0 {
            return Err(Throw::unsupported("getComputedStyle:fractional-px"));
        }
        Ok(Value::str(&format!("{size}px")))
    };
    Value::record(
        "CSSStyleDeclaration",
        vec![("getPropertyValue", Value::function("getPropertyValue", get))],
    )
}
