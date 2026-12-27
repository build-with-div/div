//! A grid item whose end line comes before its start line spans the area
//! between the two: they swap (CSS Grid 2, section 8.3.1). Equal lines leave
//! only the start line.

use div_dom::{Document, ElementTag};
use div_geometry::{LayoutUnit, Length};
use div_layout::{block_layout, ConstraintSpace};
use div_style::{
    Display, GridLine, GridPlacement, GridTrackBreadth, GridTrackComponent, GridTrackList,
    GridTrackSize,
};

fn tracks(size: f32) -> GridTrackList {
    GridTrackList::Tracks(vec![
        GridTrackComponent::Track(GridTrackSize::Breadth(
            GridTrackBreadth::Length(Length::px(size),)
        ));
        3
    ])
}

fn lines(start: i32, end: i32) -> GridPlacement {
    let line = |index| GridLine::Line { index, name: None };
    GridPlacement {
        start: line(start),
        end: line(end),
    }
}

/// The item's (x, y, width, height) in a grid of three 100px columns and
/// three 50px rows.
fn place(column: GridPlacement, row: GridPlacement) -> [f32; 4] {
    let mut doc = Document::new();
    let grid = doc.create_node(ElementTag::Div);
    doc.update_resolved_style(grid, |style| {
        style.display = Display::Grid;
        style.width = Length::px(300.0);
        style.grid_template_columns = tracks(100.0);
        style.grid_template_rows = tracks(50.0);
    });
    doc.append_child(doc.root(), grid);
    let item = doc.create_node(ElementTag::Div);
    doc.update_resolved_style(item, |style| {
        style.display = Display::Block;
        style.grid_column = column;
        style.grid_row = row;
    });
    doc.append_child(grid, item);
    let size = LayoutUnit::from_i32(400);
    let fragment = block_layout(
        &doc,
        grid,
        &ConstraintSpace::for_block_child(size, size, size, size, false),
    );
    let child = fragment
        .children
        .iter()
        .find(|child| child.node_id == item)
        .expect("grid item fragment");
    [
        child.offset.left.to_f32(),
        child.offset.top.to_f32(),
        child.size.width.to_f32(),
        child.size.height.to_f32(),
    ]
}

#[test]
fn an_end_line_before_the_start_line_swaps_with_it() {
    let in_order = [0.0, 50.0, 200.0, 100.0];
    assert_eq!(place(lines(1, 3), lines(2, 4)), in_order);
    assert_eq!(place(lines(3, 1), lines(4, 2)), in_order);
    assert_eq!(place(lines(-2, 1), lines(-1, 2)), in_order);
}

#[test]
fn equal_lines_leave_the_start_line() {
    assert_eq!(place(lines(2, 2), lines(3, 3)), [100.0, 100.0, 100.0, 50.0]);
}
