//! The text a 2D canvas context's text attributes read back.
//!
//! The `letterSpacing`, `wordSpacing` and `font` getters of
//! `CanvasTextDrawingStyles` return the serialized form of the current value
//! (HTML, "The canvas element", `CanvasTextDrawingStyles`). That text is made
//! of three pieces, one function each:
//!
//! - [`spacing_unit_text`]: the canonical name of a `<length>` unit (CSS
//!   Values 4, section 6; CSSOM, section 6.7.2, `<length>`);
//! - [`number_text`]: a number with six significant digits, as the Chrome 147
//!   recordings in `tests/fidelity/fixtures/canvas-css-text-v1` show it;
//! - [`quoted_string`]: a family name as a CSS string (CSSOM, section 2.1,
//!   "serialize a string").

use super::SpacingUnit;

/// The canonical text of a `<length>` unit the spacing setters accepted.
///
/// CSSOM, section 6.7.2 (`<length>`) writes the unit "in its canonical form
/// as defined in its respective specification"; CSS Values 4, section 5.3
/// makes unit identifiers ASCII case-insensitive, so the setter's spelling
/// is not kept. Every unit is written in lower case: the
/// `canvas-css-text-v1` recordings read back `1q` for `1Q`, and `1px`,
/// `1em`, `1vmin` and so on for every upper-case and capitalised spelling.
/// A unit the canvas cannot resolve (CSS Values 4, sections 6.1.1 and
/// 6.1.2: line-height, viewport and container units) already holds its
/// lower-case name and is written as it is (recorded for `lh`, `rlh`, `vw`,
/// `vh`, `vmin` and `vmax`).
pub(super) fn spacing_unit_text(unit: SpacingUnit) -> &'static str {
    match unit {
        SpacingUnit::Px => "px",
        SpacingUnit::Em => "em",
        SpacingUnit::Rem => "rem",
        SpacingUnit::Ex => "ex",
        SpacingUnit::Rex => "rex",
        SpacingUnit::Ch => "ch",
        SpacingUnit::Rch => "rch",
        SpacingUnit::Ic => "ic",
        SpacingUnit::Ric => "ric",
        SpacingUnit::Cap => "cap",
        SpacingUnit::Rcap => "rcap",
        SpacingUnit::Cm => "cm",
        SpacingUnit::Mm => "mm",
        // CSS Values 4, section 6.2 names the unit `Q`; the recordings
        // write it `q`.
        SpacingUnit::Q => "q",
        SpacingUnit::In => "in",
        SpacingUnit::Pt => "pt",
        SpacingUnit::Pc => "pc",
        SpacingUnit::Unresolved(name) => name,
    }
}

/// How many significant digits a number keeps: `1.23456789` reads back as
/// `1.23457` and `33.3333333` as `33.3333` (`canvas-css-text-v1`).
const SIGNIFICANT_DIGITS: usize = 6;

/// The smallest decimal exponent written in plain notation. The recordings
/// write `0.000001` (a value of about 1e-6) in plain notation and `1e-7` as
/// `1.00000e-7`, so this bound comes from those two values; no recording
/// covers values in between.
const MIN_PLAIN_EXPONENT: i32 = -6;

/// A number as the canvas getters write it.
///
/// CSSOM, section 6.7.2 (`<number>`) asks for the shortest form with at most
/// six decimals and no exponent; Chrome 147 differs, and its recordings
/// (`canvas-css-text-v1`, `letter_spacing`, `word_spacing` and `font`)
/// decide every rule here but the last:
///
/// - the exact value of the `f32` is rounded to six significant digits
///   (`0.1234565` is stored as `0.12345650047…` and reads back `0.123457`);
/// - zero of either sign is `0` (`-0px` reads back `0px`), and a negative
///   number starts with `-` (`-1.5px`), as CSSOM's `<number>` says;
/// - when the rounded number's decimal exponent is from
///   [`MIN_PLAIN_EXPONENT`] to five, it is written in plain notation without
///   trailing zeros or a trailing decimal point (`100000`, `0.5`,
///   `0.000001`);
/// - otherwise it is written as one digit, a point, five more digits with
///   their trailing zeros, `e`, the exponent's sign and its digits without
///   leading zeros (`1.23457e+6`, `1.00000e-7`, `1.00000e+21`);
/// - a non-finite value is written as a bare keyword: `infinity`,
///   `-infinity` or `NaN`. No recording covers this case (the setters
///   reject these keywords), so the bare keyword is this function's choice;
///   only the keywords' spelling comes from CSS Values 4, section 10.13,
///   which writes them inside a math function such as
///   `calc(infinity * 1px)`.
pub(super) fn number_text(value: f32) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        return if value > 0.0 { "infinity" } else { "-infinity" }.to_owned();
    }
    if value == 0.0 {
        return "0".to_owned();
    }
    let (digits, exponent) = rounded_digits(value.abs());
    let mut out = String::with_capacity(16);
    if value < 0.0 {
        out.push('-');
    }
    if (MIN_PLAIN_EXPONENT..SIGNIFICANT_DIGITS as i32).contains(&exponent) {
        write_plain(&mut out, &digits, exponent);
    } else {
        write_exponent(&mut out, &digits, exponent);
    }
    out
}

