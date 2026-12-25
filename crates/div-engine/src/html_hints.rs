//! HTML's presentational attributes under the browser style.
//!
//! The HTML Standard, section 15 "Rendering", maps attributes such as
//! `<table cellpadding>`, `<hr size>` and `<font color>` to CSS. The mappings
//! that need no number, colour or ancestor are rules in the user-agent sheet;
//! the rest are declarations made here, when an element's style is computed.
//! They rank below every author rule. Where Chromium 147 differs from the
//! standard, this follows it (`tests/fidelity/fixtures/ua-defaults-v1`, cases
//! `hr`, `font-element` and `table-*`).

use div_dom::{Namespace, NodeId};
use div_style::{
    parse_value, AuthoredStyleDeclarations, CanonicalStyleField, Color, ComputedStyle, Float,
    ListStyleType, RendererStyleValue, StyleProperty as P, StyleValue, TextAlign,
};

use crate::{Engine, EngineError, NodeHandle};

/// The attributes these mappings read.
const ATTRIBUTES: [&str; 16] = [
    "align",
    "bgcolor",
    "border",
    "bordercolor",
    "cellpadding",
    "cellspacing",
    "color",
    "face",
    "frame",
    "height",
    "noshade",
    "rules",
    "size",
    "text",
    "type",
    "width",
];

const SIDES: [[P; 4]; 4] = [
    [
        P::BorderTopWidth,
        P::BorderRightWidth,
        P::BorderBottomWidth,
        P::BorderLeftWidth,
    ],
    [
        P::BorderTopStyle,
        P::BorderRightStyle,
        P::BorderBottomStyle,
        P::BorderLeftStyle,
    ],
    [
        P::BorderTopColor,
        P::BorderRightColor,
        P::BorderBottomColor,
        P::BorderLeftColor,
    ],
    [
        P::PaddingTop,
        P::PaddingRight,
        P::PaddingBottom,
        P::PaddingLeft,
    ],
];
const WIDTHS: usize = 0;
const STYLES: usize = 1;
const COLORS: usize = 2;
const PADDINGS: usize = 3;

#[derive(Default)]
struct Hints(AuthoredStyleDeclarations);

impl Hints {
    fn set(&mut self, property: P, value: StyleValue) -> Result<(), EngineError> {
        self.0
            .try_set_validated(property, value)
            .map(|_| ())
            .map_err(|_| EngineError::AllocationFailure)
    }

    /// Set `property` to CSS text. Text the property does not take is left
    /// out, as an attribute's invalid value is.
    fn css(&mut self, property: P, text: &str) -> Result<(), EngineError> {
        match parse_value(property, text) {
            Ok(value) => self.set(property, value),
            Err(_) => Ok(()),
        }
    }

    fn sides(&mut self, group: usize, text: [&str; 4]) -> Result<(), EngineError> {
        for (property, text) in SIDES[group].into_iter().zip(text) {
            self.css(property, text)?;
        }
        Ok(())
    }

    fn color(&mut self, property: P, attribute: Option<&str>) -> Result<(), EngineError> {
        match attribute.and_then(legacy_color) {
            Some(color) => self.set(property, StyleValue::Color(color)),
            None => Ok(()),
        }
    }

    fn dimension(&mut self, property: P, attribute: Option<&str>) -> Result<(), EngineError> {
        match attribute.and_then(dimension) {
            Some(text) => self.css(property, &text),
            None => Ok(()),
        }
    }
}

impl Engine {
    /// Whether a change of this attribute can change the hints of `node` or
    /// of its descendants.
    pub(crate) fn is_html_hint(&self, node: NodeId, name: &str) -> bool {
        self.browser_defaults()
            && ATTRIBUTES
                .iter()
                .any(|attribute| name.eq_ignore_ascii_case(attribute))
            && self.hinted_name(node).is_some()
    }

    /// Whether an element is a link, which HTML makes focusable: `a` or
    /// `area` with an `href`.
    pub(crate) fn is_link(&self, handle: NodeHandle) -> bool {
        self.resolve(handle).is_ok_and(|node| {
            let data = self.document.node(node);
            data.namespace == Namespace::Html
                && matches!(data.local_name(), Some("a" | "area"))
                && self.document.attribute(node, "href").is_some()
        })
    }

    /// The local name of an HTML element that has hints.
    fn hinted_name(&self, node: NodeId) -> Option<&str> {
        let data = self.document.node(node);
        if data.namespace != Namespace::Html {
            return None;
        }
        data.local_name().filter(|name| {
            matches!(
                *name,
                "body"
                    | "col"
                    | "font"
                    | "hr"
                    | "li"
                    | "ol"
                    | "table"
                    | "tbody"
                    | "td"
                    | "tfoot"
                    | "th"
                    | "thead"
                    | "tr"
                    | "ul"
            )
        })
    }

