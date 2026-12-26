//! Text directly in a grid container: each contiguous run of it, whatever
//! number of text nodes it comes from, is one anonymous grid item
//! (CSS Grid 2, section 6), unless it is white space only.
//!
//! Every glyph of the test font is 20px wide and each line 20px high, so the
//! expected values follow from the standard.

use div_dom::{Document, ElementTag, NodeId};
use div_geometry::{LayoutUnit, Length};
use div_layout::intrinsic_sizing::compute_child_intrinsic_contribution;
use div_layout::{block_layout, ConstraintSpace, Fragment, FragmentKind};
use div_style::{
    ComputedStyleFields, Display, FontFamilyList, GridTrackBreadth, GridTrackComponent,
    GridTrackList, GridTrackSize, ItemAlignment, ItemPosition, LineHeight, Position, WhiteSpace,
    WritingMode,
};

fn lu(value: i32) -> LayoutUnit {
    LayoutUnit::from_i32(value)
}

struct Page {
    doc: Document,
    grid: NodeId,
}

impl Page {
    /// A grid as wide as `width` with rows 10px apart.
    fn new(width: f32) -> Self {
        let doc =
            Document::new_with_font_collection(div_text::FontCollection::deterministic_test());
        let mut page = Self {
            grid: doc.root(),
            doc,
        };
        page.grid = page.element(page.grid, ElementTag::Div, |style| {
            style.display = Display::Grid;
            style.width = Length::px(width);
            style.row_gap = Some(Length::px(10.0));
        });
        page
    }

    fn element(
        &mut self,
        parent: NodeId,
        tag: ElementTag,
        change: impl FnOnce(&mut ComputedStyleFields),
    ) -> NodeId {
        let node = self.doc.create_node(tag);
        self.style(node, |style| {
            style.font_family = FontFamilyList::single("Ahem");
            style.font_size = 20.0;
            style.line_height = LineHeight::Number(1.0);
            change(style);
        });
        self.doc.append_child(parent, node);
        node
    }

    fn style(&mut self, node: NodeId, change: impl FnOnce(&mut ComputedStyleFields)) {
        self.doc.update_resolved_style(node, change);
    }

    fn text_in(&mut self, parent: NodeId, content: &str) -> NodeId {
        let node = self.element(parent, ElementTag::Text, |_| ());
        self.doc.node_mut(node).text = Some(content.to_string());
        node
    }

    fn text(&mut self, content: &str) -> NodeId {
        self.text_in(self.grid, content)
    }

    fn line_break(&mut self) -> NodeId {
        self.element(self.grid, ElementTag::Break, |_| ())
    }

    fn block(&mut self, change: impl FnOnce(&mut ComputedStyleFields)) -> NodeId {
        self.element(self.grid, ElementTag::Div, |style| {
            style.display = Display::Block;
            style.height = Length::px(5.0);
            change(style);
        })
    }

    fn columns(&mut self, columns: &[GridTrackBreadth]) {
        let tracks = columns
            .iter()
            .map(|breadth| GridTrackComponent::Track(GridTrackSize::Breadth(breadth.clone())))
            .collect();
        self.style(self.grid, |style| {
            style.grid_template_columns = GridTrackList::Tracks(tracks);
        });
    }

    fn center(&mut self) {
        self.style(self.grid, |style| {
            style.justify_items = ItemAlignment::new(ItemPosition::Center);
            style.align_items = ItemAlignment::new(ItemPosition::Center);
        });
    }

    /// The grid's fragment, laid out as a child of the root.
    fn layout(&self) -> Fragment {
        let root = block_layout(
            &self.doc,
            self.doc.root(),
            &ConstraintSpace::for_root(lu(600), lu(600)),
        );
        let grid = root.children.iter().find(|box_| box_.node_id == self.grid);
        grid.expect("the grid has a box").clone()
    }

    /// The min-content and the max-content width of the grid.
    fn intrinsic(&mut self) -> (f32, f32) {
        self.style(self.grid, |style| style.width = Length::auto());
        let sizes = compute_child_intrinsic_contribution(&self.doc, self.grid);
        (
            sizes.min_content_inline_size.to_f32(),
            sizes.max_content_inline_size.to_f32(),
        )
    }
}

