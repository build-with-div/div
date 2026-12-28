//! The used value of a sticky box's inset or margin.
//!
//! A sticky box's `top`, `right`, `bottom` and `left` define the sticky view
//! rectangle as insets from the edges of its nearest scrollport (CSS
//! Positioned Layout 3, §3.4), and its margins shrink the containing block
//! that limits how far it may move. Both are `<length-percentage>` values
//! (CSS Positioned Layout 3, §3.1; CSS Values 4, §5.6): a length in px, a
//! percentage of a reference size the caller supplies, or a `calc()` that
//! mixes the two. This module turns one of them into Div's fixed-point layout
//! unit.
//!
//! The arithmetic is chosen so that the last 1/64 px equals Chrome 147's, as
//! recorded in `tests/fidelity/fixtures/sticky-inset-v1/chromium-linux.json`
//! (made by `tools/qualification/capture_sticky_inset_oracle.py`):
//!
//! - every float operation is in single precision, and
//! - the result is truncated toward zero to a whole 1/64 px, never rounded:
//!   `10%` of a 217 px scrollport is 21.7 px and is used as 21.6875 px
//!   (1388/64), and `calc(7.7% - 0.5px)` of it is 16.709 px less 0.5 px and
//!   is used as 16.203125 px (1037/64).

use div_geometry::{LayoutUnit, Length};

use crate::length_resolver::calc_value;

/// The used value of `length`, a computed inset or margin of a sticky box,
/// with `basis` as the size its percentages refer to.
///
/// - A px length is itself (CSS Values 4, §6).
/// - A percentage is that share of `basis` (CSS Values 4, §5.5). For a sticky
///   box's insets the basis is the size of the scrollport in the inset's axis
///   (CSS Positioned Layout 3, §3.1 and §3.4); for its margins it is the
///   containing block's inline size. The caller chooses it.
/// - A `calc()` is evaluated with its percentages against `basis`, then
///   clamped to its value range (CSS Values 4, §10.12). Insets and margins
///   allow negative values, so only a length that carries a non-negative
///   range is clamped.
/// - `auto` is zero: an `auto` inset represents a zero inset (CSS Positioned
///   Layout 3, §3.4), and an `auto` margin contributes no space to the sticky
///   constraint. Any other keyword, which neither property accepts, is zero
///   too.
///
/// A `basis` equal to the indefinite size (`div_geometry::INDEFINITE_SIZE`)
/// is not a size: percentages then resolve against zero, so a percentage is
/// zero and a `calc()` keeps only its fixed part. Callers are expected to pass
/// a definite basis. The function cannot tell the indefinite size from a real
/// size of exactly -1 px (the same raw value), so such a size is treated as
/// indefinite too.
///
/// The conversion to a layout unit truncates toward zero, saturates at the
/// layout unit's range (so an infinite value clamps, as CSS Values 4, §10.12
/// requires) and maps NaN to zero, so no input panics.
pub(crate) fn resolve_sticky_length(length: &Length, basis: LayoutUnit) -> LayoutUnit {
    let basis = percentage_basis(basis);
    if length.is_fixed() {
        LayoutUnit::from_f32(length.value())
    } else if length.is_percent() {
        LayoutUnit::from_f32(percentage_of(length.value(), basis))
    } else if length.is_calculated() {
        LayoutUnit::from_f32(calc_value(length, basis))
    } else {
        // `auto` (CSS Positioned Layout 3, §3.4) and keywords that are not
        // valid for insets or margins.
        LayoutUnit::zero()
    }
}

/// The size percentages refer to, in px. The indefinite size stands for "no
/// size", so percentages of it resolve against zero.
fn percentage_basis(basis: LayoutUnit) -> f32 {
    if basis.is_indefinite() {
        0.0
    } else {
        basis.to_f32()
    }
}

/// `percent`% of `basis` in single precision: the percentage is divided by
/// 100 first, then multiplied by the basis.
///
/// Chrome's results in `sticky-inset-v1` (`10%`, `33.3%`, `-5%` of 217 px and
/// 333 px, and `5%`, `7.7%`, `-3.3%`, `3.3%` margins of 1200 px) equal this
/// order to the last 1/64 px. They equal the other orders too (multiplying
/// first, or working in double precision), so the recording does not settle
/// the order itself. This is the order `Length`'s own `calc()` evaluation uses for its
/// percentage part, so a pure percentage and `calc(p% + 0px)` agree.
fn percentage_of(percent: f32, basis: f32) -> f32 {
    percent / 100.0 * basis
}