    /// The declarations `node`'s presentational attributes stand for.
    pub(crate) fn html_hints(
        &self,
        node: NodeId,
    ) -> Result<Option<AuthoredStyleDeclarations>, EngineError> {
        if !self.browser_defaults() {
            return Ok(None);
        }
        let Some(name) = self.hinted_name(node) else {
            return Ok(None);
        };
        let attribute = |name: &str| self.document.attribute(node, name);
        let mut hints = Hints::default();
        match name {
            "hr" => horizontal_rule(&mut hints, &attribute)?,
            "font" => {
                hints.color(P::Color, attribute("color"))?;
                if let Some(face) = attribute("face") {
                    hints.css(P::FontFamily, face)?;
                }
                if let Some(size) = attribute("size").and_then(font_size) {
                    hints.css(P::FontSize, size)?;
                }
            }
            "body" => {
                hints.color(P::BackgroundColor, attribute("bgcolor"))?;
                hints.color(P::Color, attribute("text"))?;
            }
            "li" | "ol" | "ul" => {
                if let Some(kind) = attribute("type").and_then(|kind| list_style(name, kind)) {
                    hints.set(P::ListStyleType, StyleValue::ListStyle(kind))?;
                }
            }
            "col" => hints.dimension(P::Width, attribute("width"))?,
            "table" => {
                let float = match attribute("align").map(str::to_ascii_lowercase).as_deref() {
                    Some("left") => Some(Float::Left),
                    Some("right") => Some(Float::Right),
                    _ => None,
                };
                if let Some(float) = float {
                    let float = RendererStyleValue::Float(float);
                    hints.set(P::Float, StyleValue::Renderer(float))?;
                }
                table(&mut hints, &attribute)?;
            }
            "td" | "th" => {
                hints.dimension(P::Width, attribute("width").filter(|v| !is_zero(v)))?;
                hints.dimension(P::Height, attribute("height").filter(|v| !is_zero(v)))?;
                hints.color(P::BackgroundColor, attribute("bgcolor"))?;
                if let Some(table) = self.table_around(node) {
                    let attribute = |name: &str| self.document.attribute(table, name);
                    cell(&mut hints, &attribute)?;
                }
            }
            _ => {
                hints.dimension(P::Height, attribute("height"))?;
                hints.color(P::BackgroundColor, attribute("bgcolor"))?;
            }
        }
        Ok(Some(hints.0))
    }

    /// The table a cell belongs to: `table > (thead | tbody | tfoot)? > tr`.
    fn table_around(&self, cell: NodeId) -> Option<NodeId> {
        let parent = |node: NodeId| {
            let parent = self.document.node(node).parent;
            (!parent.is_none()).then_some(parent)
        };
        let row = parent(cell).filter(|row| self.hinted_name(*row) == Some("tr"))?;
        let around = parent(row)?;
        match self.hinted_name(around)? {
            "table" => Some(around),
            "tbody" | "thead" | "tfoot" => {
                parent(around).filter(|table| self.hinted_name(*table) == Some("table"))
            }
            _ => None,
        }
    }

    /// HTML centres a `th` whose parent's `text-align` is the initial value,
    /// below every other `text-align` declaration.
    pub(crate) fn centre_header_cell(
        &self,
        node: NodeId,
        declarations: &AuthoredStyleDeclarations,
        parent: &ComputedStyle,
        style: &mut ComputedStyle,
    ) {
        if parent.text_align == TextAlign::Start
            && self.browser_defaults()
            && self.hinted_name(node) == Some("th")
            && !declarations.contributions().iter().any(|contribution| {
                contribution
                    .fields()
                    .contains(CanonicalStyleField::TextAlign)
            })
        {
            style.update_derived(|fields| fields.text_align = TextAlign::Center);
        }
    }
}

fn horizontal_rule<'a>(
    hints: &mut Hints,
    attribute: &dyn Fn(&str) -> Option<&'a str>,
) -> Result<(), EngineError> {
    let color = attribute("color");
    if color.is_some() {
        hints.color(P::BackgroundColor, color)?;
        for side in SIDES[COLORS] {
            hints.color(side, color)?;
        }
    } else if attribute("noshade").is_some() {
        hints.css(P::BackgroundColor, "gray")?;
    }
    // Chromium draws a rule `size` pixels high, of which two are its border.
    match attribute("size").and_then(non_negative_integer) {
        Some(0 | 1) => hints.css(P::BorderBottomWidth, "0px")?,
        Some(size) => hints.css(P::Height, &format!("{}px", size - 2))?,
        None => {}
    }
    hints.dimension(P::Width, attribute("width"))
}

