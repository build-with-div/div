//! Pages that looked worse on the shared branch than before it, reduced to the
//! boxes that moved. The expected places come from the recorded Chromium frames
//! of the WPT pages named in each test.

use div_dom::{ElementTag, ReplacedContent, ReplacedResourceKind};
use div_engine::{Engine, NodeHandle, RendererNodeState, ViewportMetrics};
use div_text::FontCollection;

#[path = "support/intrinsic_text_oracle.rs"]
mod oracle;

fn engine() -> Engine {
    Engine::new_with_font_collection(
        ViewportMetrics::from_logical_size(800.0, 600.0, 1.0).unwrap(),
        FontCollection::deterministic_test(),
    )
    .unwrap()
}

fn element(engine: &mut Engine, parent: NodeHandle, tag: ElementTag, css: &str) -> NodeHandle {
    let node = engine.create_native_element(tag).unwrap();
    engine.set_attribute(node, "style", css).unwrap();
    engine.append_child(parent, node).unwrap();
    node
}

fn text(engine: &mut Engine, parent: NodeHandle, text: &str) {
    let node = engine.create_text(text).unwrap();
    engine.append_child(parent, node).unwrap();
}

fn place(engine: &mut Engine, node: NodeHandle) -> (f32, f32) {
    let bounds = engine.bounds(node).unwrap().expect("the box is laid out");
    (bounds.x, bounds.y)
}

/// `css-position/static-position/vlr-rtl-rtl.html` and its multicol variant:
/// the frame shows the positioned box over the red text that follows it.
#[test]
fn a_static_position_moves_with_its_relative_inline_in_vertical_lines() {
    for (mode, direction) in [
        ("vertical-lr", "ltr"),
        ("vertical-lr", "rtl"),
        ("vertical-rl", "ltr"),
        ("vertical-rl", "rtl"),
    ] {
        let mut engine = engine();
        let root = engine.root();
        let block = element(
            &mut engine,
            root,
            ElementTag::Div,
            &format!(
                "display: block; position: relative; writing-mode: {mode}; direction: {direction}; \
                 width: 100px; height: 80px; font: 16px/1 Ahem"
            ),
        );
        text(&mut engine, block, "X");
        let span = element(
            &mut engine,
            block,
            ElementTag::Span,
            "position: relative; left: 15px; bottom: 20px",
        );
        text(&mut engine, span, "X");
        let positioned = element(&mut engine, span, ElementTag::Span, "position: absolute");
        text(&mut engine, positioned, "XX");
        let red = element(&mut engine, span, ElementTag::Span, "color: red");
        text(&mut engine, red, "XX");
        let expected = place(&mut engine, red);
        assert_eq!(
            place(&mut engine, positioned),
            expected,
            "{mode} {direction}"
        );
    }
}

fn size(engine: &mut Engine, node: NodeHandle) -> (f32, f32, f32, f32) {
    let b = engine.bounds(node).unwrap().expect("the box is laid out");
    (b.x, b.y, b.width, b.height)
}

