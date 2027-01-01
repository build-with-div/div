//! Layout results kept from one layout to the next.
//!
//! Laying a box out is a function of the document below it, of a few values
//! it reads from its ancestors, and of its constraint space. So a box whose
//! subtree did not change and that is given a space it was laid out in
//! before has the same result, and the kept one is returned. The same holds
//! for its intrinsic sizes.
//!
//! Before a layout, [`LayoutCache`] asks the document which nodes differ
//! from the last one ([`Document::take_layout_changes`]) and drops:
//!
//! - the results of a changed node and of every ancestor, whose subtree the
//!   change is in;
//! - the results of every descendant, unless only the node's own box changed
//!   (its sizes, edges or colours, or its list of children). Then only the
//!   children's results go: a child may read its parent's box, a deeper
//!   descendant sees it in its space alone. Columns are the exception: their
//!   descendants read the container's block size, so all of them go.
//!
//! Everything goes when fonts, the zoom or the raster context change, and
//! when any box of the document is laid out from boxes elsewhere in the tree
//! (scroll markers, anchors) while something changed.
//!
//! What is never kept: spaces with state shared between boxes (line clamping,
//! first lines), and boxes seen through a context that gives them or their
//! parent another style. The finished tree gets its scroll extents, sticky
//! positions and transforms anew in every layout.
//!
//! A result inside a fragmentainer is kept only until the end of the pass that
//! made it. Without it, columns inside columns doubled the work with each
//! level: a container lays its content out once to find the column height and
//! once more at that height.
//!
//! The results are also used within one pass, where an algorithm measures a
//! box and lays it out later. [`crate::block_layout`] keeps its own for that.

use std::cell::RefCell;

use div_dom::{Document, ElementTag, LayoutChange, NodeId};
use div_geometry::{BfcOffset, BoxStrut, LayoutUnit, MinMaxSizes};
use div_style::{Display, LineClamp, TextOverflow};

use crate::intrinsic_sizing::IntrinsicSizes;
use crate::layout_context::LayoutDocument;
use crate::pass_cache::SpaceKey;
use crate::{ConstraintSpace, Fragment};

/// What an intrinsic size of a box was asked for with.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum IntrinsicKey {
    /// Physical sizes, with the used border of a table cell.
    Block(Option<BoxStrut>),
    /// Logical inline sizes, at a definite block size.
    LogicalInline(Option<LayoutUnit>),
    /// Inline sizes at a definite block size and containing inline size.
    InlineAtBlockSize(LayoutUnit, LayoutUnit),
}

#[derive(Clone, Copy)]
enum IntrinsicValue {
    Sizes(IntrinsicSizes),
    MinMax(MinMaxSizes),
}

mod compact;

struct KeptLayout {
    space: std::sync::Arc<SpaceKey>,
    fragment: compact::Saved,
    /// The last pass that used it.
    used: u64,
}

/// The kept results of one box.
#[derive(Default)]
struct BoxResults {
    layouts: Vec<KeptLayout>,
    intrinsic: Vec<(IntrinsicKey, IntrinsicValue)>,
    /// The last pass that laid the box out, and the one before it.
    passes: [u64; 2],
    /// The [`SubtreeFact`]s looked up so far, and those that hold.
    facts: [u8; 2],
}

/// Something layout asks about the descendants of a box, which depends on
/// nothing but their styles and their place in the tree.
#[derive(Clone, Copy)]
#[repr(u8)]
pub(crate) enum SubtreeFact {
    HasBlockDependentReplacedBox = 1,
    HasPositionedBox = 2,
}

/// How many boxes the last layout laid out and how many results it reused.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LayoutCacheStats {
    /// Boxes laid out, each counted once.
    pub boxes: u64,
    /// Times a box was laid out in a space.
    pub laid_out: u64,
    /// Times a kept result was returned instead, for a box with its subtree.
    pub reused: u64,
}

/// The kept results of one document, by node.
#[derive(Default)]
struct Results {
    boxes: Vec<Option<Box<BoxResults>>>,
    geometry: compact::Boxes,
    /// Boxes with results inside a fragmentainer, for this pass only.
    in_columns: Vec<NodeId>,
    /// The identity of the document they are of.
    document: u64,
    font_generation: u64,
    pass: u64,
    stats: LayoutCacheStats,
}

