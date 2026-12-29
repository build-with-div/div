//! The computed value of `line-height` when its declaration is a math
//! function.
//!
//! CSS Inline 3, §5.1 gives the property's range and computed values:
//! `normal | <number [0,∞]> | <length-percentage [0,∞]>`, where a number
//! computes to itself (and so inherits as a number), a length to an
//! absolute length, and a percentage to that percentage of the element's
//! computed `font-size`. CSS Values 4, §10.9.1 and §10.12 say how a
//! top-level calculation leaves the math function: NaN is censored to
//! zero, a negative zero to the unsigned zero, and the result, infinities
//! included, is clamped to the range the property allows.
//!
//! Where the specifications leave precision to the implementation, the
//! rules below follow what pinned Chromium 147 reports in
//! `tests/fidelity/fixtures/line-height-math-v1/chromium-linux.json` and
//! `tests/fidelity/fixtures/calc-v1/chromium-windows.json`; each rule names
//! the cases it is inferred from.

use super::{clamp_to_i32, MathCategory, MAX_SIZING_LENGTH};
use crate::LineHeight;
use div_geometry::LayoutUnit;

mod numeric_factor;

/// The computed `line-height` for a math function of `category`, or `None`
/// when such a function is not a valid `line-height`.
///
/// - `font_size` is the element's computed font size in CSS pixels, the
///   basis of a percentage (CSS Inline 3, §5.1: "computed relative to 1em").
/// - `value` evaluates the function to one double: the number, the length
///   in pixels or the percentage. It is called only for those categories.
/// - `pixels_and_percent` splits a length with a percentage into its two
///   single-precision parts. It is called only for that category, and its
///   `None` (a function that cannot be split) is this function's `None`.
///
/// A number stays a [`LineHeight::Number`]; everything else resolves to a
/// [`LineHeight::Length`] in CSS pixels. Every result is non-negative.
pub(super) fn line_height_from_math(
    category: MathCategory,
    font_size: f32,
    value: impl FnOnce() -> f64,
    pixels_and_percent: impl FnOnce() -> Option<(f32, f32)>,
) -> Option<LineHeight> {
    match category {
        MathCategory::Number => Some(LineHeight::Number(number(value()))),
        MathCategory::Length => Some(LineHeight::Length(length(value()))),
        MathCategory::Percent => Some(LineHeight::Length(percentage(value(), font_size))),
        MathCategory::LengthPercent => {
            let (pixels, percent) = pixels_and_percent()?;
            Some(LineHeight::Length(length_and_percentage(
                pixels, percent, font_size,
            )))
        }
        // CSS Values 4, §10.9: a product of dimensions matches no type the
        // property accepts.
        MathCategory::Intermediate => None,
    }
}

/// The largest length the result may have: the computed value pinned
/// Chromium 147 reports for `calc(infinity * 1px)` (`3.35544e+07px`, used
/// height and `1lh` both 33554428 in `line-height-math-v1` and `calc-v1`).
/// CSS Values 4, §10.12 clamps an infinite result to the largest value
/// allowed; this is taken as that largest value for every length result.
const MAX_LENGTH: f32 = MAX_SIZING_LENGTH as f32;

/// A `<number [0,∞]>` (CSS Inline 3, §5.1), kept as a number so that it
/// inherits as one (`calc(1.5)` at 10px: computed `15px`, the 20px child
/// `30px`).
///
/// - NaN and anything not above zero (negative numbers, both zeros) give
///   the unsigned zero (CSS Values 4, §10.9.1 and §10.12; `calc(-2)`,
///   `calc(NaN)`: `0px`).
/// - The number is stored in single precision, so +∞ and any finite value
///   beyond it clamp to the largest float (`calc(infinity)`, `calc(1 / 0)`:
///   computed `3.40282e+38px` for the element and its child).
fn number(value: f64) -> f32 {
    if value > 0.0 {
        numeric_factor::from_calculation(value)
    } else {
        0.0
    }
}

