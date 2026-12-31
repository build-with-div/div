//! Per-pass memo of flex item layouts and intrinsic block sizes.
//!
//! A column flex container lays each item out once to find its
//! content-based flex basis and again at its final size, and its intrinsic
//! sizing asks for each item's intrinsic block sizes more than once. An engine
//! that keeps layout results on the box, and measures block sizes by layout,
//! lays a nested item whose constraints are unchanged out once. Div kept no such results, so each level of
//! nested column containers doubled the work below it: six nested columns
//! laid their innermost items out 32 times.
//!
//! The memo lives while the outermost flex container on this thread is being
//! laid out. The document is borrowed immutably for that whole time, and both
//! computations are pure functions of the document, the box and the inputs
//! in their keys, so a hit returns exactly what the computation would return
//! again. Spaces that carry shared mutable state (line-clamp and first-line
//! contexts) or fragmentation, and documents seen through a style-overriding
//! context, are never cached.
use crate::constraint_space::ConstraintSpace;
use crate::exclusions::ExclusionSpace;
use crate::fragment::Fragment;
use crate::intrinsic_sizing::IntrinsicSizes;
use crate::layout_context::LayoutDocument;
use div_dom::{Document, NodeId};
use div_geometry::{BfcOffset, BoxStrut, LayoutUnit, WritingDirectionMode};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

/// The parts of a [`ConstraintSpace`] a layout reads, for spaces with no
/// shared state.
#[derive(Clone, PartialEq)]
pub(crate) struct SpaceKey {
    extra: Option<Box<ExtraConstraints>>,
    writing_direction: WritingDirectionMode,
    available_inline_size: LayoutUnit,
    available_block_size: LayoutUnit,
    percentage_resolution_inline_size: LayoutUnit,
    percentage_resolution_block_size: LayoutUnit,
    bfc_offset: BfcOffset,
    floats_bfc_block_offset: Option<LayoutUnit>,
    exclusion_space: Option<Arc<ExclusionSpace>>,
    is_new_formatting_context: bool,
    is_fixed_inline_size: bool,
    is_fixed_block_size: bool,
    stretch_inline_size: bool,
    stretch_block_size: bool,
    is_initial_block_size_indefinite: bool,
    needs_first_baseline: bool,
    needs_last_baseline: bool,
}

// Most stored constraint spaces specify none of these. Keep their
// values together when present, with the same equality as a full key.
#[derive(Clone, PartialEq)]
struct ExtraConstraints {
    element_scrollbars: Option<(NodeId, crate::ElementScrollbars)>,
    element_used_border: Option<(NodeId, BoxStrut)>,
    table_cell: Option<NodeId>,
    fragmentation: Option<FragmentationKey>,
}

/// The part of a space that only a box inside a fragmentainer has.
#[derive(Clone, Copy, PartialEq)]
struct FragmentationKey {
    fragmentainer_block_size: LayoutUnit,
    outer_fragmentainer_block_size: LayoutUnit,
    block_offset_in_fragmentainer: LayoutUnit,
    is_resuming: bool,
}

impl SpaceKey {
    /// The key of a space outside fragmentation that has no shared state.
    pub(crate) fn new(space: &ConstraintSpace) -> Option<Self> {
        Self::with_fragmentation(space).filter(|key| !key.is_fragmented())
    }

    pub(crate) fn is_fragmented(&self) -> bool {
        self.extra
            .as_ref()
            .is_some_and(|extra| extra.fragmentation.is_some())
    }

