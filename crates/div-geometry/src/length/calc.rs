//! The value range of a `Calculated` length.
//!
//! `width`, `height` and their minimums and maximums clamp a negative `calc()`
//! to zero when it is evaluated, as Blink's `CalculationValue` with a
//! non-negative value range does. Margins and insets keep a negative result,
//! and both are resolved by the same code, so the range travels with the value.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{OnceLock, RwLock};

use super::{Length, LengthType};

/// A calculation no `percent + pixels` pair can hold: `min()`, `max()` or
/// `clamp()` with a percentage in it.
#[derive(Debug, Clone, PartialEq)]
pub enum CalcTree {
    /// `percent`% of the basis plus `px` pixels.
    Linear {
        /// Percent of the basis.
        percent: f32,
        /// Pixels.
        px: f32,
    },
    /// The smallest operand.
    Min(Vec<CalcTree>),
    /// The largest operand.
    Max(Vec<CalcTree>),
    /// The sum of the operands.
    Sum(Vec<CalcTree>),
    /// A number times the operand.
    Scale(f32, Box<CalcTree>),
}

impl CalcTree {
    /// The value in pixels for a percentage basis.
    pub fn evaluate(&self, basis: f32) -> f32 {
        match self {
            Self::Linear { percent, px } => percent / 100.0 * basis + px,
            Self::Min(operands) => operands
                .iter()
                .map(|operand| operand.evaluate(basis))
                .fold(f32::INFINITY, f32::min),
            Self::Max(operands) => operands
                .iter()
                .map(|operand| operand.evaluate(basis))
                .fold(f32::NEG_INFINITY, f32::max),
            Self::Sum(operands) => operands.iter().map(|operand| operand.evaluate(basis)).sum(),
            Self::Scale(factor, operand) => factor * operand.evaluate(basis),
        }
    }

    /// The same calculation with every pixel value multiplied by `zoom`.
    pub fn zoomed(&self, zoom: f64) -> Self {
        let all = |operands: &[Self]| operands.iter().map(|one| one.zoomed(zoom)).collect();
        match self {
            Self::Linear { percent, px } => Self::Linear {
                percent: *percent,
                px: (f64::from(*px) * zoom) as f32,
            },
            Self::Min(operands) => Self::Min(all(operands)),
            Self::Max(operands) => Self::Max(all(operands)),
            Self::Sum(operands) => Self::Sum(all(operands)),
            Self::Scale(factor, operand) => Self::Scale(*factor, Box::new(operand.zoomed(zoom))),
        }
    }
}

/// Every distinct tree made so far. A `Length` is `Copy`, so it holds an index;
/// a style sheet has few of them, and an entry is never removed. A program can
/// compute new ones for weeks, so finding one takes no longer with more.
#[derive(Default)]
struct Trees {
    by_index: Vec<&'static CalcTree>,
    /// By the hash of the tree.
    indexes: HashMap<u64, Vec<usize>>,
}

fn trees() -> &'static RwLock<Trees> {
    static TREES: OnceLock<RwLock<Trees>> = OnceLock::new();
    TREES.get_or_init(RwLock::default)
}

/// The bits of a number, the same for both zeros.
fn bits(number: f32) -> u32 {
    (number + 0.0).to_bits()
}

impl CalcTree {
    fn same(&self, other: &Self) -> bool {
        let all = |one: &[Self], two: &[Self]| {
            one.len() == two.len() && one.iter().zip(two).all(|(one, two)| one.same(two))
        };
        match (self, other) {
            (
                Self::Linear { percent, px },
                Self::Linear {
                    percent: other_percent,
                    px: other_px,
                },
            ) => bits(*percent) == bits(*other_percent) && bits(*px) == bits(*other_px),
            (Self::Min(one), Self::Min(two))
            | (Self::Max(one), Self::Max(two))
            | (Self::Sum(one), Self::Sum(two)) => all(one, two),
            (Self::Scale(one, operand), Self::Scale(two, other)) => {
                bits(*one) == bits(*two) && operand.same(other)
            }
            _ => false,
        }
    }