/// Scenario `inline` of `offset-metrics-v1`: the capture's rectangles, here
/// from the block's corner.
#[test]
fn an_inline_box_without_a_font_size_has_no_height_and_breaks_before_its_padding() {
    let mut engine = engine();
    let root = engine.root();
    let para = element(
        &mut engine,
        root,
        ElementTag::Div,
        "display: block; position: relative; width: 120px; font-size: 0; line-height: 0",
    );
    let block = |width: &str, height: &str| {
        format!("display: inline-block; width: {width}; height: {height}")
    };
    let lead = element(&mut engine, para, ElementTag::Span, &block("30px", "10px"));
    let wrap = element(&mut engine, para, ElementTag::Span, "");
    let w1 = element(&mut engine, wrap, ElementTag::Span, &block("50px", "10px"));
    let w2 = element(&mut engine, wrap, ElementTag::Span, &block("50px", "12px"));
    let w3 = element(&mut engine, wrap, ElementTag::Span, &block("50px", "10px"));
    let padded = element(
        &mut engine,
        para,
        ElementTag::Span,
        "padding: 2px 3px; border: 1px solid black; margin-left: 4px",
    );
    let p1 = element(&mut engine, padded, ElementTag::Span, &block("20px", "8px"));
    let lines: Vec<_> = engine
        .client_rects(wrap)
        .unwrap()
        .iter()
        .map(|b| (b.x, b.y, b.width, b.height))
        .collect();
    assert_eq!(lines, [(30.0, 10.0, 50.0, 0.0), (0.0, 22.0, 100.0, 0.0)]);
    let seen = [para, lead, w1, w2, w3, padded, p1].map(|node| size(&mut engine, node));
    let expected = [
        (0.0, 0.0, 120.0, 30.0),
        (0.0, 0.0, 30.0, 10.0),
        (30.0, 0.0, 50.0, 10.0),
        (0.0, 10.0, 50.0, 12.0),
        (50.0, 12.0, 50.0, 10.0),
        (4.0, 27.0, 28.0, 6.0),
        (8.0, 22.0, 20.0, 8.0),
    ];
    assert_eq!(seen, expected);
}

/// CSS Flexbox 1, section 7.2.3: a percentage basis against an indefinite
/// container is `content`. CSS Sizing 3, sections 5.1 and 5.2.1: so is a
/// percentage height, and `fit-content` on the cross axis doesn't stretch.
#[test]
fn flex_items_in_containers_without_a_size_of_their_own_take_their_contents() {
    let mut engine = engine();
    let root = engine.root();
    let mut flex = |css: &str, items: [(&str, &str); 2]| {
        let container = element(
            &mut engine,
            root,
            ElementTag::Div,
            &format!("display: flex; {css}"),
        );
        let items = items.map(|(css, inner)| {
            let item = element(&mut engine, container, ElementTag::Div, css);
            element(&mut engine, item, ElementTag::Div, inner);
            item
        });
        [container, items[0], items[1]].map(|node| {
            let (_, _, width, height) = size(&mut engine, node);
            (width, height)
        })
    };
    let small = "display: block; width: 30px; height: 10px";
    let large = "display: block; width: 50px; height: 20px";
    let grow = "display: block; flex: 1 1 0%";
    let clipped = "display: block; flex: 1 1 0%; overflow: hidden";
    assert_eq!(
        flex("width: fit-content", [(grow, small), (grow, large)]),
        [(80.0, 20.0), (30.0, 20.0), (50.0, 20.0)]
    );
    assert_eq!(
        flex(
            "flex-direction: column; width: 200px",
            [(clipped, small), (clipped, large)]
        ),
        [(200.0, 30.0), (200.0, 10.0), (200.0, 20.0)]
    );
    assert_eq!(
        flex(
            "flex-direction: column; width: 200px",
            [
                ("display: block; width: fit-content", small),
                (
                    "display: block; width: fit-content; margin-left: auto",
                    large
                )
            ]
        ),
        [(200.0, 30.0), (30.0, 10.0), (50.0, 20.0)]
    );
    let calculated = "display: block; height: calc(100% - 1px)";
    assert_eq!(
        flex("width: 200px", [(calculated, small), (calculated, large)]),
        [(200.0, 20.0), (30.0, 10.0), (50.0, 20.0)]
    );
    assert_eq!(
        flex(
            "flex-direction: column; width: 200px",
            [(calculated, small), (calculated, large)]
        ),
        [(200.0, 30.0), (200.0, 10.0), (200.0, 20.0)]
    );
}

