//! The value range of a `Calculated` length.
//!
//! `width`, `height` and their minimums and maximums clamp a negative `calc()`
//! to zero when it is evaluated, as Blink's `CalculationValue` with a
//! non-negative value range does. Margins and insets keep a negative result,
//! and both are resolved by the same code, so the range travels with the value.

use super::{Length, LengthType};

impl Length {
    /// This length with a non-negative value range, if it is `Calculated`.
    /// Other types are unchanged.
    #[doc(hidden)]
    #[inline]
    pub const fn with_non_negative_calc(mut self) -> Self {
        if matches!(self.length_type, LengthType::Calculated) {
            self.non_negative = true;
        }
        self
    }

    /// Whether this is a `Calculated` length with a non-negative value range.
    #[doc(hidden)]
    #[inline]
    pub const fn is_non_negative_calc(&self) -> bool {
        self.non_negative
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_value_range_is_part_of_a_length() {
        let any = Length::calc_percent_px(10.0, -50.0);
        let non_negative = any.with_non_negative_calc();
        assert!(!any.is_non_negative_calc());
        assert!(non_negative.is_non_negative_calc());
        assert_ne!(any, non_negative);
    }

    #[test]
    fn only_calc_takes_a_value_range() {
        assert_eq!(Length::px(-5.0).with_non_negative_calc(), Length::px(-5.0));
        assert_eq!(
            Length::percent(5.0).with_non_negative_calc(),
            Length::percent(5.0)
        );
        assert!(!Length::px(-5.0)
            .with_non_negative_calc()
            .is_non_negative_calc());
    }
}
