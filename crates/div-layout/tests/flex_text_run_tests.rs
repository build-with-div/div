//! Text directly inside a flex container, and items with a minimum height.
//!
//! CSS Flexbox 1, section 4: each contiguous run of text in a flex container
//! is wrapped in an anonymous block container flex item. So the container
//! must place and size a run of text nodes as it does an unstyled block
//! element around the same text nodes. That element is the reference here.
//!
//! Section 9.4, step 7: the hypothetical cross size of an item is found by
//! laying the item out, with `auto` treated as `fit-content`, and only then
//! clamped by its minimum and maximum cross size.

use div_dom::{Document, ElementTag, NodeId};
use div_geometry::{LayoutUnit, Length};
use div_layout::{block_layout, ConstraintSpace, Fragment};
use div_style::{
    BoxSizing, ComputedStyleFields, Display, FlexDirection, FlexWrap, ItemAlignment, ItemPosition,
    WhiteSpace, WritingMode,
};

const BREAK: &str = "<br>";

fn block(doc: &mut Document, parent: NodeId, set: impl FnOnce(&mut ComputedStyleFields)) -> NodeId {
    let node = doc.create_node(ElementTag::Div);
    doc.update_resolved_style(node, |style| {
        style.display = Display::Block;
        set(style);
    });
    doc.append_child(parent, node);
    node
}

fn texts(doc: &mut Document, parent: NodeId, texts: &[&str], white_space: WhiteSpace) {
    for text in texts {
        let tag = if *text == BREAK {
            ElementTag::Break
        } else {
            ElementTag::Text
        };
        let node = doc.create_node(tag);
        if tag == ElementTag::Text {
            doc.node_mut(node).text = Some((*text).to_string());
        }
        doc.update_resolved_style(node, |style| {
            style.display = Display::Inline;
            style.white_space = white_space;
        });
        doc.append_child(parent, node);
    }
}

fn layout_root(doc: &Document) -> Fragment {
    let space = ConstraintSpace::for_root(LayoutUnit::from_i32(1000), LayoutUnit::from_i32(600));
    block_layout(doc, doc.root(), &space)
}

fn px(value: i32) -> LayoutUnit {
    LayoutUnit::from_i32(value)
}

/// Position and size of every text fragment, relative to `fragment`.
fn text_boxes(doc: &Document, fragment: &Fragment) -> Vec<[LayoutUnit; 4]> {
    fn walk(
        doc: &Document,
        fragment: &Fragment,
        left: LayoutUnit,
        top: LayoutUnit,
        boxes: &mut Vec<[LayoutUnit; 4]>,
    ) {
        for child in &fragment.children {
            let (left, top) = (left + child.offset.left, top + child.offset.top);
            let is_text =
                !child.node_id.is_none() && doc.node(child.node_id).tag == ElementTag::Text;
            if is_text && child.children.is_empty() {
                boxes.push([left, top, child.size.width, child.size.height]);
            }
            walk(doc, child, left, top, boxes);
        }
    }
    let mut boxes = Vec::new();
    let zero = LayoutUnit::zero();
    walk(doc, fragment, zero, zero, &mut boxes);
    boxes
}

/// What a flex container made of its text.
#[derive(Debug, PartialEq)]
struct Outcome {
    container: [LayoutUnit; 2],
    item: [LayoutUnit; 4],
    text: Vec<[LayoutUnit; 4]>,
}

impl Outcome {
    /// The distinct vertical positions of the text.
    fn lines(&self) -> usize {
        let mut tops: Vec<_> = self.text.iter().map(|text| text[1]).collect();
        tops.sort();
        tops.dedup();
        tops.len()
    }
}

/// Lays `run` out in a flex container in a box `width` wide: once as direct
/// text children, once inside an unstyled block element.
fn bare_and_wrapped(
    width: i32,
    run: &[&str],
    white_space: WhiteSpace,
    set: impl Fn(&mut ComputedStyleFields),
) -> [Outcome; 2] {
    [false, true].map(|wrapped| {
        let mut doc = Document::new();
        let root = doc.root();
        let outer = block(&mut doc, root, |style| {
            style.width = Length::px(width as f32);
        });
        let container = block(&mut doc, outer, |style| {
            style.display = Display::Flex;
            style.white_space = white_space;
            set(style);
        });
        let parent = if wrapped {
            block(&mut doc, container, |style| style.white_space = white_space)
        } else {
            container
        };
        texts(&mut doc, parent, run, white_space);
        let root = layout_root(&doc);
        let container = &root.children[0].children[0];
        let item = &container.children[0];
        Outcome {
            container: [container.width(), container.height()],
            item: [
                item.offset.left,
                item.offset.top,
                item.width(),
                item.height(),
            ],
            text: text_boxes(&doc, container),
        }
    })
}