impl Results {
    fn of(&mut self, node: NodeId) -> &mut BoxResults {
        let index = node.index();
        if self.boxes.len() <= index {
            self.boxes.resize_with(index + 1, || None);
        }
        self.boxes[index].get_or_insert_default()
    }

    fn drop_box(&mut self, node: NodeId) {
        if let Some(results) = self.boxes.get_mut(node.index()) {
            *results = None;
        }
    }

    /// Drops the results that serve only the pass that made them.
    fn drop_in_columns(&mut self) {
        for node in std::mem::take(&mut self.in_columns) {
            if let Some(Some(kept)) = self.boxes.get_mut(node.index()) {
                kept.layouts.retain(|kept| !kept.space.is_fragmented());
            }
        }
    }

    /// Drops every result that the changes can alter.
    fn drop_changed(&mut self, doc: &Document, changes: &[(NodeId, LayoutChange)]) {
        // Nodes whose ancestors, and whose descendants, are done.
        let mut above = vec![false; doc.node_count()];
        let mut below = vec![false; doc.node_count()];
        for &(node, change) in changes {
            if change == LayoutChange::Scroll {
                continue;
            }
            let mut in_columns = false;
            let mut ancestor = node;
            while !ancestor.is_none() {
                in_columns |= is_columns(doc, ancestor);
                if !std::mem::replace(&mut above[ancestor.index()], true) {
                    self.drop_box(ancestor);
                }
                ancestor = doc.node(ancestor).parent;
            }
            if change == LayoutChange::Subtree || in_columns {
                let mut pending = vec![node];
                while let Some(node) = pending.pop() {
                    if !std::mem::replace(&mut below[node.index()], true) {
                        self.drop_box(node);
                        pending.extend(doc.children(node));
                    }
                }
            } else if change != LayoutChange::Children || !places_children_in_turn(doc, node) {
                // The boxes directly inside, which `display: contents` can put
                // further down the tree.
                let mut pending: Vec<_> = doc.children(node).collect();
                while let Some(child) = pending.pop() {
                    self.drop_box(child);
                    if doc.node(child).style.display == Display::Contents {
                        pending.extend(doc.children(child));
                    }
                }
            }
        }
    }
}

/// Whether the children of the node's box are laid out by nothing but their
/// own styles, this box's style and the space it gives them. In a table, a
/// fieldset or a box that the browser draws, what one child is depends on
/// the others.
fn places_children_in_turn(doc: &Document, node: NodeId) -> bool {
    let data = doc.node(node);
    matches!(
        data.tag,
        ElementTag::Viewport
            | ElementTag::Html
            | ElementTag::Body
            | ElementTag::Div
            | ElementTag::Span
            | ElementTag::Form
    ) && data.form_control.is_none()
        && matches!(
            data.style.display,
            Display::Block
                | Display::FlowRoot
                | Display::ListItem
                | Display::InlineBlock
                | Display::Flex
                | Display::InlineFlex
                | Display::Grid
                | Display::InlineGrid
        )
}

fn is_columns(doc: &Document, node: NodeId) -> bool {
    crate::multicol::ColumnLayoutAlgorithm::from_style(&doc.node(node).style).is_some()
}

/// Whether a fragment can depend on how `node`'s box is painted: columns
/// split a box by it, and the fragments of text, of an ellipsis and of a
/// fieldset's content keep the style they were made with.
fn fragments_keep_paint(doc: &Document, node: NodeId) -> bool {
    let own = doc.node(node);
    if matches!(own.tag, ElementTag::Text | ElementTag::Fieldset)
        || own.style.text_overflow != TextOverflow::Clip
    {
        return true;
    }
    let mut around = node;
    while !around.is_none() {
        let data = doc.node(around);
        if is_columns(doc, around)
            || data.style.line_clamp != LineClamp::None
            || data.style.legacy_webkit_line_clamp
        {
            return true;
        }
        around = data.parent;
    }
    false
}

struct Active {
    /// The identity of the document.
    document: u64,
    results: Results,
    transforms: crate::perspective::Transforms,
}

pub(crate) fn used_transform(
    style: &div_style::ComputedStyle,
    rect: div_geometry::PhysicalRect,
) -> Option<std::sync::Arc<crate::ResolvedFragmentTransform>> {
    ACTIVE.with_borrow_mut(|active| Some(active.as_mut()?.transforms.resolve(style, rect)))
}

