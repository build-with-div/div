//! A grid item placed by a line name that names no area in
//! `grid-template-areas` resolves the name as a line name (CSS Grid 1,
//! section 8.3), and layout doesn't overflow while looking for the area.

use div_dom::{Document, ElementTag, NodeId};
use div_geometry::{LayoutUnit, Length};
use div_layout::{block_layout, ConstraintSpace, Fragment};
use div_style::{
    Display, GridLine, GridPlacement, GridTemplateAreas, GridTrackBreadth, GridTrackComponent,
    GridTrackList, GridTrackSize,
};

fn lu(value: i32) -> LayoutUnit {
    LayoutUnit::from_i32(value)
}

fn fixed(px: f32) -> GridTrackComponent {
    GridTrackComponent::Track(GridTrackSize::Breadth(GridTrackBreadth::Length(
        Length::px(px),
    )))
}

/// The item's (x, y, width) in a 200px grid with columns `100px [a] 100px`
/// and one 50px row, optionally with the areas `"b b"`.
fn place_at_line_a(with_areas: bool) -> (i32, i32, i32) {
    let mut doc = Document::new();
    let grid = doc.create_node(ElementTag::Div);
    doc.update_resolved_style(grid, |style| {
        style.display = Display::Grid;
        style.width = Length::px(200.0);
        style.grid_template_columns = GridTrackList::Tracks(vec![
            fixed(100.0),
            GridTrackComponent::LineNames(vec!["a".to_string()]),
            fixed(100.0),
        ]);
        style.grid_template_rows = GridTrackList::Tracks(vec![fixed(50.0)]);
        if with_areas {
            style.grid_template_areas = GridTemplateAreas {
                rows: vec![vec![Some("b".to_string()), Some("b".to_string())]],
            };
        }
    });
    doc.append_child(doc.root(), grid);
    let item: NodeId = doc.create_node(ElementTag::Div);
    doc.update_resolved_style(item, |style| {
        style.display = Display::Block;
        style.grid_column = GridPlacement {
            start: GridLine::Line {
                index: 1,
                name: Some("a".to_string()),
            },
            end: GridLine::Auto,
        };
        style.height = Length::px(50.0);
    });
    doc.append_child(grid, item);
    let fragment = block_layout(
        &doc,
        grid,
        &ConstraintSpace::for_block_child(lu(400), lu(400), lu(400), lu(400), false),
    );
    let child: &Fragment = fragment
        .children
        .iter()
        .find(|child| child.node_id == item)
        .expect("grid item fragment");
    (
        child.offset.left.to_f32() as i32,
        child.offset.top.to_f32() as i32,
        child.size.width.to_f32() as i32,
    )
}

#[test]
fn a_line_name_that_names_no_area_resolves_as_a_line() {
    // `grid-column-start: a` starts at the line named `a`, the second
    // column line, whether or not the container has template areas.
    assert_eq!(place_at_line_a(false), (100, 0, 100));
    assert_eq!(place_at_line_a(true), (100, 0, 100));
}