/// The six significant decimal digits of a finite, positive `value`, and
/// the decimal exponent of the first one (`value ≈ d.ddddd × 10^exponent`).
///
/// The exact decimal expansion of the `f32` is rounded to nearest. A value
/// exactly halfway between two six-digit numbers rounds to the larger one,
/// the tie rule of ECMAScript's `Number.prototype.toPrecision`; no
/// recording has an exact tie.
fn rounded_digits(value: f32) -> ([u8; SIGNIFICANT_DIGITS], i32) {
    let (all, point) = exact_decimal(value);
    // `all` has no leading zero: its first digit has the place value
    // 10^(point - 1).
    let mut exponent = point - 1;
    let mut digits = [0u8; SIGNIFICANT_DIGITS];
    for (slot, digit) in digits.iter_mut().zip(&all) {
        *slot = *digit;
    }
    if all.get(SIGNIFICANT_DIGITS).is_some_and(|next| *next >= 5) {
        // Add one at the sixth digit and carry; past the first digit the
        // number becomes 100000 with the next exponent.
        let mut carry = true;
        for digit in digits.iter_mut().rev() {
            if *digit == 9 {
                *digit = 0;
            } else {
                *digit += 1;
                carry = false;
                break;
            }
        }
        if carry {
            digits[0] = 1;
            exponent += 1;
        }
    }
    (digits, exponent)
}

/// The exact decimal digits of a finite, positive `value`, most significant
/// first and without leading zeros, and the position of the decimal point:
/// the number of digits before it, which is negative or zero for a value
/// below one. Zeros at the low end are left out; the point still counts
/// them.
///
/// An `f32` is `m × 2^e` with an integer `m < 2^24` (IEEE 754 binary32).
/// For `e ≥ 0` the value is the integer `m × 2^e`; for `e < 0` it is
/// `m × 5^-e / 10^-e`, so its digits are those of the integer `m × 5^-e`
/// with the point `-e` places from the right. Either integer has at most
/// 112 digits.
fn exact_decimal(value: f32) -> (Vec<u8>, i32) {
    let bits = value.to_bits();
    let biased = ((bits >> 23) & 0xff) as i32;
    let fraction = bits & 0x7f_ffff;
    let (mantissa, binary_exponent) = if biased == 0 {
        (fraction, -149)
    } else {
        (fraction | 0x80_0000, biased - 150)
    };
    // Little-endian decimal digits of the integer.
    let mut digits: Vec<u8> = Vec::with_capacity(120);
    let mut rest = mantissa;
    while rest > 0 {
        digits.push((rest % 10) as u8);
        rest /= 10;
    }
    let (factor, times) = if binary_exponent >= 0 {
        (2, binary_exponent)
    } else {
        (5, -binary_exponent)
    };
    for _ in 0..times {
        let mut carry = 0u8;
        for digit in digits.iter_mut() {
            let product = *digit * factor + carry;
            *digit = product % 10;
            carry = product / 10;
        }
        if carry > 0 {
            digits.push(carry);
        }
    }
    let scale = if binary_exponent >= 0 { 0 } else { times };
    let point = digits.len() as i32 - scale;
    // Drop the zeros at the low end; they carry no digit after the point.
    let low_zeros = digits.iter().take_while(|d| **d == 0).count();
    digits.drain(..low_zeros);
    digits.reverse();
    (digits, point)
}

