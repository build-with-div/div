//! Boxes nested in boxes of their own kind: the work grows with the depth
//! and does not double with each level.

use div_dom::{Document, ElementTag, NodeId};
use div_geometry::LayoutUnit;
use div_style::{ColumnFill, ComputedStyleFields, Display, Length};

use crate::retained::COMPUTED;
use crate::{ConstraintSpace, LayoutCache};

type Style = fn(&mut ComputedStyleFields);

const COLUMNS: [(&str, Style); 5] = [
    ("balanced", |style| {
        style.display = Display::Block;
        style.column_count = Some(2);
    }),
    ("three, with padding", |style| {
        style.display = Display::Block;
        style.column_count = Some(3);
        style.padding_top = Length::px(1.0);
        style.padding_bottom = Length::px(1.0);
    }),
    ("one", |style| {
        style.display = Display::Block;
        style.column_count = Some(1);
    }),
    ("filled in turn", |style| {
        style.display = Display::Block;
        style.column_count = Some(2);
        style.column_fill = ColumnFill::Auto;
        style.height = Length::px(50.0);
    }),
    ("with a highest size", |style| {
        style.display = Display::Block;
        style.column_count = Some(2);
        style.max_height = Length::px(40.0);
    }),
];

/// `depth` boxes in each other with `style`, around `rows` blocks of
/// `height`. With `siblings`, each also holds a block before the next box.
fn nested(depth: usize, style: Style, rows: usize, height: f32, siblings: bool) -> Document {
    let block = |doc: &mut Document, parent: NodeId, height: f32| {
        let node = doc.create_node(ElementTag::Div);
        doc.append_child(parent, node);
        doc.update_resolved_style(node, |style| {
            style.display = Display::Block;
            style.height = Length::px(height);
        });
    };
    let mut doc = Document::new();
    let mut parent = doc.root();
    for _ in 0..depth {
        let node = doc.create_node(ElementTag::Div);
        doc.append_child(parent, node);
        doc.update_resolved_style(node, style);
        if siblings {
            block(&mut doc, node, 7.0);
        }
        parent = node;
    }
    for _ in 0..rows {
        block(&mut doc, parent, height);
    }
    doc
}

fn space() -> ConstraintSpace {
    ConstraintSpace::for_root(LayoutUnit::from_i32(400), LayoutUnit::from_i32(400))
}

/// The layouts and intrinsic sizes that one layout of `doc` works out.
fn work(doc: &Document) -> u64 {
    let before = COMPUTED.get();
    crate::block_layout(doc, doc.root(), &space());
    COMPUTED.get() - before
}

/// Deep trees take more stack than a test's thread has in a debug build.
fn with_stack(run: fn()) {
    let thread = std::thread::Builder::new().stack_size(64 << 20).spawn(run);
    if let Err(panic) = thread.unwrap().join() {
        std::panic::resume_unwind(panic);
    }
}

/// Each level adds the same work. Before, each doubled it: 1536 at depth 9
/// for cells without a table, now 38.
#[test]
fn nested_boxes_cost_linear_work() {
    with_stack(|| {
        let kinds: [(&str, Style); 6] = [
            ("cells", |style| style.display = Display::TableCell),
            ("captions", |style| style.display = Display::TableCaption),
            ("tables", |style| style.display = Display::Table),
            ("grids", |style| style.display = Display::Grid),
            ("inline grids", |style| style.display = Display::InlineGrid),
            ("inline flex", |style| style.display = Display::InlineFlex),
        ];
        for (name, style) in kinds {
            let counts: Vec<u64> = (3..=12)
                .map(|depth| work(&nested(depth, style, 1, 3.0, false)))
                .collect();
            let steps: Vec<u64> = counts.windows(2).map(|pair| pair[1] - pair[0]).collect();
            assert!(
                steps.iter().all(|step| *step == steps[0] && *step <= 6),
                "{name}, at depth 3 to 12: {counts:?}"
            );
        }
    });
}

/// A level of columns adds at most two layouts of each box for each column
/// height around it. Before, each level doubled the work: 768 at depth 9 for
/// balanced columns, now 48.
#[test]
fn nested_columns_do_not_double_the_work() {
    with_stack(|| {
        for (name, style) in COLUMNS {
            for siblings in [false, true] {
                let counts: Vec<u64> = (1..=10)
                    .map(|depth| work(&nested(depth, style, 1, 3.0, siblings)))
                    .collect();
                for (depth, count) in (1..).zip(&counts) {
                    assert!(
                        *count <= 4 + 2 * depth * (depth + 1),
                        "{name}, siblings {siblings}, at depth 1 to 10: {counts:?}"
                    );
                }
            }
        }
    });
}

/// `LayoutCache` compares each layout with one that keeps nothing.
#[test]
fn nested_columns_and_cells_lay_out_as_with_nothing_kept() {
    with_stack(|| {
        let cells: Style = |style| style.display = Display::TableCell;
        let columns_in_cells: Style = |style| {
            style.display = Display::TableCell;
            style.column_count = Some(2);
        };
        let kinds = [("cells", cells), ("cells with columns", columns_in_cells)];
        for (_, style) in COLUMNS.into_iter().chain(kinds) {
            for (rows, height) in [(1, 3.0), (10, 18.0), (3, 200.0)] {
                for siblings in [false, true] {
                    for depth in 1..=4 {
                        let mut doc = nested(depth, style, rows, height, siblings);
                        LayoutCache::default().layout(&mut doc, &space());
                    }
                }
            }
        }
    });
}

/// The layout to compare with keeps nothing only up to a limit. Without it,
/// 32 grids inside each other would take 2^32 steps.
#[test]
fn comparing_deeply_nested_boxes_ends() {
    with_stack(|| {
        let mut doc = nested(32, |style| style.display = Display::Grid, 1, 3.0, false);
        let before = COMPUTED.get();
        LayoutCache::default().layout(&mut doc, &space());
        let work = COMPUTED.get() - before;
        let limit = crate::retained_check::unkept_work(&doc);
        assert!(limit < work && work < limit + 1000, "{work} of {limit}");
    });
}