    /// The key of a space that has no shared state.
    pub(crate) fn with_fragmentation(space: &ConstraintSpace) -> Option<Self> {
        // Every field of `ConstraintSpace` is either part of the key or
        // excluded here; destructuring keeps a new field from being missed.
        let ConstraintSpace {
            element_scrollbars,
            element_used_border,
            subgrid,
            writing_direction,
            available_inline_size,
            available_block_size,
            percentage_resolution_inline_size,
            percentage_resolution_block_size,
            bfc_offset,
            floats_bfc_block_offset,
            exclusion_space,
            is_new_formatting_context,
            is_fixed_inline_size,
            is_fixed_block_size,
            stretch_inline_size,
            stretch_block_size,
            is_initial_block_size_indefinite,
            fragmentainer_block_size,
            outer_fragmentainer_block_size,
            block_offset_in_fragmentainer,
            is_resuming,
            needs_first_baseline,
            needs_last_baseline,
            line_clamp_context,
            first_line_context,
            table_cell,
        } = space;
        if subgrid.is_some() || line_clamp_context.is_some() || first_line_context.is_some() {
            return None;
        }
        let is_fragmented = *fragmentainer_block_size != LayoutUnit::zero()
            || *outer_fragmentainer_block_size != LayoutUnit::zero()
            || *block_offset_in_fragmentainer != LayoutUnit::zero()
            || *is_resuming;
        let extra = (element_scrollbars.is_some()
            || element_used_border.is_some()
            || table_cell.is_some()
            || is_fragmented)
            .then(|| {
                Box::new(ExtraConstraints {
                    element_scrollbars: *element_scrollbars,
                    element_used_border: *element_used_border,
                    table_cell: *table_cell,
                    fragmentation: is_fragmented.then_some(FragmentationKey {
                        fragmentainer_block_size: *fragmentainer_block_size,
                        outer_fragmentainer_block_size: *outer_fragmentainer_block_size,
                        block_offset_in_fragmentainer: *block_offset_in_fragmentainer,
                        is_resuming: *is_resuming,
                    }),
                })
            });
        Some(Self {
            extra,
            writing_direction: *writing_direction,
            available_inline_size: *available_inline_size,
            available_block_size: *available_block_size,
            percentage_resolution_inline_size: *percentage_resolution_inline_size,
            percentage_resolution_block_size: *percentage_resolution_block_size,
            bfc_offset: *bfc_offset,
            floats_bfc_block_offset: *floats_bfc_block_offset,
            exclusion_space: exclusion_space.clone(),
            is_new_formatting_context: *is_new_formatting_context,
            is_fixed_inline_size: *is_fixed_inline_size,
            is_fixed_block_size: *is_fixed_block_size,
            stretch_inline_size: *stretch_inline_size,
            stretch_block_size: *stretch_block_size,
            is_initial_block_size_indefinite: *is_initial_block_size_indefinite,
            needs_first_baseline: *needs_first_baseline,
            needs_last_baseline: *needs_last_baseline,
        })
    }
}

/// The document's identity and the box. Not the document's address: a pass
/// lays out short-lived documents too, one after another in the same place.
type BoxId = (u64, NodeId);

#[derive(Default)]
struct Memo {
    flex_items: HashMap<BoxId, Vec<(SpaceKey, Fragment)>>,
    intrinsic_block_sizes: HashMap<BoxId, Vec<(Option<BoxStrut>, IntrinsicSizes)>>,
}

