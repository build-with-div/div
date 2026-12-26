//! Literals of the list, grid placement, column and text decoration
//! longhands and their shorthands: `list-style`, `grid-area`, `columns` and
//! `text-decoration`. Div keeps each grid axis in one property, so `grid-row`
//! and `grid-column` are longhands here.

use crate::literals_box::{extra_part, length_percentage, non_negative_length};
use crate::shorthand::{any_order, initial, repeated, unexpected, Longhands, Part, Shorthand};
use crate::{
    parse_value, CssWideKeyword, GridLine, GridPlacement, LengthValue, ListStylePosition,
    ListStyleType, RendererStyleValue, StyleProperty, StyleValue,
};

/// The value of a longhand this file owns, or `None` for other properties.
pub(crate) fn literal(property: StyleProperty, input: &str) -> Option<Option<StyleValue>> {
    use StyleProperty as P;
    Some(match property {
        P::ColumnWidth | P::ColumnHeight => match input {
            "auto" => Some(LengthValue::auto()),
            _ => non_negative_length(input),
        }
        .map(StyleValue::Length),
        P::GridRow | P::GridColumn => grid_placement(input).map(|value| {
            StyleValue::Renderer(if property == P::GridRow {
                RendererStyleValue::GridRow(value)
            } else {
                RendererStyleValue::GridColumn(value)
            })
        }),
        P::ListStylePosition => match input {
            "inside" => Some(ListStylePosition::Inside),
            "outside" => Some(ListStylePosition::Outside),
            _ => None,
        }
        .map(|value| StyleValue::Renderer(RendererStyleValue::ListStylePosition(value))),
        // `auto` and `from-font` are typed keywords; a length keeps its unit.
        P::TextDecorationThickness if !matches!(input, "auto" | "from-font") => {
            length_percentage(input).map(StyleValue::Length)
        }
        _ => return None,
    })
}

/// `<list-style-position> || <list-style-image> || <list-style-type>`. A
/// `none` is the type, or the image if the type has another value.
pub(crate) fn list_style(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    use StyleProperty as P;
    let mut position = None;
    let mut list_type = None;
    let mut nones = 0;
    for part in parts {
        let value = parse_value(P::ListStylePosition, part.text).ok();
        if part.is("none") {
            nones += 1;
        } else if let (Some(value), None) = (value, &position) {
            position = Some(value);
        } else if part.text.to_ascii_lowercase().starts_with("url(") {
            return Err(format!(
                "`{}` in `list-style`: Div has no `list-style-image` yet",
                part.text
            ));
        } else if let Ok(value) = parse_value(P::ListStyleType, part.text) {
            if list_type.replace(value).is_some() {
                return Err(repeated(shorthand, part, P::ListStyleType));
            }
        } else {
            return Err(unexpected(shorthand, part, shorthand.longhands()));
        }
    }
    if nones + usize::from(list_type.is_some()) > 2 {
        return Err("`list-style` has too many `none` values for its type and image".into());
    }
    Ok(vec![
        position.map_or_else(
            || initial(P::ListStylePosition),
            |value| (P::ListStylePosition, value),
        ),
        match list_type {
            Some(value) => (P::ListStyleType, value),
            None if nones > 0 => (P::ListStyleType, StyleValue::ListStyle(ListStyleType::None)),
            None => initial(P::ListStyleType),
        },
    ])
}

/// `<grid-line> [ / <grid-line> ]{0,3}`: row start, column start, row end,
/// column end. A missing line copies the opposite one if that is a name, and
/// is `auto` otherwise.
pub(crate) fn grid_area(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    let lines = grid_lines(parts).map_err(|bad| {
        let part = bad.unwrap_or(&parts[parts.len() - 1]);
        unexpected(shorthand, part, shorthand.longhands())
    })?;
    if lines.len() > 4 {
        return Err("`grid-area` takes at most four lines".into());
    }
    let row = lines[0].clone();
    let column = lines.get(1).cloned().unwrap_or_else(|| opposite(&row));
    let row_end = lines.get(2).cloned().unwrap_or_else(|| opposite(&row));
    let column_end = lines.get(3).cloned().unwrap_or_else(|| opposite(&column));
    Ok(vec![
        (
            StyleProperty::GridRow,
            StyleValue::Renderer(RendererStyleValue::GridRow(GridPlacement {
                start: row,
                end: row_end,
            })),
        ),
        (
            StyleProperty::GridColumn,
            StyleValue::Renderer(RendererStyleValue::GridColumn(GridPlacement {
                start: column,
                end: column_end,
            })),
        ),
    ])
}

fn grid_placement(input: &str) -> Option<GridPlacement> {
    let parts = crate::shorthand::parts(input);
    let mut lines = grid_lines(&parts).ok()?.into_iter();
    let start = lines.next()?;
    let end = lines.next().unwrap_or_else(|| opposite(&start));
    lines
        .next()
        .is_none()
        .then_some(GridPlacement { start, end })
}

/// The lines between the `/`s, or the first part that makes no `<grid-line>`
/// (none if a `/` has nothing beside it).
fn grid_lines<'a, 'p>(parts: &'p [Part<'a>]) -> Result<Vec<GridLine>, Option<&'p Part<'a>>> {
    parts
        .split(|part| part.is("/"))
        .map(|words| grid_line(words).ok_or_else(|| words.first()))
        .collect()
}

