//! Benchmarks for views made of many short pieces of text.
//!
//! - `text_views/editor_edit_one_line`: a code view of 60 lines with a
//!   gutter and one span per token: 975 inline boxes (915 tokens and 60 line
//!   numbers) around 975 text nodes. Each iteration changes one token of one
//!   line and lays the retained document out again.
//! - `text_views/table_edit_one_cell`: 200 rows of five short texts. Each
//!   iteration changes one cell and lays the document out again.
//! - `text_views/shrink_to_fit_labels`: 200 inline-block labels, whose inline
//!   content is measured for its size and then laid out.
//!
//! The documents are retained between iterations, as an application's are, so
//! fonts are resolved before the first measurement.
//!
//! Run with: `cargo bench -p div-layout --bench text_views`

use criterion::{criterion_group, criterion_main, Criterion};
use div_dom::{Document, ElementTag, NodeId};
use div_geometry::{LayoutUnit, Length};
use div_layout::{block_layout, ConstraintSpace};
use div_style::*;

const EDITOR_LINES: usize = 60;
const TABLE_ROWS: usize = 200;
const TABLE_COLUMNS: usize = 5;
const LABELS: usize = 200;

fn root_space() -> ConstraintSpace {
    ConstraintSpace::for_root(LayoutUnit::from_i32(800), LayoutUnit::from_i32(600))
}

/// The inherited font of every node in a view.
#[derive(Clone, Copy)]
struct ViewFont {
    generic: GenericFontFamily,
    size: f32,
    line_height: f32,
}

const CODE: ViewFont = ViewFont {
    generic: GenericFontFamily::Monospace,
    size: 13.0,
    line_height: 18.0,
};
const LABEL: ViewFont = ViewFont {
    generic: GenericFontFamily::SansSerif,
    size: 14.0,
    line_height: 20.0,
};

fn add(
    doc: &mut Document,
    parent: NodeId,
    tag: ElementTag,
    display: Display,
    font: ViewFont,
) -> NodeId {
    let id = doc.create_node(tag);
    doc.update_resolved_style(id, |style| {
        style.display = display;
        style.font_family = FontFamilyList::generic(font.generic);
        style.font_size = font.size;
        style.line_height = LineHeight::Length(font.line_height);
    });
    doc.append_child(parent, id);
    id
}

fn add_text(doc: &mut Document, parent: NodeId, text: &str, font: ViewFont) -> NodeId {
    let id = add(doc, parent, ElementTag::Text, Display::Inline, font);
    let white_space = doc.node(parent).style.white_space;
    doc.update_resolved_style(id, |style| style.white_space = white_space);
    doc.node_mut(id).text = Some(text.to_string());
    id
}

/// A line of Rust-like source, deterministic in `n`.
fn source_line(n: usize) -> String {
    match n % 4 {
        0 => format!("fn item_{n}(value: u32) -> Option<u32> {{"),
        1 => format!("    let total = value.wrapping_mul({n}) + 7; // step"),
        2 => format!("    if total > {n} {{ return Some(total); }}"),
        _ => "    None".to_string(),
    }
}

/// Split a line as a highlighter does: words, runs of spaces, comments and
/// single punctuation characters.
fn tokens(line: &str) -> Vec<&str> {
    let bytes = line.as_bytes();
    let word = |byte: u8| byte == b'_' || byte.is_ascii_alphanumeric();
    let mut out = Vec::new();
    let mut start = 0;
    while start < bytes.len() {
        let mut end = start + 1;
        if word(bytes[start]) {
            while end < bytes.len() && word(bytes[end]) {
                end += 1;
            }
        } else if bytes[start] == b' ' {
            while end < bytes.len() && bytes[end] == b' ' {
                end += 1;
            }
        } else if line[start..].starts_with("//") {
            end = bytes.len();
        }
        out.push(&line[start..end]);
        start = end;
    }
    out
}

