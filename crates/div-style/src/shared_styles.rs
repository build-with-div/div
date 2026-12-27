//! One allocation for the equal styles of many nodes.
//!
//! The rows of a list, the cells of a table and the texts in them compute to
//! the same few styles. Each holds every property, some five kilobytes, so
//! nodes that share theirs take less memory, and whoever goes over a page
//! reads less of it.

use std::collections::hash_map::{DefaultHasher, Entry};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use crate::ComputedStyle;

/// Fewer styles than this are kept without asking who else has them.
const FEW: usize = 64;

/// How many different styles with one fingerprint are kept.
const SAME: u64 = 4;

/// Styles handed out before, to be handed out again for equal ones.
///
/// A style is copied when it is written to while it is shared
/// ([`ComputedStyle::update_derived`]), so sharing changes no value.
#[derive(Debug, Clone, Default)]
pub struct SharedStyles {
    styles: HashMap<u64, ComputedStyle>,
    /// The number of styles at which those that nobody else has go.
    limit: usize,
}

impl SharedStyles {
    /// `style`, or the equal one that an earlier call returned.
    pub fn share(&mut self, style: ComputedStyle) -> ComputedStyle {
        // The whole process has one of these.
        let initial = ComputedStyle::initial();
        if style == initial {
            return initial;
        }
        let first = fingerprint(&style);
        for next in 0..SAME {
            match self.styles.entry(first.wrapping_add(next)) {
                Entry::Occupied(mut kept) => {
                    if *kept.get() == style {
                        return kept.get().clone();
                    }
                    if next == SAME - 1 {
                        kept.insert(style.clone());
                    }
                }
                Entry::Vacant(free) => {
                    free.insert(style.clone());
                    if self.styles.len() > self.limit.max(FEW) {
                        self.styles.retain(|_, style| style.is_shared());
                        self.limit = 2 * self.styles.len();
                    }
                    break;
                }
            }
        }
        style
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.styles.len()
    }
}

/// A number that equal styles have in common and most others do not. It
/// reads the values that often tell the styles of a page apart.
fn fingerprint(style: &ComputedStyle) -> u64 {
    let mut hasher = DefaultHasher::new();
    let colors = [style.color, style.background_color];
    let lengths = [
        style.width,
        style.height,
        style.margin_top,
        style.margin_left,
        style.padding_top,
        style.padding_left,
        style.top,
        style.left,
    ];
    std::mem::discriminant(&style.display).hash(&mut hasher);
    std::mem::discriminant(&style.position).hash(&mut hasher);
    std::mem::discriminant(&style.visibility).hash(&mut hasher);
    for color in colors {
        for channel in [color.r, color.g, color.b, color.a] {
            channel.to_bits().hash(&mut hasher);
        }
    }
    for length in lengths {
        length.value().to_bits().hash(&mut hasher);
    }
    for number in [
        style.font_size,
        style.opacity,
        style.flex_grow,
        style.border_top_left_radius.0,
    ] {
        number.to_bits().hash(&mut hasher);
    }
    [
        style.border_top_width,
        style.border_bottom_width,
        style.border_left_width,
    ]
    .hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Color;

    fn row(index: i32) -> ComputedStyle {
        ComputedStyle::initial().derive(|style| style.border_top_width = index)
    }

    #[test]
    fn equal_styles_become_one_until_one_is_written() {
        let mut shared = SharedStyles::default();
        let first = shared.share(row(3));
        let mut second = shared.share(row(3));
        assert!(first.shares_with(&second));
        assert!(!first.shares_with(&row(3)));

        second.update_derived(|style| style.color = Color::RED);
        assert_ne!(first, second);
        assert_eq!(first, row(3));
        assert_eq!(shared.share(row(3)), row(3));
    }

    #[test]
    fn an_initial_style_is_the_one_of_the_process() {
        let changed = ComputedStyle::initial().derive(|style| style.order = 1);
        let same = changed.derive(|style| style.order = 0);
        let shared = SharedStyles::default().share(same);
        assert!(shared.shares_with(&ComputedStyle::initial()));
    }

    /// The fingerprint reads a few values only.
    #[test]
    fn styles_that_differ_elsewhere_stay_apart() {
        let mut shared = SharedStyles::default();
        let above = |order| ComputedStyle::initial().derive(|style| style.order = order);
        assert_eq!(fingerprint(&above(1)), fingerprint(&above(2)));
        let [one, two] = [1, 2].map(|order| shared.share(above(order)));
        assert_eq!((one.order, two.order), (1, 2));
        assert!(shared.share(above(1)).shares_with(&one));
        assert!(shared.share(above(2)).shares_with(&two));
        for order in 0..50 {
            assert_eq!(shared.share(above(order)).order, order);
        }
    }

    #[test]
    fn styles_that_nobody_has_are_let_go() {
        let mut shared = SharedStyles::default();
        let used: Vec<_> = (0..100).map(|index| shared.share(row(index))).collect();
        for index in 100..2_000 {
            shared.share(row(index));
        }
        assert!(shared.len() <= 2 * used.len() + 1, "{}", shared.len());
        for (index, style) in used.iter().enumerate() {
            assert!(shared.share(row(index as i32)).shares_with(style));
        }
    }
}