/// `css-sizing/slice-intrinsic-size.html` (`css-sizing/clone-intrinsic-size.html`
/// with `clone`): the frame shows an unbreakable `aaa]aa[` of 66px with the
/// opening edge of the next box, whose own space is where the line may end.
#[test]
fn an_opening_edge_before_a_space_counts_for_the_line_it_ends() {
    let mut engine = engine();
    let root = engine.root();
    let mut width = |decoration: &str, middle: &str, last: &str| {
        let block = element(
            &mut engine,
            root,
            ElementTag::Div,
            "display: block; font: 10px/1 Ahem; width: min-content",
        );
        let edges = format!(
            "margin: 0 4px 0 3px; padding: 0 10px 0 6px; border: 0 solid gray; \
             border-width: 0 8px 0 5px; box-decoration-break: {decoration}"
        );
        let first = element(&mut engine, block, ElementTag::Span, &edges);
        text(&mut engine, first, "aaa");
        text(&mut engine, block, middle);
        let second = element(&mut engine, block, ElementTag::Span, &edges);
        text(&mut engine, second, last);
        size(&mut engine, block).2
    };
    assert_eq!(
        width("slice", "aa", " aaa"),
        14.0 + 30.0 + 22.0 + 20.0 + 14.0
    );
    assert_eq!(width("slice", "aa ", "aaa"), 14.0 + 30.0 + 22.0 + 20.0);
}

/// `css-overflow/scroll-markers/column-scroll-marker-004.html`: a fieldset's
/// height is its columns' height, so 210px of contents take five of them.
#[test]
fn a_fieldset_with_a_height_fills_columns_of_that_height() {
    let mut engine = engine();
    let root = engine.root();
    let fieldset = element(
        &mut engine,
        root,
        ElementTag::Fieldset,
        "display: block; margin: 0; padding: 0; border: 15px solid; width: 90px; height: 50px; \
         columns: 3; column-gap: 0; column-fill: auto",
    );
    let contents = element(
        &mut engine,
        fieldset,
        ElementTag::Div,
        "display: block; height: 210px",
    );
    let columns = engine.client_rects(contents).unwrap();
    let columns: Vec<_> = columns.iter().map(|b| (b.x, b.y, b.height)).collect();
    assert_eq!(
        columns,
        [
            (15.0, 15.0, 50.0),
            (45.0, 15.0, 50.0),
            (75.0, 15.0, 50.0),
            (105.0, 15.0, 50.0),
            (135.0, 15.0, 10.0)
        ]
    );
}

/// Contexts `shrink` and `table-cell` of `calc-sizing-v1`.
#[test]
fn a_zero_maximum_and_an_endless_cell_width_keep_their_parents_small() {
    let mut engine = engine();
    let root = engine.root();
    let mut widths = |parent: &str, child: &str| {
        let parent = element(&mut engine, root, ElementTag::Div, parent);
        let child = element(&mut engine, parent, ElementTag::Div, child);
        element(
            &mut engine,
            child,
            ElementTag::Div,
            "display: block; width: 250px; height: 9px",
        );
        [parent, child].map(|node| size(&mut engine, node).2)
    };
    for parent in ["display: inline-block", "display: block; float: left"] {
        assert_eq!(
            widths(parent, "display: block; max-width: 0px"),
            [0.0, 0.0],
            "{parent}"
        );
    }
    for width in ["500px", "calc(1px * infinity)"] {
        assert_eq!(
            widths(
                "display: table; width: 300px; height: 200px",
                &format!("display: table-cell; width: {width}")
            ),
            [300.0, 300.0],
            "{width}"
        );
    }
}

/// WPT `css-flexbox/flex-direction-row-vertical`: both containers are as high
/// as their three items together, and the first item of the right-to-left one
/// is its lowest.
#[test]
fn a_vertical_flex_container_is_as_long_as_its_items() {
    let mut engine = engine();
    let root = engine.root();
    let block = element(
        &mut engine,
        root,
        ElementTag::Div,
        "display: block; writing-mode: vertical-lr",
    );
    for (direction, places) in [("ltr", [0.0, 16.0, 32.0]), ("rtl", [32.0, 16.0, 0.0])] {
        let flex = element(
            &mut engine,
            block,
            ElementTag::Div,
            &format!("display: flex; width: 48px; direction: {direction}"),
        );
        let items = [0; 3].map(|_| {
            element(
                &mut engine,
                flex,
                ElementTag::Span,
                "width: 16px; height: 16px",
            )
        });
        assert_eq!(size(&mut engine, flex).3, 48.0, "{direction}");
        assert_eq!(
            items.map(|item| place(&mut engine, item).1),
            places,
            "{direction}"
        );
    }
}