/// The document of the editor view, and a text node of its middle line.
fn editor_view() -> (Document, NodeId) {
    let mut doc = Document::new();
    let root = doc.root();
    let shell = add(&mut doc, root, ElementTag::Div, Display::Flex, CODE);
    doc.update_resolved_style(shell, |style| {
        style.flex_direction = FlexDirection::Column;
        style.height = Length::px(600.0);
    });
    let scroller = add(&mut doc, shell, ElementTag::Div, Display::Block, CODE);
    doc.update_resolved_style(scroller, |style| {
        style.overflow_x = Overflow::Auto;
        style.overflow_y = Overflow::Auto;
        style.flex_grow = 1.0;
        style.min_height = Length::px(0.0);
    });
    let mut edited = NodeId::NONE;
    for n in 0..EDITOR_LINES {
        let line = add(&mut doc, scroller, ElementTag::Div, Display::Block, CODE);
        doc.update_resolved_style(line, |style| {
            style.height = Length::px(CODE.line_height);
            style.white_space = WhiteSpace::Pre;
        });
        let gutter = add(&mut doc, line, ElementTag::Span, Display::InlineBlock, CODE);
        doc.update_resolved_style(gutter, |style| {
            style.width = Length::px(48.0);
            style.white_space = WhiteSpace::Pre;
        });
        add_text(&mut doc, gutter, &(n + 1).to_string(), CODE);
        for token in tokens(&source_line(n)) {
            let span = add(&mut doc, line, ElementTag::Span, Display::Inline, CODE);
            doc.update_resolved_style(span, |style| style.white_space = WhiteSpace::Pre);
            let text = add_text(&mut doc, span, token, CODE);
            if n == EDITOR_LINES / 2 {
                edited = text;
            }
        }
    }
    (doc, edited)
}

fn cell_text(row: usize, column: usize) -> String {
    match column {
        0 => format!("Row {row}"),
        1 => format!("user{row}@example.test"),
        2 => ["Active", "Invited", "Paused"][row % 3].to_string(),
        3 => format!("{}.{:02}", row * 37 % 1000, row * 7 % 100),
        _ => "Edit".to_string(),
    }
}

/// The document of the table, and a text node in its middle row.
fn long_table() -> (Document, NodeId) {
    let mut doc = Document::new();
    let root = doc.root();
    let table = add(&mut doc, root, ElementTag::Table, Display::Table, LABEL);
    let body = add(
        &mut doc,
        table,
        ElementTag::TableBody,
        Display::TableRowGroup,
        LABEL,
    );
    let mut edited = NodeId::NONE;
    for row in 0..TABLE_ROWS {
        let tr = add(
            &mut doc,
            body,
            ElementTag::TableRow,
            Display::TableRow,
            LABEL,
        );
        for column in 0..TABLE_COLUMNS {
            let cell = add(
                &mut doc,
                tr,
                ElementTag::TableCell,
                Display::TableCell,
                LABEL,
            );
            let text = add_text(&mut doc, cell, &cell_text(row, column), LABEL);
            if row == TABLE_ROWS / 2 && column == 3 {
                edited = text;
            }
        }
    }
    (doc, edited)
}

fn labels() -> (Document, NodeId) {
    let mut doc = Document::new();
    let root = doc.root();
    let flow = add(&mut doc, root, ElementTag::Div, Display::Block, LABEL);
    let mut edited = NodeId::NONE;
    for n in 0..LABELS {
        let label = add(
            &mut doc,
            flow,
            ElementTag::Span,
            Display::InlineBlock,
            LABEL,
        );
        edited = add_text(&mut doc, label, &format!("label {n}"), LABEL);
    }
    (doc, edited)
}

/// Lay `view` out once, then measure changing `edited` and laying it out.
fn bench_edit(c: &mut Criterion, name: &str, (mut doc, edited): (Document, NodeId)) {
    block_layout(&doc, doc.root(), &root_space());
    let mut edit = 0usize;
    c.bench_function(name, |b| {
        b.iter(|| {
            edit += 1;
            doc.node_mut(edited).text = Some(format!("edit{}", edit % 1000));
            block_layout(&doc, doc.root(), &root_space())
        })
    });
}

fn bench_views(c: &mut Criterion) {
    bench_edit(c, "text_views/editor_edit_one_line", editor_view());
    bench_edit(c, "text_views/table_edit_one_cell", long_table());
    bench_edit(c, "text_views/shrink_to_fit_labels", labels());
}

criterion_group!(
    name = benches;
    config = Criterion::default().sample_size(20);
    targets = bench_views
);
criterion_main!(benches);