fn table<'a>(
    hints: &mut Hints,
    attribute: &dyn Fn(&str) -> Option<&'a str>,
) -> Result<(), EngineError> {
    hints.dimension(P::Width, attribute("width").filter(|v| !is_zero(v)))?;
    hints.dimension(P::Height, attribute("height"))?;
    hints.color(P::BackgroundColor, attribute("bgcolor"))?;
    if let Some(spacing) = attribute("cellspacing").and_then(non_negative_integer) {
        hints.css(P::BorderSpacing, &format!("{spacing}px"))?;
    }
    let color = attribute("bordercolor");
    for side in SIDES[COLORS] {
        hints.color(side, color)?;
    }
    let border = attribute("border").map(border_width);
    if let Some(width) = border {
        let width = format!("{width}px");
        hints.sides(WIDTHS, [width.as_str(); 4])?;
        if border != Some(0) {
            let style = if color.is_some() { "solid" } else { "outset" };
            hints.sides(STYLES, [style; 4])?;
        }
    }
    let shown = match attribute("frame").map(str::to_ascii_lowercase).as_deref() {
        Some("void") => [false; 4],
        Some("above") => [true, false, false, false],
        Some("below") => [false, false, true, false],
        Some("hsides") => [true, false, true, false],
        Some("lhs") => [false, false, false, true],
        Some("rhs") => [false, true, false, false],
        Some("vsides") => [false, true, false, true],
        Some("box" | "border") => [true; 4],
        _ => return Ok(()),
    };
    if border.is_none() {
        hints.sides(WIDTHS, ["1px"; 4])?;
    }
    hints.sides(
        STYLES,
        shown.map(|shown| if shown { "solid" } else { "hidden" }),
    )
}

/// What `attribute`s of the table mean for its cells.
fn cell<'a>(
    hints: &mut Hints,
    attribute: &dyn Fn(&str) -> Option<&'a str>,
) -> Result<(), EngineError> {
    if let Some(padding) = attribute("cellpadding").and_then(non_negative_integer) {
        let padding = format!("{padding}px");
        hints.sides(PADDINGS, [padding.as_str(); 4])?;
    }
    let ruled = attribute("rules").is_some_and(|rules| {
        ["none", "groups", "rows", "cols", "all"]
            .iter()
            .any(|name| rules.eq_ignore_ascii_case(name))
    });
    if !ruled && attribute("border").is_some_and(|border| border_width(border) > 0) {
        let solid = attribute("bordercolor").is_some();
        hints.sides(WIDTHS, ["1px"; 4])?;
        hints.sides(STYLES, [if solid { "solid" } else { "inset" }; 4])?;
        for side in SIDES[COLORS] {
            hints.set(side, StyleValue::Wide(div_style::CssWideKeyword::Inherit))?;
        }
    }
    Ok(())
}

/// The `type` of a list or an item. Letters keep their case, which a
/// selector on `type` does not.
fn list_style(element: &str, kind: &str) -> Option<ListStyleType> {
    let numbered = match kind {
        "1" => Some(ListStyleType::Decimal),
        "a" => Some(ListStyleType::LowerAlpha),
        "A" => Some(ListStyleType::UpperAlpha),
        "i" => Some(ListStyleType::LowerRoman),
        "I" => Some(ListStyleType::UpperRoman),
        _ => None,
    };
    let drawn = match kind.to_ascii_lowercase().as_str() {
        "none" => Some(ListStyleType::None),
        "disc" => Some(ListStyleType::Disc),
        "circle" => Some(ListStyleType::Circle),
        "square" => Some(ListStyleType::Square),
        _ => None,
    };
    match element {
        "ol" => numbered,
        "ul" => drawn,
        _ => numbered.or(drawn),
    }
}

/// A `border` attribute's width: one pixel when it is not a number.
fn border_width(text: &str) -> u32 {
    non_negative_integer(text).unwrap_or(1)
}

/// HTML's "rules for parsing non-negative integers".
fn non_negative_integer(text: &str) -> Option<u32> {
    let text = text.trim_start_matches(|c: char| c.is_ascii_whitespace());
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let end = digits
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(digits.len());
    let value = digits[..end].parse().ok()?;
    (!negative || value == 0).then_some(value)
}

/// HTML's "rules for parsing dimension values", as CSS text.
fn dimension(text: &str) -> Option<String> {
    let text = text.trim_start_matches(|c: char| c.is_ascii_whitespace());
    let whole = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    if whole == 0 {
        return None;
    }
    let mut end = whole;
    if let Some(fraction) = text[whole..].strip_prefix('.') {
        let digits = fraction
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(fraction.len());
        if digits > 0 {
            end = whole + 1 + digits;
        }
    }
    let unit = if text[end..].starts_with('%') {
        "%"
    } else {
        "px"
    };
    Some(format!("{}{unit}", &text[..end]))
}