/// WPT `css-sizing/aspect-ratio/grid-aspect-ratio-041`: the column of a grid
/// without a width has room for a box that its row makes 100px high.
#[test]
fn a_column_widens_for_a_ratio_that_its_row_decides() {
    let mut engine = engine();
    let root = engine.root();
    let grid = element(
        &mut engine,
        root,
        ElementTag::Div,
        "display: grid; width: 0px; height: 100px; justify-items: center",
    );
    let item = element(
        &mut engine,
        grid,
        ElementTag::Div,
        "display: block; height: 100%",
    );
    let square = element(
        &mut engine,
        item,
        ElementTag::Div,
        "display: block; height: 100%; aspect-ratio: 1",
    );
    assert_eq!(size(&mut engine, square), (0.0, 0.0, 100.0, 100.0));
}

/// WPT `css-sizing/max-content-input-001`: `white-space: pre` keeps the lines
/// of a textarea whole, so a narrow one is as high as its two lines.
#[test]
fn a_textarea_keeps_lines_that_do_not_wrap() {
    let mut engine = engine();
    let root = engine.root();
    let mut height = |white_space: &str| {
        let area = element(
            &mut engine,
            root,
            ElementTag::TextArea,
            &format!(
                "display: block; field-sizing: content; width: 60px; font: 20px/1 Ahem; \
                 white-space: {white_space}"
            ),
        );
        text(&mut engine, area, "XX XX XX\nXX");
        size(&mut engine, area).3
    };
    assert_eq!(height("pre"), 40.0);
    assert_eq!(height("pre-wrap"), 80.0);
}

/// WPT `css-grid/grid-items/grid-automatic-minimum-intrinsic-aspect-ratio-001`
/// and CSS 2.2, section 10.4: limits scale both sizes of an image only if both
/// are `auto`. The frame shows the first three images at these sizes.
#[test]
fn a_given_size_of_an_image_ignores_the_limits_of_the_other() {
    let mut engine = engine();
    let root = engine.root();
    for display in ["block", "grid"] {
        let mut image = |css: &str| {
            let parent = element(
                &mut engine,
                root,
                ElementTag::Div,
                &format!("display: {display}; width: 200px"),
            );
            let image = element(
                &mut engine,
                parent,
                ElementTag::Image,
                &format!("display: block; {css}"),
            );
            engine
                .set_renderer_node_state(
                    image,
                    RendererNodeState::Replaced(Some(ReplacedContent {
                        resource: ReplacedResourceKind::TransparentCanvas,
                        intrinsic_width: Some(100.0),
                        intrinsic_height: Some(50.0),
                        intrinsic_ratio: Some((100.0, 50.0)),
                    })),
                )
                .unwrap();
            let (_, _, width, height) = size(&mut engine, image);
            (width, height, size(&mut engine, parent).3)
        };
        assert_eq!(image("height: 25px; max-width: 40px"), (40.0, 25.0, 25.0));
        assert_eq!(image("height: 25px; max-height: 10px"), (20.0, 10.0, 10.0));
        assert_eq!(
            image("height: 25px; min-height: 30px; max-width: 50px"),
            (50.0, 30.0, 30.0)
        );
        assert_eq!(image("width: 50px; max-height: 10px"), (50.0, 10.0, 10.0));
        assert_eq!(image("max-width: 40px"), (40.0, 20.0, 20.0));
        assert_eq!(image("max-height: 10px"), (20.0, 10.0, 10.0));
    }
}

/// `css-sizing/replaced-aspect-ratio-stretch-fit-001.html`: the minimum height
/// widens the image past its container, as far as the maximum width allows.
#[test]
fn a_stretched_width_follows_the_limits_of_the_height() {
    let mut engine = engine();
    let root = engine.root();
    let parent = element(
        &mut engine,
        root,
        ElementTag::Div,
        "display: block; width: 50px",
    );
    let image = element(
        &mut engine,
        parent,
        ElementTag::Svg,
        "display: block; width: stretch; max-width: 100px; min-height: 100px",
    );
    engine
        .set_renderer_node_state(
            image,
            RendererNodeState::Replaced(Some(ReplacedContent {
                resource: ReplacedResourceKind::TransparentCanvas,
                intrinsic_width: None,
                intrinsic_height: None,
                intrinsic_ratio: Some((2.0, 1.0)),
            })),
        )
        .unwrap();
    let (_, _, width, height) = size(&mut engine, image);
    assert_eq!((width, height), (100.0, 100.0));
}

