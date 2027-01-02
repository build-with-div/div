//! The 2D context's `filter` attribute (HTML Standard, section 4.12.5.1.19,
//! "Filters"): which strings it accepts, the CSS filter functions they
//! resolve to, and the Skia image filter a draw goes through.
//!
//! The functions are read by div-style's `filter` property parser; this
//! module only adds what the attribute needs around it: comments, an
//! unclosed last function, font-relative lengths against the context's font,
//! and `url()` references.
//!
//! Original work.

use div_style::{
    Color, FilterOperation, LengthContext, RendererStyleValue, StyleProperty, StyleValue,
};
use skia_safe::{color_filters, image_filters, ColorFilter, ImageFilter, TileMode};

/// The `filter` attribute of one state entry.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CanvasFilter {
    /// The string as it was set, which the getter returns unchanged.
    pub text: String,
    /// The filter functions in order, `url()` references left out.
    pub operations: Vec<FilterOperation>,
}

impl Default for CanvasFilter {
    fn default() -> Self {
        Self {
            text: "none".to_owned(),
            operations: Vec::new(),
        }
    }
}

impl CanvasFilter {
    /// The filter for `input`, or `None` when the string is not a valid
    /// `<filter-value-list>` or `none`. `font_size` is what `em` resolves
    /// against (the context's font when the attribute is set), and
    /// `current_color` what `currentcolor` names.
    pub fn parse(input: &str, font_size: f32, current_color: Color) -> Option<Self> {
        let operations = parse_operations(input, font_size, current_color)?;
        Some(Self {
            text: input.to_owned(),
            operations,
        })
    }

    /// The image filter a draw goes through, or `None` when no function
    /// changes the drawing.
    pub fn image_filter(&self) -> Option<ImageFilter> {
        image_filter(&self.operations)
    }
}

/// The filter functions of `input` in order, without `url()` references.
fn parse_operations(
    input: &str,
    font_size: f32,
    current_color: Color,
) -> Option<Vec<FilterOperation>> {
    let text = without_comments(input);
    let text = text.trim_matches(|c: char| c.is_ascii_whitespace());
    if text.is_empty() || text.contains([';', '!', '{', '}']) {
        return None;
    }
    if text.eq_ignore_ascii_case("none") {
        return Some(Vec::new());
    }
    let text = closed(text)?;
    let mut functions = Vec::new();
    let mut references = 0;
    for item in top_level_functions(&text)? {
        let name = item.split('(').next().unwrap_or_default();
        if name.eq_ignore_ascii_case("url") {
            references += 1;
        } else {
            functions.push(item);
        }
    }
    if functions.is_empty() {
        return (references > 0).then(Vec::new);
    }
    let list = functions.join(" ");
    let value = div_style::parse_value(StyleProperty::Filter, &list).ok()?;
    let value = match value {
        StyleValue::Contextual(contextual) => {
            // A `rem` has no root element to read here: it counts as the
            // initial 16px. The viewport units have no viewport.
            let context = LengthContext::without_font(font_size, 16.0, (0.0, 0.0));
            contextual
                .bind_colors(current_color, false, div_style::UsedColors::default())
                .resolve(StyleProperty::Filter, &context)?
        }
        other => other,
    };
    match value {
        StyleValue::Renderer(RendererStyleValue::Filter(operations)) => Some(operations),
        _ => None,
    }
}

/// `input` with each comment replaced by a space; an unclosed comment runs
/// to the end. Quoted strings are kept as they are.
fn without_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    let mut quote: Option<char> = None;
    while let Some(c) = rest.chars().next() {
        match quote {
            Some(open) => {
                if c == '\\' {
                    let escaped: String = rest.chars().take(2).collect();
                    out.push_str(&escaped);
                    rest = &rest[escaped.len()..];
                    continue;
                }
                if c == open {
                    quote = None;
                }
            }
            None if rest.starts_with("/*") => {
                out.push(' ');
                rest = match rest[2..].find("*/") {
                    Some(end) => &rest[2 + end + 2..],
                    None => "",
                };
                continue;
            }
            None if c == '"' || c == '\'' => quote = Some(c),
            None => {}
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// `text` with the functions left open at its end closed, as the end of a
/// CSS value closes them; `None` for a `)` without its `(`.
fn closed(text: &str) -> Option<String> {
    let mut depth = 0usize;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for c in text.chars() {
        match quote {
            Some(_) if escaped => escaped = false,
            Some(_) if c == '\\' => escaped = true,
            Some(open) if c == open => quote = None,
            Some(_) => {}
            None => match c {
                '"' | '\'' => quote = Some(c),
                '(' => depth += 1,
                ')' => depth = depth.checked_sub(1)?,
                _ => {}
            },
        }
    }
    let mut out = text.to_owned();
    if let Some(open) = quote {
        out.push(open);
    }
    out.push_str(&")".repeat(depth));
    Some(out)
}

/// The functions of a closed list, each `name(...)`, separated by optional
/// whitespace; `None` when anything else is at the top level.
fn top_level_functions(text: &str) -> Option<Vec<&str>> {
    let mut items = Vec::new();
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index].is_ascii_whitespace() {
            index += 1;
            continue;
        }
        let start = index;
        while index < bytes.len()
            && (bytes[index].is_ascii_alphanumeric() || matches!(bytes[index], b'-' | b'_'))
        {
            index += 1;
        }
        if index == start || bytes.get(index) != Some(&b'(') {
            return None;
        }
        let mut depth = 0usize;
        let mut quote: Option<u8> = None;
        let mut escaped = false;
        while index < bytes.len() {
            let b = bytes[index];
            index += 1;
            match quote {
                Some(_) if escaped => escaped = false,
                Some(_) if b == b'\\' => escaped = true,
                Some(open) if b == open => quote = None,
                Some(_) => {}
                None => match b {
                    b'"' | b'\'' => quote = Some(b),
                    b'(' => depth += 1,
                    b')' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                },
            }
        }
        items.push(&text[start..index]);
    }
    Some(items)
}