/// A `<length [0,∞]>` in CSS pixels (CSS Inline 3, §5.1), clamped to
/// `[0, MAX_LENGTH]` (CSS Values 4, §10.12) with NaN as zero (§10.9.1).
///
/// The computed value keeps single precision, not layout units:
/// `calc(10px * 1.333)` computes to `13.33px`, though its used height is
/// 13.328125 (`line-height-math-v1`).
fn length(pixels: f64) -> f32 {
    if pixels > 0.0 {
        pixels.min(f64::from(MAX_LENGTH)) as f32
    } else {
        0.0
    }
}

/// The single-precision form of [`length`], for results computed in floats.
fn length_f32(pixels: f32) -> f32 {
    if pixels > 0.0 {
        pixels.min(MAX_LENGTH)
    } else {
        0.0
    }
}

/// A `<percentage [0,∞]>`: that percentage of the font size, computed to a
/// length (CSS Inline 3, §5.1).
///
/// Chromium 147 applies only the whole part of the percentage, truncated
/// toward zero and saturated to a 32-bit integer (NaN as zero): at 14px,
/// `calc(100% / 3)` computes to `4.62px` (33%), `calc(100% + 49.5%)` to
/// `20.86px` (149%) and `calc(142.857%)` to `19.88px` (142%), in `calc-v1`.
/// The product is taken in single precision as `font_size * whole / 100`.
fn percentage(percent: f64, font_size: f32) -> f32 {
    let whole = clamp_to_i32(percent) as f32;
    length_f32(font_size * whole / 100.0)
}

/// A length with a percentage (`calc(10% + 1em)`), resolved against the
/// font size to one length (CSS Inline 3, §5.1).
///
/// Chromium 147 keeps the full percentage here and computes in layout
/// units: the sum `pixels + percent / 100 * font_size`, in single
/// precision, truncated toward zero to a 1/64px multiple. At 14px,
/// `calc(33.3333% + 1px)` computes to `5.65625px` and `calc(10% + 1em)` to
/// `15.3906px` (15.390625), in `calc-v1`. The font size is taken in layout
/// units too, as Div's other path for a length with a percentage in
/// `line-height` does; every font size in the oracles is a multiple of
/// 1/64px, so they cannot show it. NaN gives zero, an infinite part
/// saturates the layout unit, and the result is clamped to
/// `[0, MAX_LENGTH]` (CSS Values 4, §10.9.1 and §10.12).
fn length_and_percentage(pixels: f32, percent: f32, font_size: f32) -> f32 {
    let basis = LayoutUnit::from_f32(font_size).to_f32();
    let sum = pixels + percent / 100.0 * basis;
    length_f32(LayoutUnit::from_f32(sum).to_f32())
}

#[cfg(test)]
mod tests {
    //! The rules above against the specifications and against every
    //! `calc()` case of the two Chromium 147 oracles.
    //!
    //! Each oracle case is a `line-height` text at a font size. Its inputs
    //! to [`line_height_from_math`] are what `math.rs` derives from that
    //! text: the category of the parsed function, the font size, and the
    //! function evaluated by a [`MathResolver`] at that font size with a
    //! 16px root font size (Chromium's default). The case's
    //! `getComputedStyle` text is compared with the result as Chromium
    //! serializes a pixel value (six significant digits), and `lh`, the
    //! computed line height in layout units, with the result truncated to
    //! 1/64px.

    use super::super::{MathFunction, MathResolver};
    use super::*;
    use std::cell::Cell;
    use std::path::Path;

    fn compute(
        category: MathCategory,
        font_size: f32,
        value: f64,
        parts: Option<(f32, f32)>,
    ) -> Option<LineHeight> {
        line_height_from_math(category, font_size, || value, || parts)
    }

    fn px(category: MathCategory, font_size: f32, value: f64) -> f32 {
        match compute(category, font_size, value, None) {
            Some(LineHeight::Length(pixels)) => pixels,
            other => panic!("{category:?} {value}: {other:?}"),
        }
    }