thread_local! {
    static ACTIVE: RefCell<Option<Active>> = const { RefCell::new(None) };
    /// Layouts and intrinsic sizes worked out on this thread.
    #[cfg(any(test, feature = "check-retained-layout"))]
    pub(crate) static COMPUTED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// The document whose layout keeps nothing, and the count at which it
    /// starts to.
    #[cfg(any(test, feature = "check-retained-layout"))]
    static KEEP_FROM: std::cell::Cell<Option<(u64, u64)>> = const { std::cell::Cell::new(None) };
}

/// Counts a layout or an intrinsic size that is worked out now, not returned
/// from a kept result.
#[inline]
fn count_computed(_doc: &dyn LayoutDocument) {
    #[cfg(any(test, feature = "check-retained-layout"))]
    {
        let count = COMPUTED.get() + 1;
        COMPUTED.set(count);
        // Layouts of other documents, for the text of a control, go on inside.
        let document = _doc.source_document();
        if KEEP_FROM
            .get()
            .is_some_and(|(identity, from)| identity == document.identity() && count >= from)
            && ACTIVE.with_borrow(Option::is_none)
        {
            KEEP_FROM.set(None);
            // `keeping_nothing_until` drops the results.
            std::mem::forget(enter(document));
        }
    }
}

/// Runs `layout` of `doc`, which works out about `limit` results with nothing
/// kept. From there on it keeps its own, so its work is no longer multiplied
/// by each box that lays its content out more than once.
#[cfg(any(test, feature = "check-retained-layout"))]
pub(crate) fn keeping_nothing_until<T>(
    doc: &Document,
    limit: u64,
    layout: impl FnOnce() -> T,
) -> T {
    struct Limit;
    impl Drop for Limit {
        fn drop(&mut self) {
            KEEP_FROM.set(None);
            drop(ACTIVE.take());
        }
    }
    assert!(
        ACTIVE.with_borrow(Option::is_none),
        "a layout is keeping results"
    );
    let _limit = Limit;
    KEEP_FROM.set(Some((doc.identity(), COMPUTED.get() + limit)));
    layout()
}

/// Keeps results while the outermost layout of a document runs.
pub(crate) struct Scope {
    owner: bool,
}

/// Starts keeping results for the pass, if no pass is running.
pub(crate) fn enter(doc: &Document) -> Scope {
    enter_with(doc, Results::default)
}

fn enter_with(doc: &Document, results: impl FnOnce() -> Results) -> Scope {
    let owner = ACTIVE.with_borrow_mut(|active| {
        let owner = active.is_none();
        if owner {
            *active = Some(Active {
                document: doc.identity(),
                results: results(),
                transforms: Default::default(),
            });
        }
        owner
    });
    Scope { owner }
}

impl Drop for Scope {
    fn drop(&mut self) {
        if self.owner {
            // Take the results out first: dropping them must not find them
            // borrowed.
            drop(ACTIVE.take());
        }
    }
}

/// Whether results are kept for `node` as `doc` shows it.
pub(crate) fn keeps(doc: &dyn LayoutDocument, node: NodeId) -> bool {
    is_active_for(doc) && doc.lays_out_like_document(node)
}

fn is_active_for(doc: &dyn LayoutDocument) -> bool {
    let document = doc.source_document().identity();
    ACTIVE.with_borrow(|active| {
        active
            .as_ref()
            .is_some_and(|active| active.document == document)
    })
}

fn with_results<T>(read: impl FnOnce(&mut Results) -> T) -> Option<T> {
    ACTIVE.with_borrow_mut(|active| active.as_mut().map(|active| read(&mut active.results)))
}