/// A component transfer function of Filter Effects 1, section 15.11, as
/// the 8-bit lookup table of one channel: each entry is the function of
/// `i / 255`, clamped to [0, 1] and scaled to 255 with the fraction dropped.
/// The canvas filter functions of the pinned Chromium apply brightness,
/// contrast, invert and opacity this way: its outputs match these tables
/// (for example `invert(1)` maps 221 to 33, `brightness(0.5)` 221 to 110;
/// `tests/fidelity/fixtures/canvas-filter-v1`).
fn transfer_table(function: impl Fn(f64) -> f64) -> [u8; 256] {
    let mut table = [0; 256];
    for (i, entry) in table.iter_mut().enumerate() {
        *entry = (function(i as f64 / 255.0).clamp(0.0, 1.0) * 255.0) as u8;
    }
    table
}

/// `type="linear"`: `slope * c + intercept`.
fn linear_table(slope: f32, intercept: f64) -> [u8; 256] {
    let slope = f64::from(slope);
    transfer_table(|c| slope * c + intercept)
}

/// `type="table"` with the values `values`, piecewise linear between them.
fn table_table(values: [f64; 2]) -> [u8; 256] {
    let [from, to] = values;
    // With two values there is one piece, from c = 0 to 1.
    transfer_table(|c| from + c * (to - from))
}

/// Brightness, contrast, invert and opacity as lookup tables on the
/// unpremultiplied channels.
fn transfer_filter(operation: &FilterOperation) -> Option<ColorFilter> {
    use FilterOperation as F;
    let color = |table: [u8; 256]| color_filters::table_argb(None, &table, &table, &table);
    match *operation {
        F::Brightness(amount) => color(linear_table(amount, 0.0)),
        F::Contrast(amount) => color(linear_table(amount, 0.5 - 0.5 * f64::from(amount))),
        F::Invert(amount) => {
            let amount = f64::from(amount);
            color(table_table([amount, 1.0 - amount]))
        }
        F::Opacity(amount) => {
            let alpha = table_table([0.0, f64::from(amount)]);
            color_filters::table_argb(&alpha, None, None, None)
        }
        _ => None,
    }
}

/// The colour matrix of a colour function (Filter Effects 1, section 13),
/// by rows: red, green and blue, each with its offset. Alpha is unchanged.
fn color_matrix(operation: &FilterOperation) -> Option<[[f32; 4]; 3]> {
    use FilterOperation as F;
    Some(match *operation {
        F::Grayscale(amount) => {
            let r = 1.0 - amount;
            [
                [
                    0.2126 + 0.7874 * r,
                    0.7152 - 0.7152 * r,
                    0.0722 - 0.0722 * r,
                    0.0,
                ],
                [
                    0.2126 - 0.2126 * r,
                    0.7152 + 0.2848 * r,
                    0.0722 - 0.0722 * r,
                    0.0,
                ],
                [
                    0.2126 - 0.2126 * r,
                    0.7152 - 0.7152 * r,
                    0.0722 + 0.9278 * r,
                    0.0,
                ],
            ]
        }
        F::Sepia(amount) => {
            let r = 1.0 - amount;
            [
                [0.393 + 0.607 * r, 0.769 - 0.769 * r, 0.189 - 0.189 * r, 0.0],
                [0.349 - 0.349 * r, 0.686 + 0.314 * r, 0.168 - 0.168 * r, 0.0],
                [0.272 - 0.272 * r, 0.534 - 0.534 * r, 0.131 + 0.869 * r, 0.0],
            ]
        }
        F::Saturate(s) => [
            [0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s, 0.0],
            [0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s, 0.0],
            [0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s, 0.0],
        ],
        F::HueRotate(degrees) => {
            let (sin, cos) = degrees.to_radians().sin_cos();
            [
                [
                    0.213 + cos * 0.787 - sin * 0.213,
                    0.715 - cos * 0.715 - sin * 0.715,
                    0.072 - cos * 0.072 + sin * 0.928,
                    0.0,
                ],
                [
                    0.213 - cos * 0.213 + sin * 0.143,
                    0.715 + cos * 0.285 + sin * 0.140,
                    0.072 - cos * 0.072 - sin * 0.283,
                    0.0,
                ],
                [
                    0.213 - cos * 0.213 - sin * 0.787,
                    0.715 - cos * 0.715 + sin * 0.715,
                    0.072 + cos * 0.928 + sin * 0.072,
                    0.0,
                ],
            ]
        }
        F::Brightness(_)
        | F::Contrast(_)
        | F::Invert(_)
        | F::Opacity(_)
        | F::Blur(_)
        | F::DropShadow { .. } => return None,
    })
}