    // CSS Inline 3, §5.1: a number computes to itself.
    #[test]
    fn a_number_stays_a_number() {
        let number = |value| compute(MathCategory::Number, 16.0, value, None);
        assert_eq!(number(1.5), Some(LineHeight::Number(1.5)));
        assert_eq!(
            number(1.25 / 0.875),
            Some(LineHeight::Number((1.25f64 / 0.875) as f32))
        );
        assert_eq!(number(1e-50), Some(LineHeight::Number(0.0)));
    }

    // CSS Values 4, §10.9.1 and §10.12: NaN censors to zero, a signed zero
    // to the unsigned zero, and the range [0, ∞] clamps the rest.
    #[test]
    fn a_number_out_of_range_clamps() {
        for value in [-2.0, -0.0, f64::NAN, f64::NEG_INFINITY, -1e300] {
            let Some(LineHeight::Number(number)) = compute(MathCategory::Number, 16.0, value, None)
            else {
                panic!("{value}");
            };
            assert_eq!(number.to_bits(), 0f32.to_bits(), "{value}");
        }
        for value in [f64::INFINITY, f64::MAX, 1e39] {
            assert_eq!(
                compute(MathCategory::Number, 16.0, value, None),
                Some(LineHeight::Number(f32::MAX)),
                "{value}"
            );
        }
    }

    #[test]
    fn a_length_keeps_single_precision() {
        assert_eq!(px(MathCategory::Length, 16.0, 13.33), 13.33f32);
        assert_eq!(px(MathCategory::Length, 16.0, 0.1), 0.1f32);
        assert_eq!(px(MathCategory::Length, 99.0, 20.0), 20.0);
    }

    #[test]
    fn a_length_out_of_range_clamps() {
        for value in [-10.0, -0.0, f64::NAN, f64::NEG_INFINITY] {
            assert_eq!(
                px(MathCategory::Length, 16.0, value).to_bits(),
                0f32.to_bits(),
                "{value}"
            );
        }
        for value in [f64::INFINITY, f64::MAX, 1e30] {
            assert_eq!(px(MathCategory::Length, 16.0, value), 33_554_428.0);
        }
    }

    #[test]
    fn a_percentage_applies_its_whole_part() {
        assert_eq!(px(MathCategory::Percent, 14.0, 150.0), 21.0);
        assert_eq!(px(MathCategory::Percent, 14.0, 100.0 / 3.0), 4.62f32);
        assert_eq!(px(MathCategory::Percent, 14.0, 149.5), 20.86f32);
        assert_eq!(px(MathCategory::Percent, 13.5, 142.857), 19.17f32);
        assert_eq!(px(MathCategory::Percent, 16.0, 0.9), 0.0);
        for value in [-10.0, -0.4, f64::NAN, f64::NEG_INFINITY] {
            assert_eq!(
                px(MathCategory::Percent, 16.0, value).to_bits(),
                0f32.to_bits()
            );
        }
        assert_eq!(px(MathCategory::Percent, 16.0, f64::INFINITY), 33_554_428.0);
    }

    #[test]
    fn a_length_with_a_percentage_resolves_in_layout_units() {
        let both = |font_size, pixels, percent| {
            compute(
                MathCategory::LengthPercent,
                font_size,
                f64::NAN,
                Some((pixels, percent)),
            )
        };
        let length = |pixels| Some(LineHeight::Length(pixels));
        assert_eq!(both(14.0, 1.0, 100.0f32 / 3.0), length(5.65625));
        assert_eq!(both(14.0, 14.0, 10.0), length(15.390625));
        assert_eq!(both(14.0, 0.5, 110.0), length(15.890625));
        assert_eq!(both(13.5, 2.0, 50.0), length(8.75));
        assert_eq!(both(16.0, -20.0, 50.0), length(0.0));
        assert_eq!(both(16.0, f32::NAN, 50.0), length(0.0));
        assert_eq!(both(16.0, 1.0, f32::NAN), length(0.0));
        assert_eq!(both(16.0, f32::NEG_INFINITY, 50.0), length(0.0));
        assert_eq!(both(16.0, f32::INFINITY, 50.0), length(33_554_428.0));
        assert_eq!(both(16.0, 1.0, f32::INFINITY), length(33_554_428.0));
        assert_eq!(
            compute(MathCategory::LengthPercent, 16.0, 1.0, None),
            None,
            "a function that cannot be split"
        );
    }

