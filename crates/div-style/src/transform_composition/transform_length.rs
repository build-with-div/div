//! Used values, interpolation and addition of translate lengths.
//!
//! A translate length is a `<length-percentage>` (CSS Values 4, §5.6): a
//! plain length, a plain percentage, or a `calc()` that mixes the two. The
//! parent module reduces each one to [`TransformLengthCoefficients`]: a px
//! part, a percentage part and a [`TransformLengthKind`]. This module gives
//! such a length its used value against a reference size, interpolates two
//! of them for transitions and animations, and adds two of them for added
//! and accumulated transform lists.
//!
//! The kind of a length is kept through interpolation and addition because
//! it selects the float arithmetic of [`resolve`]: Chrome 147 resolves a pure
//! percentage and a `calc()` holding the same percentage to different `f32`
//! values (the parent's baseline unit test records the bits).

use super::{TransformLengthCoefficients, TransformLengthKind};

/// The used value of `length`, in CSS px, against a reference size of
/// `reference` px.
///
/// - A plain length is its px value.
/// - A percentage refers to the size of the reference box along the axis of
///   the length (CSS Transforms 1, §6 and §9; CSS Values 4, §5.6). It is
///   evaluated as `reference × percentage`, then divided by 100. Where that
///   product is not finite (references above about 3.4e36 px), it divides
///   by 100 first, so only a result that is itself out of range clamps.
/// - A `calc()` mix adds its px part to its percentage of the reference
///   (CSS Values 4, §5.6 and §10). Its percentage is divided by 100 first,
///   then multiplied by the reference, then added to the px part.
///
/// Both orders are evaluated in `f32`. The specifications define the value,
/// not the float order; the order is the one that reproduces the bits in the
/// parent's baseline unit test (`calc(29% + 1px)` against 5 px is
/// `0x401CCCCC`, and `29%` differs from `calc(29% + 0px)`), and it agrees
/// with every reading of the `translate-blend-v1` Chrome 147 oracle.
///
/// The result is censored as a top-level calculation (CSS Values 4,
/// §10.9.1 and §10.12): NaN becomes 0, an infinity is clamped to the
/// largest finite `f32` of its sign, and a negative zero becomes zero, so
/// the result is finite for every input.
pub(super) fn resolve(length: TransformLengthCoefficients, reference: f32) -> f32 {
    let value = match length.kind {
        TransformLengthKind::Fixed => length.pixels,
        TransformLengthKind::Percent => percentage_of(length.percent, reference),
        TransformLengthKind::Calculated => length.pixels + length.percent / 100.0 * reference,
    };
    censor(value)
}

/// The length at `progress` between `from` (progress 0) and `to` (progress
/// 1), for interpolating a translate length (CSS Transforms 1, §11 and §12;
/// CSS Transforms 2, §14; CSS Values 4, §3).
///
/// - At progress exactly 0 the result is `from` and at exactly 1 it is `to`,
///   each with its own kind (CSS Values 4, §3: p = 0 produces VA and p = 1
///   produces VB; the brief and the parent's baseline test). This rule comes
///   before the rules below. Chrome's serialisation shows a px endpoint of a
///   mixed blend as `calc(0% + Xpx)` and a zero endpoint as `0%`, where this
///   returns the endpoint unchanged; the oracle shows no difference in used
///   value.
/// - Two lengths of the same kind interpolate their parts as numbers and
///   keep that kind (CSS Values 4, §5.6.1).
/// - Lengths of different kinds become `calc()` expressions whose px and
///   percentage parts interpolate separately; the result is `Calculated`
///   even where one of its parts comes out zero (CSS Values 4, §5.6.1, and
///   the parent's baseline unit test).
/// - Between the endpoints, a plain zero (`0px` or `0%`) commits to no unit:
///   it takes the kind of the other endpoint, so `0px` to `29%` interpolates
///   as percentages (the parent's baseline unit test; the oracle's `0px` to
///   `100%` blend serialises as pure percentages between its endpoints).
///
/// Progress may lie outside 0..1 (extrapolation, CSS Values 4, §3). Each
/// part uses the parent's `f32` interpolation helper.
pub(super) fn interpolate(
    from: TransformLengthCoefficients,
    to: TransformLengthCoefficients,
    progress: f64,
) -> TransformLengthCoefficients {
    if progress == 0.0 {
        return from;
    }
    if progress == 1.0 {
        return to;
    }
    let kind = common_kind(from, to);
    let (from_pixels, from_percent) = parts(from);
    let (to_pixels, to_percent) = parts(to);
    let pixels = super::blend_float(from_pixels, to_pixels, progress);
    let percent = super::blend_float(from_percent, to_percent, progress);
    with_kind(pixels, percent, kind)
}

