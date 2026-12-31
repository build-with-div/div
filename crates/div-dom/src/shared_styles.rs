//! One allocation for the equal styles of many nodes.
//!
//! The rows of a list, the cells of a table and the texts in them compute to
//! the same few styles. Each holds every property, some five kilobytes, so
//! nodes that share theirs take less memory, and whoever goes over a page
//! reads less of it.

use std::collections::hash_map::{DefaultHasher, Entry};
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

use div_geometry::RasterConfiguration;
use div_style::{ComputedStyle, ComputedStyleFields};

/// Fewer styles than this are kept without asking which of them are in use.
const FEW: usize = 64;

/// How many different styles with one fingerprint are kept.
const SAME: u64 = 4;

/// Where a style's values are. Clones of a style have one place until one of
/// them is written.
fn place(style: &ComputedStyle) -> *const ComputedStyleFields {
    let fields: &ComputedStyleFields = style;
    fields
}

/// Whether both are one allocation, not only equal.
pub fn one_allocation(a: &ComputedStyle, b: &ComputedStyle) -> bool {
    place(a) == place(b)
}

/// Whether both have the same values. Shared ones are not read.
pub fn same_style(a: &ComputedStyle, b: &ComputedStyle) -> bool {
    one_allocation(a, b) || a == b
}

/// Records the surface `style` is laid out and painted for. Writing copies a
/// shared style, so one that says so already is left alone.
pub(crate) fn set_surface(
    style: &mut ComputedStyle,
    raster_configuration: RasterConfiguration,
    device_scale_factor: f64,
) {
    if style.raster_configuration != raster_configuration
        || style.device_scale_factor != device_scale_factor
    {
        style.set_raster_context(raster_configuration, device_scale_factor);
    }
}

/// Styles handed out before, to be handed out again for equal ones.
///
/// A style is copied when it is written to while it is shared
/// ([`ComputedStyle::update_derived`]), so sharing changes no value.
#[derive(Debug, Clone, Default)]
pub struct SharedStyles {
    styles: HashMap<u64, ComputedStyle>,
    /// The number of styles from which on those that are not in use go.
    limit: usize,
}

impl SharedStyles {
    /// `style`, or the equal one that an earlier call returned.
    pub fn share(&mut self, style: ComputedStyle) -> ComputedStyle {
        // The whole process has one of these.
        let initial = ComputedStyle::initial();
        if same_style(&style, &initial) {
            return initial;
        }
        let first = fingerprint(&style);
        for next in 0..SAME {
            match self.styles.entry(first.wrapping_add(next)) {
                Entry::Occupied(mut kept) => {
                    if same_style(kept.get(), &style) {
                        return kept.get().clone();
                    }
                    if next == SAME - 1 {
                        kept.insert(style.clone());
                    }
                }
                Entry::Vacant(free) => {
                    free.insert(style.clone());
                    break;
                }
            }
        }
        style
    }

    /// The style equal to `style` that an earlier call of
    /// [`share`](Self::share) returned, if there is one.
    pub(crate) fn find(&self, style: &ComputedStyle) -> Option<ComputedStyle> {
        let first = fingerprint(style);
        (0..SAME)
            .map_while(|next| self.styles.get(&first.wrapping_add(next)))
            .find(|kept| same_style(kept, style))
            .cloned()
    }

    /// Whether so many styles were handed out that it is time to
    /// [`keep_only`](Self::keep_only) those in use.
    pub(crate) fn is_full(&self) -> bool {
        self.styles.len() > self.limit.max(FEW)
    }

    /// Each live node can hold at most a used and a computed style.
    pub(crate) fn outgrew(&self, nodes: usize) -> bool {
        self.styles.len() > nodes.saturating_mul(2).max(FEW)
    }