/// `digits × 10^(exponent - 5)` in plain notation, for
/// `MIN_PLAIN_EXPONENT ≤ exponent < 6`, without trailing zeros after the
/// point or a trailing point.
fn write_plain(out: &mut String, digits: &[u8; SIGNIFICANT_DIGITS], exponent: i32) {
    let used = SIGNIFICANT_DIGITS - digits.iter().rev().take_while(|d| **d == 0).count();
    if exponent < 0 {
        out.push_str("0.");
        for _ in 0..(-exponent - 1) {
            out.push('0');
        }
        push_digits(out, &digits[..used]);
        return;
    }
    let whole = exponent as usize + 1;
    push_digits(out, &digits[..whole]);
    if used > whole {
        out.push('.');
        push_digits(out, &digits[whole..used]);
    }
}

/// `d.ddddde±x`: every one of the six digits, then the exponent with its
/// sign and no leading zeros.
fn write_exponent(out: &mut String, digits: &[u8; SIGNIFICANT_DIGITS], exponent: i32) {
    push_digits(out, &digits[..1]);
    out.push('.');
    push_digits(out, &digits[1..]);
    out.push('e');
    out.push(if exponent < 0 { '-' } else { '+' });
    out.push_str(&exponent.unsigned_abs().to_string());
}

fn push_digits(out: &mut String, digits: &[u8]) {
    out.extend(digits.iter().map(|d| char::from(b'0' + d)));
}