/// Every piece of text with its left, top and right edge.
fn texts(fragment: &Fragment) -> Vec<(String, f32, f32, f32)> {
    fn visit(fragment: &Fragment, x: f32, y: f32, output: &mut Vec<(String, f32, f32, f32)>) {
        for child in &fragment.children {
            let x = x + child.offset.left.to_f32();
            let y = y + child.offset.top.to_f32();
            if child.kind == FragmentKind::Text {
                let content = child.text_content.clone().unwrap_or_default();
                if !content.trim().is_empty() {
                    output.push((content, x, y, x + child.size.width.to_f32()));
                }
            }
            visit(child, x, y, output);
        }
    }
    let mut output = Vec::new();
    visit(fragment, 0.0, 0.0, &mut output);
    output
}

/// Where each piece of text starts.
fn starts(fragment: &Fragment) -> Vec<(String, f32, f32)> {
    texts(fragment)
        .into_iter()
        .map(|(content, x, y, _)| (content.trim().to_string(), x, y))
        .collect()
}

fn at(content: &str, x: f32, y: f32) -> (String, f32, f32) {
    (content.to_string(), x, y)
}

#[test]
fn a_label_and_a_value_are_centred_on_one_line() {
    let mut page = Page::new(200.0);
    page.center();
    page.style(page.grid, |style| style.height = Length::px(100.0));
    page.text("Count: ");
    page.text("3");
    let grid = page.layout();
    // "Count: 3" is 160px wide.
    assert_eq!(
        starts(&grid),
        [at("Count:", 20.0, 40.0), at("3", 160.0, 40.0)]
    );
}

#[test]
fn a_run_takes_one_cell() {
    let mut page = Page::new(200.0);
    page.text("a");
    page.text("b");
    let box_id = page.block(|_| ());
    page.text("c");
    page.text("d");
    let grid = page.layout();
    assert_eq!(
        starts(&grid),
        [
            at("a", 0.0, 0.0),
            at("b", 20.0, 0.0),
            at("c", 0.0, 45.0),
            at("d", 20.0, 45.0)
        ]
    );
    let block = grid.children.iter().find(|child| child.node_id == box_id);
    assert_eq!(block.unwrap().offset.top, lu(30));
    assert_eq!(grid.size.height, lu(65));
}

#[test]
fn a_line_break_stays_in_the_run() {
    let mut page = Page::new(200.0);
    page.center();
    page.text("aaaa");
    page.line_break();
    page.text("bb");
    let grid = page.layout();
    // One item 80px wide: its lines start at its left edge, without a gap.
    assert_eq!(starts(&grid), [at("aaaa", 60.0, 0.0), at("bb", 60.0, 20.0)]);
    assert_eq!(grid.size.height, lu(40));
}

#[test]
fn a_leading_line_break_makes_an_empty_line() {
    let mut page = Page::new(200.0);
    page.center();
    page.line_break();
    page.text("ab");
    let grid = page.layout();
    assert_eq!(starts(&grid), [at("ab", 80.0, 20.0)]);
    assert_eq!(grid.size.height, lu(40));
}

#[test]
fn a_space_between_two_texts_is_kept() {
    let mut page = Page::new(200.0);
    page.text("a");
    page.text(" ");
    page.text("b");
    let grid = page.layout();
    assert_eq!(starts(&grid), [at("a", 0.0, 0.0), at("b", 40.0, 0.0)]);
    assert_eq!(page.intrinsic(), (20.0, 60.0));
}

#[test]
fn white_space_around_items_makes_no_item() {
    let mut page = Page::new(200.0);
    page.style(page.grid, |style| style.white_space = WhiteSpace::Pre);
    for content in ["\n  ", " "] {
        let blank = page.text(content);
        page.style(blank, |style| style.white_space = WhiteSpace::Pre);
    }
    let box_id = page.block(|_| ());
    page.text("\n");
    let grid = page.layout();
    assert_eq!(grid.children.len(), 1);
    assert_eq!(grid.children[0].node_id, box_id);
    assert_eq!(grid.size.height, lu(5));
}

