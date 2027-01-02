//! Layouts made with the inline caches equal layouts made without them.

use std::sync::Arc;

use div_dom::{Document, ElementTag, NodeId};
use div_geometry::LayoutUnit;
use div_style::{ComputedStyle, Display};
use div_text::{TextDirection, TextShaper};

use super::collected_items::{COLLECTED, ENABLED};
use super::items_builder::style_to_font_description;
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
/// for, the children of inline content also measured one by one, and every
/// text shaped each time it is met. This empties the shape cache of the
/// document's collection for good, so give it a document of its own.
fn layout_without_caches(doc: &Document) -> Vec<FragmentValues> {
    doc.font_collection().set_shape_cache_limit(0);
    ENABLED.set(false);
    let fragments = layout(doc);
    ENABLED.set(true);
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
    let (mut collected, mut collected_without, mut fragments) = (0, 0, 0);
    let (mut hits, mut misses) = (0, 0);
    for seed in 0..DOCUMENTS {
        // Twins: one keeps its shapes through every edit, the other never
        // keeps any.
        let (mut doc, texts) = document(seed);
        let (mut plain_doc, plain_texts) = document(seed);
        for step in 0..3 {
            if step > 0 {
                edit(&mut doc, &texts, step);
                edit(&mut plain_doc, &plain_texts, step);
            }
            let before = doc.font_collection().shape_cache_stats();
            COLLECTED.set(0);
            let cached = layout(&doc);
            collected += COLLECTED.replace(0);
            let after = doc.font_collection().shape_cache_stats();
            if step > 0 {
                // The first layout after an edit starts with the shapes of
                // the layout before it, and reuses more than it adds.
                assert!(before.entries > 0, "document {seed}, step {step}");
                let (reused, shaped) = (after.hits - before.hits, after.misses - before.misses);
                assert!(
                    reused > shaped,
                    "document {seed}, step {step}: {reused} reused, {shaped} shaped"
                );
                hits += reused;
                misses += shaped;
            }
            // A pass over texts that are all in the cache.
            assert_same(&layout(&doc), &cached, "second pass");
            let plain = layout_without_caches(&plain_doc);
            collected_without += COLLECTED.replace(0);
            assert_eq!(plain_doc.font_collection().shape_cache_stats().entries, 0);
            fragments += cached.len();
            assert_same(&cached, &plain, &format!("document {seed}, step {step}"));
        }
    }
    println!(
        "{fragments} fragments compared; {hits} shaping results reused and {misses} made in \
         first layouts after an edit; content collected {collected} times, \
         {collected_without} without the memo"
    );
    // The comparison says something only if the caches were used.
    assert!(
        hits > misses * 10,
        "{hits} shaping results reused, {misses} made"
    );
    assert!(
        collected * 2 < collected_without,
        "collected {collected} times, {collected_without} without the memo"
    );
}