fn is_zero(text: &str) -> bool {
    dimension(text)
        .and_then(|css| css.trim_end_matches(['%', 'p', 'x']).parse::<f32>().ok())
        .is_some_and(|value| value == 0.0)
}

/// HTML's "rules for parsing a legacy font size", as a CSS keyword.
fn font_size(text: &str) -> Option<&'static str> {
    let text = text.trim_start_matches(|c: char| c.is_ascii_whitespace());
    let (sign, digits) = match text.as_bytes().first()? {
        b'+' => (1, &text[1..]),
        b'-' => (-1, &text[1..]),
        _ => (0, text),
    };
    let end = digits
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(digits.len());
    if end == 0 {
        return None;
    }
    let number = digits[..end].parse::<i64>().unwrap_or(i64::from(i32::MAX));
    let value = if sign == 0 { number } else { 3 + sign * number };
    const KEYWORDS: [&str; 7] = [
        "x-small",
        "small",
        "medium",
        "large",
        "x-large",
        "xx-large",
        "xxx-large",
    ];
    Some(KEYWORDS[value.clamp(1, 7) as usize - 1])
}

/// HTML's "rules for parsing a legacy color value".
fn legacy_color(text: &str) -> Option<Color> {
    if text.is_empty() {
        return None;
    }
    let text = text.trim_matches(|c: char| c.is_ascii_whitespace());
    if text.eq_ignore_ascii_case("transparent") {
        return None;
    }
    if !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        if let Ok(StyleValue::Color(color)) = parse_value(P::BackgroundColor, text) {
            return Some(color);
        }
    }
    let hex = |c: char| c.to_digit(16).map(|digit| digit as u8);
    if let Some(short) = text.strip_prefix('#').filter(|short| short.len() == 3) {
        let digits: Vec<u8> = short.chars().filter_map(hex).collect();
        if let [r, g, b] = digits[..] {
            return Some(Color::from_rgba8(r * 17, g * 17, b * 17, 255));
        }
    }
    let mut digits: Vec<u8> = Vec::new();
    let mut characters = 0;
    for (index, c) in text.chars().enumerate() {
        // A character outside the Basic Multilingual Plane counts as "00".
        let units = if u32::from(c) > 0xFFFF { 2 } else { 1 };
        for _ in 0..units {
            if characters == 128 {
                break;
            }
            characters += 1;
            if index > 0 || c != '#' {
                digits.push(hex(c).unwrap_or(0));
            }
        }
    }
    while digits.is_empty() || digits.len() % 3 != 0 {
        digits.push(0);
    }
    let length = digits.len() / 3;
    let mut parts: Vec<&[u8]> = digits.chunks(length).collect();
    if length > 8 {
        for part in &mut parts {
            *part = &part[length - 8..];
        }
    }
    while parts[0].len() > 2 && parts.iter().all(|part| part[0] == 0) {
        for part in &mut parts {
            *part = &part[1..];
        }
    }
    let channel = |part: &[u8]| {
        part.iter()
            .take(2)
            .fold(0u8, |value, digit| value * 16 + digit)
    };
    Some(Color::from_rgba8(
        channel(parts[0]),
        channel(parts[1]),
        channel(parts[2]),
        255,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_colors_follow_the_standard() {
        let rgb = |r, g, b| Some(Color::from_rgba8(r, g, b, 255));
        // Pinned Chrome 147: cases `hr/badcolor`, `font-element/hex`,
        // `hr/colorsize` and `font-element/color`.
        assert_eq!(legacy_color("zqbttv"), rgb(0, 176, 0));
        assert_eq!(legacy_color("0f0"), rgb(0, 15, 0));
        assert_eq!(legacy_color("#0f0"), rgb(0, 255, 0));
        assert_eq!(legacy_color("red"), rgb(255, 0, 0));
        assert_eq!(legacy_color(""), None);
        assert_eq!(legacy_color(" transparent "), None);
    }

    #[test]
    fn numbers_follow_the_standard() {
        assert_eq!(dimension(" 12.5px"), Some("12.5px".into()));
        assert_eq!(dimension("50%"), Some("50%".into()));
        assert_eq!(dimension("12."), Some("12px".into()));
        assert_eq!(dimension("a"), None);
        assert!(is_zero("0") && is_zero("0%") && !is_zero("10"));
        assert_eq!(non_negative_integer("+3x"), Some(3));
        assert_eq!(non_negative_integer("-3"), None);
        assert_eq!(font_size("+1"), Some("large"));
        assert_eq!(font_size("-9"), Some("x-small"));
        assert_eq!(font_size("x"), None);
    }
}