fn row(_: &mut ComputedStyleFields) {}

fn column(position: ItemPosition) -> impl Fn(&mut ComputedStyleFields) {
    move |style| {
        style.flex_direction = FlexDirection::Column;
        style.align_items = ItemAlignment::new(position);
    }
}

const SENTENCE: &str = "There are no messages in this folder yet, write the first one now";

/// The height of a flex container without a height of its own, and that of
/// its only item, which holds a block `content` high.
fn row_heights(
    content: f32,
    container: impl Fn(&mut ComputedStyleFields),
    item: impl Fn(&mut ComputedStyleFields),
) -> [i32; 3] {
    let mut doc = Document::new();
    let root = doc.root();
    let flex = block(&mut doc, root, |style| {
        style.display = Display::Flex;
        container(style);
    });
    let item = block(&mut doc, flex, item);
    block(&mut doc, item, |style| {
        style.width = Length::px(30.0);
        style.height = Length::px(content);
    });
    block(&mut doc, root, |style| style.height = Length::px(10.0));
    let root = layout_root(&doc);
    [
        root.children[0].height().to_i32(),
        root.children[0].children[0].height().to_i32(),
        root.children[1].offset.top.to_i32(),
    ]
}

#[test]
fn a_row_item_taller_than_its_minimum_height_keeps_its_content_height() {
    for wrap in [FlexWrap::Nowrap, FlexWrap::Wrap] {
        for align in [ItemPosition::Normal, ItemPosition::Center] {
            for minimum in [Length::px(0.0), Length::px(40.0)] {
                let heights = row_heights(
                    100.0,
                    |style| {
                        style.flex_wrap = wrap;
                        style.align_items = ItemAlignment::new(align);
                    },
                    |style| style.min_height = minimum,
                );
                assert_eq!(heights, [100; 3], "{wrap:?} {align:?} {minimum:?}");
            }
        }
    }
}

#[test]
fn a_row_item_shorter_than_its_minimum_height_gets_the_minimum() {
    let minimum = |style: &mut ComputedStyleFields| {
        style.min_height = Length::px(40.0);
        style.padding_top = Length::px(5.0);
    };
    assert_eq!(row_heights(20.0, row, minimum), [45; 3]);
    assert_eq!(
        row_heights(20.0, row, |style| {
            minimum(style);
            style.box_sizing = BoxSizing::BorderBox;
        }),
        [40; 3]
    );
    // The content and its padding are higher than the minimum.
    assert_eq!(row_heights(60.0, row, minimum), [65; 3]);
}

#[test]
fn a_maximum_height_still_limits_an_item_with_a_minimum_height() {
    let heights = row_heights(100.0, row, |style| {
        style.min_height = Length::px(40.0);
        style.max_height = Length::px(70.0);
    });
    assert_eq!(heights, [70; 3]);
}

#[test]
fn text_in_an_aligned_column_wraps_at_the_container() {
    for position in [
        ItemPosition::Center,
        ItemPosition::FlexStart,
        ItemPosition::FlexEnd,
        ItemPosition::Stretch,
    ] {
        for run in [
            &[SENTENCE][..],
            &["You have ", "12", " unread messages today"],
        ] {
            let [bare, wrapped] = bare_and_wrapped(120, run, WhiteSpace::Normal, column(position));
            assert!(bare.lines() > 1, "{position:?} {bare:?}");
            assert!(bare.item[0] >= px(0) && bare.item[2] <= px(120), "{bare:?}");
            assert_eq!(bare, wrapped, "{position:?} {run:?}");
        }
    }
}

#[test]
fn a_word_wider_than_an_aligned_column_keeps_its_width() {
    let run = ["an incomprehensibilities", " a"];
    let [bare, wrapped] =
        bare_and_wrapped(40, &run, WhiteSpace::Normal, column(ItemPosition::Center));
    assert!(bare.item[2] > px(40), "{bare:?}");
    assert_eq!(bare, wrapped);
}