    #[test]
    fn a_product_of_dimensions_is_not_a_line_height() {
        assert_eq!(
            compute(MathCategory::Intermediate, 16.0, 1.0, Some((1.0, 1.0))),
            None
        );
    }

    #[test]
    fn only_the_needed_evaluation_runs() {
        let categories = [
            MathCategory::Number,
            MathCategory::Length,
            MathCategory::Percent,
            MathCategory::LengthPercent,
            MathCategory::Intermediate,
        ];
        for category in categories {
            let (values, splits) = (Cell::new(0), Cell::new(0));
            line_height_from_math(
                category,
                16.0,
                || {
                    values.set(values.get() + 1);
                    1.0
                },
                || {
                    splits.set(splits.get() + 1);
                    Some((1.0, 1.0))
                },
            );
            let split = category == MathCategory::LengthPercent;
            let valued = !split && category != MathCategory::Intermediate;
            assert_eq!(values.get(), usize::from(valued), "{category:?}");
            assert_eq!(splits.get(), usize::from(split), "{category:?}");
        }
    }

    #[test]
    fn serialization_matches_chromium_text() {
        for (value, text) in [
            (0.0, "0px"),
            (15.0, "15px"),
            (13.33f32 as f64, "13.33px"),
            (15.390625, "15.3906px"),
            (2.0 + 1.0 / 3.0, "2.33333px"),
            (33_554_428.0, "3.35544e+07px"),
            (f32::MAX as f64, "3.40282e+38px"),
            (0.000_012_5, "1.25e-05px"),
            (123_456.4, "123456px"),
            (999_999.7, "1e+06px"),
        ] {
            assert_eq!(css_px(value), text);
        }
    }

    // ---- The Chromium oracles ----

    /// A JSON value, enough of it to read the oracle fixtures.
    #[derive(Debug)]
    enum Json {
        /// `true`, `false` or `null`, which the tests never read.
        Keyword,
        Number(f64),
        Text(String),
        List(Vec<Json>),
        Object(Vec<(String, Json)>),
    }

    impl Json {
        fn get(&self, key: &str) -> &Json {
            match self {
                Json::Object(fields) => fields
                    .iter()
                    .find(|(name, _)| name == key)
                    .map(|(_, value)| value)
                    .unwrap_or_else(|| panic!("no {key}")),
                _ => panic!("{key} of a non-object"),
            }
        }

        fn text(&self) -> &str {
            match self {
                Json::Text(text) => text,
                other => panic!("not text: {other:?}"),
            }
        }

        fn number(&self) -> f64 {
            match self {
                Json::Number(number) => *number,
                other => panic!("not a number: {other:?}"),
            }
        }

        fn list(&self) -> &[Json] {
            match self {
                Json::List(items) => items,
                other => panic!("not a list: {other:?}"),
            }
        }
    }

