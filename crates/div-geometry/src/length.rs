//! One CSS sizing value: a length, a percentage, a mixture of the two, a sizing
//! keyword or a flexible length.
//!
//! A [`Length`] is a computed value. Turning it into a used size needs the
//! containing block and the contents, so that is left to layout. This module
//! stores the value and says what kind it is.
//!
//! Comments cite these specifications by their short names:
//!
//! - CSS Values 4: CSS Values and Units Module Level 4
//! - CSS Sizing 3 and CSS Sizing 4: CSS Box Sizing Module Level 3 and Level 4
//! - CSS Flexbox 1: CSS Flexible Box Layout Module Level 1
//! - CSS Grid 2: CSS Grid Layout Module Level 2

mod calc;

pub use calc::CalcTree;

/// The kind of value a [`Length`] holds.
///
/// The representation and the numbers are part of this crate's interface. No
/// specification defines them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum LengthType {
    /// `auto`: the layout mode chooses the size (CSS Sizing 3 § 3.2, "Sizing
    /// Values").
    Auto = 0,
    /// A `<percentage>` (CSS Values 4 § 5.5, "Percentages").
    Percent = 1,
    /// A `<length>` in pixels (CSS Values 4 § 6, "Distance Units").
    Fixed = 2,
    /// `min-content` (CSS Sizing 3 § 3.2, "Sizing Values").
    MinContent = 3,
    /// `max-content` (CSS Sizing 3 § 3.2, "Sizing Values").
    MaxContent = 4,
    /// An intrinsic minimum size. The specifications above have no keyword for
    /// it, and no constructor builds it.
    MinIntrinsic = 5,
    /// `stretch` (CSS Sizing 3 § 3.2, "Sizing Values").
    Stretch = 6,
    /// The keyword `fit-content` (CSS Sizing 3 § 3.2, "Sizing Values") or the
    /// function `fit-content()` (CSS Sizing 4 § 3.2, "New Sizing Values").
    FitContent = 7,
    /// The sum of a `<percentage>` and a `<length>`, as `calc()` writes it (CSS
    /// Values 4 § 5.6, "Mixing Percentages and Dimensions").
    Calculated = 8,
    /// A `<flex>` in `fr` (CSS Grid 2 § 7.2.4, "Flexible Lengths").
    Flex = 9,
    /// `none`: the size has no limit (CSS Sizing 3 § 3.2, "Sizing Values").
    None = 10,
    /// `content`, a value of `flex-basis` (CSS Flexbox 1 § 7.1, "The flex
    /// Shorthand").
    Content = 11,
}

/// A computed `<length-percentage>`, sizing keyword or `<flex>`.
///
/// Numbers are kept exactly as given. They are not range checked, because the
/// allowed range belongs to the property (CSS Values 4 § 10.12, "Range
/// Checking"). A mixture is not simplified, because a zero percentage still
/// makes it depend on a basis (CSS Values 4 § 10.11, "Computed Value").
#[derive(Debug, Clone, Copy)]
pub struct Length {
    length_type: LengthType,
    /// The pixels, the percentage or the flex factor. For a mixture and for a
    /// `fit-content()` argument, the percentage part.
    value: f32,
    /// The pixel part of a mixture or of a `fit-content()` argument.
    calc_offset: f32,
    /// Whether a mixture that resolves below zero is clamped to zero.
    non_negative: bool,
    /// Whether `fit-content` was given an argument. The numbers cannot say so,
    /// because `fit-content(0px)` is not the keyword.
    fit_content_function: bool,
    /// Which calculation tree a mixture stands for: one plus its position in
    /// the store kept by the `calc` child module, or 0 for none.
    ///
    /// The computed value of a math function is its calculation tree,
    /// simplified as far as computed-value information allows (CSS Values 4
    /// § 10.10, "Internal Representation", and § 10.11, "Computed Value").
    /// When `min()`, `max()` or `clamp()` (CSS Values 4 § 10.2, "Comparison
    /// Functions") keeps a percentage, that tree is not one percentage plus
    /// one length, so `value` and `calc_offset` cannot hold it. Only the
    /// `calc` child module sets this, on a [`LengthType::Calculated`] value;
    /// every constructor here gives 0, and then the numbers are the whole
    /// value. Otherwise the numbers are derived from the tree, and equality
    /// compares the index instead of them.
    calc_tree: u32,
}

impl Length {
    const fn new(length_type: LengthType, value: f32, calc_offset: f32) -> Self {
        Self {
            length_type,
            value,
            calc_offset,
            non_negative: false,
            fit_content_function: false,
            calc_tree: 0,
        }
    }