/// Lays `node` out in `space`, or returns the result it has for it.
pub(crate) fn layout(
    doc: &dyn LayoutDocument,
    node: NodeId,
    space: &ConstraintSpace,
    compute: impl FnOnce(&ConstraintSpace) -> Fragment,
) -> Fragment {
    // The root's fragment is finished in place, after its layout.
    if node == doc.root() || !keeps(doc, node) {
        count_computed(doc);
        return compute(space);
    }
    // Where a box is in its formatting context matters only beside floats.
    let mut at_origin = None;
    let space = if space.exclusion_space.is_none() && space.bfc_offset != BfcOffset::zero() {
        let at_origin = at_origin.insert(space.clone());
        at_origin.bfc_offset = BfcOffset::zero();
        &*at_origin
    } else {
        space
    };
    let Some(key) = SpaceKey::with_fragmentation(space) else {
        count_computed(doc);
        return compute(space);
    };
    let is_fragmented = key.is_fragmented();
    let found = with_results(|results| {
        let pass = results.pass;
        let found = results.boxes.get_mut(node.index())?.as_mut()?;
        let kept = found.layouts.iter_mut().find(|kept| *kept.space == key)?;
        kept.used = pass;
        results.stats.reused += 1;
        Some(kept.fragment.restore())
    });
    if let Some(fragment) = found.flatten() {
        return fragment;
    }
    count_computed(doc);
    let mut fragment = compute(space);
    // Done here once, these leave the kept children as they are whenever
    // the finished tree goes through them. The container of the columns still
    // cuts a fragmented box up, and no later pass sees it.
    if !is_fragmented {
        let document = doc.source_document();
        crate::scroll_area::populate(document, &mut fragment);
        crate::transform::finalize_transforms(document, &mut fragment, None, true);
    }
    with_results(|results| {
        results.stats.laid_out += 1;
        if !is_fragmented {
            if let Some(Some(entry)) = results.boxes.get(node.index()) {
                compact::share_line(&mut fragment, &entry.layouts);
            }
        }
        let saved = results.geometry.save(&fragment);
        let constraints = results.geometry.space(key, space);
        let pass = results.pass;
        let kept = results.of(node);
        let first_time = kept.passes[0] != pass;
        if first_time {
            kept.passes = [pass, kept.passes[0]];
            // Spaces that neither this pass nor the last one here gave the
            // box are of sizes gone by.
            let last = kept.passes[1];
            kept.layouts.retain(|kept| kept.used >= last);
        }
        if kept.layouts.len() < 8 {
            // Most boxes have only two or three different spaces.
            kept.layouts.reserve_exact(1);
        }
        kept.layouts.push(KeptLayout {
            space: constraints,
            fragment: saved,
            used: pass,
        });
        if is_fragmented {
            results.in_columns.push(node);
        }
        results.stats.boxes += u64::from(first_time);
    });
    fragment
}

/// Whether a [`crate::fragment_children::Stage`] can note the lists it has
/// been over: while results are kept, and for the document's own styles.
pub(crate) fn keeps_stages(doc: &dyn LayoutDocument) -> bool {
    doc.context_id() == 0 && is_active_for(doc)
}

fn intrinsic(
    doc: &dyn LayoutDocument,
    node: NodeId,
    key: IntrinsicKey,
    compute: impl FnOnce() -> IntrinsicValue,
) -> IntrinsicValue {
    if !keeps(doc, node) {
        count_computed(doc);
        return compute();
    }
    let found = with_results(|results| {
        let found = results.boxes.get(node.index())?.as_ref()?;
        let (_, value) = found.intrinsic.iter().find(|(kept, _)| *kept == key)?;
        Some(*value)
    });
    if let Some(value) = found.flatten() {
        return value;
    }
    count_computed(doc);
    let value = compute();
    with_results(|results| {
        let kept = results.of(node);
        // Sizes at the block sizes of earlier layouts: a few are enough.
        if kept.intrinsic.len() >= 16 {
            kept.intrinsic.remove(0);
        }
        kept.intrinsic.push((key, value));
    });
    value
}

/// Whether `fact` holds for the descendants of `node`: looked up once, until
/// one of them changes.
pub(crate) fn subtree_fact(
    doc: &dyn LayoutDocument,
    node: NodeId,
    fact: SubtreeFact,
    look_up: impl FnOnce() -> bool,
) -> bool {
    if !keeps(doc, node) {
        return look_up();
    }
    let fact = fact as u8;
    let found = with_results(|results| {
        let [known, holds] = results.boxes.get(node.index())?.as_ref()?.facts;
        (known & fact != 0).then_some(holds & fact != 0)
    });
    found.flatten().unwrap_or_else(|| {
        let holds = look_up();
        with_results(|results| {
            let facts = &mut results.of(node).facts;
            facts[0] |= fact;
            facts[1] |= if holds { fact } else { 0 };
        });
        holds
    })
}

/// Computes intrinsic sizes of a box, or returns the ones it has.
pub(crate) fn intrinsic_sizes(
    doc: &dyn LayoutDocument,
    node: NodeId,
    key: IntrinsicKey,
    compute: impl FnOnce() -> IntrinsicSizes,
) -> IntrinsicSizes {
    match intrinsic(doc, node, key, || IntrinsicValue::Sizes(compute())) {
        IntrinsicValue::Sizes(sizes) => sizes,
        IntrinsicValue::MinMax(_) => unreachable!("each key has one kind of value"),
    }
}

