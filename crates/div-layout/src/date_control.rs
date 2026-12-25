//! The parts of a date field: month, day and year with slashes between them.
//!
//! HTML section 4.10.5.1.7 leaves the look to the browser. The parts, their
//! one-pixel padding and the sizes are measured from pinned Chromium 147 in
//! English (United States), case `date-fields` of
//! `tests/fidelity/fixtures/ua-defaults-v1`.

use div_dom::{Document, NodeId};
use div_geometry::LayoutUnit;
use div_text::{Font, TextDirection, TextShaper};

/// A part of the field: what it shows, and whether it can be edited, which
/// gives it a pixel on either side.
pub struct DatePart {
    pub text: String,
    pub editable: bool,
}

/// What a field shows for `value`: the date, or the pattern to fill in when
/// it is not a valid date string.
pub fn date_parts(value: Option<&str>) -> [DatePart; 5] {
    let date = value.and_then(valid_date);
    let part = |text: String, editable| DatePart { text, editable };
    let shown = |index: usize, pattern: &str| {
        date.as_ref()
            .map_or(pattern.to_owned(), |date| date[index].clone())
    };
    [
        part(shown(1, "mm"), true),
        part("/".to_owned(), false),
        part(shown(2, "dd"), true),
        part("/".to_owned(), false),
        part(shown(0, "yyyy"), true),
    ]
}

/// The year, month and day of a valid date string (HTML section 2.3.5.2).
fn valid_date(value: &str) -> Option<[String; 3]> {
    let mut fields = value.split('-');
    let (year, month, day) = (fields.next()?, fields.next()?, fields.next()?);
    let digits = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    if fields.next().is_some()
        || year.len() < 4
        || (month.len(), day.len()) != (2, 2)
        || ![year, month, day].into_iter().all(digits)
    {
        return None;
    }
    let (y, m, d) = (
        year.parse::<u64>().ok()?,
        month.parse::<u32>().ok()?,
        day.parse::<u32>().ok()?,
    );
    let leap = y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
    let last = match m {
        2 => 28 + u32::from(leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    (y > 0 && (1..=last).contains(&d)).then(|| [year.to_owned(), month.to_owned(), day.to_owned()])
}

/// The width a text takes on the layout grid.
pub fn part_width(font: &Font, text: &str) -> f32 {
    let width = TextShaper::new()
        .shape(text, font, TextDirection::Ltr)
        .width();
    LayoutUnit::from_f32_ceil(width).to_f32()
}

/// The space beside an editable part and around the calendar button.
pub const PART_PADDING: f32 = 1.0;
pub const BUTTON_PADDING: f32 = 2.0;

/// The natural width and height of a date field's content: room for the
/// widest date, up to the year 275760, and the calendar button of one em.
pub fn natural_size(doc: &Document, node: NodeId, font: &Font, line: f32) -> (f32, f32) {
    let digit = ('0'..='9')
        .map(|digit| part_width(font, &digit.to_string().repeat(6)) / 6.0)
        .fold(0.0, f32::max);
    let padding = doc.zoomed(2.0 * PART_PADDING);
    let field =
        |pattern: &str, digits: f32| part_width(font, pattern).max(digit * digits) + padding;
    let dates =
        field("mm", 2.0) + field("dd", 2.0) + field("yyyy", 6.0) + 2.0 * part_width(font, "/");
    let button = doc.node(node).style.font_size + doc.zoomed(2.0 * BUTTON_PADDING);
    (dates.ceil() + button, (line + padding).max(button))
}

#[cfg(test)]
mod tests {
    use super::date_parts;

    fn shown(value: &str) -> String {
        date_parts(Some(value)).map(|part| part.text).concat()
    }

    #[test]
    fn only_a_valid_date_string_is_shown() {
        assert_eq!(shown("2026-12-25"), "12/25/2026");
        assert_eq!(shown("2024-02-29"), "02/29/2024");
        for value in [
            "2026-02-29",
            "2026-13-01",
            "26-01-01",
            "2026-1-1",
            "x",
            "",
            "0000-01-01",
        ] {
            assert_eq!(shown(value), "mm/dd/yyyy", "{value}");
        }
    }
}
