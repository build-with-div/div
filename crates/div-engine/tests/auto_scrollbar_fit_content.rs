//! An auto-sized scroll container counts its auto vertical scrollbar in its
//! fit-content width: floats, inline-blocks, absolutely positioned boxes,
//! flex and grid items, and inline flex and grid containers, with `overflow`,
//! `overflow-x` and `overflow-y` set to `auto` or `scroll`.
//!
//! Expected `offsetWidth`, `offsetHeight`, `clientWidth` and `clientHeight`
//! come from the pinned Chrome 147.0.7727.50 (sha256 0ba87684...), measured
//! twice with identical results in an offline namespace at 800x600, scale 1
//! (record docs/progress/2026-12-26-auto-scrollbar-fit-content.md). Vertical
//! writing modes are a named gap and not listed.

use div_dom::ElementTag;
use div_engine::{Engine, FontCollection, NodeHandle, ViewportMetrics};
use div_style::{parse_literal, StyleProperty};

type Case = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    [i32; 4],
);

const CASES: &[Case] = &[
    (
        "float/auto/tall",
        "",
        "float:left;overflow:auto;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 100],
    ),
    (
        "float/auto/wide",
        "",
        "float:left;overflow:auto;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 100, 50],
    ),
    (
        "float/auto-y/tall",
        "",
        "float:left;overflow-y:auto;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 100],
    ),
    (
        "float/auto-x/wide",
        "",
        "float:left;overflow-x:auto;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 100, 50],
    ),
    (
        "float/scroll/tall",
        "",
        "float:left;overflow:scroll;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 85],
    ),
    (
        "float/scroll/wide",
        "",
        "float:left;overflow:scroll;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 85, 50],
    ),
    (
        "float/scroll-y/tall",
        "",
        "float:left;overflow-y:scroll;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 100],
    ),
    (
        "float/scroll-x/wide",
        "",
        "float:left;overflow-x:scroll;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 100, 50],
    ),
    (
        "inline-block/auto/tall",
        "",
        "display:inline-block;overflow:auto;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 100],
    ),
    (
        "inline-block/auto/wide",
        "",
        "display:inline-block;overflow:auto;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 100, 50],
    ),
    (
        "inline-block/auto-y/tall",
        "",
        "display:inline-block;overflow-y:auto;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 100],
    ),
    (
        "inline-block/auto-x/wide",
        "",
        "display:inline-block;overflow-x:auto;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 100, 50],
    ),
    (
        "inline-block/scroll/tall",
        "",
        "display:inline-block;overflow:scroll;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 85],
    ),
    (
        "inline-block/scroll/wide",
        "",
        "display:inline-block;overflow:scroll;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 85, 50],
    ),
    (
        "inline-block/scroll-y/tall",
        "",
        "display:inline-block;overflow-y:scroll;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 100],
    ),
    (
        "inline-block/scroll-x/wide",
        "",
        "display:inline-block;overflow-x:scroll;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 100, 50],
    ),
    (
        "absolute/auto/tall",
        "position:relative;height:400px",
        "position:absolute;left:0;top:0;overflow:auto;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 100],
    ),
    (
        "absolute/auto/wide",
        "position:relative;height:400px",
        "position:absolute;left:0;top:0;overflow:auto;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 100, 50],
    ),
    (
        "absolute/auto-y/tall",
        "position:relative;height:400px",
        "position:absolute;left:0;top:0;overflow-y:auto;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 100],
    ),
    (
        "absolute/auto-x/wide",
        "position:relative;height:400px",
        "position:absolute;left:0;top:0;overflow-x:auto;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 100, 50],
    ),
    (
        "absolute/scroll/tall",
        "position:relative;height:400px",
        "position:absolute;left:0;top:0;overflow:scroll;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 85],
    ),
    (
        "absolute/scroll/wide",
        "position:relative;height:400px",
        "position:absolute;left:0;top:0;overflow:scroll;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 85, 50],
    ),
    (
        "absolute/scroll-y/tall",
        "position:relative;height:400px",
        "position:absolute;left:0;top:0;overflow-y:scroll;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 100],
    ),
    (
        "absolute/scroll-x/wide",
        "position:relative;height:400px",
        "position:absolute;left:0;top:0;overflow-x:scroll;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 100, 50],
    ),
    (
        "flex-item/auto/tall",
        "display:flex;align-items:flex-start",
        ";overflow:auto;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 100],
    ),
    (
        "flex-item/auto/wide",
        "display:flex;align-items:flex-start",
        ";overflow:auto;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 100, 50],
    ),
    (
        "flex-item/auto-y/tall",
        "display:flex;align-items:flex-start",
        ";overflow-y:auto;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 100],
    ),
    (
        "flex-item/auto-x/wide",
        "display:flex;align-items:flex-start",
        ";overflow-x:auto;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 100, 50],
    ),
    (
        "flex-item/scroll/tall",
        "display:flex;align-items:flex-start",
        ";overflow:scroll;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 85],
    ),
    (
        "flex-item/scroll/wide",
        "display:flex;align-items:flex-start",
        ";overflow:scroll;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 85, 50],
    ),
    (
        "flex-item/scroll-y/tall",
        "display:flex;align-items:flex-start",
        ";overflow-y:scroll;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 100],
    ),
    (
        "flex-item/scroll-x/wide",
        "display:flex;align-items:flex-start",
        ";overflow-x:scroll;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 100, 50],
    ),
    (
        "flex-col-item/auto/tall",
        "display:flex;flex-direction:column;align-items:flex-start",
        ";overflow:auto;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 100],
    ),
    (
        "flex-col-item/auto/wide",
        "display:flex;flex-direction:column;align-items:flex-start",
        ";overflow:auto;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 100, 50],
    ),
    (
        "flex-col-item/auto-y/tall",
        "display:flex;flex-direction:column;align-items:flex-start",
        ";overflow-y:auto;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 100],
    ),
    (
        "flex-col-item/auto-x/wide",
        "display:flex;flex-direction:column;align-items:flex-start",
        ";overflow-x:auto;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 100, 50],
    ),
    (
        "flex-col-item/scroll/tall",
        "display:flex;flex-direction:column;align-items:flex-start",
        ";overflow:scroll;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 85],
    ),
    (
        "flex-col-item/scroll/wide",
        "display:flex;flex-direction:column;align-items:flex-start",
        ";overflow:scroll;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 85, 50],
    ),
    (
        "flex-col-item/scroll-y/tall",
        "display:flex;flex-direction:column;align-items:flex-start",
        ";overflow-y:scroll;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 100],
    ),
    (
        "flex-col-item/scroll-x/wide",
        "display:flex;flex-direction:column;align-items:flex-start",
        ";overflow-x:scroll;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 100, 50],
    ),
    (
        "grid-item/auto/tall",
        "display:grid;justify-items:start;align-items:start",
        ";overflow:auto;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 100],
    ),
    (
        "grid-item/auto/wide",
        "display:grid;justify-items:start;align-items:start",
        ";overflow:auto;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 100, 50],
    ),
    (
        "grid-item/auto-y/tall",
        "display:grid;justify-items:start;align-items:start",
        ";overflow-y:auto;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 100],
    ),
    (
        "grid-item/auto-x/wide",
        "display:grid;justify-items:start;align-items:start",
        ";overflow-x:auto;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 100, 50],
    ),
    (
        "grid-item/scroll/tall",
        "display:grid;justify-items:start;align-items:start",
        ";overflow:scroll;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 85],
    ),
    (
        "grid-item/scroll/wide",
        "display:grid;justify-items:start;align-items:start",
        ";overflow:scroll;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 85, 50],
    ),
    (
        "grid-item/scroll-y/tall",
        "display:grid;justify-items:start;align-items:start",
        ";overflow-y:scroll;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 100],
    ),
    (
        "grid-item/scroll-x/wide",
        "display:grid;justify-items:start;align-items:start",
        ";overflow-x:scroll;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 100, 50],
    ),
    (
        "inline-flex/auto/tall",
        "",
        "display:inline-flex;overflow:auto;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 100],
    ),
    (
        "inline-flex/auto/wide",
        "",
        "display:inline-flex;overflow:auto;max-width:100px",
        "width:300px;height:50px",
        [100, 50, 100, 50],
    ),
    (
        "inline-flex/auto-y/tall",
        "",
        "display:inline-flex;overflow-y:auto;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 100],
    ),
    (
        "inline-flex/auto-x/wide",
        "",
        "display:inline-flex;overflow-x:auto;max-width:100px",
        "width:300px;height:50px",
        [100, 50, 100, 50],
    ),
    (
        "inline-flex/scroll/tall",
        "",
        "display:inline-flex;overflow:scroll;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 85],
    ),
    (
        "inline-flex/scroll/wide",
        "",
        "display:inline-flex;overflow:scroll;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 85, 50],
    ),
    (
        "inline-flex/scroll-y/tall",
        "",
        "display:inline-flex;overflow-y:scroll;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 100],
    ),
    (
        "inline-flex/scroll-x/wide",
        "",
        "display:inline-flex;overflow-x:scroll;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 100, 50],
    ),
    (
        "table-cell-ish/auto/tall",
        "",
        "display:inline-grid;overflow:auto;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 100],
    ),
    (
        "table-cell-ish/auto/wide",
        "",
        "display:inline-grid;overflow:auto;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 100, 50],
    ),
    (
        "table-cell-ish/auto-y/tall",
        "",
        "display:inline-grid;overflow-y:auto;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 100],
    ),
    (
        "table-cell-ish/auto-x/wide",
        "",
        "display:inline-grid;overflow-x:auto;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 100, 50],
    ),
    (
        "table-cell-ish/scroll/tall",
        "",
        "display:inline-grid;overflow:scroll;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 85],
    ),
    (
        "table-cell-ish/scroll/wide",
        "",
        "display:inline-grid;overflow:scroll;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 85, 50],
    ),
    (
        "table-cell-ish/scroll-y/tall",
        "",
        "display:inline-grid;overflow-y:scroll;max-height:100px",
        "width:100px;height:300px",
        [115, 100, 100, 100],
    ),
    (
        "table-cell-ish/scroll-x/wide",
        "",
        "display:inline-grid;overflow-x:scroll;max-width:100px",
        "width:300px;height:50px",
        [100, 65, 100, 50],
    ),
];

