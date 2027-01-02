//! Inline content collected and shaped once per layout pass.
//!
//! A block's inline content is asked for several times in one pass: to
//! measure its min- and max-content sizes, to find its block size at each of
//! them, to place its floats, and to lay out its lines. The items are the
//! same each time, so the first caller's are kept until the pass ends.
//!
//! The memo lives while [`crate::block_layout`] runs. The document is
//! borrowed immutably for that whole time, and collection and shaping are
//! functions of the document, the layout context it is seen through, the
//! block and its children. Shaping, line layout and nested boxes can
//! also ask for the same font in a single pass.
//!
//! A pass also makes documents of its own, for the anonymous cell around
//! text directly in a table row, and contexts that override styles or
//! children. Each has an identity of its own, so its items are never taken
//! for another's.

use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use div_dom::NodeId;
use div_style::ComputedStyle;
use div_text::{Font, FontCollection, FontMetrics};

use super::items_builder::{
    style_to_font_description, FloatPlaceholder, InlineItemsBuilder, InlineItemsData,
};
use crate::layout_context::LayoutDocument;

/// The inline content of one block, or of a run of its children.
pub(crate) struct CollectedItems {
    /// The items in document order, before bidi analysis and shaping.
    pub(crate) items: Arc<InlineItemsData>,
    /// The floats met while collecting them.
    pub(crate) floats: Vec<FloatPlaceholder>,
    shaped: OnceCell<Arc<InlineItemsData>>,
}

impl CollectedItems {
    fn new((items, floats): (InlineItemsData, Vec<FloatPlaceholder>)) -> Self {
        Self {
            items: Arc::new(items),
            floats,
            shaped: OnceCell::new(),
        }
    }

    /// The items after [`InlineItemsData::shape_for_base_style`] with the
    /// style of the block they were collected for.
    pub(crate) fn shaped(
        &self,
        doc: &dyn LayoutDocument,
        block_node_id: NodeId,
    ) -> Arc<InlineItemsData> {
        Arc::clone(self.shaped.get_or_init(|| {
            let mut data = self.items.as_ref().clone();
            data.shape_for_base_style(&doc.node(block_node_id).style);
            Arc::new(data)
        }))
    }
}

/// The identity of the document, that of the context it is seen through, the
/// block, and the children collected when they are not all of the block's.
type Key = (u64, u64, NodeId, Option<Box<[NodeId]>>);

/// How many items the memo keeps: enough for the measured boxes of a large
/// table to be found again when they are laid out.
const MAX_ITEMS: usize = 32 * 1024;

/// Collected content in two generations. When the recent one holds half the
/// limit it replaces the older one.
#[derive(Default)]
struct Memo {
    recent: HashMap<Key, Rc<CollectedItems>>,
    recent_items: usize,
    older: HashMap<Key, Rc<CollectedItems>>,
    fonts: Vec<ResolvedFont>,
    next_font: usize,
}

impl Memo {
    fn get(&mut self, key: &Key) -> Option<Rc<CollectedItems>> {
        if let Some(found) = self.recent.get(key) {
            return Some(Rc::clone(found));
        }
        let (key, found) = self.older.remove_entry(key)?;
        self.insert(key, Rc::clone(&found));
        Some(found)
    }

    fn insert(&mut self, key: Key, collected: Rc<CollectedItems>) {
        if self.recent_items >= MAX_ITEMS / 2 {
            self.older = std::mem::take(&mut self.recent);
            self.recent_items = 0;
        }
        self.recent_items += collected.items.items.len() + 1;
        self.recent.insert(key, collected);
    }
}

thread_local! {
    static MEMO: RefCell<Option<Memo>> = const { RefCell::new(None) };
    /// Whether [`enter`] starts a memo; tests compare layouts without one.
    #[cfg(test)]
    pub(super) static ENABLED: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    /// How often content was collected.
    #[cfg(test)]
    pub(super) static COLLECTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Whether this thread lays out with the memo and the steps that rely on it.
#[cfg(test)]
pub(crate) fn enabled() -> bool {
    ENABLED.get()
}

/// Keeps the memo alive while the outermost layout on this thread runs.
pub(crate) struct Scope {
    owner: bool,
}

pub(crate) fn enter() -> Scope {
    #[cfg(test)]
    if !enabled() {
        return Scope { owner: false };
    }
    MEMO.with_borrow_mut(|memo| {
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
            // Take the memo out first: dropping it must not find it borrowed.
            drop(MEMO.take());
        }
    }
}

/// Collect the inline content of `block_node_id`, or of only `children`,
/// through the memo when one is active.
pub(crate) fn collect(
    doc: &dyn LayoutDocument,
    block_node_id: NodeId,
    children: Option<&[NodeId]>,
) -> Rc<CollectedItems> {
    let key: Key = (
        doc.source_document().identity(),
        doc.context_id(),
        block_node_id,
        children.map(Into::into),
    );
    if let Some(found) = MEMO.with_borrow_mut(|memo| memo.as_mut()?.get(&key)) {
        return found;
    }
    // Collecting measures nested boxes, which may collect in turn.
    #[cfg(test)]
    COLLECTED.set(COLLECTED.get() + 1);
    let collected = Rc::new(CollectedItems::new(match children {
        Some(children) => {
            InlineItemsBuilder::collect_for_children_with_floats(doc, block_node_id, children)
        }
        None => InlineItemsBuilder::collect_with_floats(doc, block_node_id),
    }));
    MEMO.with_borrow_mut(|memo| {
        if let Some(memo) = memo {
            memo.insert(key, Rc::clone(&collected));
        }
    });
    collected
}

/// The font keeps its collection alive, and the style holds a reference
/// to its copy-on-write fields. Neither address can be recycled on a hit.
struct ResolvedFont {
    style: ComputedStyle,
    generation: u64,
    font: Rc<Font>,
}

/// Resolve once for shared, immutable style fields. Even the same
/// collection can gain or lose faces between two requests.
pub(super) fn resolve_font(style: &ComputedStyle, collection: &Arc<FontCollection>) -> Rc<Font> {
    // A fixed limit keeps a long sequence of unique styles inexpensive.
    const LIMIT: usize = 16;
    let generation = collection.generation();
    let known = MEMO.with_borrow(|memo| {
        let entry = memo.as_ref()?.fonts.iter().find(|entry| {
            std::ptr::eq(&*entry.style, &**style)
                && Arc::ptr_eq(entry.font.collection(), collection)
                && entry.generation == generation
        })?;
        Some(Rc::clone(&entry.font))
    });
    if let Some(font) = known {
        return font;
    }
    let font = Rc::new(Font::new_in_collection(
        style_to_font_description(style),
        Arc::clone(collection),
    ));
    if generation != u64::MAX {
        MEMO.with_borrow_mut(|memo| {
            let Some(memo) = memo else {
                return;
            };
            let entry = ResolvedFont {
                style: style.clone(),
                generation,
                font: Rc::clone(&font),
            };
            if memo.fonts.len() < LIMIT {
                memo.fonts.push(entry);
            } else {
                memo.fonts[memo.next_font] = entry;
                memo.next_font = (memo.next_font + 1) % LIMIT;
            }
        });
    }
    font
}

/// The metrics of the primary font of an inline item's style.
pub(crate) fn primary_font_metrics(doc: &dyn LayoutDocument, style: &ComputedStyle) -> FontMetrics {
    resolve_font(style, doc.font_collection())
        .font_metrics()
        .copied()
        .unwrap_or_default()
}
