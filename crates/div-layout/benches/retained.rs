//! What a small change costs when layout results are kept.
//!
//! The document is a form page of about six hundred boxes: two panels of
//! sixteen cards, each with a title and four rows of a label and a field.
//! Each iteration makes one change and lays the page out through one
//! [`LayoutCache`]:
//!
//! - `retained/field_text`: the text of one field, a box of a fixed size;
//! - `retained/title_text`: the text of one title, which can move the cards
//!   below it;
//! - `retained/field_height`: the height of one field, which does;
//! - `retained/nothing`: no change;
//! - `retained/everything`: a new cache, which lays every box out.
//!
//! Run with: `cargo bench -p div-layout --bench retained`

use criterion::{criterion_group, criterion_main, Criterion};
use div_dom::{Document, ElementTag, NodeId};
use div_geometry::{LayoutUnit, Length};
use div_layout::{ConstraintSpace, LayoutCache};
use div_style::*;

struct Page {
    doc: Document,
    titles: Vec<NodeId>,
    fields: Vec<NodeId>,
    field_texts: Vec<NodeId>,
}

fn space() -> ConstraintSpace {
    ConstraintSpace::for_root(LayoutUnit::from_i32(1280), LayoutUnit::from_i32(900))
}

fn add(
    doc: &mut Document,
    parent: NodeId,
    display: Display,
    style: impl FnOnce(&mut ComputedStyleFields),
) -> NodeId {
    let node = doc.create_node(ElementTag::Div);
    doc.update_resolved_style(node, |fields| {
        fields.display = display;
        style(fields);
    });
    doc.append_child(parent, node);
    node
}

fn add_text(doc: &mut Document, parent: NodeId, text: &str) -> NodeId {
    let node = doc.create_node(ElementTag::Text);
    doc.node_mut(node).text = Some(text.to_owned());
    doc.append_child(parent, node);
    node
}

fn column(gap: f32) -> impl FnOnce(&mut ComputedStyleFields) {
    move |style| {
        style.flex_direction = FlexDirection::Column;
        style.row_gap = Some(Length::px(gap));
    }
}

fn page() -> Page {
    let mut doc = Document::new();
    let (mut titles, mut fields, mut field_texts) = (Vec::new(), Vec::new(), Vec::new());
    let root = doc.root();
    let body = add(&mut doc, root, Display::Block, |_| {});
    let panels = add(&mut doc, body, Display::Flex, |_| {});
    for panel in 0..2 {
        let panel_box = add(&mut doc, panels, Display::Flex, |style| {
            column(24.0)(style);
            style.flex_grow = 1.0;
            style.flex_basis = Length::px(0.0);
            style.padding_left = Length::px(24.0);
        });
        for card in 0..16 {
            let card_box = add(&mut doc, panel_box, Display::Flex, column(12.0));
            let title = add(&mut doc, card_box, Display::Block, |_| {});
            titles.push(add_text(
                &mut doc,
                title,
                &format!("Card {card} of panel {panel}"),
            ));
            for row in 0..4 {
                let row_box = add(&mut doc, card_box, Display::Flex, |_| {});
                let label = add(&mut doc, row_box, Display::Block, |style| {
                    style.flex_grow = 1.0;
                });
                add_text(&mut doc, label, &format!("Setting {row}"));
                let field = add(&mut doc, row_box, Display::Block, |style| {
                    (style.width, style.height) = (Length::px(200.0), Length::px(36.0));
                    (style.overflow_x, style.overflow_y) = (Overflow::Hidden, Overflow::Hidden);
                });
                fields.push(field);
                field_texts.push(add_text(&mut doc, field, "typed"));
            }
        }
    }
    Page {
        doc,
        titles,
        fields,
        field_texts,
    }
}

fn bench_retained(c: &mut Criterion) {
    let mut group = c.benchmark_group("retained");
    let space = space();
    let mut run = |name: &str, change: &dyn Fn(&mut Page, usize)| {
        let mut page = page();
        let mut cache = LayoutCache::default();
        cache.layout(&mut page.doc, &space);
        let first = cache.stats();
        let mut step = 0;
        group.bench_function(name, |b| {
            b.iter(|| {
                step += 1;
                change(&mut page, step);
                cache.layout(&mut page.doc, &space)
            })
        });
        println!("{name}: {:?}; the first layout: {first:?}", cache.stats());
    };
    run("field_text", &|page, step| {
        page.doc.node_mut(page.field_texts[70]).text = Some(format!("typed {}", step % 50));
    });
    run("title_text", &|page, step| {
        page.doc.node_mut(page.titles[17]).text = Some(format!("A title {}", step % 50));
    });
    run("field_height", &|page, step| {
        page.doc.update_resolved_style(page.fields[70], |style| {
            style.height = Length::px(36.0 + (step % 2) as f32);
        });
    });
    run("nothing", &|_, _| {});
    let mut page = page();
    group.bench_function("everything", |b| {
        b.iter(|| LayoutCache::default().layout(&mut page.doc, &space))
    });
    group.finish();
}

criterion_group!(benches, bench_retained);
criterion_main!(benches);