    const fn keyword(length_type: LengthType) -> Self {
        Self::new(length_type, 0.0, 0.0)
    }

    const fn fit_content_argument(percent: f32, px: f32) -> Self {
        Self {
            fit_content_function: true,
            ..Self::new(LengthType::FitContent, percent, px)
        }
    }

    /// `0px` (CSS Values 4 § 6, "Distance Units").
    #[inline]
    pub const fn zero() -> Self {
        Self::px(0.0)
    }

    /// `auto` (CSS Sizing 3 § 3.2, "Sizing Values").
    #[inline]
    pub const fn auto() -> Self {
        Self::keyword(LengthType::Auto)
    }

    /// `none` (CSS Sizing 3 § 3.2, "Sizing Values").
    #[inline]
    pub const fn none() -> Self {
        Self::keyword(LengthType::None)
    }

    /// A `<length>` in `px`, the unit that computed lengths use (CSS Values 4
    /// § 6, "Distance Units").
    #[inline]
    pub const fn px(value: f32) -> Self {
        Self::new(LengthType::Fixed, value, 0.0)
    }

    /// A `<percentage>`: `percent(50.0)` is `50%` (CSS Values 4 § 5.5,
    /// "Percentages").
    #[inline]
    pub const fn percent(value: f32) -> Self {
        Self::new(LengthType::Percent, value, 0.0)
    }

    /// `min-content` (CSS Sizing 3 § 3.2, "Sizing Values").
    #[inline]
    pub const fn min_content() -> Self {
        Self::keyword(LengthType::MinContent)
    }

    /// `max-content` (CSS Sizing 3 § 3.2, "Sizing Values").
    #[inline]
    pub const fn max_content() -> Self {
        Self::keyword(LengthType::MaxContent)
    }

    /// `stretch` (CSS Sizing 3 § 3.2, "Sizing Values").
    #[inline]
    pub const fn stretch() -> Self {
        Self::keyword(LengthType::Stretch)
    }

    /// The keyword `fit-content`, which fits the contents into the available
    /// space (CSS Sizing 3 § 3.2, "Sizing Values").
    #[inline]
    pub const fn fit_content() -> Self {
        Self::keyword(LengthType::FitContent)
    }

    /// `fit-content(<length>)`, which fits the contents into `px` pixels (CSS
    /// Sizing 4 § 3.2, "New Sizing Values").
    #[inline]
    pub const fn fit_content_px(px: f32) -> Self {
        Self::fit_content_argument(0.0, px)
    }

    /// `fit-content(<percentage>)`, which fits the contents into `percent` per
    /// cent of the basis (CSS Sizing 4 § 3.2, "New Sizing Values").
    #[inline]
    pub const fn fit_content_percent(percent: f32) -> Self {
        Self::fit_content_argument(percent, 0.0)
    }

    /// `content`, a value of `flex-basis` (CSS Flexbox 1 § 7.1, "The flex
    /// Shorthand").
    #[inline]
    pub const fn content() -> Self {
        Self::keyword(LengthType::Content)
    }

    /// A `<flex>`: `flex(2.0)` is `2fr` (CSS Grid 2 § 7.2.4, "Flexible
    /// Lengths").
    #[inline]
    pub const fn flex(factor: f32) -> Self {
        Self::new(LengthType::Flex, factor, 0.0)
    }

    /// A mixture: `calc_percent_px(50.0, -10.0)` is `calc(50% - 10px)` (CSS
    /// Values 4 § 5.6, "Mixing Percentages and Dimensions").
    ///
    /// The result is [`LengthType::Calculated`] even if a term is zero.
    #[inline]
    pub const fn calc_percent_px(percent: f32, px: f32) -> Self {
        Self::new(LengthType::Calculated, percent, px)
    }

    /// Whether this is `auto` (CSS Sizing 3 § 3.2, "Sizing Values").
    #[inline]
    pub const fn is_auto(&self) -> bool {
        matches!(self.length_type, LengthType::Auto)
    }

    /// Whether this is a `<length>` (CSS Values 4 § 6, "Distance Units").
    #[inline]
    pub const fn is_fixed(&self) -> bool {
        matches!(self.length_type, LengthType::Fixed)
    }

    /// Whether this is a `<percentage>` (CSS Values 4 § 5.5, "Percentages"). A
    /// mixture is not one; see [`Self::is_calculated`].
    #[inline]
    pub const fn is_percent(&self) -> bool {
        matches!(self.length_type, LengthType::Percent)
    }

    /// Whether this is `none` (CSS Sizing 3 § 3.2, "Sizing Values").
    #[inline]
    pub const fn is_none(&self) -> bool {
        matches!(self.length_type, LengthType::None)
    }

