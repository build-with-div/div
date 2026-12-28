//! A length-percentage math function as a pixel part and a percent part.
//!
//! In a property whose percentages resolve against a length, a percentage in
//! a math function takes the type of a length with a percent hint (CSS Values
//! 4, section 10.9), so `calc(50% + 10px)` is a valid length. Its computed
//! value keeps the percentage, because the basis is known only at layout
//! (section 10.11: `calc(100% - 100% + 1px)` computes to `calc(0% + 1px)`).
//! Div stores such a value as "pixels plus percent of the basis", and this
//! module finds the two parts from the calculation tree.
//!
//! The tree is evaluated as a sum of terms, each a coefficient times a power
//! of the percentage and a power of the length (section 10.9 gives every
//! value such a type, a map of base types to powers). Sums combine the terms
//! of equal powers (section 10.10.1, "combining similar units"), products
//! multiply every term of one side with every term of the other ("distributing
//! multiplication over sums"), and an inverse divides one term. The result has
//! two parts exactly when every term is a length to the power one or a
//! percentage to the power one; any other term, such as `%²/px`, needs the
//! basis to evaluate and cannot be stored as two parts.
//!
//! The parts are single precision. Each literal is resolved to pixels (or
//! kept in percent) in double precision, as the rest of `math.rs` does, and
//! then rounded once to `f32`; all arithmetic on the parts is in `f32`. The
//! Chrome 147 calc oracles (`calc-v1`, `calc-sizing-v1`,
//! `line-height-math-v1`) lay out exactly the boxes these parts give.

use super::{length_px, MathNode, MathOperation, MathOperator, MathResolver, MathUnit};

/// One term of a calculation: `coefficient × percent^percent × px^length`.
///
/// The powers are those of a CSS type (CSS Values 4, section 10.9) with the
/// percentage kept as its own base type, because its basis is not known yet.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Term {
    /// The power of the percentage.
    percent: i32,
    /// The power of the length, in pixels.
    length: i32,
    /// The factor, in percent and pixels to the powers above.
    coefficient: f32,
}

/// A sum of terms, each pair of powers at most once.
type Terms = Vec<Term>;

/// The most terms a value below the root may hold, as the root may hold
/// only a length term and a percentage term.
///
/// A value with more can never shrink back to two: a sum or a difference
/// keeps every pair of powers of its operands (CSS Values 4, section
/// 10.10.1, combining only identical units); a product's pairs are every sum
/// of one pair from each factor, at least as many as the larger factor has
/// (section 10.9, multiplying types); and the inverse of more than one term
/// is no sum of terms. So a value past the limit makes the answer `None`, and
/// stopping there keeps every step constant-time and the walk linear.
const MAX_TERMS: usize = 2;

/// `terms`, or `None` if it holds more than [`MAX_TERMS`].
fn within_limit(terms: Terms) -> Option<Terms> {
    (terms.len() <= MAX_TERMS).then_some(terms)
}