/// The sum of two lengths, for added and accumulated transform lists (CSS
/// Transforms 2, §15) under `animation-composition: add` and `accumulate`
/// (Web Animations 1, §5.4.4). `a` is the underlying value and `b` the
/// effect value.
///
/// The px parts and the percentage parts add separately (CSS Values 4,
/// §5.6.1: addition is defined like interpolation, adding each component).
/// The kind of the sum follows from the summed parts, not from the kinds of
/// `a` and `b` (CSS Values 4, §5.6.1, computed value of a mix):
///
/// - a zero percentage part gives a plain length;
/// - otherwise a zero px part gives a plain percentage;
/// - otherwise the sum is a `calc()`.
///
/// So `calc(29% + 0px)` plus `0px` resolves as `29%`, as the parent's
/// baseline unit test requires.
pub(super) fn sum(
    a: TransformLengthCoefficients,
    b: TransformLengthCoefficients,
) -> TransformLengthCoefficients {
    let (a_pixels, a_percent) = parts(a);
    let (b_pixels, b_percent) = parts(b);
    let pixels = a_pixels + b_pixels;
    let percent = a_percent + b_percent;
    let kind = if percent == 0.0 {
        TransformLengthKind::Fixed
    } else if pixels == 0.0 {
        TransformLengthKind::Percent
    } else {
        TransformLengthKind::Calculated
    };
    with_kind(pixels, percent, kind)
}

/// The kind in which two endpoints interpolate (CSS Values 4, §5.6.1): their
/// shared kind, the other endpoint's kind when one is a plain zero, and a
/// `calc()` otherwise.
fn common_kind(
    from: TransformLengthCoefficients,
    to: TransformLengthCoefficients,
) -> TransformLengthKind {
    if from.kind == to.kind || is_plain_zero(from) {
        to.kind
    } else if is_plain_zero(to) {
        from.kind
    } else {
        TransformLengthKind::Calculated
    }
}

/// Whether `length` is `0px` or `0%`: a plain value of zero, which needs no
/// unit and so does not force a `calc()` on the other endpoint. A `calc()`
/// is never a plain zero, whatever its parts.
fn is_plain_zero(length: TransformLengthCoefficients) -> bool {
    match length.kind {
        TransformLengthKind::Fixed => length.pixels == 0.0,
        TransformLengthKind::Percent => length.percent == 0.0,
        TransformLengthKind::Calculated => false,
    }
}

/// The px and percentage parts of `length`, reading only the parts its kind
/// has: a plain length has no percentage part and a plain percentage has no
/// px part (CSS Values 4, §5.6.1: each possibly zero).
fn parts(length: TransformLengthCoefficients) -> (f32, f32) {
    match length.kind {
        TransformLengthKind::Fixed => (length.pixels, 0.0),
        TransformLengthKind::Percent => (0.0, length.percent),
        TransformLengthKind::Calculated => (length.pixels, length.percent),
    }
}

/// A length of `kind` from its parts. The part that `kind` does not have is
/// stored as zero.
fn with_kind(pixels: f32, percent: f32, kind: TransformLengthKind) -> TransformLengthCoefficients {
    let (pixels, percent) = match kind {
        TransformLengthKind::Fixed => (pixels, 0.0),
        TransformLengthKind::Percent => (0.0, percent),
        TransformLengthKind::Calculated => (pixels, percent),
    };
    TransformLengthCoefficients {
        pixels,
        percent,
        kind,
    }
}

/// `percent`% of `reference` for a pure percentage: multiplied first, which
/// gives the bits the parent's baseline test needs, and divided first only
/// where the product overflows, so a finite result is not lost to the
/// intermediate step (CSS Values 4, §10.12 clamps only the result).
fn percentage_of(percent: f32, reference: f32) -> f32 {
    let product = reference * percent;
    if product.is_finite() {
        product / 100.0
    } else {
        percent / 100.0 * reference
    }
}