#[test]
fn several_text_nodes_in_a_row_wrap_like_one() {
    let run = ["You have ", "12", " unread messages in your inbox today"];
    let whole = [run.concat()];
    let whole = [whole[0].as_str()];
    for width in [60, 200, 900] {
        let [bare, wrapped] = bare_and_wrapped(width, &run, WhiteSpace::Normal, row);
        assert_eq!(bare, wrapped, "{width}");
        let [single, _] = bare_and_wrapped(width, &whole, WhiteSpace::Normal, row);
        assert_eq!(bare.lines(), single.lines(), "{width}");
        assert_eq!(bare.item[3], single.item[3], "{width}");
        assert_eq!(bare.lines() == 1, width == 900, "{bare:?}");
    }
}

#[test]
fn an_empty_text_node_at_the_end_of_a_run_changes_nothing() {
    for width in [60, 200, 900] {
        let [marked, _] = bare_and_wrapped(width, &[SENTENCE, ""], WhiteSpace::Normal, row);
        let [plain, _] = bare_and_wrapped(width, &[SENTENCE], WhiteSpace::Normal, row);
        assert_eq!(marked.container, plain.container, "{width}");
        assert_eq!(marked.item, plain.item, "{width}");
    }
}

#[test]
fn a_run_shrinks_no_further_than_its_widest_unbreakable_piece() {
    // The digits have no break opportunity between their three text nodes, so
    // the piece is wider than each node.
    let run = ["order ", "4711", "0815", "2342", " is on its way"];
    let [bare, wrapped] = bare_and_wrapped(20, &run, WhiteSpace::Normal, row);
    assert_eq!(bare, wrapped);
    let [digits, _] = bare_and_wrapped(900, &["471108152342"], WhiteSpace::Normal, row);
    assert_eq!(bare.item[2], digits.item[2]);
}

#[test]
fn forced_breaks_and_white_space_apply_to_the_whole_run() {
    for direction in [FlexDirection::Row, FlexDirection::Column] {
        for (run, white_space) in [
            (
                &["one ", "two", BREAK, "three and", " four"][..],
                WhiteSpace::Normal,
            ),
            (&["no ", "wrapping ", "here at all"], WhiteSpace::Nowrap),
            (
                &["one ", "two\n", "three and", " four"],
                WhiteSpace::PreWrap,
            ),
        ] {
            for width in [50, 900] {
                let [bare, wrapped] = bare_and_wrapped(width, run, white_space, |style| {
                    column(ItemPosition::Center)(style);
                    style.flex_direction = direction;
                });
                assert_eq!(bare, wrapped, "{direction:?} {white_space:?} {width}");
            }
        }
    }
}

#[test]
fn a_shrink_to_fit_container_is_as_wide_as_its_run() {
    let run = ["Total: ", "3", " items ", "left"];
    for direction in [FlexDirection::Row, FlexDirection::Column] {
        for width in [
            Length::max_content(),
            Length::min_content(),
            Length::fit_content(),
        ] {
            for available in [50, 900] {
                let [bare, wrapped] =
                    bare_and_wrapped(available, &run, WhiteSpace::Normal, |style| {
                        style.flex_direction = direction;
                        style.width = width;
                    });
                assert_eq!(bare, wrapped, "{direction:?} {width:?} {available}");
            }
        }
    }
}

/// The width of an `inline-flex` box on a line, around `run` and a box 50px
/// wide, and the height of the item that the run makes.
fn inline_flex_box(wrapped: bool, run: &[&str]) -> [LayoutUnit; 2] {
    let mut doc = Document::new();
    let root = doc.root();
    let line = block(&mut doc, root, |_| {});
    let container = block(&mut doc, line, |style| style.display = Display::InlineFlex);
    let parent = if wrapped {
        block(&mut doc, container, |_| {})
    } else {
        container
    };
    texts(&mut doc, parent, run, WhiteSpace::Normal);
    block(&mut doc, container, |style| style.width = Length::px(50.0));
    fn find(fragment: &Fragment, node: NodeId) -> Option<&Fragment> {
        if fragment.node_id == node {
            return Some(fragment);
        }
        fragment.children.iter().find_map(|child| find(child, node))
    }
    let root = layout_root(&doc);
    let container = find(&root, container).expect("the box is laid out");
    [container.width(), container.children[0].height()]
}