    /// A strict reader of one JSON document.
    struct Reader<'a> {
        bytes: &'a [u8],
        at: usize,
    }

    impl Reader<'_> {
        fn skip_space(&mut self) {
            while self
                .bytes
                .get(self.at)
                .is_some_and(|byte| byte.is_ascii_whitespace())
            {
                self.at += 1;
            }
        }

        fn expect(&mut self, byte: u8) {
            self.skip_space();
            assert_eq!(self.bytes.get(self.at), Some(&byte), "at {}", self.at);
            self.at += 1;
        }

        fn eat(&mut self, byte: u8) -> bool {
            self.skip_space();
            let found = self.bytes.get(self.at) == Some(&byte);
            if found {
                self.at += 1;
            }
            found
        }

        fn keyword(&mut self, word: &str) -> Json {
            assert!(self.bytes[self.at..].starts_with(word.as_bytes()));
            self.at += word.len();
            Json::Keyword
        }

        fn value(&mut self) -> Json {
            self.skip_space();
            match self.bytes.get(self.at) {
                Some(b'{') => {
                    self.at += 1;
                    let mut fields = Vec::new();
                    if !self.eat(b'}') {
                        loop {
                            self.skip_space();
                            let name = self.string();
                            self.expect(b':');
                            fields.push((name, self.value()));
                            if !self.eat(b',') {
                                self.expect(b'}');
                                break;
                            }
                        }
                    }
                    Json::Object(fields)
                }
                Some(b'[') => {
                    self.at += 1;
                    let mut items = Vec::new();
                    if !self.eat(b']') {
                        loop {
                            items.push(self.value());
                            if !self.eat(b',') {
                                self.expect(b']');
                                break;
                            }
                        }
                    }
                    Json::List(items)
                }
                Some(b'"') => Json::Text(self.string()),
                Some(b't') => self.keyword("true"),
                Some(b'f') => self.keyword("false"),
                Some(b'n') => self.keyword("null"),
                _ => {
                    let start = self.at;
                    while self
                        .bytes
                        .get(self.at)
                        .is_some_and(|byte| b"+-.0123456789eE".contains(byte))
                    {
                        self.at += 1;
                    }
                    let text = std::str::from_utf8(&self.bytes[start..self.at]).unwrap();
                    Json::Number(text.parse().unwrap_or_else(|_| panic!("number at {start}")))
                }
            }
        }

        fn string(&mut self) -> String {
            assert_eq!(self.bytes[self.at], b'"');
            self.at += 1;
            let mut out = Vec::new();
            loop {
                let byte = self.bytes[self.at];
                self.at += 1;
                match byte {
                    b'"' => break,
                    b'\\' => {
                        let escape = self.bytes[self.at];
                        self.at += 1;
                        let decoded = match escape {
                            b'n' => '\n',
                            b't' => '\t',
                            b'r' => '\r',
                            b'b' => '\u{8}',
                            b'f' => '\u{c}',
                            b'u' => {
                                let hex =
                                    std::str::from_utf8(&self.bytes[self.at..self.at + 4]).unwrap();
                                self.at += 4;
                                char::from_u32(u32::from_str_radix(hex, 16).unwrap())
                                    .unwrap_or(char::REPLACEMENT_CHARACTER)
                            }
                            other => char::from(other),
                        };
                        let mut buffer = [0; 4];
                        out.extend_from_slice(decoded.encode_utf8(&mut buffer).as_bytes());
                    }
                    other => out.push(other),
                }
            }
            String::from_utf8(out).unwrap()
        }
    }

    /// Reads a fixture under `tests/fidelity/fixtures/` of the workspace.
    fn oracle(name: &str) -> Json {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fidelity/fixtures")
            .join(name);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let mut reader = Reader {
            bytes: text.as_bytes(),
            at: 0,
        };
        let value = reader.value();
        reader.skip_space();
        assert_eq!(reader.at, text.len(), "trailing text in {name}");
        assert_eq!(value.get("chromium").text(), "147.0.7727.50");
        value
    }

    /// A pixel value as `getComputedStyle` writes it: six significant
    /// digits, trailing zeros dropped, and an exponent below 1e-4 or from
    /// 1e6 on (as C's `%g`).
    fn css_px(value: f64) -> String {
        fn trim(text: &str) -> &str {
            if text.contains('.') {
                text.trim_end_matches('0').trim_end_matches('.')
            } else {
                text
            }
        }
        if value == 0.0 {
            return "0px".to_string();
        }
        let scientific = format!("{value:.5e}");
        let (mantissa, exponent) = scientific.split_once('e').unwrap();
        let exponent: i32 = exponent.parse().unwrap();
        let text = if (-4..6).contains(&exponent) {
            let decimals = (5 - exponent) as usize;
            trim(&format!("{value:.decimals$}")).to_string()
        } else {
            let sign = if exponent < 0 { '-' } else { '+' };
            format!("{}e{sign}{:02}", trim(mantissa), exponent.abs())
        };
        format!("{text}px")
    }

    /// The math functions other than `calc()`, which Div's parser rejects
    /// and which are outside this slice.
    const OTHER_FUNCTIONS: [&str; 6] = ["min(", "max(", "clamp(", "round(", "abs(", "sign("];

    /// One oracle case, mapped to this function's inputs and checked.
    /// Returns whether Chromium kept the declaration.
    fn check_case(case: &Json, child: bool) -> bool {
        let text = case.get("line_height").text();
        let font_size = case.get("font_size").number() as f32;
        let label = format!("{text} at {font_size}px");
        let function = MathFunction::parse(text);
        let resolver = MathResolver {
            font_size,
            root_font_size: 16.0,
            viewport: (400.0, 300.0),
            ch: font_size * 0.5,
            ex: font_size * 0.5,
            lh: font_size * 1.2,
        };
        let result = function
            .as_ref()
            .and_then(|function| function.line_height(&resolver));
        if case.get("declared").text().is_empty() {
            assert_eq!(result, None, "{label}: Chromium dropped it");
            return false;
        }
        let function = function.unwrap_or_else(|| panic!("{label}: Chromium kept it"));
        let computed = case.get("computed").text();
        match result {
            // Chromium's resolved value of a number is the number times
            // the font size, kept within the float range.
            Some(LineHeight::Number(number)) => {
                let resolved = |size: f32| f64::from((number * size).min(f32::MAX));
                assert_eq!(css_px(resolved(font_size)), computed, "{label}");
                if child {
                    // It inherits as a number: the child at 2em multiplies
                    // it by its own font size.
                    let inherited = case.get("child_computed").text();
                    assert_eq!(css_px(resolved(2.0 * font_size)), inherited, "{label}");
                }
            }
            Some(LineHeight::Length(pixels)) => {
                assert_eq!(css_px(f64::from(pixels)), computed, "{label}");
                let lh = LayoutUnit::from_f32(pixels).to_f32();
                assert_eq!(f64::from(lh), case.get("lh").number(), "{label}");
                if child {
                    // A length inherits as that length.
                    assert_eq!(case.get("child_computed").text(), computed, "{label}");
                }
            }
            other => panic!("{label}: {other:?} from {:?}", function.category()),
        }
        true
    }

    /// `line-height-math-v1`: every `calc()` case except `calc(1ex * 3)`.
    /// Its `ex` is DejaVu Sans's x-height, which reaches this function only
    /// as a length already resolved from the selected font; the resolver
    /// here has no font.
    #[test]
    fn line_height_math_oracle_calc_cases() {
        let fixture = oracle("line-height-math-v1/chromium-linux.json");
        let (mut kept, mut dropped) = (0, 0);
        for case in fixture.get("results").list() {
            let text = case.get("line_height").text();
            let calc_only = text.to_ascii_lowercase().starts_with("calc(")
                && !OTHER_FUNCTIONS.iter().any(|name| text.contains(name));
            let font_metrics = MathFunction::parse(text)
                .is_some_and(|function| function.depends_on_font_metrics());
            if !calc_only || font_metrics {
                continue;
            }
            if check_case(case, true) {
                kept += 1;
            } else {
                dropped += 1;
            }
        }
        // 5 font sizes; per size 34 calc() values without `ex`, one of
        // them (`calc(1em + 1.5)`) dropped.
        assert_eq!((kept, dropped), (165, 5));
    }

    /// `calc-v1`: every case written with `calc()` (Windows, Arial). None
    /// uses a font-metric unit.
    #[test]
    fn calc_oracle_cases() {
        let fixture = oracle("calc-v1/chromium-windows.json");
        let (mut kept, mut dropped) = (0, 0);
        for case in fixture.get("cases").list() {
            let text = case.get("line_height").text();
            if !text.to_ascii_lowercase().starts_with("calc(") {
                continue;
            }
            if check_case(case, false) {
                kept += 1;
            } else {
                dropped += 1;
            }
        }
        assert_eq!((kept, dropped), (248, 48));
    }
}
