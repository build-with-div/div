//! Layouts made with the inline caches equal layouts made without them.

use std::sync::Arc;

use div_dom::Document;
use div_geometry::LayoutUnit;
use div_style::ComputedStyle;

use super::collected_items::{COLLECTED, ENABLED};
use super::mixed_text_corpus::{document, edit};
use crate::{block_layout, ConstraintSpace, Fragment};

const DOCUMENTS: u64 = 30;

/// Every value of one fragment but its children, which follow it.
type FragmentValues = (String, Option<Arc<ComputedStyle>>);

fn flatten(mut fragment: Fragment, values: &mut Vec<FragmentValues>) {
    let children = std::mem::take(&mut fragment.children);
    // Styles are compared as values: their text is most of a tree's.
    let style = fragment.inherited_style.take();
    values.push((format!("{} children, {fragment:?}", children.len()), style));
    for child in children {
        flatten(child, values);
    }
}

/// The fragment tree of the document.
fn layout(doc: &Document) -> Vec<FragmentValues> {
    let space = ConstraintSpace::for_root(LayoutUnit::from_i32(420), LayoutUnit::from_i32(600));
    let mut values = Vec::new();
    flatten(block_layout(doc, doc.root(), &space), &mut values);
    values
}

/// [`layout`] with the content of this pass collected each time it is asked
/// for, and every text shaped each time it is met.
fn layout_without_caches(doc: &Document) -> Vec<FragmentValues> {
    doc.font_collection().set_shape_cache_limit(0);
    ENABLED.set(false);
    let fragments = layout(doc);
    ENABLED.set(true);
    doc.font_collection()
        .set_shape_cache_limit(16 * 1024 * 1024);
    fragments
}

#[track_caller]
fn assert_same(cached: &[FragmentValues], plain: &[FragmentValues], what: &str) {
    for (index, (cached, plain)) in cached.iter().zip(plain).enumerate() {
        assert_eq!(cached.0, plain.0, "{what}: fragment {index}");
        assert!(cached.1 == plain.1, "{what}: style of fragment {index}");
    }
    assert_eq!(cached.len(), plain.len(), "{what}: number of fragments");
}

#[test]
fn mixed_documents_lay_out_the_same_with_and_without_the_caches() {
    let (mut collected, mut collected_without, mut hits, mut fragments) = (0, 0, 0, 0);
    for seed in 0..DOCUMENTS {
        let (mut doc, texts) = document(seed);
        for step in 0..3 {
            if step > 0 {
                // Later passes find the shapes of the unchanged texts.
                edit(&mut doc, &texts, step);
            }
            COLLECTED.set(0);
            let cached = layout(&doc);
            collected += COLLECTED.replace(0);
            // A pass over texts that are all in the cache.
            assert_same(&layout(&doc), &cached, "second pass");
            hits += doc.font_collection().shape_cache_stats().hits;
            COLLECTED.set(0);
            let plain = layout_without_caches(&doc);
            collected_without += COLLECTED.replace(0);
            fragments += cached.len();
            assert_same(&cached, &plain, &format!("document {seed}, step {step}"));
        }
    }
    println!(
        "{fragments} fragments compared; {hits} shaping results reused; content collected \
         {collected} times, {collected_without} without the memo"
    );
    // The comparison says something only if the caches were used.
    assert!(hits > 10_000, "{hits} shaping results reused");
    assert!(
        collected * 2 < collected_without,
        "collected {collected} times, {collected_without} without the memo"
    );
}

/// Lay a flex item out through a context that overrides its style, inside a
/// pass that also lays it out as authored.
#[test]
fn a_context_that_overrides_a_style_does_not_share_its_items() {
    use div_dom::ElementTag;
    use div_style::{Display, Float};

    let mut doc = Document::new();
    let root = doc.root();
    let block = doc.create_node(ElementTag::Div);
    doc.update_resolved_style(block, |style| style.display = Display::Block);
    doc.append_child(root, block);
    let text = doc.create_node(ElementTag::Text);
    doc.node_mut(text).text = Some("text".into());
    doc.append_child(block, text);

    let _scope = super::collected_items::enter();
    let plain = super::collected_items::collect(&doc, block, None);
    assert_eq!((plain.items.items.len(), plain.floats.len()), (1, 0));

    let floated = doc
        .node(text)
        .style
        .derive(|style| style.float = Float::Left);
    let context = crate::layout_context::NodeStyleContext::new(&doc, text, floated);
    let overridden = super::collected_items::collect(&context, block, None);
    assert_eq!(
        (overridden.items.items.len(), overridden.floats.len()),
        (0, 1)
    );

    let again = super::collected_items::collect(&doc, block, None);
    assert!(std::rc::Rc::ptr_eq(&plain, &again));
}