#[cfg(test)]
mod tests {
    use super::*;
    use div_geometry::{CalcTree, INDEFINITE_SIZE};

    /// The Chrome 147 recording of sticky boxes with each inset form.
    const ORACLE: &str = "../../tests/fidelity/fixtures/sticky-inset-v1/chromium-linux.json";

    /// The scrollport of every layout in the recording: 333 px by 217 px.
    const SCROLLPORT_WIDTH: i32 = 333;
    const SCROLLPORT_HEIGHT: i32 = 217;
    /// The sticky box: 50 px by 40 px.
    const BOX_WIDTH: f64 = 50.0;
    const BOX_HEIGHT: f64 = 40.0;
    /// The containing block `#cb`: 1200 px square, 150 px into the scrolled
    /// content.
    const BLOCK_SIZE: i32 = 1200;
    const BLOCK_START: f64 = 150.0;

    fn px(raw_64ths: i32) -> LayoutUnit {
        LayoutUnit::from_raw(raw_64ths)
    }

    fn oracle() -> serde_json::Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(ORACLE);
        let json = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
        serde_json::from_str(&json).expect("the oracle is JSON")
    }

    /// The `Length` a declared inset or margin value of the recording
    /// computes to: `auto`, `<n>px`, `<n>%` or `calc(<p>% ± <o>px)`.
    fn parse(value: &str) -> Length {
        let value = value.trim();
        if value == "auto" {
            return Length::auto();
        }
        if let Some(inner) = value
            .strip_prefix("calc(")
            .and_then(|rest| rest.strip_suffix(')'))
        {
            let parts: Vec<&str> = inner.split_whitespace().collect();
            assert_eq!(parts.len(), 3, "unexpected calc() in the oracle: {value}");
            let percent: f32 = parts[0]
                .strip_suffix('%')
                .and_then(|number| number.parse().ok())
                .unwrap_or_else(|| panic!("no percentage in {value}"));
            let offset: f32 = parts[2]
                .strip_suffix("px")
                .and_then(|number| number.parse().ok())
                .unwrap_or_else(|| panic!("no px offset in {value}"));
            let offset = match parts[1] {
                "+" => offset,
                "-" => -offset,
                sign => panic!("unexpected operator {sign} in {value}"),
            };
            return Length::calc_percent_px(percent, offset);
        }
        if let Some(number) = value.strip_suffix('%') {
            return Length::percent(number.parse().expect("a percentage"));
        }
        let number = value.strip_suffix("px").unwrap_or(value);
        Length::px(number.parse().expect("a px length"))
    }

    fn declarations(style: &str) -> Vec<(&str, &str)> {
        style
            .split(';')
            .filter_map(|declaration| declaration.split_once(':'))
            .map(|(name, value)| (name.trim(), value.trim()))
            .collect()
    }

    fn rect(step: &serde_json::Value) -> [f64; 4] {
        let rect = step["rect"].as_array().expect("a rect");
        let at = |index: usize| rect[index].as_f64().expect("a number");
        [at(0), at(1), at(2), at(3)]
    }

    fn exact(value: f64) -> LayoutUnit {
        let raw = value * 64.0;
        assert_eq!(raw.fract(), 0.0, "{value} is not a whole 1/64 px");
        LayoutUnit::from_raw(raw as i32)
    }

    /// Every single inset of the `flex` layout: the box is stuck to that
    /// inset at one of the recorded scroll offsets, so its rectangle gives
    /// Chrome's used inset, which must equal the resolved one to the 1/64 px.
    ///
    /// - `top` and `left` at scroll (760, 771): the box's normal place is
    ///   above and left of the scrollport, so its edge sits at the inset.
    /// - `bottom` and `right` at scroll (400, 450): its normal place is below
    ///   and right of where the inset holds it, so its far edge sits at the
    ///   inset from the scrollport's far edge.
    #[test]
    fn single_insets_match_chrome() {
        let oracle = oracle();
        let mut checked = 0;
        for case in oracle["results"].as_array().expect("results") {
            let style = case["style"].as_str().expect("a style");
            if case["layout"] != "flex" || style.contains(';') {
                continue;
            }
            let &[(side, value)] = declarations(style).as_slice() else {
                continue;
            };
            if value == "auto" {
                continue;
            }
            let steps = case["steps"].as_array().expect("steps");
            let (basis, chrome) = match side {
                "top" => (SCROLLPORT_HEIGHT, rect(&steps[3])[1]),
                "left" => (SCROLLPORT_WIDTH, rect(&steps[3])[0]),
                "bottom" => (
                    SCROLLPORT_HEIGHT,
                    f64::from(SCROLLPORT_HEIGHT) - BOX_HEIGHT - rect(&steps[1])[1],
                ),
                "right" => (
                    SCROLLPORT_WIDTH,
                    f64::from(SCROLLPORT_WIDTH) - BOX_WIDTH - rect(&steps[1])[0],
                ),
                other => panic!("unexpected property {other}"),
            };
            let resolved = resolve_sticky_length(&parse(value), LayoutUnit::from_i32(basis));
            assert_eq!(resolved, exact(chrome), "{style}");
            checked += 1;
        }
        // Nine non-auto values for each of the four sides.
        assert_eq!(checked, 36);
    }

    /// Percentage insets in both axes at once, in the `block` layout: the box
    /// is stuck to both its `top` and its `left` from scroll (760, 771) on.
    #[test]
    fn percentage_insets_in_both_axes_match_chrome() {
        let oracle = oracle();
        let case = oracle["results"]
            .as_array()
            .expect("results")
            .iter()
            .find(|case| case["style"] == "margin-left:47.9%;top:10%;left:10%")
            .expect("the block case with top and left percentages");
        let [x, y, _, _] = rect(&case["steps"][3]);
        let top = resolve_sticky_length(
            &Length::percent(10.0),
            LayoutUnit::from_i32(SCROLLPORT_HEIGHT),
        );
        let left = resolve_sticky_length(
            &Length::percent(10.0),
            LayoutUnit::from_i32(SCROLLPORT_WIDTH),
        );
        assert_eq!(top, exact(y));
        assert_eq!(left, exact(x));
    }

    /// A percentage margin shrinks the containing block the sticky box may
    /// move in. With `top: 10px; margin: 5%` the box, pushed down by its
    /// inset at the last scroll offset, stops where its bottom margin meets
    /// the containing block's bottom edge.
    #[test]
    fn percentage_margins_match_chrome() {
        let oracle = oracle();
        let case = oracle["results"]
            .as_array()
            .expect("results")
            .iter()
            .find(|case| case["style"] == "top:10px;left:10px;margin:5%")
            .expect("the flex case with 5% margins");
        let step = &case["steps"][5];
        let scroll_top = step["scroll"][1].as_f64().expect("a scroll offset");
        let margin = resolve_sticky_length(&Length::percent(5.0), LayoutUnit::from_i32(BLOCK_SIZE));
        let block_end = BLOCK_START + f64::from(BLOCK_SIZE);
        let chrome_margin = block_end - BOX_HEIGHT - scroll_top - rect(step)[1];
        assert_eq!(margin, exact(chrome_margin));
    }

    /// The conversion to 1/64 px truncates toward zero rather than rounding,
    /// as the recording shows: `10%` of 217 px (21.7 px) is used as
    /// 21.6875 px, not 21.703125 px, and `-5%` (-10.85 px) as -10.84375 px.
    #[test]
    fn conversion_truncates_toward_zero() {
        let basis = LayoutUnit::from_i32(SCROLLPORT_HEIGHT);
        assert_eq!(
            resolve_sticky_length(&Length::percent(10.0), basis),
            px(1388)
        );
        assert_eq!(
            resolve_sticky_length(&Length::percent(-5.0), basis),
            px(-694)
        );
        assert_eq!(resolve_sticky_length(&Length::px(0.999), basis), px(63));
        assert_eq!(resolve_sticky_length(&Length::px(-0.999), basis), px(-63));
    }

    /// A px length is itself, whatever the basis (CSS Values 4, §6).
    #[test]
    fn fixed_lengths_ignore_the_basis() {
        for basis in [
            LayoutUnit::zero(),
            LayoutUnit::from_i32(500),
            INDEFINITE_SIZE,
        ] {
            assert_eq!(resolve_sticky_length(&Length::px(10.0), basis), px(640));
            assert_eq!(resolve_sticky_length(&Length::px(-10.0), basis), px(-640));
            assert_eq!(resolve_sticky_length(&Length::px(0.5), basis), px(32));
        }
    }

    /// `auto` is a zero inset (CSS Positioned Layout 3, §3.4) and an `auto`
    /// margin contributes nothing; keywords neither property accepts are zero.
    #[test]
    fn keywords_are_zero() {
        let basis = LayoutUnit::from_i32(400);
        for length in [
            Length::auto(),
            Length::none(),
            Length::fit_content(),
            Length::min_content(),
            Length::max_content(),
            Length::stretch(),
        ] {
            assert_eq!(resolve_sticky_length(&length, basis), LayoutUnit::zero());
        }
    }

    /// A `calc()` adds its fixed part to its percentage of the basis and keeps
    /// a negative result, as insets and margins allow (CSS Values 4, §10.12).
    #[test]
    fn calc_mixes_percentage_and_px() {
        let basis = LayoutUnit::from_i32(SCROLLPORT_HEIGHT);
        // 7.7% of 217 px is 16.709 px; less 0.5 px, truncated: 1037/64.
        let mixed = Length::calc_percent_px(7.7, -0.5);
        assert_eq!(resolve_sticky_length(&mixed, basis), px(1037));
        let negative = Length::calc_percent_px(10.0, -50.0);
        assert_eq!(
            resolve_sticky_length(&negative, LayoutUnit::from_i32(100)),
            px(-40 * 64)
        );
    }

    /// A `calc()` that carries a non-negative range is clamped to it after
    /// evaluation (CSS Values 4, §10.12).
    #[test]
    fn calc_value_range_applies() {
        let non_negative = Length::calc_percent_px(10.0, -50.0).with_non_negative_calc();
        let basis = LayoutUnit::from_i32(100);
        assert_eq!(
            resolve_sticky_length(&non_negative, basis),
            LayoutUnit::zero()
        );
        let large = LayoutUnit::from_i32(1000);
        assert_eq!(resolve_sticky_length(&non_negative, large), px(50 * 64));
    }

    /// `min()`, `max()` and `clamp()` inside a `calc()` are evaluated against
    /// the basis as a whole (CSS Values 4, §10).
    #[test]
    fn calc_trees_use_the_basis() {
        let linear = |percent, px| CalcTree::Linear { percent, px };
        let smaller = Length::calc_tree(CalcTree::Min(vec![linear(50.0, 0.0), linear(0.0, 30.0)]));
        assert_eq!(
            resolve_sticky_length(&smaller, LayoutUnit::from_i32(40)),
            px(20 * 64)
        );
        assert_eq!(
            resolve_sticky_length(&smaller, LayoutUnit::from_i32(100)),
            px(30 * 64)
        );
    }

    /// The indefinite size is not a size: a percentage of it is zero and a
    /// `calc()` keeps its fixed part, instead of taking a share of -1 px.
    #[test]
    fn indefinite_basis_resolves_percentages_against_zero() {
        assert_eq!(
            resolve_sticky_length(&Length::percent(50.0), INDEFINITE_SIZE),
            LayoutUnit::zero()
        );
        assert_eq!(
            resolve_sticky_length(&Length::calc_percent_px(50.0, 12.5), INDEFINITE_SIZE),
            px(800)
        );
    }

    /// A zero or negative basis is used as given; only the indefinite size is
    /// special.
    #[test]
    fn zero_and_negative_bases() {
        assert_eq!(
            resolve_sticky_length(&Length::percent(50.0), LayoutUnit::zero()),
            LayoutUnit::zero()
        );
        assert_eq!(
            resolve_sticky_length(&Length::percent(50.0), LayoutUnit::from_i32(-2)),
            px(-64)
        );
    }

    /// Values outside the layout unit's range saturate and NaN is zero, so no
    /// input panics; infinite values clamp (CSS Values 4, §10.12).
    #[test]
    fn extreme_values_do_not_panic() {
        let basis = LayoutUnit::max();
        assert_eq!(
            resolve_sticky_length(&Length::px(f32::INFINITY), basis),
            LayoutUnit::max()
        );
        assert_eq!(
            resolve_sticky_length(&Length::px(f32::NEG_INFINITY), basis),
            LayoutUnit::min()
        );
        assert_eq!(
            resolve_sticky_length(&Length::px(f32::NAN), basis),
            LayoutUnit::zero()
        );
        assert_eq!(
            resolve_sticky_length(&Length::percent(f32::MAX), basis),
            LayoutUnit::max()
        );
        assert_eq!(
            resolve_sticky_length(&Length::calc_percent_px(f32::MAX, f32::MAX), basis),
            LayoutUnit::max()
        );
    }
}