/// Lay a flex item out through a context that overrides its style, inside a
/// pass that also lays it out as authored.
#[test]
fn a_context_that_overrides_a_style_does_not_share_its_items() {
    use div_style::Float;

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

fn painted_texts(fragment: &Fragment, texts: &mut Vec<(NodeId, String, LayoutUnit)>) {
    if let Some(text) = &fragment.text_content {
        texts.push((fragment.node_id, text.to_string(), fragment.size.width));
    }
    for child in &fragment.children {
        painted_texts(child, texts);
    }
}

/// Text directly in a table row is laid out in an anonymous cell, through a
/// document made for that cell alone.
#[test]
fn each_anonymous_cell_shows_its_own_text() {
    let mut doc = Document::new();
    let add = |doc: &mut Document, parent, tag, display| {
        let id = doc.create_node(tag);
        doc.update_resolved_style(id, |style| style.display = display);
        doc.append_child(parent, id);
        id
    };
    let root = doc.root();
    // The flex container's memo is active too.
    let flex = add(&mut doc, root, ElementTag::Div, Display::Flex);
    let table = add(&mut doc, flex, ElementTag::Div, Display::Table);
    let mut expected = Vec::new();
    for text in ["alpha", "a much longer second", "third"] {
        let row = add(&mut doc, table, ElementTag::Div, Display::TableRow);
        let id = add(&mut doc, row, ElementTag::Text, Display::Inline);
        doc.node_mut(id).text = Some(text.into());
        let font = doc.resolve_font(style_to_font_description(&doc.node(id).style));
        let width = TextShaper::new()
            .shape(text, &font, TextDirection::Ltr)
            .width();
        expected.push((id, text.to_owned(), width));
    }

    let space = ConstraintSpace::for_root(LayoutUnit::from_i32(600), LayoutUnit::from_i32(400));
    let mut painted = Vec::new();
    painted_texts(&block_layout(&doc, root, &space), &mut painted);
    assert_eq!(painted.len(), expected.len());
    for ((node, text, width), (own_node, own_text, own_width)) in painted.iter().zip(&expected) {
        assert_eq!((node, text), (own_node, own_text));
        assert!(
            (width.to_f32() - own_width).abs() < 0.05,
            "{text:?} is {width:?} wide, and {own_width} when shaped alone"
        );
    }
    assert_same(&layout(&doc), &layout_without_caches(&doc), "table");
}

#[test]
fn inline_font_reuse_follows_shared_values_and_the_active_collection() {
    use super::collected_items::{enter, resolve_font};
    use div_text::FontCollection;
    use std::rc::Rc;

    let first = FontCollection::system();
    let other = FontCollection::system();
    let style = ComputedStyle::default().derive(|style| style.font_size = 13.0);
    let snapshot = style.clone();
    let pass = enter();
    let old = resolve_font(&style, &first);
    assert!(Rc::ptr_eq(&old, &resolve_font(&snapshot, &first)));
    let larger = style.derive(|style| style.font_size = 23.0);
    let changed = resolve_font(&larger, &first);
    assert_eq!((old.size(), changed.size()), (13.0, 23.0));
    let separate = resolve_font(&snapshot, &other);
    assert!(Arc::ptr_eq(separate.collection(), &other));
    assert!(Rc::ptr_eq(&old, &resolve_font(&snapshot, &first)));

    let retained = Rc::downgrade(&old);
    drop(old);
    assert!(retained.upgrade().is_some());
    drop(pass);
    assert!(retained.upgrade().is_none());
}

#[test]
fn inline_fonts_follow_registration_and_removal_within_a_pass() {
    use super::collected_items::{enter, resolve_font};
    use div_text::{FontCollection, FontPaletteBase, FontPaletteValuesDescriptor};
    use std::rc::Rc;

    let fonts = FontCollection::system();
    let style = ComputedStyle::default();
    let _pass = enter();
    let before = resolve_font(&style, &fonts);
    let palette = fonts
        .register_palette_values(FontPaletteValuesDescriptor {
            name: "--inline-test".into(),
            family: "Example".into(),
            base_palette: FontPaletteBase::Normal,
            overrides: Vec::new(),
        })
        .unwrap();
    let added = resolve_font(&style, &fonts);
    assert!(!Rc::ptr_eq(&before, &added));
    assert!(Rc::ptr_eq(&added, &resolve_font(&style, &fonts)));
    fonts.unregister_palette_values(palette).unwrap();
    let removed = resolve_font(&style, &fonts);
    assert!(!Rc::ptr_eq(&added, &removed));
    assert!(!Rc::ptr_eq(&before, &removed));
}

#[test]
fn a_long_run_of_distinct_inline_styles_does_not_hold_all_the_fonts() {
    use super::collected_items::{enter, resolve_font};
    use div_text::FontCollection;
    use std::rc::Rc;

    let fonts = FontCollection::system();
    let initial = ComputedStyle::default();
    let _pass = enter();
    let old = resolve_font(&initial, &fonts);
    let expected = old.font_metrics().copied();
    let first = Rc::downgrade(&old);
    drop(old);
    for i in 0..64 {
        let style = initial.derive(|style| style.font_size = (i + 8) as f32);
        assert_eq!(resolve_font(&style, &fonts).size(), (i + 8) as f32);
    }
    assert!(first.upgrade().is_none());
    let again = resolve_font(&initial, &fonts);
    assert_eq!(again.font_metrics().copied(), expected);
}