/// Computes min- and max-content sizes of a box, or returns the ones it has.
pub(crate) fn min_max_sizes(
    doc: &dyn LayoutDocument,
    node: NodeId,
    key: IntrinsicKey,
    compute: impl FnOnce() -> MinMaxSizes,
) -> MinMaxSizes {
    match intrinsic(doc, node, key, || IntrinsicValue::MinMax(compute())) {
        IntrinsicValue::MinMax(sizes) => sizes,
        IntrinsicValue::Sizes(_) => unreachable!("each key has one kind of value"),
    }
}

/// The layout results of one retained document. Laying it out through the
/// same cache each time repeats only the work its changes ask for, and gives
/// the tree [`crate::block_layout`] gives, with its transforms resolved.
#[derive(Default)]
pub struct LayoutCache {
    results: Results,
    /// The space and the finished tree of the last layout.
    last: Option<(SpaceKey, Fragment)>,
    unchanged: bool,
}

impl LayoutCache {
    /// Lays the document out from its root. Nothing is reused if it is not
    /// the document of the last call.
    pub fn layout(&mut self, doc: &mut Document, space: &ConstraintSpace) -> Fragment {
        let mut changes = doc.take_layout_changes();
        let doc = &*doc;
        if let Some(changes) = &mut changes {
            changes.retain(|(node, change)| {
                *change != LayoutChange::Paint || fragments_keep_paint(doc, *node)
            });
        }
        let font_generation = doc.font_collection().generation();
        let results = &mut self.results;
        let known =
            (results.document, results.font_generation) == (doc.identity(), font_generation);
        results.stats = LayoutCacheStats::default();
        self.unchanged = false;
        let key = SpaceKey::new(space);
        match changes.filter(|_| known) {
            Some(changes) if changes.is_empty() => {
                if let Some((_, fragment)) =
                    (self.last.as_ref()).filter(|(last, _)| Some(last) == key.as_ref())
                {
                    self.unchanged = true;
                    return checked(doc, space, fragment.clone());
                }
            }
            Some(changes) if !doc.layout_reads_across_tree() => {
                results.drop_changed(doc, &changes);
            }
            _ => results.boxes.clear(),
        }
        results.document = doc.identity();
        results.font_generation = font_generation;
        results.pass += 1;

        let mut fragment = {
            let _collected_items = crate::inline::collected_items::enter();
            let scope = enter_with(doc, || std::mem::take(results));
            assert!(scope.owner, "a layout does not start another");
            let fragment = div_dom::while_laying_out(|| {
                crate::block::block_layout_with_layout(doc, doc.root(), space)
            });
            if let Some(active) = ACTIVE.take() {
                *results = active.results;
                results.drop_in_columns();
                results.geometry.clear();
            }
            fragment
        };
        crate::transform::finalize_transforms(doc, &mut fragment, None, true);
        self.last = key.map(|key| (key, fragment.clone()));
        checked(doc, space, fragment)
    }

    /// Whether the last layout returned the tree of the one before it: no
    /// value it depends on was different.
    pub fn is_unchanged(&self) -> bool {
        self.unchanged
    }

    /// How many results inside a fragmentainer are kept.
    #[cfg(test)]
    pub(crate) fn kept_in_columns(&self) -> usize {
        let layouts = self
            .results
            .boxes
            .iter()
            .flatten()
            .flat_map(|kept| &kept.layouts);
        layouts.filter(|kept| kept.space.is_fragmented()).count()
    }

    /// What the last layout did.
    pub fn stats(&self) -> LayoutCacheStats {
        self.results.stats
    }
}

/// Whether results kept from earlier frames are compared with new ones, as
/// in the tests of this crate and of those that ask for it.
pub const CHECKS_KEPT_RESULTS: bool = cfg!(any(test, feature = "check-retained-layout"));

/// `fragment`, after tests compared it with a full layout.
fn checked(_doc: &Document, _space: &ConstraintSpace, fragment: Fragment) -> Fragment {
    #[cfg(any(test, feature = "check-retained-layout"))]
    crate::retained_check::assert_same_as_full_layout(_doc, _space, &fragment);
    fragment
}