/// A colour function as a Skia colour filter.
fn color_filter(operation: &FilterOperation) -> Option<ColorFilter> {
    if let Some(filter) = transfer_filter(operation) {
        return Some(filter);
    }
    let mut rows = [0.0; 20];
    rows[18] = 1.0;
    for (row, [red, green, blue, offset]) in color_matrix(operation)?.into_iter().enumerate() {
        rows[row * 5..row * 5 + 5].copy_from_slice(&[red, green, blue, 0.0, offset]);
    }
    Some(color_filters::matrix_row_major(&rows, None))
}

/// The operations one after another, each taking the previous one's result.
/// A blur and a shadow see transparent black outside the drawing.
fn image_filter(operations: &[FilterOperation]) -> Option<ImageFilter> {
    let mut filter = None;
    for operation in operations {
        filter = match *operation {
            FilterOperation::Blur(sigma) if sigma <= 0.0 => filter,
            FilterOperation::Blur(sigma) => {
                image_filters::blur((sigma, sigma), TileMode::Decal, filter, None)
            }
            FilterOperation::DropShadow { x, y, blur, color } => image_filters::drop_shadow(
                (x, y),
                (blur, blur),
                skia_safe::Color4f::new(color.r, color.g, color.b, color.a),
                None,
                filter,
                None,
            ),
            other => match color_filter(&other) {
                Some(color) => image_filters::color_filter(color, filter, None),
                None => filter,
            },
        };
    }
    filter
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ops(input: &str) -> Option<Vec<FilterOperation>> {
        parse_operations(input, 10.0, Color::BLACK)
    }

    #[test]
    fn accepts_what_the_attribute_accepts() {
        assert_eq!(ops("none"), Some(Vec::new()));
        assert_eq!(ops("NONE"), Some(Vec::new()));
        assert_eq!(ops("blur(5px"), Some(vec![FilterOperation::Blur(5.0)]));
        assert_eq!(ops("/**/blur(5px)"), Some(vec![FilterOperation::Blur(5.0)]));
        assert_eq!(ops("blur(1em)"), Some(vec![FilterOperation::Blur(10.0)]));
        assert_eq!(
            ops("blur(5px)blur(2px)"),
            Some(vec![FilterOperation::Blur(5.0), FilterOperation::Blur(2.0)])
        );
        assert_eq!(ops("url(#f)"), Some(Vec::new()));
        assert_eq!(ops("url("), Some(Vec::new()));
        assert_eq!(
            ops("url(x.svg#f) blur(1px)"),
            Some(vec![FilterOperation::Blur(1.0)])
        );
    }

    /// Values read from the Chromium capture of `filter-functions`: the
    /// red `#d33` and the yellow `#fc2` stroke, each opaque.
    #[test]
    fn transfer_tables_drop_the_fraction() {
        let brightness = linear_table(0.5, 0.0);
        assert_eq!(
            [brightness[221], brightness[51], brightness[204]],
            [110, 25, 102]
        );
        let invert = table_table([1.0, 0.0]);
        assert_eq!([invert[221], invert[51], invert[34]], [33, 204, 221]);
        let contrast = linear_table(0.3, 0.5 - 0.5 * f64::from(0.3f32));
        assert_eq!(
            [contrast[221], contrast[51], contrast[255]],
            [155, 104, 165]
        );
    }

    #[test]
    fn rejects_what_the_attribute_ignores() {
        for input in [
            "",
            " ",
            "inherit",
            "initial",
            "unset",
            "revert",
            "blur(5px);",
            "blur(5px) !important",
            "none blur(1px)",
            "blur(1px),blur(2px)",
            "blur 5px",
            "grayscale",
            "blur(1px) junk",
            "blur(5px))",
        ] {
            assert_eq!(ops(input), None, "{input:?}");
        }
    }
}
