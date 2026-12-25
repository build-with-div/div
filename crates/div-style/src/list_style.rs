//! The `list-style-type` keywords beside `none`, `disc` and the disclosure
//! triangles (CSS Lists 3 section 3.1, CSS Counter Styles 3 section 6).

use crate::{CounterStyle, ListStyleType};

const COUNTERS: [(&str, CounterStyle); 8] = [
    ("decimal", CounterStyle::Decimal),
    ("decimal-leading-zero", CounterStyle::DecimalLeadingZero),
    ("lower-alpha", CounterStyle::LowerAlpha),
    ("lower-latin", CounterStyle::LowerAlpha),
    ("upper-alpha", CounterStyle::UpperAlpha),
    ("upper-latin", CounterStyle::UpperAlpha),
    ("lower-roman", CounterStyle::LowerRoman),
    ("upper-roman", CounterStyle::UpperRoman),
];

pub(crate) fn counter_or_symbol(name: &str) -> Option<ListStyleType> {
    match name {
        "circle" => Some(ListStyleType::Circle),
        "square" => Some(ListStyleType::Square),
        _ => COUNTERS
            .iter()
            .find(|(known, _)| *known == name)
            .map(|(_, style)| ListStyleType::Counter(*style)),
    }
}