#[test]
fn an_inline_flex_box_on_a_line_is_as_wide_as_its_items() {
    for run in [
        &["Total: ", "3", " items left"][..],
        &["three and four", BREAK, "one ", "two"],
    ] {
        let bare = inline_flex_box(false, run);
        assert_eq!(bare, inline_flex_box(true, run), "{run:?}");
        let [widest, _] = bare_and_wrapped(900, run, WhiteSpace::Normal, row);
        assert_eq!(bare, [widest.item[2] + px(50), widest.item[3]], "{run:?}");
    }
}

/// Two text nodes with a box between them, in a flex container as wide as its
/// contents: the widths and offsets of the items, and the container's width.
fn around_a_box(set: impl Fn(&mut ComputedStyleFields)) -> (Vec<[i32; 2]>, i32) {
    let mut doc = Document::new();
    let root = doc.root();
    let container = block(&mut doc, root, |style| {
        style.display = Display::Flex;
        style.width = Length::max_content();
        style.column_gap = Some(Length::px(10.0));
    });
    texts(&mut doc, container, &["one "], WhiteSpace::Normal);
    block(&mut doc, container, |style| {
        style.width = Length::px(50.0);
        style.height = Length::px(5.0);
        set(style);
    });
    texts(&mut doc, container, &["two"], WhiteSpace::Normal);
    let root = layout_root(&doc);
    let container = &root.children[0];
    let items = container
        .children
        .iter()
        .map(|item| [item.offset.left.to_i32(), item.width().to_i32()])
        .collect();
    (items, container.width().to_i32())
}

#[test]
fn a_hidden_box_does_not_split_the_text_around_it() {
    let [together, _] = bare_and_wrapped(900, &["one ", "two"], WhiteSpace::Normal, |style| {
        style.width = Length::max_content();
    });
    let width = together.item[2].to_i32();
    let (items, container) = around_a_box(|style| style.display = Display::None);
    assert_eq!((items, container), (vec![[0, width]], width));
}

#[test]
fn a_reordered_box_still_splits_the_text_around_it() {
    let width_of = |text| {
        let [alone, _] = bare_and_wrapped(900, &[text], WhiteSpace::Normal, row);
        alone.item[2]
    };
    let (one, two) = (width_of("one"), width_of("two"));
    let (items, container) = around_a_box(|style| style.order = 1);
    assert_eq!(items.len(), 3, "{items:?}");
    assert_eq!(items[0], [0, one.to_i32()]);
    assert_eq!(items[1], [(one + px(10)).to_i32(), two.to_i32()]);
    assert_eq!(container, (one + two + px(70)).to_i32());
}

/// Latin text is set sideways in a vertical line, with the advances it has in
/// a horizontal one, so a vertical container is the horizontal one turned.
#[test]
fn vertical_text_in_a_flex_container_is_measured_like_horizontal_text() {
    for run in [
        &["Total: 3 items left"][..],
        &["Total: ", "3", " items ", "left"],
        &["one ", "two", BREAK, "three"],
    ] {
        for direction in [FlexDirection::Row, FlexDirection::Column] {
            for inline_size in [
                Length::max_content(),
                Length::min_content(),
                Length::px(70.0),
            ] {
                let [horizontal, vertical] = [WritingMode::HorizontalTb, WritingMode::VerticalRl]
                    .map(|mode| {
                        let is_vertical = mode == WritingMode::VerticalRl;
                        let mut doc = Document::new();
                        let root = doc.root();
                        let container = block(&mut doc, root, |style| {
                            style.writing_mode = mode;
                            style.display = Display::Flex;
                            style.flex_direction = direction;
                            style.align_items = ItemAlignment::new(ItemPosition::Center);
                            let block_size = Length::px(200.0);
                            (style.width, style.height) = if is_vertical {
                                (block_size, inline_size)
                            } else {
                                (inline_size, block_size)
                            };
                        });
                        texts(&mut doc, container, run, WhiteSpace::Normal);
                        for child in doc.children(container).collect::<Vec<_>>() {
                            doc.update_resolved_style(child, |style| style.writing_mode = mode);
                        }
                        let root = layout_root(&doc);
                        let container = &root.children[0];
                        let item = &container.children[0];
                        if is_vertical {
                            [container.height(), item.height(), item.width()]
                        } else {
                            [container.width(), item.width(), item.height()]
                        }
                    });
                assert_eq!(
                    vertical, horizontal,
                    "{direction:?} {inline_size:?} {run:?}"
                );
            }
        }
    }
}