    /// Lets go of the styles that are not among `used`.
    pub(crate) fn keep_only<'a>(&mut self, used: impl Iterator<Item = &'a ComputedStyle>) {
        let used: HashSet<_> = used.map(place).collect();
        self.styles.retain(|_, style| used.contains(&place(style)));
        self.limit = 2 * self.styles.len();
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
    use crate::{Document, ElementTag};
    use div_style::Color;

    fn row(index: i32) -> ComputedStyle {
        ComputedStyle::initial().derive(|style| style.border_top_width = index)
    }

    #[test]
    fn equal_styles_become_one_until_one_is_written() {
        let mut shared = SharedStyles::default();
        let first = shared.share(row(3));
        let mut second = shared.share(row(3));
        assert!(one_allocation(&first, &second));
        assert!(!one_allocation(&first, &row(3)));

        second.update_derived(|style| style.color = Color::RED);
        assert_ne!(first, second);
        assert_eq!(first, row(3));
        assert_eq!(shared.share(row(3)), row(3));

        assert_eq!(shared.find(&row(4)), None);
        let fourth = shared.share(row(4));
        let found = shared.find(&row(4)).unwrap();
        assert!(one_allocation(&found, &fourth));
    }

    #[test]
    fn an_initial_style_is_the_one_of_the_process() {
        let changed = ComputedStyle::initial().derive(|style| style.order = 1);
        let same = changed.derive(|style| style.order = 0);
        let shared = SharedStyles::default().share(same);
        assert!(one_allocation(&shared, &ComputedStyle::initial()));
    }

    /// The fingerprint reads a few values only.
    #[test]
    fn styles_that_differ_elsewhere_stay_apart() {
        let mut shared = SharedStyles::default();
        let above = |order| ComputedStyle::initial().derive(|style| style.order = order);
        assert_eq!(fingerprint(&above(1)), fingerprint(&above(2)));
        let [one, two] = [1, 2].map(|order| shared.share(above(order)));
        assert_eq!((one.order, two.order), (1, 2));
        assert!(one_allocation(&shared.share(above(1)), &one));
        assert!(one_allocation(&shared.share(above(2)), &two));
        for order in 0..50 {
            assert_eq!(shared.share(above(order)).order, order);
        }
    }

    /// A document lets go of the styles that none of its nodes has.
    #[test]
    fn styles_that_no_node_has_are_let_go() {
        let mut document = Document::new();
        let nodes: Vec<_> = (0..100)
            .map(|_| document.create_node(ElementTag::Div))
            .collect();
        for (index, node) in nodes.iter().enumerate() {
            document.install_resolved_style(*node, row(index as i32));
        }
        for index in 100..2_000 {
            document.share_style(row(index));
        }
        let kept = document.shared_styles().len();
        assert!((100..=202).contains(&kept), "{kept}");
        for (index, node) in nodes.iter().enumerate() {
            let same = document.share_style(row(index as i32));
            assert!(one_allocation(&same, &document.node(*node).style));
        }
    }

    #[test]
    fn retiring_many_nodes_keeps_both_attached_and_detached_styles() {
        let mut doc = Document::new();
        let make = |doc: &mut Document, index| {
            let node = doc.create_node(ElementTag::Div);
            doc.install_resolved_style(node, row(index));
            node
        };
        let first = make(&mut doc, 1);
        doc.append_child(doc.root(), first);
        let other = make(&mut doc, 2);
        let retired: Vec<_> = (3..256).map(|n| make(&mut doc, n)).collect();
        assert!(doc.shared_styles().len() > 200);
        doc.release_nodes_after_layout(&retired);
        assert!(doc.shared_styles().len() <= 3);
        assert!(doc.known_style(&row(200)).is_none());
        for id in [first, other] {
            let style = &doc.node(id).style;
            assert!(one_allocation(style, &doc.known_style(style).unwrap()));
        }
    }

    /// A style that is on its surface already is not copied to say so.
    #[test]
    fn a_surface_is_written_once() {
        let shared = row(3);
        let mut style = shared.clone();
        set_surface(&mut style, shared.raster_configuration, 1.0);
        assert!(one_allocation(&style, &shared));
        set_surface(&mut style, shared.raster_configuration, 1.5);
        assert!(!one_allocation(&style, &shared));
        assert_eq!(
            (shared.device_scale_factor, style.device_scale_factor),
            (1.0, 1.5)
        );
    }
}