/// `css-grid/alignment/grid-align-baseline-multicol-002.html`: a row makes room
/// for all columns of an item whose lines are vertical. Three columns of 30px
/// and two gaps of 1em; a box across all columns counts once.
#[test]
fn a_row_holds_every_column_of_a_vertical_item() {
    let mut engine = engine();
    let root = engine.root();
    for (spanning, expected) in [("0", 130.0), ("200px", 200.0)] {
        let grid = element(&mut engine, root, ElementTag::Div, "display: grid");
        let item = element(
            &mut engine,
            grid,
            ElementTag::Div,
            "display: block; writing-mode: vertical-rl; column-count: 3; font: 20px/0 Ahem",
        );
        element(
            &mut engine,
            item,
            ElementTag::Div,
            "display: block; width: 10px; height: 30px",
        );
        element(
            &mut engine,
            item,
            ElementTag::Div,
            &format!("display: block; column-span: all; width: 10px; height: {spanning}"),
        );
        assert_eq!(size(&mut engine, grid).3, expected, "{spanning}");
    }
}

/// `css-grid/grid-items/grid-minimum-size-grid-items-008.html`: the frame shows
/// the alternative text of a broken image as wide as its longest word.
#[test]
fn a_missing_image_in_a_narrow_grid_is_as_wide_as_a_word() {
    let mut engine = engine();
    let root = engine.root();
    let grid = element(
        &mut engine,
        root,
        ElementTag::Div,
        "display: grid; width: 10px; font: 16px/1 Ahem",
    );
    let image = element(
        &mut engine,
        grid,
        ElementTag::Image,
        "display: inline; height: 100px",
    );
    engine
        .set_attribute(image, "alt", "Image download support must be enabled")
        .unwrap();
    engine.set_attribute(image, "src", "gone.png").unwrap();
    engine
        .show_missing_image(image, div_engine::MissingImage::Broken)
        .unwrap();
    let (_, _, width, height) = size(&mut engine, image);
    assert_eq!(
        (width, height),
        oracle::size(&oracle::results()["missingImage"])
    );
}

/// `css-sizing/stretch/replaced-next-to-float-2.html`: a stretched width and a
/// given height are both given, and the ratio decides neither.
/// `css-sizing/intrinsic-percent-replaced-029.tentative.html`: the width of a
/// canvas with vertical lines is its block size, which nothing compresses.
#[test]
fn a_canvas_keeps_a_stretched_width_and_a_vertical_one_its_own() {
    let mut engine = engine();
    let root = engine.root();
    let mut canvas = |parent: &str, css: &str| {
        let parent = element(&mut engine, root, ElementTag::Div, parent);
        let canvas = element(&mut engine, parent, ElementTag::Canvas, css);
        engine
            .set_renderer_node_state(
                canvas,
                RendererNodeState::Replaced(Some(ReplacedContent {
                    resource: ReplacedResourceKind::TransparentCanvas,
                    intrinsic_width: Some(100.0),
                    intrinsic_height: Some(100.0),
                    intrinsic_ratio: Some((100.0, 100.0)),
                })),
            )
            .unwrap();
        let (_, _, width, height) = size(&mut engine, canvas);
        (width, height)
    };
    assert_eq!(
        canvas(
            "display: block; width: 200px",
            "display: flow-root; width: stretch; height: 25px"
        ),
        (200.0, 25.0)
    );
    assert_eq!(
        canvas(
            "display: block; width: min-content",
            "display: inline-block; writing-mode: vertical-rl; width: 100%"
        ),
        (100.0, 100.0)
    );
}