fn apply(engine: &mut Engine, node: NodeHandle, style: &str) {
    for declaration in style.split(';').filter(|text| !text.trim().is_empty()) {
        let (name, value) = declaration.split_once(':').unwrap();
        let property = StyleProperty::from_css_name(name.trim()).unwrap();
        let value = parse_literal(property, value.trim()).unwrap();
        engine.set_property(node, property, value).unwrap();
    }
}

#[test]
fn auto_sized_scroll_containers_count_their_scrollbars() {
    let mut wrong = Vec::new();
    for (name, wrapper, container, child, expected) in CASES {
        let viewport = ViewportMetrics::from_logical_size(800.0, 600.0, 1.0).unwrap();
        let mut engine =
            Engine::new_with_font_collection(viewport, FontCollection::deterministic_test())
                .unwrap();
        let outer = engine.create_native_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), outer).unwrap();
        apply(&mut engine, outer, wrapper);
        let scroller = engine.create_native_element(ElementTag::Div).unwrap();
        engine.append_child(outer, scroller).unwrap();
        apply(&mut engine, scroller, container);
        let content = engine.create_native_element(ElementTag::Div).unwrap();
        engine.append_child(scroller, content).unwrap();
        apply(&mut engine, content, child);
        let offset = engine.offset_metrics(scroller).unwrap();
        let actual = [
            offset.width,
            offset.height,
            engine.client_width(scroller).unwrap(),
            engine.client_height(scroller).unwrap(),
        ];
        if actual != *expected {
            wrong.push(format!("{name}: {actual:?}, Chrome {expected:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
