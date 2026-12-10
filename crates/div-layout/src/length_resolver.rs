//! Length resolution — converting CSS Length values to LayoutUnit.
//!
//! Extracted from Blink's `length_utils.h` / `length_utils.cc`.
//! This is where percentage, auto, and fixed lengths get resolved against
//! a containing block dimension.

use div_geometry::{LayoutUnit, Length, LengthType};

/// Resolve a CSS Length to a concrete LayoutUnit value.
///
/// Matches Blink's `ResolveInlineLength()` / `ResolveBlockLength()` logic.
///
/// - `Fixed` → the pixel value directly.
/// - `Percent` → `(percentage / 100) * containing_block_size`.
/// - `Auto` → returns `auto_value` (caller decides what auto means).
/// - `None` → returns `none_value` (for max-width/max-height, typically unconstrained).
pub fn resolve_length(
    length: &Length,
    containing_block_size: LayoutUnit,
    auto_value: LayoutUnit,
    none_value: LayoutUnit,
) -> LayoutUnit {
    match length.length_type() {
        LengthType::Fixed => LayoutUnit::from_f32(length.value()),
        LengthType::Percent => {
            if containing_block_size.is_indefinite() {
                // Percentage against indefinite containing block → auto
                auto_value
            } else {
                // Blink: (percentage / 100) * containing_block_size
                // Div multiplies first, so 33.333332% of 300 is exactly 100.
                LayoutUnit::from_f32(containing_block_size.to_f32() * length.value() / 100.0)
            }
        }
        LengthType::Auto => auto_value,
        LengthType::None => none_value,
        LengthType::Calculated => {
            // calc(<percent>% ± <px>px): resolve percent then add offset.
            if containing_block_size.is_indefinite() {
                auto_value
            } else {
                LayoutUnit::from_f32(calc_value(length, containing_block_size.to_f32()))
            }
        }
        // Intrinsic sizes resolved elsewhere.
        _ => auto_value,
    }
}

/// A `Calculated` length against `basis`: Blink's
/// `CalculationValue::Evaluate`, pixels plus percent / 100 of the basis.
pub(crate) fn calc_value(length: &Length, basis: f32) -> f32 {
    let value = length.value() / 100.0 * basis + length.calc_offset();
    if length.is_non_negative_calc() && value < 0.0 {
        0.0
    } else {
        value
    }
}

/// Whether a maximum size has no effect: a value with a percentage against an
/// indefinite base behaves as `none` (Blink's `length_utils.cc`).
pub(crate) fn max_size_is_indefinite(length: &Length, containing_block_size: LayoutUnit) -> bool {
    containing_block_size.is_indefinite() && (length.is_percent() || length.is_calculated())
}

/// Resolve a minimum size. Blink's `ResolveInlineLengthInternal` and its block
/// counterpart resolve a minimum's percentage against zero when the base is
/// indefinite, so the definite part of a `calc()` still applies:
/// `min-height: calc(0% + 40px)` is 40px where `height` would be `auto`.
pub(crate) fn resolve_min_size(length: &Length, containing_block_size: LayoutUnit) -> LayoutUnit {
    if length.is_calculated() && containing_block_size.is_indefinite() {
        LayoutUnit::from_f32(calc_value(length, 0.0))
    } else {
        resolve_length(
            length,
            containing_block_size,
            LayoutUnit::zero(),
            LayoutUnit::zero(),
        )
    }
}

/// Resolve a padding/margin length. Same as `resolve_length` but auto is
/// resolved against the inline size (for margins) or treated as 0 (for padding).
pub fn resolve_margin_or_padding(
    length: &Length,
    containing_inline_size: LayoutUnit,
) -> LayoutUnit {
    match length.length_type() {
        LengthType::Fixed => LayoutUnit::from_f32(length.value()),
        LengthType::Percent => {
            if containing_inline_size.is_indefinite() {
                LayoutUnit::zero()
            } else {
                LayoutUnit::from_f32(length.value() / 100.0 * containing_inline_size.to_f32())
            }
        }
        // Auto margins are resolved later during layout (centering, etc.)
        // For now return 0 — the block layout algorithm handles auto margins.
        LengthType::Auto => LayoutUnit::zero(),
        LengthType::Calculated => {
            if containing_inline_size.is_indefinite() {
                LayoutUnit::zero()
            } else {
                LayoutUnit::from_f32(calc_value(length, containing_inline_size.to_f32()))
            }
        }
        _ => LayoutUnit::zero(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calc_value_keeps_its_range() {
        let any = Length::calc_percent_px(10.0, -50.0);
        assert_eq!(calc_value(&any, 100.0), -40.0);
        let non_negative = any.with_non_negative_calc();
        assert_eq!(calc_value(&non_negative, 100.0), 0.0);
        assert_eq!(calc_value(&non_negative, 1000.0), 50.0);
    }

    #[test]
    fn resolve_fixed() {
        let l = Length::px(100.0);
        let result = resolve_length(
            &l,
            LayoutUnit::from_i32(500),
            LayoutUnit::zero(),
            LayoutUnit::max(),
        );
        assert_eq!(result.to_i32(), 100);
    }

    #[test]
    fn resolve_percent() {
        let l = Length::percent(50.0);
        let result = resolve_length(
            &l,
            LayoutUnit::from_i32(400),
            LayoutUnit::zero(),
            LayoutUnit::max(),
        );
        assert_eq!(result.to_i32(), 200);
    }

    #[test]
    fn resolve_auto() {
        let l = Length::auto();
        let result = resolve_length(
            &l,
            LayoutUnit::from_i32(400),
            LayoutUnit::from_i32(999),
            LayoutUnit::max(),
        );
        assert_eq!(result.to_i32(), 999);
    }

    #[test]
    fn resolve_none() {
        let l = Length::none();
        let result = resolve_length(
            &l,
            LayoutUnit::from_i32(400),
            LayoutUnit::zero(),
            LayoutUnit::max(),
        );
        assert_eq!(result, LayoutUnit::max());
    }

    #[test]
    fn resolve_percent_against_indefinite() {
        let l = Length::percent(50.0);
        let indef = LayoutUnit::from_raw(-64); // kIndefiniteSize
        let result = resolve_length(&l, indef, LayoutUnit::from_i32(42), LayoutUnit::max());
        // Percentage against indefinite → auto value
        assert_eq!(result.to_i32(), 42);
    }

    #[test]
    fn resolve_calc_percent_px() {
        // calc(50% - 10px) against 400px → 200 - 10 = 190
        let l = Length::calc_percent_px(50.0, -10.0);
        let result = resolve_length(
            &l,
            LayoutUnit::from_i32(400),
            LayoutUnit::zero(),
            LayoutUnit::max(),
        );
        assert_eq!(result.to_i32(), 190);
    }

    #[test]
    fn resolve_calc_percent_px_positive_offset() {
        // calc(25% + 20px) against 200px → 50 + 20 = 70
        let l = Length::calc_percent_px(25.0, 20.0);
        let result = resolve_length(
            &l,
            LayoutUnit::from_i32(200),
            LayoutUnit::zero(),
            LayoutUnit::max(),
        );
        assert_eq!(result.to_i32(), 70);
    }

    #[test]
    fn resolve_calc_against_indefinite() {
        let l = Length::calc_percent_px(50.0, -10.0);
        let indef = LayoutUnit::from_raw(-64);
        let result = resolve_length(&l, indef, LayoutUnit::from_i32(42), LayoutUnit::max());
        assert_eq!(result.to_i32(), 42);
    }
}