/// `auto | <custom-ident> | [ <integer> && <custom-ident>? ] |
/// [ span && [ <integer [1,∞]> || <custom-ident> ] ]`. `span` stands at
/// either end, not between the other two.
pub(crate) fn grid_line(words: &[Part]) -> Option<GridLine> {
    if let [word] = words {
        if word.is("auto") {
            return Some(GridLine::Auto);
        }
    }
    let (span, words) = match words {
        [first, rest @ ..] if first.is("span") => (true, rest),
        [rest @ .., last] if last.is("span") => (true, rest),
        _ => (false, words),
    };
    let mut index = None;
    let mut name = None;
    for word in words {
        if let Some(integer) = integer(word.text) {
            if integer == 0 || index.replace(integer).is_some() {
                return None;
            }
        } else if !custom_ident(word) || name.replace(word.decoded()).is_some() {
            return None;
        }
    }
    match (span, index, name) {
        (_, None, None) => None,
        (true, index, name) => Some(GridLine::Span {
            count: u32::try_from(index.unwrap_or(1)).ok()?,
            name,
        }),
        (false, index, name) => Some(GridLine::Line {
            index: index.unwrap_or(0),
            name,
        }),
    }
}

/// An `<integer>` token.
pub(crate) fn integer(text: &str) -> Option<i32> {
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    (!digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

/// An `<integer>` token, or the nearest integer Div holds (CSS Values 4,
/// section 5: a value out of the supported range is the closest one in it).
pub(crate) fn clamped_integer(text: &str) -> Option<i32> {
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let limit = if text.starts_with('-') {
        i32::MIN
    } else {
        i32::MAX
    };
    Some(text.parse().unwrap_or(limit))
}

fn custom_ident(part: &Part) -> bool {
    part.is_ident()
        && !["auto", "span", "default"]
            .iter()
            .any(|keyword| part.is(keyword))
        && CssWideKeyword::from_css(part.text).is_none()
}

/// What a missing end line copies: a lone name.
fn opposite(line: &GridLine) -> GridLine {
    match line {
        GridLine::Line {
            index: 0,
            name: Some(_),
        } => line.clone(),
        _ => GridLine::Auto,
    }
}

/// `[ <column-width> || <column-count> ] [ / <column-height> ]?`. An `auto`
/// goes to whichever of the two has no other value.
pub(crate) fn columns(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    use StyleProperty as P;
    let (columns, height) = match parts.iter().position(|part| part.is("/")) {
        None => (parts, None),
        Some(slash) => (&parts[..slash], Some(&parts[slash + 1..])),
    };
    let height = match height {
        None => initial(P::ColumnHeight),
        Some([part]) => crate::shorthand::component(shorthand, P::ColumnHeight, part)?,
        Some([]) => return Err("`/` in `columns` needs a `column-height`".into()),
        Some([_, extra, ..]) => return Err(extra_part(shorthand, extra, 1)),
    };
    if columns.is_empty() {
        return Err("`/` in `columns` needs a value before it".into());
    }
    if let Some(extra) = columns.get(2) {
        return Err(extra_part(shorthand, extra, 2));
    }
    let given: Vec<Part> = columns
        .iter()
        .copied()
        .filter(|part| !part.is("auto"))
        .collect();
    let mut declarations = any_order(shorthand, &[P::ColumnWidth, P::ColumnCount], &given)?;
    declarations.push(height);
    declarations.push(initial(P::ColumnWrap));
    Ok(declarations)
}

/// `<text-decoration-line> || <text-decoration-thickness> ||
/// <text-decoration-style> || <text-decoration-color>`, where the line can be
/// several keywords next to each other.
pub(crate) fn text_decoration(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    use StyleProperty as P;
    let line = |part: &Part| parse_value(P::TextDecorationLine, part.text).is_ok();
    let Some(start) = parts.iter().position(line) else {
        return others(shorthand, parts, initial(P::TextDecorationLine));
    };
    let length = parts[start..].iter().take_while(|part| line(part)).count();
    let end = start + length;
    let lines = &parts[start..end];
    if let Some(part) = parts[end..].iter().find(|part| line(part)) {
        return Err(repeated(shorthand, part, P::TextDecorationLine));
    }
    for (index, part) in lines.iter().enumerate() {
        let alone = ["none", "spelling-error", "grammar-error"]
            .iter()
            .any(|keyword| part.is(keyword));
        if alone && length > 1 || lines[..index].iter().any(|earlier| earlier.is(part.text)) {
            return Err(repeated(shorthand, part, P::TextDecorationLine));
        }
    }
    let words: Vec<_> = lines.iter().map(|part| part.text).collect();
    let value = parse_value(P::TextDecorationLine, &words.join(" "))?;
    let rest: Vec<Part> = parts[..start]
        .iter()
        .chain(&parts[end..])
        .copied()
        .collect();
    others(shorthand, &rest, (P::TextDecorationLine, value))
}

fn others(
    shorthand: Shorthand,
    parts: &[Part],
    line: (StyleProperty, StyleValue),
) -> Result<Longhands, String> {
    let mut declarations = vec![line];
    declarations.extend(any_order(shorthand, &shorthand.longhands()[1..], parts)?);
    Ok(declarations)
}