    /// Whether this is a mixture of a `<percentage>` and a `<length>` (CSS
    /// Values 4 § 5.6, "Mixing Percentages and Dimensions").
    #[inline]
    pub const fn is_calculated(&self) -> bool {
        matches!(self.length_type, LengthType::Calculated)
    }

    /// Whether this is `min-content` (CSS Sizing 3 § 3.2, "Sizing Values").
    #[inline]
    pub const fn is_min_content(&self) -> bool {
        matches!(self.length_type, LengthType::MinContent)
    }

    /// Whether this is `max-content` (CSS Sizing 3 § 3.2, "Sizing Values").
    #[inline]
    pub const fn is_max_content(&self) -> bool {
        matches!(self.length_type, LengthType::MaxContent)
    }

    /// Whether this is `stretch` (CSS Sizing 3 § 3.2, "Sizing Values").
    #[inline]
    pub const fn is_stretch(&self) -> bool {
        matches!(self.length_type, LengthType::Stretch)
    }

    /// Whether this is the keyword `fit-content` (CSS Sizing 3 § 3.2, "Sizing
    /// Values") or the function `fit-content()` (CSS Sizing 4 § 3.2, "New
    /// Sizing Values").
    #[inline]
    pub const fn is_fit_content(&self) -> bool {
        matches!(self.length_type, LengthType::FitContent)
    }

    /// Whether this is the function `fit-content()`, whose argument replaces
    /// the available space that the keyword uses (CSS Sizing 4 § 3.2, "New
    /// Sizing Values").
    #[inline]
    pub const fn is_fit_content_function(&self) -> bool {
        self.fit_content_function
    }

    /// Whether the size comes from the contents of the box: an intrinsic size
    /// (CSS Sizing 3 § 5, "Intrinsic Size Determination"), either form of
    /// `fit-content`, which intrinsic sizes bound (CSS Sizing 3 § 2.1, "Auto Box
    /// Sizes"), or `content` (CSS Flexbox 1 § 7.1, "The flex Shorthand").
    ///
    /// `stretch` is not included, because it fills the containing block (CSS
    /// Sizing 3 § 4.2, "Stretch-fit Sizing"). Nor is `auto`, which depends on
    /// the layout mode.
    #[inline]
    pub const fn is_content_or_intrinsic(&self) -> bool {
        matches!(
            self.length_type,
            LengthType::MinContent
                | LengthType::MaxContent
                | LengthType::MinIntrinsic
                | LengthType::FitContent
                | LengthType::Content
        )
    }

    /// Whether this is a `<length-percentage>`: a length, a percentage or a
    /// mixture of the two (CSS Values 4 § 5.6, "Mixing Percentages and
    /// Dimensions").
    #[inline]
    pub const fn is_specified(&self) -> bool {
        matches!(
            self.length_type,
            LengthType::Fixed | LengthType::Percent | LengthType::Calculated
        )
    }

    /// The number of a `<length>` in pixels, of a `<percentage>` or of a
    /// `<flex>`. For a mixture (CSS Values 4 § 5.6, "Mixing Percentages and
    /// Dimensions") and for a `fit-content()` argument, the percentage part.
    /// Zero for a keyword.
    #[inline]
    pub const fn value(&self) -> f32 {
        self.value
    }

    /// The kind of value this is.
    #[inline]
    pub const fn length_type(&self) -> LengthType {
        self.length_type
    }

    /// The pixel part of a mixture (CSS Values 4 § 5.6, "Mixing Percentages and
    /// Dimensions") or of a `fit-content()` argument. Zero for anything else.
    #[inline]
    pub const fn calc_offset(&self) -> f32 {
        self.calc_offset
    }
}

impl PartialEq for Length {
    /// Whether both are the same kind of value with the same numbers. `0px` and
    /// `0%` differ, because only the percentage depends on a basis (CSS Values 4
    /// § 5.5, "Percentages"). Lengths that stand for different calculation
    /// trees, or of which only one stands for a tree, differ even when their
    /// numbers agree, because the numbers do not describe a tree (CSS Values 4
    /// § 10.10, "Internal Representation"). Lengths that stand for the same
    /// tree are compared by that tree and their value range, not by the numbers
    /// derived from it, so such a length equals itself even when those numbers
    /// are NaN (CSS Values 4 § 10.9.1, "Infinities, NaN, and Signed Zero").
    fn eq(&self, other: &Self) -> bool {
        if self.length_type != other.length_type || self.calc_tree != other.calc_tree {
            return false;
        }
        match self.length_type {
            LengthType::Fixed | LengthType::Percent | LengthType::Flex => self.value == other.value,
            LengthType::Calculated => {
                self.non_negative == other.non_negative
                    && (self.calc_tree != 0
                        || (self.value == other.value && self.calc_offset == other.calc_offset))
            }
            LengthType::FitContent => {
                self.value == other.value
                    && self.calc_offset == other.calc_offset
                    && self.fit_content_function == other.fit_content_function
            }
            LengthType::Auto
            | LengthType::None
            | LengthType::MinContent
            | LengthType::MaxContent
            | LengthType::MinIntrinsic
            | LengthType::Stretch
            | LengthType::Content => true,
        }
    }
}