/// `value` as a CSS string: CSSOM, section 2.1, "serialize a string".
///
/// The result is `value` between double quotes, where:
///
/// - NULL (U+0000) becomes U+FFFD REPLACEMENT CHARACTER;
/// - U+0001 to U+001F and U+007F are "escaped as code point": a backslash,
///   the code point in the fewest lower-case hexadecimal digits, and one
///   space (the recordings read back `"My\f ont"` for the family
///   `My\Font`, whose `\F` is U+000F, and `"My\1 Font"`);
/// - `"` and `\` are escaped with a backslash (`"My\"Font"`, `"My\\Font"`);
/// - every other character, including `'` and non-ASCII letters and emoji,
///   is written as it is (`"My'Font"`, `"Ñandú Sans"`).
pub(super) fn quoted_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '\0' => out.push('\u{fffd}'),
            '\u{1}'..='\u{1f}' | '\u{7f}' => {
                out.push_str(&format!("\\{:x} ", u32::from(c)));
            }
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::super::Spacing;
    use super::*;
    use serde_json::Value;
    use std::path::Path;

    /// The `canvas-css-text-v1` recording for `platform`.
    fn css_text_oracle(platform: &str) -> Value {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../../tests/fidelity/fixtures/canvas-css-text-v1/chromium-{platform}.json"
        ));
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        serde_json::from_str(&text).expect("parse the canvas-css-text-v1 recording")
    }

    fn records<'a>(oracle: &'a Value, key: &str) -> &'a [Value] {
        oracle[key].as_array().expect("an array of records")
    }

    fn text<'a>(record: &'a Value, key: &str) -> &'a str {
        record[key].as_str().expect("a string field")
    }

    #[test]
    fn units_are_written_in_lower_case() {
        let cases = [
            (SpacingUnit::Px, "px"),
            (SpacingUnit::Em, "em"),
            (SpacingUnit::Rem, "rem"),
            (SpacingUnit::Ex, "ex"),
            (SpacingUnit::Rex, "rex"),
            (SpacingUnit::Ch, "ch"),
            (SpacingUnit::Rch, "rch"),
            (SpacingUnit::Ic, "ic"),
            (SpacingUnit::Ric, "ric"),
            (SpacingUnit::Cap, "cap"),
            (SpacingUnit::Rcap, "rcap"),
            (SpacingUnit::Cm, "cm"),
            (SpacingUnit::Mm, "mm"),
            (SpacingUnit::Q, "q"),
            (SpacingUnit::In, "in"),
            (SpacingUnit::Pt, "pt"),
            (SpacingUnit::Pc, "pc"),
            (SpacingUnit::Unresolved("vmin"), "vmin"),
            (SpacingUnit::Unresolved("rlh"), "rlh"),
        ];
        for (unit, expected) in cases {
            assert_eq!(spacing_unit_text(unit), expected, "{unit:?}");
        }
    }

    #[test]
    fn numbers_keep_six_significant_digits() {
        // `canvas-css-text-v1`, `letter_spacing` and `font`.
        assert_eq!(number_text(1.0), "1");
        assert_eq!(number_text(0.5), "0.5");
        assert_eq!(number_text(1.234_567_9), "1.23457");
        assert_eq!(number_text(33.333_333), "33.3333");
        assert_eq!(number_text(0.123_456_5), "0.123457");
        assert_eq!(number_text(100_000.0), "100000");
        assert_eq!(number_text(-1.5), "-1.5");
        assert_eq!(number_text(0.1), "0.1");
        assert_eq!(number_text(0.001), "0.001");
        assert_eq!(number_text(0.0001), "0.0001");
        assert_eq!(number_text(0.000_001), "0.000001");
        assert_eq!(number_text(12.345_678), "12.3457");
        assert_eq!(number_text(10.333), "10.333");
        assert_eq!(number_text(96.0 / 101.6), "0.944882");
    }

    #[test]
    fn zero_has_no_sign() {
        assert_eq!(number_text(0.0), "0");
        assert_eq!(number_text(-0.0), "0");
    }

    #[test]
    fn numbers_beyond_plain_notation_use_an_exponent() {
        // `canvas-css-text-v1`, `letter_spacing`.
        assert_eq!(number_text(123_456_789.0), "1.23457e+8");
        assert_eq!(number_text(1_234_567.0), "1.23457e+6");
        assert_eq!(number_text(1e-7), "1.00000e-7");
        assert_eq!(number_text(1e21), "1.00000e+21");
        // The same form for a negative number and a rounding carry.
        assert_eq!(number_text(-1_234_567.0), "-1.23457e+6");
        assert_eq!(number_text(9_999_999.0), "1.00000e+7");
        assert_eq!(number_text(1.5e-7), "1.50000e-7");
    }

    #[test]
    fn rounding_carries_into_the_next_digit() {
        assert_eq!(number_text(9.999_999), "10");
        assert_eq!(number_text(0.199_999_9), "0.2");
        assert_eq!(number_text(99_999.95), "100000");
    }

    #[test]
    fn extreme_floats_are_exact() {
        // The smallest subnormal is 2^-149 = 1.40129846…e-45.
        assert_eq!(number_text(f32::from_bits(1)), "1.40130e-45");
        assert_eq!(number_text(-f32::from_bits(1)), "-1.40130e-45");
        // The largest finite value is 3.40282347…e38.
        assert_eq!(number_text(f32::MAX), "3.40282e+38");
        assert_eq!(number_text(f32::MIN_POSITIVE), "1.17549e-38");
    }

    #[test]
    fn non_finite_numbers_are_keywords() {
        assert_eq!(number_text(f32::INFINITY), "infinity");
        assert_eq!(number_text(f32::NEG_INFINITY), "-infinity");
        assert_eq!(number_text(f32::NAN), "NaN");
    }

    #[test]
    fn exact_decimal_expansion() {
        assert_eq!(exact_decimal(1.0), (vec![1], 1));
        assert_eq!(exact_decimal(0.5), (vec![5], 0));
        assert_eq!(exact_decimal(0.0625), (vec![6, 2, 5], -1));
        assert_eq!(exact_decimal(1024.0), (vec![1, 0, 2, 4], 4));
        // 0.1f32 is 0.100000001490116119384765625.
        let (digits, point) = exact_decimal(0.1);
        assert_eq!(point, 0);
        let text: String = digits.iter().map(|d| char::from(b'0' + d)).collect();
        assert_eq!(text, "100000001490116119384765625");
    }

    #[test]
    fn strings_escape_quotes_backslashes_and_controls() {
        assert_eq!(quoted_string("My Font"), "\"My Font\"");
        assert_eq!(quoted_string("My\"Font"), "\"My\\\"Font\"");
        assert_eq!(quoted_string("My\\Font"), "\"My\\\\Font\"");
        assert_eq!(quoted_string("My'Font"), "\"My'Font\"");
        assert_eq!(quoted_string("My\u{f}ont"), "\"My\\f ont\"");
        assert_eq!(quoted_string("My\u{1}Font"), "\"My\\1 Font\"");
        assert_eq!(quoted_string("\u{1f}\u{7f}"), "\"\\1f \\7f \"");
        assert_eq!(quoted_string("a\0b"), "\"a\u{fffd}b\"");
        assert_eq!(quoted_string("Ñandú Sans"), "\"Ñandú Sans\"");
        assert_eq!(quoted_string("\u{80}\u{a0}😀"), "\"\u{80}\u{a0}😀\"");
        assert_eq!(quoted_string(""), "\"\"");
    }

    /// Every `letterSpacing` and `wordSpacing` record: the sentinel `3px`,
    /// then the value, then the getter's text. The parser is `text.rs`'s;
    /// the text it stores is this file's number and unit.
    #[test]
    fn spacing_read_back_matches_chrome() {
        for platform in ["linux", "windows"] {
            let oracle = css_text_oracle(platform);
            for key in ["letter_spacing", "word_spacing"] {
                let list = records(&oracle, key);
                assert_eq!(list.len(), 423, "{platform} {key}");
                for record in list {
                    let mut spacing = Spacing::default();
                    spacing.set("3px");
                    spacing.set(text(record, "set"));
                    assert_eq!(
                        spacing.parsed,
                        text(record, "get"),
                        "{platform} {key} {:?}",
                        text(record, "set")
                    );
                }
            }
        }
    }

    /// Decodes one CSS string token (CSS Syntax 3, "consume a string token"
    /// and "consume an escaped code point") written by Chrome, quotes
    /// included.
    fn decode_css_string(token: &str) -> String {
        let inner = &token[1..token.len() - 1];
        let mut out = String::new();
        let mut chars = inner.chars().peekable();
        while let Some(c) = chars.next() {
            if c != '\\' {
                out.push(c);
                continue;
            }
            let mut hex = String::new();
            while hex.len() < 6 && chars.peek().is_some_and(char::is_ascii_hexdigit) {
                hex.push(chars.next().unwrap());
            }
            if hex.is_empty() {
                out.push(chars.next().expect("an escaped character"));
                continue;
            }
            if chars.peek() == Some(&' ') {
                chars.next();
            }
            let code = u32::from_str_radix(&hex, 16).unwrap();
            out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
        }
        out
    }

    /// The double-quoted string tokens in a `font` getter's text.
    fn quoted_tokens(font: &str) -> Vec<&str> {
        let mut tokens = Vec::new();
        let mut start = None;
        let mut escaped = false;
        for (i, c) in font.char_indices() {
            match (start, c) {
                (None, '"') => start = Some(i),
                (Some(_), _) if escaped => escaped = false,
                (Some(_), '\\') => escaped = true,
                (Some(s), '"') => {
                    tokens.push(&font[s..=i]);
                    start = None;
                }
                _ => {}
            }
        }
        assert_eq!(start, None, "an unterminated string in {font:?}");
        tokens
    }

    /// Every quoted family name Chrome wrote in a `font` record is what this
    /// file writes for the name it decodes to.
    #[test]
    fn family_strings_match_chrome() {
        let mut checked = 0;
        for platform in ["linux", "windows"] {
            let oracle = css_text_oracle(platform);
            for record in records(&oracle, "font") {
                for token in quoted_tokens(text(record, "get")) {
                    assert_eq!(
                        quoted_string(&decode_css_string(token)),
                        token,
                        "{platform}"
                    );
                    checked += 1;
                }
            }
        }
        // Both recordings quote family names (`"My Font"`, `"serif"`,
        // `"My\"Font"`, `"My\f ont"`, ...).
        assert!(checked > 100, "{checked} quoted names");
    }

    /// The font sizes the `font` getter writes, checked against the sizes
    /// this file can reproduce without the font machinery: the records
    /// whose size is given in `px` and in an absolute unit.
    #[test]
    fn font_sizes_match_chrome() {
        let cases: [(&str, f32); 7] = [
            ("13.33333px serif", 13.333_33),
            ("1e-3px serif", 1e-3),
            ("0.0001px serif", 0.0001),
            ("12.345678px serif", 12.345_678),
            ("13.3333333333px serif", 13.333_333),
            ("1e3px serif", 1000.0),
            ("12PX serif", 12.0),
        ];
        for platform in ["linux", "windows"] {
            let oracle = css_text_oracle(platform);
            let list = records(&oracle, "font");
            for (set, size) in cases {
                let record = list
                    .iter()
                    .find(|r| text(r, "set") == set)
                    .unwrap_or_else(|| panic!("{platform}: no record for {set:?}"));
                let expected = text(record, "get");
                let written = expected.strip_suffix("px serif").expect("a px size");
                assert_eq!(number_text(size), written, "{platform} {set:?}");
            }
        }
    }
}