/// Censors a top-level result (CSS Values 4, §10.9.1 and §10.12): NaN and
/// both zeros become zero, and an infinity is clamped to the largest finite
/// `f32` of its sign.
fn censor(value: f32) -> f32 {
    if value.is_nan() || value == 0.0 {
        0.0
    } else {
        value.clamp(f32::MIN, f32::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::TransformLengthKind::{Calculated, Fixed, Percent};
    use super::*;

    fn fixed(pixels: f32) -> TransformLengthCoefficients {
        TransformLengthCoefficients {
            pixels,
            percent: 0.0,
            kind: Fixed,
        }
    }
    fn percent(percent: f32) -> TransformLengthCoefficients {
        TransformLengthCoefficients {
            pixels: 0.0,
            percent,
            kind: Percent,
        }
    }
    fn calc(pixels: f32, percent: f32) -> TransformLengthCoefficients {
        TransformLengthCoefficients {
            pixels,
            percent,
            kind: Calculated,
        }
    }
    fn same(a: TransformLengthCoefficients, b: TransformLengthCoefficients) -> bool {
        a.kind == b.kind
            && a.pixels.to_bits() == b.pixels.to_bits()
            && a.percent.to_bits() == b.percent.to_bits()
    }

    /// The parent's baseline bits: `calc(29% + 1px)` against 5 px divides
    /// the percentage first; a pure `29%` multiplies first, so it differs
    /// from `calc(29% + 0px)`.
    #[test]
    fn percentages_and_calc_use_their_own_float_order() {
        assert_eq!(resolve(calc(1.0, 29.0), 5.0).to_bits(), 0x401C_CCCC);
        assert_eq!(resolve(calc(0.0, 29.0), 5.0).to_bits(), 0x3FB9_9999);
        assert_eq!(resolve(percent(29.0), 5.0).to_bits(), 0x3FB9_999A);
        assert_eq!(resolve(fixed(2.45), 5.0).to_bits(), 2.45f32.to_bits());
        assert_eq!(resolve(percent(50.0), 200.0), 100.0);
        assert_eq!(resolve(calc(-40.0, 100.0), 200.0), 160.0);
    }

    /// A plain length or percentage reads only the part its kind has.
    #[test]
    fn resolving_ignores_the_part_a_kind_does_not_have() {
        let stray = TransformLengthCoefficients {
            pixels: 7.0,
            percent: 50.0,
            kind: Fixed,
        };
        assert_eq!(resolve(stray, 200.0), 7.0);
        let stray = TransformLengthCoefficients {
            pixels: 7.0,
            percent: 50.0,
            kind: Percent,
        };
        assert_eq!(resolve(stray, 200.0), 100.0);
    }

    /// A huge reference whose product with the percentage overflows still
    /// gives the finite percentage (CSS Values 4, §10.12 clamps only the
    /// result), while ordinary references keep the multiply-first bits.
    #[test]
    fn huge_references_do_not_overflow_a_finite_percentage() {
        assert_eq!(resolve(percent(50.0), 1e37), 5e36);
        assert_eq!(resolve(percent(-50.0), 1e37), -5e36);
        assert_eq!(resolve(percent(100.0), f32::MAX), f32::MAX);
        assert_eq!(resolve(percent(200.0), f32::MAX), f32::MAX);
        assert_eq!(resolve(percent(-200.0), f32::MAX), f32::MIN);
        assert_eq!(resolve(percent(29.0), 5.0).to_bits(), 0x3FB9_999A);
        assert_eq!(resolve(percent(50.0), f32::INFINITY), f32::MAX);
    }

    /// CSS Values 4, §10.9.1 and §10.12: special values do not escape.
    #[test]
    fn results_are_censored_to_finite_values() {
        assert_eq!(resolve(fixed(f32::NAN), 10.0).to_bits(), 0);
        assert_eq!(resolve(percent(50.0), f32::NAN).to_bits(), 0);
        assert_eq!(resolve(fixed(f32::INFINITY), 10.0), f32::MAX);
        assert_eq!(resolve(fixed(f32::NEG_INFINITY), 10.0), f32::MIN);
        assert_eq!(resolve(percent(f32::MAX), f32::MAX), f32::MAX);
        assert_eq!(resolve(calc(f32::MAX, f32::MAX), f32::MAX), f32::MAX);
        assert_eq!(
            resolve(calc(f32::INFINITY, f32::NEG_INFINITY), 1.0).to_bits(),
            0
        );
        assert_eq!(resolve(percent(-50.0), 0.0).to_bits(), 0);
        assert_eq!(resolve(fixed(-0.0), 0.0).to_bits(), 0);
        assert_eq!(resolve(calc(-0.0, -0.0), 1.0).to_bits(), 0);
        let wild = interpolate(fixed(1.0), percent(3.0), f64::INFINITY);
        assert!(resolve(wild, 10.0).is_finite());
        let wild = interpolate(fixed(1.0), fixed(1.0), f64::NAN);
        assert_eq!(resolve(wild, 10.0).to_bits(), 0);
    }

    /// CSS Values 4, §3: progress 0 produces the first value and 1 the
    /// second, each keeping its kind.
    #[test]
    fn endpoints_keep_their_kind() {
        let from = percent(29.0);
        let to = calc(0.0, 29.0);
        assert!(same(interpolate(from, to, 0.0), from));
        assert!(same(interpolate(from, to, -0.0), from));
        assert!(same(interpolate(from, to, 1.0), to));
        assert!(same(interpolate(to, from, 1.0), from));
        assert_eq!(
            resolve(interpolate(from, to, 0.0), 5.0).to_bits(),
            0x3FB9_999A
        );
        assert_eq!(
            resolve(interpolate(from, to, 1.0), 5.0).to_bits(),
            0x3FB9_9999
        );
        let big = fixed(16_777_216.0);
        assert!(same(interpolate(fixed(0.1), big, 1.0), big));
    }

    /// CSS Values 4, §5.6.1: same kinds interpolate as numbers; mixed kinds
    /// as a `calc()`, which stays one when a part comes out zero.
    #[test]
    fn mixed_kinds_interpolate_as_calc() {
        assert!(same(
            interpolate(fixed(10.0), fixed(40.0), 0.25),
            fixed(17.5)
        ));
        assert!(same(
            interpolate(percent(10.0), percent(50.0), 1.5),
            percent(70.0)
        ));
        assert!(same(
            interpolate(calc(10.0, 10.0), calc(-20.0, 50.0), 0.5),
            calc(-5.0, 30.0)
        ));
        assert!(same(
            interpolate(fixed(10.0), percent(50.0), 0.5),
            calc(5.0, 25.0)
        ));
        assert!(same(
            interpolate(fixed(10.0), percent(50.0), -0.5),
            calc(15.0, -25.0)
        ));
        assert!(same(
            interpolate(percent(29.0), calc(0.0, 29.0), 0.5),
            calc(0.0, 29.0)
        ));
        assert!(same(
            interpolate(calc(10.0, 10.0), fixed(30.0), -0.5),
            calc(0.0, 15.0)
        ));
        assert_eq!(
            resolve(interpolate(percent(29.0), calc(0.0, 29.0), 0.5), 5.0).to_bits(),
            0x3FB9_9999
        );
    }

    /// A plain zero endpoint takes the other endpoint's kind.
    #[test]
    fn plain_zero_endpoints_do_not_force_calc() {
        assert!(same(
            interpolate(fixed(0.0), percent(29.0), 0.5),
            percent(14.5)
        ));
        assert!(same(
            interpolate(percent(100.0), fixed(0.0), 0.25),
            percent(75.0)
        ));
        assert!(same(interpolate(percent(0.0), fixed(8.0), 0.5), fixed(4.0)));
        assert!(same(
            interpolate(fixed(-0.0), percent(10.0), 0.5),
            percent(5.0)
        ));
        assert!(same(
            interpolate(fixed(0.0), calc(-40.0, 100.0), 0.5),
            calc(-20.0, 50.0)
        ));
        assert!(same(
            interpolate(calc(0.0, 0.0), percent(10.0), 0.5),
            calc(0.0, 5.0)
        ));
        assert_eq!(
            resolve(interpolate(fixed(0.0), percent(58.0), 0.5), 5.0).to_bits(),
            0x3FB9_999A
        );
    }

    /// Interpolated parts use the parent's `f32` interpolation helper.
    #[test]
    fn parts_interpolate_with_the_parent_helper() {
        let p = 0.129;
        let blended = interpolate(fixed(0.0), fixed(1.9), p);
        assert_eq!(
            blended.pixels.to_bits(),
            super::super::blend_float(0.0, 1.9, p).to_bits()
        );
        let blended = interpolate(fixed(3.3), percent(7.0), 0.507);
        assert_eq!(
            blended.pixels.to_bits(),
            super::super::blend_float(3.3, 0.0, 0.507).to_bits()
        );
        assert_eq!(
            blended.percent.to_bits(),
            super::super::blend_float(0.0, 7.0, 0.507).to_bits()
        );
    }

    /// CSS Values 4, §5.6.1: the sum's kind follows from its parts.
    #[test]
    fn sums_take_their_kind_from_the_parts() {
        assert!(same(sum(fixed(10.0), fixed(40.0)), fixed(50.0)));
        assert!(same(sum(percent(50.0), percent(25.0)), percent(75.0)));
        assert!(same(sum(percent(29.0), fixed(1.0)), calc(1.0, 29.0)));
        assert!(same(sum(calc(0.0, 29.0), fixed(0.0)), percent(29.0)));
        assert!(same(sum(calc(1.0, 29.0), fixed(-1.0)), percent(29.0)));
        assert!(same(sum(calc(20.0, 10.0), percent(-10.0)), fixed(20.0)));
        assert!(same(sum(percent(10.0), percent(-10.0)), fixed(0.0)));
        assert!(same(sum(fixed(10.0), percent(50.0)), calc(10.0, 50.0)));
        assert_eq!(
            resolve(sum(percent(29.0), fixed(1.0)), 5.0).to_bits(),
            0x401C_CCCC
        );
        assert_eq!(
            resolve(sum(calc(0.0, 29.0), fixed(0.0)), 5.0).to_bits(),
            0x3FB9_999A
        );
        let stray = TransformLengthCoefficients {
            pixels: 3.0,
            percent: 9.0,
            kind: Percent,
        };
        assert!(same(sum(stray, fixed(1.0)), calc(1.0, 9.0)));
    }

    mod oracle {
        //! Holds the functions to the Chrome 147 `translate-blend-v1`
        //! oracle: 19 blends at six progress values and 23 composite cases
        //! at three. The oracle serialises computed values and matrices
        //! with six significant digits, so each reading is compared at six
        //! significant digits; it cannot settle exact float bits, which the
        //! unit tests above take from the parent's baseline test.

        use super::super::{interpolate, resolve, sum};
        use super::super::{TransformLengthCoefficients, TransformLengthKind};
        use std::path::Path;

        type Length = TransformLengthCoefficients;

        enum Json {
            Null,
            Bool,
            Number,
            Text(String),
            List(Vec<Json>),
            Object(Vec<(String, Json)>),
        }

        impl Json {
            fn get(&self, key: &str) -> Option<&Json> {
                match self {
                    Json::Object(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
                    _ => None,
                }
            }
            fn field(&self, key: &str) -> &Json {
                self.get(key)
                    .unwrap_or_else(|| panic!("oracle field {key} is missing"))
            }
            fn text(&self) -> &str {
                match self {
                    Json::Text(text) => text,
                    _ => panic!("oracle value is not a string"),
                }
            }
            fn list(&self) -> &[Json] {
                match self {
                    Json::List(items) => items,
                    _ => panic!("oracle value is not a list"),
                }
            }
            fn entries(&self) -> &[(String, Json)] {
                match self {
                    Json::Object(entries) => entries,
                    _ => panic!("oracle value is not an object"),
                }
            }
        }

        /// A small JSON reader for the fixture; the crate has no JSON
        /// dependency. Numbers are skipped: the fixture keeps every
        /// reading as text.
        struct Reader<'a> {
            chars: std::iter::Peekable<std::str::Chars<'a>>,
        }

        impl Reader<'_> {
            fn skip_space(&mut self) {
                while self.chars.next_if(|c| c.is_whitespace()).is_some() {}
            }
            fn expect(&mut self, wanted: char) {
                self.skip_space();
                assert_eq!(self.chars.next(), Some(wanted), "malformed oracle JSON");
            }
            fn value(&mut self) -> Json {
                self.skip_space();
                match self.chars.peek().copied() {
                    Some('{') => {
                        self.chars.next();
                        let mut entries = Vec::new();
                        self.skip_space();
                        if self.chars.next_if_eq(&'}').is_none() {
                            loop {
                                self.skip_space();
                                let key = self.string();
                                self.expect(':');
                                entries.push((key, self.value()));
                                self.skip_space();
                                match self.chars.next() {
                                    Some(',') => {}
                                    Some('}') => break,
                                    other => panic!("malformed oracle JSON at {other:?}"),
                                }
                            }
                        }
                        Json::Object(entries)
                    }
                    Some('[') => {
                        self.chars.next();
                        let mut items = Vec::new();
                        self.skip_space();
                        if self.chars.next_if_eq(&']').is_none() {
                            loop {
                                items.push(self.value());
                                self.skip_space();
                                match self.chars.next() {
                                    Some(',') => {}
                                    Some(']') => break,
                                    other => panic!("malformed oracle JSON at {other:?}"),
                                }
                            }
                        }
                        Json::List(items)
                    }
                    Some('"') => Json::Text(self.string()),
                    Some('t') | Some('f') | Some('n') => {
                        let word: String =
                            std::iter::from_fn(|| self.chars.next_if(|c| c.is_ascii_alphabetic()))
                                .collect();
                        match word.as_str() {
                            "true" | "false" => Json::Bool,
                            "null" => Json::Null,
                            _ => panic!("malformed oracle JSON word {word}"),
                        }
                    }
                    _ => {
                        let number: String = std::iter::from_fn(|| {
                            self.chars
                                .next_if(|c| matches!(c, '0'..='9' | '-' | '+' | '.' | 'e' | 'E'))
                        })
                        .collect();
                        assert!(
                            number.parse::<f64>().is_ok(),
                            "malformed oracle number {number}"
                        );
                        Json::Number
                    }
                }
            }
            fn string(&mut self) -> String {
                assert_eq!(self.chars.next(), Some('"'), "malformed oracle string");
                let mut out = String::new();
                loop {
                    match self.chars.next() {
                        Some('"') => return out,
                        Some('\\') => match self.chars.next() {
                            Some('n') => out.push('\n'),
                            Some('t') => out.push('\t'),
                            Some('u') => {
                                let hex: String =
                                    (0..4).filter_map(|_| self.chars.next()).collect();
                                let code = u32::from_str_radix(&hex, 16).expect("oracle escape");
                                out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                            }
                            Some(c) => out.push(c),
                            None => panic!("unterminated oracle string"),
                        },
                        Some(c) => out.push(c),
                        None => panic!("unterminated oracle string"),
                    }
                }
            }
        }

        fn load() -> Json {
            let path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fidelity/fixtures/translate-blend-v1/chromium-linux.json");
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("reading {}: {error}", path.display()));
            let mut reader = Reader {
                chars: text.chars().peekable(),
            };
            reader.value()
        }

        /// The test box from the oracle's `box` style: width, height and
        /// font size in px.
        struct TestBox {
            width: f32,
            height: f32,
            em: f32,
        }

        fn test_box(style: &str) -> TestBox {
            let px = |name: &str| -> f32 {
                style
                    .split(';')
                    .filter_map(|declaration| declaration.split_once(':'))
                    .find(|(property, _)| property.trim() == name)
                    .and_then(|(_, value)| value.trim().strip_suffix("px"))
                    .and_then(|value| value.parse().ok())
                    .unwrap_or_else(|| panic!("box style has no {name} in px"))
            };
            TestBox {
                width: px("width"),
                height: px("height"),
                em: px("font-size"),
            }
        }

        /// Splits `text` at `separator` outside parentheses, dropping empty
        /// pieces.
        fn split_top(text: &str, separator: char) -> Vec<&str> {
            let mut pieces = Vec::new();
            let mut depth = 0usize;
            let mut start = 0;
            for (index, c) in text.char_indices() {
                match c {
                    '(' => depth += 1,
                    ')' => depth = depth.saturating_sub(1),
                    c if c == separator && depth == 0 => {
                        pieces.push(&text[start..index]);
                        start = index + c.len_utf8();
                    }
                    _ => {}
                }
            }
            pieces.push(&text[start..]);
            pieces
                .into_iter()
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .collect()
        }

        /// One `px`, `%` or `em` dimension (or a unitless zero) as px and
        /// percentage parts.
        fn dimension(token: &str, em: f32) -> (f32, f32) {
            let number = |digits: &str| -> f32 {
                digits
                    .parse::<f64>()
                    .unwrap_or_else(|_| panic!("bad number {token}")) as f32
            };
            if let Some(digits) = token.strip_suffix('%') {
                (0.0, number(digits))
            } else if let Some(digits) = token.strip_suffix("px") {
                (number(digits), 0.0)
            } else if let Some(digits) = token.strip_suffix("em") {
                (number(digits) * em, 0.0)
            } else {
                assert_eq!(number(token), 0.0, "unitless length {token}");
                (0.0, 0.0)
            }
        }

        /// A `<length-percentage>` in the oracle's syntax: a dimension or a
        /// `calc()` sum of dimensions.
        fn length(text: &str, em: f32) -> Length {
            let text = text.trim();
            if let Some(inner) = text.strip_prefix("calc(").and_then(|t| t.strip_suffix(')')) {
                let (mut pixels, mut percent, mut sign) = (0.0f32, 0.0f32, 1.0f32);
                for token in inner.split_whitespace() {
                    match token {
                        "+" => sign = 1.0,
                        "-" => sign = -1.0,
                        _ => {
                            let (p, q) = dimension(token, em);
                            pixels += sign * p;
                            percent += sign * q;
                        }
                    }
                }
                return Length {
                    pixels,
                    percent,
                    kind: TransformLengthKind::Calculated,
                };
            }
            let (pixels, percent) = dimension(text, em);
            let kind = if text.ends_with('%') {
                TransformLengthKind::Percent
            } else {
                TransformLengthKind::Fixed
            };
            Length {
                pixels,
                percent,
                kind,
            }
        }

        fn zero() -> Length {
            Length {
                pixels: 0.0,
                percent: 0.0,
                kind: TransformLengthKind::Fixed,
            }
        }

        /// A `translate` property value as its x and y lengths.
        fn translate_property(text: &str, em: f32) -> (Length, Length) {
            if text.trim() == "none" {
                return (zero(), zero());
            }
            let parts = split_top(text, ' ');
            let x = parts.first().map_or_else(zero, |t| length(t, em));
            let y = parts.get(1).map_or_else(zero, |t| length(t, em));
            (x, y)
        }

        /// The functions of a `transform` list as names and arguments.
        fn functions(text: &str) -> Vec<(&str, Vec<&str>)> {
            if text.trim() == "none" {
                return Vec::new();
            }
            split_top(text, ' ')
                .into_iter()
                .map(|function| {
                    let (name, rest) = function.split_once('(').expect("transform function");
                    let arguments = rest.strip_suffix(')').expect("closed transform function");
                    (name, split_top(arguments, ','))
                })
                .collect()
        }

        /// The x and y lengths of the translate functions in a `transform`
        /// list (a translate primitive, CSS Transforms 2, §14), and whether
        /// the list also has other functions.
        fn transform_translation(text: &str, em: f32) -> ((Length, Length), bool) {
            let mut translation = (zero(), zero());
            let mut other = false;
            for (name, arguments) in functions(text) {
                let at = |i: usize| arguments.get(i).map_or_else(zero, |t| length(t, em));
                match name {
                    "translate" | "translate3d" => translation = (at(0), at(1)),
                    "translateX" => translation = (at(0), zero()),
                    "translateY" => translation = (zero(), at(0)),
                    _ => other = true,
                }
            }
            (translation, other)
        }

        /// The translation (e, f) of a serialised computed `transform`.
        fn matrix_translation(text: &str) -> (f64, f64) {
            let number = |t: &str| t.parse::<f64>().unwrap_or_else(|_| panic!("matrix {text}"));
            match functions(text).as_slice() {
                [] => (0.0, 0.0),
                [("matrix", values)] if values.len() == 6 => (number(values[4]), number(values[5])),
                [("matrix3d", values)] if values.len() == 16 => {
                    (number(values[12]), number(values[13]))
                }
                _ => panic!("unexpected computed transform {text}"),
            }
        }

        fn parts(length: Length) -> (f32, f32) {
            match length.kind {
                TransformLengthKind::Fixed => (length.pixels, 0.0),
                TransformLengthKind::Percent => (0.0, length.percent),
                TransformLengthKind::Calculated => (length.pixels, length.percent),
            }
        }

        /// Six significant digits, the precision of the serialised oracle.
        fn six(value: f64) -> String {
            format!("{:.5e}", value + 0.0)
        }

        /// Checks one reading: the computed `translate` text against the
        /// parts of a translate-property result, or the computed `transform`
        /// matrix against the used values of a transform result.
        fn check(
            reading: &Json,
            property: &str,
            (x, y): (Length, Length),
            size: &TestBox,
            label: &str,
        ) {
            if property == "translate" {
                let (want_x, want_y) = translate_property(reading.field("translate").text(), 0.0);
                for (axis, got, want) in [("x", x, want_x), ("y", y, want_y)] {
                    let (got, want) = (parts(got), parts(want));
                    assert_eq!(
                        (six(got.0 as f64), six(got.1 as f64)),
                        (six(want.0 as f64), six(want.1 as f64)),
                        "{label} {axis}: px and % parts"
                    );
                }
            } else {
                let (e, f) = matrix_translation(reading.field("transform").text());
                assert_eq!(
                    six(resolve(x, size.width) as f64),
                    six(e),
                    "{label}: matrix e"
                );
                assert_eq!(
                    six(resolve(y, size.height) as f64),
                    six(f),
                    "{label}: matrix f"
                );
            }
        }

        /// A property value of either kind as x and y lengths.
        fn translation(property: &str, text: &str, em: f32) -> ((Length, Length), bool) {
            if property == "translate" {
                (translate_property(text, em), false)
            } else {
                transform_translation(text, em)
            }
        }

        fn lerp(a: (Length, Length), b: (Length, Length), p: f64) -> (Length, Length) {
            (interpolate(a.0, b.0, p), interpolate(a.1, b.1, p))
        }

        fn add(a: (Length, Length), b: (Length, Length)) -> (Length, Length) {
            (sum(a.0, b.0), sum(a.1, b.1))
        }

        /// 19 blends, each at progress -0.5, 0, 0.25, 0.5, 1 and 1.5
        /// (CSS Values 4, §3 and §5.6.1; CSS Transforms 2, §14).
        #[test]
        fn blends_match_chrome() {
            let oracle = load();
            let size = test_box(oracle.field("box").text());
            let mut readings = 0;
            for blend in oracle.field("blends").list() {
                let property = blend.field("property").text();
                let (from, _) = translation(property, blend.field("from").text(), size.em);
                let (to, _) = translation(property, blend.field("to").text(), size.em);
                for (progress, reading) in blend.field("values").entries() {
                    let p: f64 = progress.parse().expect("progress");
                    let label = format!(
                        "{property} {} -> {} at {progress}",
                        blend.field("from").text(),
                        blend.field("to").text()
                    );
                    check(reading, property, lerp(from, to, p), &size, &label);
                    readings += 1;
                }
            }
            assert_eq!(readings, 114);
        }

        /// 23 composite cases at progress 0, 0.5 and 1 (Web Animations 1,
        /// §5.4.4; CSS Transforms 2, §15). Each keyframe is composited onto
        /// the underlying value, then the keyframes interpolate; a stacked
        /// animation composites onto the result of the one below. Where
        /// `add` appends a list that holds functions other than translates,
        /// the matrix translation is no longer a sum of lengths, so those
        /// readings (one case) are left to the parent's list tests.
        #[test]
        fn composites_match_chrome() {
            let oracle = load();
            let size = test_box(oracle.field("box").text());
            let mut readings = 0;
            for case in oracle.field("composites").list() {
                let name = case.field("name").text();
                let animations = case.field("animations").list();
                let animates_transform = animations
                    .iter()
                    .flat_map(|animation| animation.field("keyframes").list())
                    .any(|frame| frame.get("transform").is_some());
                let property = if animates_transform {
                    "transform"
                } else {
                    "translate"
                };
                let (base, base_other) = match case.field("underlying").text().split_once(':') {
                    Some((_, value)) => translation(property, value, size.em),
                    None => ((zero(), zero()), false),
                };
                for (progress, reading) in case.field("values").entries() {
                    let p: f64 = progress.parse().expect("progress");
                    let mut value = base;
                    let mut other_so_far = base_other;
                    let mut appended_other = false;
                    for animation in animations {
                        let options = animation.field("options");
                        let mut frames_other = false;
                        let frames: Vec<(Length, Length)> = animation
                            .field("keyframes")
                            .list()
                            .iter()
                            .map(|frame| {
                                let (own, other) =
                                    translation(property, frame.field(property).text(), size.em);
                                frames_other |= other;
                                let operation = frame
                                    .get("composite")
                                    .or_else(|| options.get("composite"))
                                    .map_or("replace", Json::text);
                                match operation {
                                    "replace" => own,
                                    "add" => {
                                        appended_other |= other || other_so_far;
                                        add(value, own)
                                    }
                                    "accumulate" => add(value, own),
                                    _ => panic!("unknown composite {operation}"),
                                }
                            })
                            .collect();
                        other_so_far |= frames_other;
                        let [first, last] = frames.as_slice() else {
                            panic!("{name}: expected two keyframes");
                        };
                        value = lerp(*first, *last, p);
                    }
                    if appended_other {
                        continue;
                    }
                    check(
                        reading,
                        property,
                        value,
                        &size,
                        &format!("{name} at {progress}"),
                    );
                    readings += 1;
                }
            }
            assert_eq!(readings, 66);
        }
    }
}