    fn hash_bits(&self, state: &mut impl Hasher) {
        std::mem::discriminant(self).hash(state);
        match self {
            Self::Linear { percent, px } => (bits(*percent), bits(*px)).hash(state),
            Self::Min(operands) | Self::Max(operands) | Self::Sum(operands) => {
                operands.len().hash(state);
                for operand in operands {
                    operand.hash_bits(state);
                }
            }
            Self::Scale(factor, operand) => {
                bits(*factor).hash(state);
                operand.hash_bits(state);
            }
        }
    }
}

impl Trees {
    fn index(&mut self, tree: CalcTree) -> usize {
        let mut hasher = DefaultHasher::new();
        tree.hash_bits(&mut hasher);
        let known = self.indexes.entry(hasher.finish()).or_default();
        if let Some(&index) = known.iter().find(|&&at| self.by_index[at].same(&tree)) {
            return index;
        }
        let index = self.by_index.len();
        known.push(index);
        self.by_index.push(Box::leak(Box::new(tree)));
        index
    }
}

impl Length {
    /// A `Calculated` length with `min()`, `max()` or `clamp()` in it.
    #[doc(hidden)]
    pub fn calc_tree(tree: CalcTree) -> Self {
        // What code that reads only the percentage and the offset sees.
        let (percent, px) = (
            tree.evaluate(100.0) - tree.evaluate(0.0),
            tree.evaluate(0.0),
        );
        let mut trees = trees().write().unwrap_or_else(|error| error.into_inner());
        let index = trees.index(tree);
        Self {
            calc_tree: index as u32 + 1,
            // A percentage of zero would read as a plain pixel value.
            ..Self::calc_percent_px(if percent == 0.0 { 1.0 } else { percent }, px)
        }
    }

    /// The calculation of a length made with [`Length::calc_tree`].
    #[doc(hidden)]
    pub fn tree(&self) -> Option<&'static CalcTree> {
        let index = (self.calc_tree as usize).checked_sub(1)?;
        let trees = trees().read().unwrap_or_else(|error| error.into_inner());
        trees.by_index.get(index).copied()
    }

    /// A `Calculated` length against a percentage basis, in pixels, before
    /// its value range applies.
    #[doc(hidden)]
    #[inline]
    pub fn calculated(&self, basis: f32) -> f32 {
        if self.calc_tree != 0 {
            if let Some(tree) = self.tree() {
                return tree.evaluate(basis);
            }
        }
        self.value / 100.0 * basis + self.calc_offset
    }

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
    fn a_tree_is_evaluated_against_its_basis() {
        let linear = |percent, px| CalcTree::Linear { percent, px };
        let tree = CalcTree::Min(vec![linear(100.0, 0.0), linear(0.0, 500.0)]);
        let length = Length::calc_tree(tree.clone());
        assert!(length.is_calculated());
        assert_eq!(length, Length::calc_tree(tree));
        assert_eq!(length.calculated(300.0), 300.0);
        assert_eq!(length.calculated(800.0), 500.0);
        assert_eq!(length.tree().unwrap().zoomed(2.0).evaluate(2000.0), 1000.0);
    }

    #[test]
    fn a_known_tree_is_found_among_many() {
        let tree = |number: usize| {
            let part = |percent, px| CalcTree::Linear { percent, px };
            CalcTree::Max(vec![
                CalcTree::Sum(vec![part(50.0, 0.0), part(0.0, number as f32)]),
                CalcTree::Scale(0.5, Box::new(part(100.0, -0.0))),
            ])
        };
        let made: Vec<_> = (0..50_000)
            .map(|number| Length::calc_tree(tree(number)))
            .collect();
        for number in [0, 1, 25_000, 49_999] {
            assert_eq!(Length::calc_tree(tree(number)), made[number]);
            assert_eq!(made[number].tree(), Some(&tree(number)));
        }
        assert_ne!(made[0], made[1]);
        // The operands' order and kind are part of the calculation's text.
        let part = CalcTree::Linear {
            percent: 1.0,
            px: 2.0,
        };
        let min = Length::calc_tree(CalcTree::Min(vec![part.clone()]));
        assert_ne!(min, Length::calc_tree(CalcTree::Max(vec![part])));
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