impl Default for Length {
    /// `0px`. This is part of the crate's interface; no specification defines
    /// it. The initial value of a property comes from that property.
    fn default() -> Self {
        Self::zero()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructors_set_the_type_and_the_numbers_in_const_contexts() {
        const LENGTHS: [(Length, LengthType, f32, f32); 14] = [
            (Length::zero(), LengthType::Fixed, 0.0, 0.0),
            (Length::auto(), LengthType::Auto, 0.0, 0.0),
            (Length::none(), LengthType::None, 0.0, 0.0),
            (Length::px(-1.5), LengthType::Fixed, -1.5, 0.0),
            (Length::percent(50.0), LengthType::Percent, 50.0, 0.0),
            (Length::min_content(), LengthType::MinContent, 0.0, 0.0),
            (Length::max_content(), LengthType::MaxContent, 0.0, 0.0),
            (Length::stretch(), LengthType::Stretch, 0.0, 0.0),
            (Length::fit_content(), LengthType::FitContent, 0.0, 0.0),
            (
                Length::fit_content_px(40.0),
                LengthType::FitContent,
                0.0,
                40.0,
            ),
            (
                Length::fit_content_percent(25.0),
                LengthType::FitContent,
                25.0,
                0.0,
            ),
            (Length::content(), LengthType::Content, 0.0, 0.0),
            (Length::flex(2.0), LengthType::Flex, 2.0, 0.0),
            (
                Length::calc_percent_px(50.0, 500.0),
                LengthType::Calculated,
                50.0,
                500.0,
            ),
        ];
        for (length, length_type, value, calc_offset) in LENGTHS {
            assert_eq!(length.length_type(), length_type, "{length:?}");
            assert_eq!(length.value().to_bits(), value.to_bits(), "{length:?}");
            assert_eq!(
                length.calc_offset().to_bits(),
                calc_offset.to_bits(),
                "{length:?}"
            );
        }
    }

    #[test]
    fn each_kind_answers_to_its_own_predicates_only() {
        type Predicate = (&'static str, fn(&Length) -> bool);
        let predicates: [Predicate; 12] = [
            ("auto", Length::is_auto),
            ("none", Length::is_none),
            ("fixed", Length::is_fixed),
            ("percent", Length::is_percent),
            ("calculated", Length::is_calculated),
            ("min-content", Length::is_min_content),
            ("max-content", Length::is_max_content),
            ("stretch", Length::is_stretch),
            ("fit-content", Length::is_fit_content),
            ("fit-content()", Length::is_fit_content_function),
            ("specified", Length::is_specified),
            ("from contents", Length::is_content_or_intrinsic),
        ];
        let cases: [(Length, &[&str]); 14] = [
            (Length::auto(), &["auto"]),
            (Length::none(), &["none"]),
            (Length::zero(), &["fixed", "specified"]),
            (Length::percent(0.0), &["percent", "specified"]),
            (
                Length::calc_percent_px(0.0, 0.0),
                &["calculated", "specified"],
            ),
            (Length::min_content(), &["min-content", "from contents"]),
            (Length::max_content(), &["max-content", "from contents"]),
            (
                Length::keyword(LengthType::MinIntrinsic),
                &["from contents"],
            ),
            (Length::fit_content(), &["fit-content", "from contents"]),
            (
                Length::fit_content_px(40.0),
                &["fit-content", "fit-content()", "from contents"],
            ),
            (
                Length::fit_content_percent(25.0),
                &["fit-content", "fit-content()", "from contents"],
            ),
            (Length::content(), &["from contents"]),
            (Length::stretch(), &["stretch"]),
            (Length::flex(1.0), &[]),
        ];
        for (length, expected) in cases {
            let answers: Vec<&str> = predicates
                .iter()
                .filter(|(_, predicate)| predicate(&length))
                .map(|(name, _)| *name)
                .collect();
            assert_eq!(answers, expected, "{length:?}");
        }
    }

    /// Chromium 147 computes `max-width: calc(0% + 40px)` to itself, not to
    /// `40px` (`tests/fidelity/fixtures/calc-sizing-v1`).
    #[test]
    fn a_mixture_keeps_its_zero_terms() {
        assert_ne!(Length::calc_percent_px(0.0, 40.0), Length::px(40.0));
        assert_ne!(Length::calc_percent_px(25.0, 0.0), Length::percent(25.0));
    }

    #[test]
    fn a_zero_argument_does_not_make_fit_content_the_keyword() {
        for function in [
            Length::fit_content_px(0.0),
            Length::fit_content_percent(0.0),
        ] {
            assert!(function.is_fit_content_function());
            assert_ne!(function, Length::fit_content());
        }
    }

    #[test]
    fn numbers_keep_their_bits() {
        for number in [-0.0_f32, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let bits = number.to_bits();
            assert_eq!(Length::px(number).value().to_bits(), bits);
            assert_eq!(Length::percent(number).value().to_bits(), bits);
            assert_eq!(Length::flex(number).value().to_bits(), bits);
            assert_eq!(Length::fit_content_px(number).calc_offset().to_bits(), bits);
            assert_eq!(Length::fit_content_percent(number).value().to_bits(), bits);
            let mixture = Length::calc_percent_px(number, number);
            assert_eq!(mixture.value().to_bits(), bits);
            assert_eq!(mixture.calc_offset().to_bits(), bits);
        }
    }

    #[test]
    fn equal_lengths_have_the_same_type_and_numbers() {
        for length in [
            Length::auto(),
            Length::px(8.0),
            Length::percent(8.0),
            Length::flex(8.0),
            Length::calc_percent_px(8.0, 4.0),
            Length::fit_content(),
            Length::fit_content_px(8.0),
        ] {
            let copy = length;
            assert_eq!(length, copy);
        }
        for (left, right) in [
            (Length::auto(), Length::none()),
            (Length::px(0.0), Length::percent(0.0)),
            (Length::px(8.0), Length::px(9.0)),
            (Length::percent(8.0), Length::percent(9.0)),
            (Length::flex(1.0), Length::flex(2.0)),
            (
                Length::calc_percent_px(8.0, 4.0),
                Length::calc_percent_px(9.0, 4.0),
            ),
            (
                Length::calc_percent_px(8.0, 4.0),
                Length::calc_percent_px(8.0, 5.0),
            ),
            (Length::fit_content_px(8.0), Length::fit_content_px(9.0)),
            (
                Length::fit_content_px(8.0),
                Length::fit_content_percent(8.0),
            ),
        ] {
            assert_ne!(left, right);
        }
    }

    #[test]
    fn constructors_give_no_calculation_tree() {
        for length in [
            Length::zero(),
            Length::auto(),
            Length::none(),
            Length::px(8.0),
            Length::percent(8.0),
            Length::min_content(),
            Length::max_content(),
            Length::stretch(),
            Length::fit_content(),
            Length::fit_content_px(8.0),
            Length::fit_content_percent(8.0),
            Length::content(),
            Length::flex(8.0),
            Length::calc_percent_px(8.0, 4.0),
            Length::default(),
        ] {
            assert_eq!(length.calc_tree, 0, "{length:?}");
        }
    }

    #[test]
    fn equality_compares_the_calculation_tree() {
        let plain = Length::calc_percent_px(8.0, 4.0);
        let first = Length {
            calc_tree: 1,
            ..plain
        };
        let second = Length {
            calc_tree: 2,
            ..plain
        };
        assert_ne!(plain, first);
        assert_ne!(first, second);
        let copy = first;
        assert_eq!(first, copy);
    }

    #[test]
    fn a_tree_equals_itself_when_its_derived_numbers_are_nan() {
        let tree = CalcTree::Linear {
            percent: f32::INFINITY,
            px: 0.0,
        };
        let length = Length::calc_tree(tree.clone());
        assert!(length.value().is_nan());
        assert!(length.calc_offset().is_nan());
        let copy = length;
        assert_eq!(length, copy);
        assert_eq!(length, Length::calc_tree(tree));
        assert_ne!(length, length.with_non_negative_calc());
    }

    #[test]
    fn numbers_compare_as_floating_point() {
        assert_eq!(Length::px(0.0), Length::px(-0.0));
        assert_ne!(Length::px(f32::NAN), Length::px(f32::NAN));
        assert_ne!(
            Length::calc_percent_px(f32::NAN, 0.0),
            Length::calc_percent_px(f32::NAN, 0.0)
        );
    }

    #[test]
    fn the_default_is_a_fixed_zero() {
        assert_eq!(Length::default(), Length::px(0.0));
    }
}