#[test]
fn a_no_break_space_makes_an_item() {
    let mut page = Page::new(200.0);
    page.text("\u{a0}");
    assert_eq!(page.layout().size.height, lu(20));
}

#[test]
fn a_run_wraps_between_words_of_different_nodes() {
    let mut page = Page::new(100.0);
    page.text("aa ");
    page.text("bb ");
    page.text("cc");
    let grid = page.layout();
    assert_eq!(
        starts(&grid),
        [at("aa", 0.0, 0.0), at("bb", 60.0, 0.0), at("cc", 0.0, 20.0)]
    );
    assert_eq!(grid.size.height, lu(40));
}

#[test]
fn a_word_of_two_nodes_is_not_split_to_fit() {
    let mut page = Page::new(200.0);
    page.text("ab");
    page.text("cd ef");
    assert_eq!(page.intrinsic(), (80.0, 140.0));
}

#[test]
fn the_longest_forced_line_sizes_a_column() {
    let mut page = Page::new(400.0);
    page.columns(&[GridTrackBreadth::MaxContent, GridTrackBreadth::Flex(1.0)]);
    page.text("aaa ");
    page.text("b");
    page.line_break();
    page.text("cc");
    let box_id = page.block(|_| ());
    let grid = page.layout();
    let block = grid.children.iter().find(|child| child.node_id == box_id);
    assert_eq!(block.unwrap().offset.left, lu(100));
}

#[test]
fn a_preserved_newline_ends_a_line_of_the_run() {
    let mut page = Page::new(400.0);
    for content in ["aa\nb", "bb"] {
        let text = page.text(content);
        page.style(text, |style| style.white_space = WhiteSpace::Pre);
    }
    let grid = page.layout();
    assert_eq!(
        starts(&grid),
        [at("aa", 0.0, 0.0), at("b", 0.0, 20.0), at("bb", 20.0, 20.0)]
    );
    assert_eq!(page.intrinsic(), (60.0, 60.0));
}

#[test]
fn a_box_ends_the_run_and_one_without_a_box_does_not() {
    let mut page = Page::new(200.0);
    page.text("a");
    page.block(|style| style.display = Display::None);
    page.text("b");
    page.block(|style| style.position = Position::Absolute);
    page.text("c");
    let grid = page.layout();
    assert_eq!(
        starts(&grid),
        [at("a", 0.0, 0.0), at("b", 20.0, 0.0), at("c", 0.0, 30.0)]
    );
}

#[test]
fn text_in_display_contents_joins_the_text_around_it() {
    let mut page = Page::new(200.0);
    page.text("a");
    let contents = page.element(page.grid, ElementTag::Span, |style| {
        style.display = Display::Contents;
    });
    page.text_in(contents, "b");
    page.text("c");
    let grid = page.layout();
    assert_eq!(
        starts(&grid),
        [at("a", 0.0, 0.0), at("b", 20.0, 0.0), at("c", 40.0, 0.0)]
    );
    assert_eq!(page.intrinsic(), (60.0, 60.0));
}

#[test]
fn a_run_in_a_vertical_grid_is_one_line() {
    let mut page = Page::new(200.0);
    let vertical = |style: &mut ComputedStyleFields| style.writing_mode = WritingMode::VerticalLr;
    page.style(page.grid, vertical);
    page.style(page.grid, |style| {
        style.width = Length::auto();
        style.height = Length::px(200.0);
        style.justify_items = ItemAlignment::new(ItemPosition::Center);
    });
    for content in ["aa ", "b"] {
        let text = page.text(content);
        page.style(text, vertical);
    }
    let grid = page.layout();
    // The run is 80px long in a column of 200px.
    assert_eq!(starts(&grid), [at("aa", 0.0, 60.0), at("b", 0.0, 120.0)]);
    assert_eq!(grid.size.width, lu(20));
}