/// The pixel part and the percent part of a length-percentage calculation.
///
/// Returns `Some((pixels, percent))` when `node` equals `pixels` plus
/// `percent`% of the basis for every basis, with each relative length
/// resolved through `resolver` (CSS Values 4, sections 6.1 and 10.11) and
/// `50%` given as `50.0`. A part that does not occur is zero; a part that
/// occurs with a zero value is zero as well (section 10.10.1 keeps a zero
/// term, and the caller keeps the result a length-percentage).
///
/// Returns `None` when the calculation has a term that is not a length or a
/// percentage to the power one (such as the inverse of a sum, or a product
/// of percentages that no length cancels), when it is a plain number, and
/// when an operation has a number of operands its operator does not take.
///
/// Infinities and NaN pass through as IEEE-754 values (section 10.9.1); the
/// caller censors and clamps them as a top-level result (section 10.12).
///
/// The tree is walked with an explicit stack, once per node, so neither a
/// deep tree nor a long one can exhaust the call stack, and no value holds
/// more than [`MAX_TERMS`] terms, so the walk is linear in the size of the
/// tree.
pub(super) fn split_length_percent(node: &MathNode, resolver: &MathResolver) -> Option<(f32, f32)> {
    /// A node to evaluate, or an operation whose operands are evaluated.
    enum Step<'a> {
        Enter(&'a MathNode),
        Combine(&'a MathOperation),
    }

    let mut steps = vec![Step::Enter(node)];
    // The values of the operands evaluated so far, in tree order.
    let mut values: Vec<Terms> = Vec::new();
    while let Some(step) = steps.pop() {
        match step {
            Step::Enter(MathNode::Literal { value, unit }) => {
                values.push(vec![literal_term(*value, *unit, resolver)]);
            }
            Step::Enter(MathNode::Operation(operation)) => {
                steps.push(Step::Combine(operation));
                // Reversed, so the leftmost operand is evaluated first.
                steps.extend(operation.operands.iter().rev().map(Step::Enter));
            }
            Step::Combine(operation) => {
                let start = values.len().checked_sub(operation.operands.len())?;
                let result = combine(operation.operator, &values[start..])?;
                values.truncate(start);
                values.push(result);
            }
        }
    }
    match values.as_slice() {
        [terms] => parts(terms),
        _ => None,
    }
}

/// The term of a literal.
///
/// A number has no base type, a percentage is kept in percent, and a length
/// is resolved to pixels: absolute units by their fixed ratios (CSS Values 4,
/// section 6.2), font-relative and viewport units through the resolver
/// (section 6.1, and section 10.11 for doing so at computed-value time).
fn literal_term(value: f64, unit: MathUnit, resolver: &MathResolver) -> Term {
    let (percent, length, coefficient) = match unit {
        MathUnit::Number => (0, 0, value),
        MathUnit::Percent => (1, 0, value),
        _ => (0, 1, length_px(value, unit, resolver)),
    };
    Term {
        percent,
        length,
        coefficient: coefficient as f32,
    }
}

/// Adds `term` to `terms`, combined with the term of the same powers if
/// there is one (CSS Values 4, section 10.10.1: numeric values with
/// identical units combine, and a zero-valued term stays).
fn add_term(terms: &mut Terms, term: Term) {
    match terms
        .iter_mut()
        .find(|known| known.percent == term.percent && known.length == term.length)
    {
        Some(known) => known.coefficient += term.coefficient,
        None => terms.push(term),
    }
}

/// The product of two sums: every term of one times every term of the
/// other, the powers added (CSS Values 4, section 10.9, "multiply the
/// types"; section 10.10.1, distributing multiplication over sums).
///
/// `None` if a power leaves the range of `i32`, or if the product holds more
/// than [`MAX_TERMS`] terms. Both factors are within the limit, so this is
/// constant-time.
fn product(left: &[Term], right: &[Term]) -> Option<Terms> {
    let mut terms = Terms::with_capacity(left.len().max(right.len()));
    for first in left {
        for second in right {
            add_term(
                &mut terms,
                Term {
                    percent: first.percent.checked_add(second.percent)?,
                    length: first.length.checked_add(second.length)?,
                    coefficient: first.coefficient * second.coefficient,
                },
            );
        }
    }
    within_limit(terms)
}

/// The inverse of a single term: the reciprocal of its coefficient and its
/// powers negated (CSS Values 4, section 10.9, "inverting" a type; section
/// 10.10, the Invert node). Dividing by zero gives an infinity (section
/// 10.9.1).
///
/// The inverse of a sum of several terms is no sum of terms, so it is
/// `None`, as is a power that leaves the range of `i32`.
fn reciprocal(terms: &[Term]) -> Option<Terms> {
    let [term] = terms else {
        return None;
    };
    Some(vec![Term {
        percent: term.percent.checked_neg()?,
        length: term.length.checked_neg()?,
        coefficient: 1.0 / term.coefficient,
    }])
}

/// The value of an operation from the values of its operands (CSS Values 4,
/// section 10.10: Sum, Negate, Product and Invert nodes).
///
/// A sum or a product takes one operand or more, a subtraction or a
/// division two, an inverse one; any other count is `None`. Every operand
/// is within [`MAX_TERMS`], and a value past it is `None` as soon as it
/// appears, so each step costs a constant per operand.
fn combine(operator: MathOperator, operands: &[Terms]) -> Option<Terms> {
    match (operator, operands) {
        (MathOperator::Add, [first, rest @ ..]) => {
            let mut sum = first.clone();
            for term in rest.iter().flatten() {
                add_term(&mut sum, *term);
                if sum.len() > MAX_TERMS {
                    return None;
                }
            }
            Some(sum)
        }
        // `a - b` is `a + (-1 × b)`; in IEEE-754 `x + (-y)` is `x - y`.
        (MathOperator::Subtract, [left, right]) => {
            let mut difference = left.clone();
            for term in right {
                add_term(
                    &mut difference,
                    Term {
                        coefficient: -term.coefficient,
                        ..*term
                    },
                );
            }
            within_limit(difference)
        }
        (MathOperator::Multiply, [first, rest @ ..]) => rest
            .iter()
            .try_fold(first.clone(), |terms, operand| product(&terms, operand)),
        // `a / b` is `a × (1 / b)` (section 10.10).
        (MathOperator::Divide, [left, right]) => product(left, &reciprocal(right)?),
        (MathOperator::Invert, [operand]) => reciprocal(operand),
        _ => None,
    }
}

/// The pixel part and the percent part of a finished sum of terms, or
/// `None` if a term is anything but a length or a percentage to the power
/// one.
///
/// A term of another type is `None` whatever its coefficient, even zero: the
/// type of a calculation does not depend on its values (CSS Values 4,
/// section 10.9, "algebraic simplifications do not affect the validity").
fn parts(terms: &[Term]) -> Option<(f32, f32)> {
    if terms.is_empty() {
        return None;
    }
    let (mut pixels, mut percent) = (0.0, 0.0);
    for term in terms {
        match (term.percent, term.length) {
            (0, 1) => pixels = term.coefficient,
            (1, 0) => percent = term.coefficient,
            _ => return None,
        }
    }
    Some((pixels, percent))
}

#[cfg(test)]
mod tests {
    use super::super::{MathCategory, MathFunction, MathType};
    use super::*;
    use crate::LineHeight;
    use div_geometry::LayoutUnit;
    use std::path::PathBuf;

    // ---- Helpers ----

    fn resolver(font_size: f32) -> MathResolver {
        MathResolver {
            font_size,
            root_font_size: 16.0,
            viewport: (800.0, 600.0),
            ch: 7.0,
            ex: 9.0,
            lh: 20.0,
        }
    }

    fn parse(input: &str) -> MathFunction {
        MathFunction::parse(input).unwrap_or_else(|| panic!("{input} does not parse"))
    }

    /// The parts of a parsed length-percentage calculation.
    fn split(input: &str, font_size: f32) -> Option<(f32, f32)> {
        let function = parse(input);
        assert_eq!(function.category(), MathCategory::LengthPercent, "{input}");
        split_length_percent(&function.root, &resolver(font_size))
    }

    fn literal(value: f64, unit: MathUnit) -> MathNode {
        MathNode::Literal { value, unit }
    }

    /// An operation node built by hand. Its type fields are not read here.
    fn operation(operator: MathOperator, operands: Vec<MathNode>) -> MathNode {
        MathNode::Operation(Box::new(MathOperation {
            operator,
            operands,
            category: MathCategory::LengthPercent,
            math_type: MathType {
                valid: true,
                length: 1,
                percent: 0,
                hint: None,
            },
            nested: false,
            nested_intermediate: false,
        }))
    }

    /// Frees a deep tree without the recursion of its `Drop`.
    fn dismantle(node: MathNode) {
        let mut pending = vec![node];
        while let Some(node) = pending.pop() {
            if let MathNode::Operation(mut operation) = node {
                pending.append(&mut operation.operands);
            }
        }
    }

    // ---- CSS Values 4, sections 10.9 to 10.11 ----

    // Section 10.10.1: a sum combines terms of the same unit, and section
    // 10.11 resolves the relative lengths while keeping the percentage.
    #[test]
    fn a_sum_keeps_pixels_and_percent_apart() {
        for (input, font_size, wanted) in [
            ("calc(50% + 10px)", 16.0, (10.0, 50.0)),
            ("calc(10px + 50%)", 16.0, (10.0, 50.0)),
            ("calc(50% - 10px)", 16.0, (-10.0, 50.0)),
            ("calc(100% - 6px - 2em)", 16.0, (-38.0, 100.0)),
            ("calc(110% - 3px + 0.25em)", 14.0, (0.5, 110.0)),
            ("calc(1em + 10% + 1em - 5%)", 14.0, (28.0, 5.0)),
            ("calc(10px - (20% - 5px))", 16.0, (15.0, -20.0)),
            ("calc(1in + 10% + 1pt)", 16.0, (96.0 + 4.0 / 3.0, 10.0)),
        ] {
            assert_eq!(split(input, font_size), Some(wanted), "{input}");
        }
    }

    // Section 10.10.1, note: a zero-valued term is not removed.
    #[test]
    fn a_zero_part_is_still_a_part() {
        for input in ["calc(0% + 40px)", "calc(40px + 0%)", "calc(40px - 0% * 2)"] {
            assert_eq!(split(input, 16.0), Some((40.0, 0.0)), "{input}");
        }
        assert_eq!(split("calc(0px + 25%)", 16.0), Some((0.0, 25.0)));
        assert_eq!(split("calc(100% - 100% + 1px)", 16.0), Some((1.0, 0.0)));
    }

    // Section 6.1: font-relative and viewport units resolve now.
    #[test]
    fn relative_lengths_resolve_through_the_resolver() {
        for (input, pixels) in [
            ("calc(10% + 2em)", 28.0),
            ("calc(10% + 2rem)", 32.0),
            ("calc(10% + 2ch)", 14.0),
            ("calc(10% + 2ex)", 18.0),
            ("calc(10% + 2lh)", 40.0),
            ("calc(10% + 5vw)", 40.0),
            ("calc(10% + 5vh)", 30.0),
            ("calc(10% + 5vmin)", 30.0),
            ("calc(10% + 5vmax)", 40.0),
        ] {
            assert_eq!(split(input, 14.0), Some((pixels, 10.0)), "{input}");
        }
    }

    // Section 10.10.1: a number multiplies every term of a sum, whether or
    // not the parser distributed it already.
    #[test]
    fn a_number_scales_both_parts() {
        for (input, wanted) in [
            ("calc(2 * (25% + 3px))", (6.0, 50.0)),
            ("calc((25% + 3px) * 2)", (6.0, 50.0)),
            ("calc((1em + 10% + 1px) * 2)", (34.0, 20.0)),
            ("calc(2 * (1em + 10% + 1px))", (34.0, 20.0)),
            ("calc((1em + 10% + 1px) / 4)", (4.25, 2.5)),
            ("calc(-1 * (1em + 10% - 1px))", (-15.0, -10.0)),
            ("calc((1em + 10%) * 2 * 3)", (96.0, 60.0)),
        ] {
            assert_eq!(split(input, 16.0), Some(wanted), "{input}");
        }
    }

    // Section 10.9: types multiply by adding powers, so a length divided by
    // a length is a number again and the result is a length-percentage.
    #[test]
    fn units_that_cancel_leave_two_parts() {
        assert_eq!(
            split("calc((10% + 1em + 1px) * 2px / 1px)", 16.0),
            Some((34.0, 20.0))
        );
        assert_eq!(
            split("calc((10% + 1px) * (1em / 1px))", 16.0),
            Some((16.0, 160.0))
        );
        assert_eq!(
            split("calc(1px * (10% + 1em) / 2px)", 16.0),
            Some((8.0, 5.0))
        );
    }

    // A term such as `%²/px` or `px²/(% + px)` needs the basis: no pixel
    // and percent pair holds it, even where the type is a length.
    #[test]
    fn other_terms_cannot_be_split() {
        for input in [
            "calc(1px * 1px / (10% + 1px))",
            "calc((10% + 1px) * (10% + 1px) / 1px)",
            "calc((10% + 1px) * 10% / 1px)",
            "calc(((10% + 1px) * (10% + 1px) - 10% * 10%) / 1px)",
        ] {
            let function = parse(input);
            assert_eq!(function.category(), MathCategory::LengthPercent, "{input}");
            assert_eq!(
                split_length_percent(&function.root, &resolver(16.0)),
                None,
                "{input}"
            );
            assert!(!function.is_valid_for_sizing(), "{input}");
        }
    }

    // Section 10.9: a length alone or a percentage alone has one part; a
    // number has neither.
    #[test]
    fn a_single_type_has_one_part() {
        let parts = |input: &str| {
            let function = parse(input);
            split_length_percent(&function.root, &resolver(16.0))
        };
        assert_eq!(parts("calc(2em + 3px)"), Some((35.0, 0.0)));
        assert_eq!(parts("calc(100% / 4)"), Some((0.0, 25.0)));
        assert_eq!(parts("calc(10% * 2px / 1px)"), Some((0.0, 20.0)));
        assert_eq!(parts("calc(1px / 2px)"), None);
        assert_eq!(parts("calc(3)"), None);
        assert_eq!(parts("calc(1px * 1px)"), None);
    }

    // Single precision: each literal is rounded once to f32. The Chrome
    // oracle lays out this value in a 123.390625px parent as 37.796875px
    // (`used_widths_match_chromium`).
    #[test]
    fn parts_are_single_precision() {
        assert_eq!(
            split("calc((100% - 10px) / 3)", 16.0),
            Some(((-10.0f64 / 3.0) as f32, (100.0f64 / 3.0) as f32))
        );
    }

    // Section 10.9.1: infinities and NaN stay IEEE-754 values here.
    #[test]
    fn infinities_and_nan_pass_through() {
        assert_eq!(
            split("calc(1px * infinity + 10%)", 16.0),
            Some((f32::INFINITY, 10.0))
        );
        let (pixels, percent) = split("calc(1px * NaN + 10%)", 16.0).unwrap();
        assert!(pixels.is_nan());
        assert_eq!(percent, 10.0);
        // A huge length rounds to an infinite f32.
        assert_eq!(
            split("calc(1e300px + 10%)", 16.0),
            Some((f32::INFINITY, 10.0))
        );
        // Dividing by a zero that the parser keeps as an inverse.
        let zero = operation(MathOperator::Invert, vec![literal(0.0, MathUnit::Number)]);
        let tree = operation(
            MathOperator::Multiply,
            vec![
                operation(
                    MathOperator::Add,
                    vec![literal(10.0, MathUnit::Percent), literal(1.0, MathUnit::Px)],
                ),
                zero,
            ],
        );
        assert_eq!(
            split_length_percent(&tree, &resolver(16.0)),
            Some((f32::INFINITY, f32::INFINITY))
        );
    }

    #[test]
    fn malformed_operations_are_none_without_panicking() {
        let px = || literal(1.0, MathUnit::Px);
        let percent = || literal(1.0, MathUnit::Percent);
        for tree in [
            operation(MathOperator::Add, vec![]),
            operation(MathOperator::Multiply, vec![]),
            operation(MathOperator::Subtract, vec![px()]),
            operation(MathOperator::Subtract, vec![px(), percent(), px()]),
            operation(MathOperator::Divide, vec![px()]),
            operation(MathOperator::Invert, vec![]),
            operation(MathOperator::Invert, vec![px(), px()]),
        ] {
            assert_eq!(
                split_length_percent(&tree, &resolver(16.0)),
                None,
                "{tree:?}"
            );
        }
        // More operands than the parser makes are still a sum or a product.
        let sum = operation(MathOperator::Add, vec![px(), percent(), px(), percent()]);
        assert_eq!(
            split_length_percent(&sum, &resolver(16.0)),
            Some((2.0, 2.0))
        );
        let divided = operation(
            MathOperator::Divide,
            vec![
                operation(MathOperator::Add, vec![px(), percent()]),
                literal(4.0, MathUnit::Number),
            ],
        );
        assert_eq!(
            split_length_percent(&divided, &resolver(16.0)),
            Some((0.25, 0.25))
        );
    }

    #[test]
    fn a_deep_tree_does_not_recurse() {
        let run = || {
            let mut tree = literal(10.0, MathUnit::Percent);
            for _ in 0..100_000 {
                tree = operation(MathOperator::Add, vec![tree, literal(1.0, MathUnit::Px)]);
            }
            let parts = split_length_percent(&tree, &resolver(16.0));
            dismantle(tree);
            parts
        };
        let thread = std::thread::Builder::new().stack_size(256 * 1024);
        let parts = thread.spawn(run).unwrap().join().unwrap();
        assert_eq!(parts, Some((100_000.0, 10.0)));
    }

    // A product of many length-percentage sums holds ever more terms
    // (section 10.9: the powers of the factors add), so it is no pair. It is
    // `None` after the second factor, whatever the length of the product; a
    // walk that kept every term would need days for this one.
    #[test]
    fn a_long_product_of_sums_stops_early() {
        const FACTORS: usize = 100_000;
        let sum = || {
            operation(
                MathOperator::Add,
                vec![literal(10.0, MathUnit::Percent), literal(1.0, MathUnit::Px)],
            )
        };
        // `sum` captures nothing, so the thread takes a copy of it.
        let run = move || {
            let started = std::time::Instant::now();
            let flat = operation(
                MathOperator::Multiply,
                (0..FACTORS).map(|_| sum()).collect(),
            );
            let flat_parts = split_length_percent(&flat, &resolver(16.0));
            let mut chain = sum();
            for _ in 1..FACTORS {
                chain = operation(MathOperator::Multiply, vec![chain, sum()]);
            }
            let chain_parts = split_length_percent(&chain, &resolver(16.0));
            dismantle(chain);
            (flat_parts, chain_parts, started.elapsed())
        };
        let thread = std::thread::Builder::new().stack_size(256 * 1024);
        let (flat, chain, elapsed) = thread.spawn(run).unwrap().join().unwrap();
        assert_eq!(flat, None);
        assert_eq!(chain, None);
        // Linear work takes milliseconds; the bound only catches a walk that
        // grows faster than linearly, which would take days here.
        assert!(elapsed < std::time::Duration::from_secs(20), "{elapsed:?}");
        // A long sum of the same sums keeps two terms all the way.
        let long_sum = operation(MathOperator::Add, (0..FACTORS).map(|_| sum()).collect());
        assert_eq!(
            split_length_percent(&long_sum, &resolver(16.0)),
            Some((FACTORS as f32, 10.0 * FACTORS as f32))
        );
    }

    // ---- Chrome 147 oracles ----

    /// Just enough JSON for the fixtures.
    #[derive(Debug)]
    enum Json {
        /// `true`, `false` or `null`, which no test reads.
        Literal,
        Number(f64),
        Text(String),
        List(Vec<Json>),
        Map(Vec<(String, Json)>),
    }

    impl Json {
        fn get(&self, key: &str) -> &Json {
            match self {
                Json::Map(entries) => entries
                    .iter()
                    .find(|(name, _)| name == key)
                    .map(|(_, value)| value)
                    .unwrap_or_else(|| panic!("no {key}")),
                _ => panic!("not an object: {key}"),
            }
        }

        fn list(&self) -> &[Json] {
            match self {
                Json::List(items) => items,
                _ => panic!("not an array"),
            }
        }

        fn text(&self) -> &str {
            match self {
                Json::Text(text) => text,
                _ => panic!("not a string"),
            }
        }

        fn number(&self) -> f64 {
            match self {
                Json::Number(value) => *value,
                _ => panic!("not a number"),
            }
        }
    }

    struct JsonReader<'a> {
        bytes: &'a [u8],
        position: usize,
    }

    impl JsonReader<'_> {
        fn skip_space(&mut self) {
            while self
                .bytes
                .get(self.position)
                .is_some_and(|byte| byte.is_ascii_whitespace())
            {
                self.position += 1;
            }
        }

        fn expect(&mut self, byte: u8) {
            self.skip_space();
            assert_eq!(
                self.bytes.get(self.position),
                Some(&byte),
                "at {}",
                self.position
            );
            self.position += 1;
        }

        fn value(&mut self) -> Json {
            self.skip_space();
            match self.bytes[self.position] {
                b'{' => {
                    self.position += 1;
                    let mut entries = Vec::new();
                    self.skip_space();
                    if self.bytes[self.position] == b'}' {
                        self.position += 1;
                        return Json::Map(entries);
                    }
                    loop {
                        self.skip_space();
                        let Json::Text(key) = self.value() else {
                            panic!("a key at {}", self.position)
                        };
                        self.expect(b':');
                        entries.push((key, self.value()));
                        self.skip_space();
                        self.position += 1;
                        if self.bytes[self.position - 1] == b'}' {
                            return Json::Map(entries);
                        }
                    }
                }
                b'[' => {
                    self.position += 1;
                    let mut items = Vec::new();
                    self.skip_space();
                    if self.bytes[self.position] == b']' {
                        self.position += 1;
                        return Json::List(items);
                    }
                    loop {
                        items.push(self.value());
                        self.skip_space();
                        self.position += 1;
                        if self.bytes[self.position - 1] == b']' {
                            return Json::List(items);
                        }
                    }
                }
                b'"' => {
                    self.position += 1;
                    let mut text = Vec::new();
                    loop {
                        let byte = self.bytes[self.position];
                        self.position += 1;
                        match byte {
                            b'"' => break,
                            b'\\' => {
                                let escape = self.bytes[self.position];
                                self.position += 1;
                                let decoded = match escape {
                                    b'n' => '\n',
                                    b't' => '\t',
                                    b'r' => '\r',
                                    b'b' => '\u{8}',
                                    b'f' => '\u{c}',
                                    b'u' => {
                                        let hex = std::str::from_utf8(
                                            &self.bytes[self.position..self.position + 4],
                                        )
                                        .unwrap();
                                        self.position += 4;
                                        char::from_u32(u32::from_str_radix(hex, 16).unwrap())
                                            .unwrap_or('\u{fffd}')
                                    }
                                    other => char::from(other),
                                };
                                let mut buffer = [0; 4];
                                text.extend_from_slice(decoded.encode_utf8(&mut buffer).as_bytes());
                            }
                            other => text.push(other),
                        }
                    }
                    Json::Text(String::from_utf8(text).unwrap())
                }
                b't' => self.word("true"),
                b'f' => self.word("false"),
                b'n' => self.word("null"),
                _ => {
                    let start = self.position;
                    while self.bytes.get(self.position).is_some_and(|byte| {
                        byte.is_ascii_digit() || matches!(byte, b'-' | b'+' | b'.' | b'e' | b'E')
                    }) {
                        self.position += 1;
                    }
                    let text = std::str::from_utf8(&self.bytes[start..self.position]).unwrap();
                    Json::Number(text.parse().unwrap_or_else(|_| panic!("number {text}")))
                }
            }
        }

        fn word(&mut self, word: &str) -> Json {
            assert!(self.bytes[self.position..].starts_with(word.as_bytes()));
            self.position += word.len();
            Json::Literal
        }
    }

    /// A fixture under `tests/fidelity/fixtures`, read at run time.
    fn fixture(name: &str) -> Json {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fidelity/fixtures")
            .join(name);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let mut reader = JsonReader {
            bytes: text.as_bytes(),
            position: 0,
        };
        let value = reader.value();
        assert_eq!(value.get("chromium").text(), "147.0.7727.50");
        value
    }

    /// A number as Chrome serializes it: six significant digits, no
    /// exponent, no trailing zeros.
    fn six_digits(value: f64) -> String {
        if value == 0.0 {
            return "0".to_string();
        }
        let scientific = format!("{value:.5e}");
        let (mantissa, exponent) = scientific.split_once('e').unwrap();
        let exponent: i32 = exponent.parse().unwrap();
        let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
        let point = exponent + 1;
        let mut text = if point <= 0 {
            format!("0.{}{digits}", "0".repeat(point.unsigned_abs() as usize))
        } else if point as usize >= digits.len() {
            format!("{digits}{}", "0".repeat(point as usize - digits.len()))
        } else {
            let (whole, fraction) = digits.split_at(point as usize);
            format!("{whole}.{fraction}")
        };
        if text.contains('.') {
            text = text.trim_end_matches('0').trim_end_matches('.').to_string();
        }
        if value < 0.0 {
            text.insert(0, '-');
        }
        text
    }

    #[test]
    fn six_digits_matches_chrome_serialization() {
        assert_eq!(six_digits((100.0f64 / 3.0) as f32 as f64), "33.3333");
        assert_eq!(six_digits((-10.0f64 / 3.0) as f32 as f64), "-3.33333");
        assert_eq!(six_digits(1000.0), "1000");
        assert_eq!(six_digits(0.5), "0.5");
        assert_eq!(six_digits(12.5), "12.5");
        assert_eq!(six_digits(0.03125), "0.03125");
    }

    /// A computed length-percentage as Chrome serializes it, as six-digit
    /// (pixels, percent): `calc(P% + Xpx)`, `calc(P% - Xpx)`, or `P%` when
    /// the pixels are zero.
    fn serialized_parts(text: &str) -> (String, String) {
        if let Some(inner) = text.strip_prefix("calc(").and_then(|t| t.strip_suffix(')')) {
            let (percent, rest) = inner.split_once("% ").unwrap();
            let (sign, pixels) = rest.split_once(' ').unwrap();
            let pixels = pixels.strip_suffix("px").unwrap();
            let pixels = match (sign, pixels) {
                (_, "0") | ("+", _) => pixels.to_string(),
                ("-", _) => format!("-{pixels}"),
                _ => panic!("{text}"),
            };
            return (pixels, percent.to_string());
        }
        let percent = text.strip_suffix('%').unwrap_or_else(|| panic!("{text}"));
        ("0".to_string(), percent.to_string())
    }

    // calc-sizing-v1: Chrome's computed `min-*` and `max-*` keep the
    // percentage and give the pixels with `em` resolved; Div's parts
    // serialize the same.
    #[test]
    fn computed_min_and_max_sizes_match_chromium() {
        let oracle = fixture("calc-sizing-v1/chromium-windows.json");
        let mut checked = 0;
        for case in oracle.get("cases").list() {
            let case = case.list();
            let (property, value, computed) = (case[1].text(), case[2].text(), case[4].text());
            if !(property.starts_with("min-") || property.starts_with("max-")) {
                continue;
            }
            let Some(function) = MathFunction::parse(value) else {
                continue;
            };
            if function.category() != MathCategory::LengthPercent
                || function.depends_on_font_metrics()
            {
                continue;
            }
            let (pixels, percent) = split_length_percent(&function.root, &resolver(16.0))
                .unwrap_or_else(|| panic!("{value}"));
            assert_eq!(
                (six_digits(pixels.into()), six_digits(percent.into())),
                serialized_parts(computed),
                "{property}: {value}"
            );
            checked += 1;
        }
        // 17 length-percentages on 4 properties in 16 contexts.
        assert_eq!(checked, 4 * 17 * 16);
    }

    // calc-sizing-v1: the used width of a block in a definite parent is the
    // percent part of the parent's width plus the pixel part, in f32, at
    // least zero (CSS Values 4, section 10.12), in layout units.
    #[test]
    fn used_widths_match_chromium() {
        let oracle = fixture("calc-sizing-v1/chromium-windows.json");
        let mut checked = 0;
        for case in oracle.get("cases").list() {
            let case = case.list();
            let (context, property, value) = (case[0].text(), case[1].text(), case[2].text());
            if !matches!(context, "block" | "fractional") || property != "width" {
                continue;
            }
            let Some(function) = MathFunction::parse(value) else {
                continue;
            };
            if function.category() != MathCategory::LengthPercent
                || function.depends_on_font_metrics()
            {
                continue;
            }
            let (width, parent_width) = (case[5].number(), case[7].number());
            let length = function.sizing_length(&resolver(16.0)).unwrap();
            let used = length.calculated(parent_width as f32).max(0.0);
            assert_eq!(
                f64::from(LayoutUnit::from_f32(used).to_f32()),
                width,
                "{context}: {value}"
            );
            checked += 1;
        }
        assert_eq!(checked, 34);
    }

    // calc-sizing-v1, dialog-negative-max: `calc(100% - 6px - 2em)` at a
    // 16px font computes to `calc(100% - 38px)` at every viewport.
    #[test]
    fn dialog_maximum_matches_chromium() {
        let oracle = fixture("calc-sizing-v1/dialog-negative-max-chromium-windows.json");
        let declarations = oracle.get("declarations");
        assert_eq!(declarations.get("font-size").text(), "16px");
        for property in ["max-width", "max-height"] {
            let function = parse(declarations.get(property).text());
            let parts = split_length_percent(&function.root, &resolver(16.0)).unwrap();
            for case in oracle.get("cases").list() {
                let computed = case.list()[if property == "max-width" { 6 } else { 7 }].text();
                assert_eq!(
                    (six_digits(parts.0.into()), six_digits(parts.1.into())),
                    serialized_parts(computed),
                    "{property}"
                );
            }
        }
    }

    // calc-v1 and line-height-math-v1: a `line-height` with a length and a
    // percentage gives the height of a `1lh` box Chrome measured.
    #[test]
    fn line_heights_match_chromium() {
        let mut checked = 0;
        for (name, key) in [
            ("calc-v1/chromium-windows.json", "cases"),
            ("line-height-math-v1/chromium-linux.json", "results"),
        ] {
            let oracle = fixture(name);
            for case in oracle.get(key).list() {
                let value = case.get("line_height").text();
                let Some(function) = MathFunction::parse(value) else {
                    continue;
                };
                if function.category() != MathCategory::LengthPercent
                    || function.depends_on_font_metrics()
                {
                    continue;
                }
                let font_size = case.get("font_size").number() as f32;
                let lh = case.get("lh").number() as f32;
                assert_eq!(
                    function.line_height(&resolver(font_size)),
                    Some(LineHeight::Length(lh)),
                    "{name}: {value} at {font_size}px"
                );
                checked += 1;
            }
        }
        assert_eq!(checked, 52);
    }
}