thread_local! {
    static MEMO: RefCell<Option<Memo>> = const { RefCell::new(None) };
    #[cfg(test)]
    static COMPUTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Keeps the memo alive while the outermost flex container is laid out.
pub(crate) struct Scope {
    owner: bool,
}

pub(crate) fn enter() -> Scope {
    MEMO.with(|memo| {
        let mut memo = memo.borrow_mut();
        let owner = memo.is_none();
        if owner {
            *memo = Some(Memo::default());
        }
        Scope { owner }
    })
}

impl Drop for Scope {
    fn drop(&mut self) {
        if self.owner {
            MEMO.with(|memo| *memo.borrow_mut() = None);
        }
    }
}

/// The box in the plain document, when `doc` is one. Wrapping contexts
/// override styles or children, so their results are not the document's.
fn plain_box(doc: &dyn LayoutDocument, node: NodeId) -> Option<BoxId> {
    let source = doc.source_document();
    std::ptr::eq(
        doc as *const dyn LayoutDocument as *const u8,
        source as *const Document as *const u8,
    )
    .then(|| (source.identity(), node))
}

/// Lays a flex item out through the memo when one is active.
pub(crate) fn flex_item(
    doc: &dyn LayoutDocument,
    node: NodeId,
    space: &ConstraintSpace,
    layout: impl FnOnce() -> Fragment,
) -> Fragment {
    if doc.node(node).tag != div_dom::ElementTag::Text && crate::retained::keeps(doc, node) {
        return computed(layout);
    }
    let Some((id, space_key)) =
        plain_box(doc, node).and_then(|id| Some((id, SpaceKey::new(space)?)))
    else {
        return computed(layout);
    };
    let hit = MEMO.with(|memo| {
        let memo = memo.borrow();
        let entries = memo.as_ref()?.flex_items.get(&id)?;
        entries
            .iter()
            .find(|(key, _)| *key == space_key)
            .map(|(_, fragment)| fragment.clone())
    });
    if let Some(fragment) = hit {
        return fragment;
    }
    let fragment = computed(layout);
    MEMO.with(|memo| {
        if let Some(memo) = memo.borrow_mut().as_mut() {
            memo.flex_items
                .entry(id)
                .or_default()
                .push((space_key, fragment.clone()));
        }
    });
    fragment
}

/// Computes a box's intrinsic block sizes through the memo when one is
/// active.
pub(crate) fn intrinsic_block_sizes(
    doc: &dyn LayoutDocument,
    node: NodeId,
    used_border: Option<BoxStrut>,
    compute: impl FnOnce() -> IntrinsicSizes,
) -> IntrinsicSizes {
    if crate::retained::keeps(doc, node) {
        return computed(compute);
    }
    let Some(id) = plain_box(doc, node) else {
        return computed(compute);
    };
    let hit = MEMO.with(|memo| {
        let memo = memo.borrow();
        let entries = memo.as_ref()?.intrinsic_block_sizes.get(&id)?;
        entries
            .iter()
            .find(|(border, _)| *border == used_border)
            .map(|(_, sizes)| *sizes)
    });
    if let Some(sizes) = hit {
        return sizes;
    }
    let sizes = computed(compute);
    MEMO.with(|memo| {
        if let Some(memo) = memo.borrow_mut().as_mut() {
            memo.intrinsic_block_sizes
                .entry(id)
                .or_default()
                .push((used_border, sizes));
        }
    });
    sizes
}

fn computed<T>(compute: impl FnOnce() -> T) -> T {
    #[cfg(test)]
    COMPUTED.with(|count| count.set(count.get() + 1));
    compute()
}

#[cfg(test)]
mod tests {
    use super::{SpaceKey, COMPUTED};
    use crate::ConstraintSpace;
    use div_dom::{Document, ElementTag, NodeId};
    use div_geometry::{LayoutUnit, Length};
    use div_style::{Display, FlexDirection};

    /// A result for one place in the columns never serves another place.
    #[test]
    fn the_key_has_all_of_the_place_in_the_columns() {
        type Change = fn(&mut ConstraintSpace);
        let changes: [Change; 4] = [
            |space| space.fragmentainer_block_size = LayoutUnit::from_i32(50),
            |space| space.outer_fragmentainer_block_size = LayoutUnit::from_i32(90),
            |space| space.block_offset_in_fragmentainer = LayoutUnit::from_i32(7),
            |space| space.is_resuming = true,
        ];
        let plain = ConstraintSpace::for_root(LayoutUnit::from_i32(400), LayoutUnit::from_i32(300));
        let mut in_columns = plain.clone();
        in_columns.fragmentainer_block_size = LayoutUnit::from_i32(60);
        for around in [&plain, &in_columns] {
            let key = SpaceKey::with_fragmentation(around);
            for (index, change) in changes.iter().enumerate() {
                let mut space = around.clone();
                change(&mut space);
                assert!(
                    SpaceKey::with_fragmentation(&space) != key,
                    "change {index}"
                );
                assert!(SpaceKey::new(&space).is_none(), "change {index}");
            }
        }
    }

    /// `depth` nested `display: flex; flex-direction: column` containers, each
    /// `flex-grow: 1; min-height: 0`, around `rows` 18px block rows: the
    /// sample app's list shape.
    fn nested_columns(depth: usize, rows: usize) -> (Document, NodeId) {
        let mut doc = Document::new();
        let outer = doc.create_node(ElementTag::Div);
        doc.update_resolved_style(outer, |style| {
            style.update_derived(|computed| {
                computed.display = Display::Flex;
                computed.flex_direction = FlexDirection::Column;
                computed.width = Length::px(800.0);
                computed.height = Length::px(600.0);
            })
        });
        doc.append_child(doc.root(), outer);
        let mut parent = outer;
        for _ in 0..depth {
            let column = doc.create_node(ElementTag::Div);
            doc.update_resolved_style(column, |style| {
                style.update_derived(|computed| {
                    computed.display = Display::Flex;
                    computed.flex_direction = FlexDirection::Column;
                    computed.flex_grow = 1.0;
                    computed.min_height = Length::px(0.0);
                })
            });
            doc.append_child(parent, column);
            parent = column;
        }
        for _ in 0..rows {
            let row = doc.create_node(ElementTag::Div);
            doc.update_resolved_style(row, |style| {
                style.update_derived(|computed| {
                    computed.display = Display::Block;
                    computed.height = Length::px(18.0);
                })
            });
            doc.append_child(parent, row);
        }
        (doc, outer)
    }

    /// Item layouts and intrinsic block sizings computed for one layout.
    fn computations(depth: usize) -> usize {
        let (doc, outer) = nested_columns(depth, 4);
        let space = ConstraintSpace::for_root(LayoutUnit::from_i32(800), LayoutUnit::from_i32(600));
        let before = COMPUTED.with(std::cell::Cell::get);
        let fragment = crate::flex::flex_layout(&doc, outer, &space);
        assert_eq!(fragment.height(), LayoutUnit::from_i32(600));
        COMPUTED.with(std::cell::Cell::get) - before
    }

    /// Past the first level, whose container is the definite-height outer
    /// one, each nested column adds the same number of computations. Before
    /// the memo the count roughly doubled with every level.
    #[test]
    fn nested_column_containers_cost_linear_work() {
        let counts: Vec<usize> = (1..=8).map(computations).collect();
        let steps: Vec<usize> = counts.windows(2).map(|pair| pair[1] - pair[0]).collect();
        assert!(
            steps[1..].windows(2).all(|pair| pair[0] == pair[1]),
            "computations by depth 1 to 8: {counts:?}"
        );
    }

    /// `depth` nested flex rows of automatic height, each the last item of
    /// the one around it and after the text nodes `words `, `12`,
    /// ` more`, laid out in `width`. Returns the computations.
    fn row_computations(depth: usize, width: i32, min_height: Option<f32>) -> usize {
        let mut doc = Document::new();
        let mut parent = doc.root();
        for _ in 0..=depth {
            let row = doc.create_node(ElementTag::Div);
            doc.update_resolved_style(row, |style| {
                style.display = Display::Flex;
                if let Some(height) = min_height {
                    style.min_height = Length::px(height);
                }
            });
            doc.append_child(parent, row);
            for content in ["words ", "12", " more"] {
                let text = doc.create_node(ElementTag::Text);
                doc.node_mut(text).text = Some(content.to_string());
                doc.update_resolved_style(text, |style| style.display = Display::Inline);
                doc.append_child(row, text);
            }
            parent = row;
        }
        let space =
            ConstraintSpace::for_root(LayoutUnit::from_i32(width), LayoutUnit::from_i32(600));
        let before = COMPUTED.with(std::cell::Cell::get);
        crate::block_layout(&doc, doc.root(), &space);
        COMPUTED.with(std::cell::Cell::get) - before
    }

    /// Laying an item out before its minimum height applies adds no layouts
    /// to those that rows without one need, at any depth. Past the outermost
    /// rows, whose text may still fit, each level adds the same number.
    #[test]
    fn a_minimum_height_adds_no_layouts_to_nested_rows() {
        for width in [60, 2000] {
            let count = |min_height| -> Vec<usize> {
                (1..=8)
                    .map(|depth| row_computations(depth, width, min_height))
                    .collect()
            };
            let without = count(None);
            assert_eq!(count(Some(10.0)), without, "{width}");
            assert_eq!(count(Some(0.0)), without, "{width}");
            let steps: Vec<usize> = without.windows(2).map(|pair| pair[1] - pair[0]).collect();
            assert!(
                steps[2..].windows(2).all(|pair| pair[0] == pair[1]),
                "computations by depth 1 to 8 at {width}: {without:?}"
            );
        }
    }
}
