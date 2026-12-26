//! Fallback content of a `<canvas>` and `drawFocusIfNeeded`.
//!
//! The interactive elements inside a canvas draw nothing, yet they can be
//! focused, by script and in the sequential focus order, and they reach the
//! accessibility tree under the canvas (HTML, "being used as relevant canvas
//! fallback content"). `drawFocusIfNeeded` draws a focus ring around a path
//! when its element has focus and is inside the canvas.
//!
//! The ring cases are the ones `tools/canvas/capture_focus_ring.py` ran in
//! pinned Chrome 147 (`tests/fidelity/fixtures/canvas-focus-ring-v1`, equal
//! on Windows and Linux). Each is built here with the same calls, and the
//! bitmap's bytes must equal Chrome's (by sha256), as must the focused element.

#[path = "support/recorded_fonts.rs"]
mod recorded_fonts;

use div::canvas::{CanvasFillRule, Path2D};
use div::prelude::*;
use div::testing::sha256_hex;
use div::{CanvasRenderingContext2d, CanvasRenderingContext2dSettings, HtmlCanvasElement};
use serde_json::Value;

const WINDOWS: &str =
    include_str!("../../../tests/fidelity/fixtures/canvas-focus-ring-v1/chromium-windows.json");
const LINUX: &str =
    include_str!("../../../tests/fidelity/fixtures/canvas-focus-ring-v1/chromium-linux.json");

struct Page {
    document: Document,
    canvas: HtmlCanvasElement,
    ctx: CanvasRenderingContext2d,
    /// The button inside the canvas.
    b: Element,
    /// A button after the canvas.
    o: Element,
}

/// The capture's page: a 60x40 canvas holding a button, then a button.
fn page() -> Page {
    let document = Document::new(320, 200).unwrap();
    let canvas = HtmlCanvasElement::create(&document).unwrap();
    canvas.set_width(60).unwrap();
    canvas.set_height(40).unwrap();
    let b = Element::create(&document, "button").unwrap();
    b.set_attribute("id", "b").unwrap();
    b.append_text_node("Play").unwrap();
    canvas.element().append_child(&b).unwrap();
    let o = Element::create(&document, "button").unwrap();
    o.set_attribute("id", "o").unwrap();
    o.append_text_node("Out").unwrap();
    document.body().append_child(canvas.element()).unwrap();
    document.body().append_child(&o).unwrap();
    let ctx = canvas
        .get_context_2d(CanvasRenderingContext2dSettings::default())
        .unwrap()
        .unwrap();
    Page {
        document,
        canvas,
        ctx,
        b,
        o,
    }
}

fn rect(ctx: &CanvasRenderingContext2d) {
    ctx.begin_path();
    ctx.rect(10.0, 10.0, 30.0, 20.0);
}

/// A child of the canvas with an id.
fn child(page: &Page, tag: &str, id: &str) -> Element {
    let element = Element::create(&page.document, tag).unwrap();
    element.set_attribute("id", id).unwrap();
    page.canvas.element().append_child(&element).unwrap();
    element
}

/// Builds one captured case, as the capture script's `CASES`.
fn run(name: &str) -> Page {
    let page = page();
    let (ctx, b) = (&page.ctx, &page.b);
    match name {
        "focused" => {
            b.focus().unwrap();
            rect(ctx);
            ctx.draw_focus_if_needed(b);
        }
        "unfocused" => {
            rect(ctx);
            ctx.draw_focus_if_needed(b);
        }
        "outside" => {
            page.o.focus().unwrap();
            rect(ctx);
            ctx.draw_focus_if_needed(&page.o);
        }
        "canvas-self" => {
            let c = page.canvas.element();
            c.set_attribute("id", "c").unwrap();
            c.set_attribute("tabindex", "0").unwrap();
            c.focus().unwrap();
            rect(ctx);
            ctx.draw_focus_if_needed(c);
        }
        "path2d" => {
            b.focus().unwrap();
            let mut path = Path2D::new();
            path.path()
                .arc(30.0, 20.0, 12.0, 0.0, 2.0 * std::f64::consts::PI, false)
                .unwrap();
            ctx.draw_focus_if_needed_path2d(&path, b);
        }
        "path2d-unfocused" => {
            let mut path = Path2D::new();
            path.path().rect(10.0, 10.0, 30.0, 20.0);
            ctx.draw_focus_if_needed_path2d(&path, b);
        }
        "state" => {
            b.focus().unwrap();
            ctx.set_stroke_style("red");
            ctx.set_line_width(6.0);
            ctx.set_global_alpha(0.5);
            ctx.set_shadow_color("blue");
            ctx.set_shadow_blur(3.0);
            ctx.set_shadow_offset_x(4.0);
            ctx.set_global_composite_operation("xor");
            ctx.set_line_dash(&[2.0, 2.0]);
            ctx.set_line_join("miter");
            ctx.set_line_cap("square");
            ctx.set_filter("blur(2px)");
            rect(ctx);
            ctx.draw_focus_if_needed(b);
        }
        "transform" => {
            b.focus().unwrap();
            ctx.translate(30.0, 20.0);
            ctx.rotate(0.3);
            ctx.scale(1.5, 0.8);
            ctx.begin_path();
            ctx.rect(-10.0, -8.0, 20.0, 16.0);
            ctx.draw_focus_if_needed(b);
        }
        "scaled" => {
            b.focus().unwrap();
            ctx.scale(2.0, 2.0);
            ctx.begin_path();
            ctx.rect(5.0, 5.0, 15.0, 10.0);
            ctx.draw_focus_if_needed(b);
        }
        "singular" => {
            b.focus().unwrap();
            ctx.scale(0.0, 1.0);
            rect(ctx);
            ctx.draw_focus_if_needed(b);
        }
        "clip" => {
            b.focus().unwrap();
            ctx.begin_path();
            ctx.rect(0.0, 0.0, 25.0, 40.0);
            ctx.clip(CanvasFillRule::NonZero);
            rect(ctx);
            ctx.draw_focus_if_needed(b);
        }
        "over" => {
            b.focus().unwrap();
            ctx.set_fill_style("#4a8");
            ctx.fill_rect(0.0, 0.0, 60.0, 40.0);
            rect(ctx);
            ctx.draw_focus_if_needed(b);
        }
        "path-kept" => {
            b.focus().unwrap();
            rect(ctx);
            ctx.draw_focus_if_needed(b);
            ctx.line_to(55.0, 35.0);
            ctx.set_stroke_style("black");
            ctx.set_line_width(1.0);
            ctx.stroke();
        }
        "empty-path" => {
            b.focus().unwrap();
            ctx.begin_path();
            ctx.draw_focus_if_needed(b);
        }
        "open-path" => {
            b.focus().unwrap();
            ctx.begin_path();
            ctx.move_to(10.0, 10.0);
            ctx.line_to(50.0, 30.0);
            ctx.draw_focus_if_needed(b);
        }
        "curve" => {
            b.focus().unwrap();
            ctx.begin_path();
            ctx.move_to(8.0, 32.0);
            ctx.bezier_curve_to(10.0, 2.0, 50.0, 2.0, 52.0, 32.0);
            ctx.close_path();
            ctx.draw_focus_if_needed(b);
        }
        "tabindex-div" => {
            let d = child(&page, "div", "d");
            d.set_attribute("tabindex", "-1").unwrap();
            d.focus().unwrap();
            rect(ctx);
            ctx.draw_focus_if_needed(&d);
        }
        "nested" => {
            let d = Element::create(&page.document, "div").unwrap();
            let i = Element::create(&page.document, "input").unwrap();
            i.set_attribute("id", "i").unwrap();
            d.append_child(&i).unwrap();
            page.canvas.element().append_child(&d).unwrap();
            i.focus().unwrap();
            rect(ctx);
            ctx.draw_focus_if_needed(&i);
        }
        "twice" => {
            b.focus().unwrap();
            rect(ctx);
            ctx.draw_focus_if_needed(b);
            ctx.draw_focus_if_needed(b);
        }
        "dark" => {
            page.canvas
                .element()
                .set_attribute("style", "color-scheme: dark")
                .unwrap();
            b.focus().unwrap();
            rect(ctx);
            ctx.draw_focus_if_needed(b);
        }
        "tab-key" => {
            page.document.advance_focus(1).unwrap();
            rect(ctx);
            ctx.draw_focus_if_needed(b);
        }
        other => panic!("no Div version of the captured case {other}"),
    }
    page
}

fn focused_id(page: &Page) -> Option<String> {
    let mut ids = Vec::new();
    for id in ["b", "o", "c", "d", "i"] {
        if let Some(element) = page.document.element_by_id(id).unwrap() {
            if element.has_focus().unwrap() {
                ids.push(id.to_owned());
            }
        }
    }
    assert!(ids.len() <= 1, "{ids:?} all have focus");
    ids.pop()
}

#[test]
fn focus_rings_match_chromium() {
    for (platform, text) in [("windows", WINDOWS), ("linux", LINUX)] {
        let oracle: Value = serde_json::from_str(text).unwrap();
        let cases = oracle["cases"].as_object().unwrap();
        assert_eq!(cases.len(), 21, "{platform}: the capture's cases");
        let mut failures = Vec::new();
        for (name, expected) in cases {
            let page = run(name);
            let focused = focused_id(&page);
            if focused.as_deref() != expected["focused"].as_str() {
                failures.push(format!(
                    "{name}: focused {focused:?}, Chromium {}",
                    expected["focused"]
                ));
            }
            let data = page.ctx.get_image_data(0, 0, 60, 40).unwrap();
            let painted = data.data().chunks(4).filter(|p| p[3] != 0).count();
            if sha256_hex(data.data()) != expected["sha256"].as_str().unwrap() {
                failures.push(format!(
                    "{name}: bitmap differs ({painted} painted pixels, Chromium {})",
                    expected["painted"]
                ));
            }
        }
        assert!(failures.is_empty(), "{platform}:\n{}", failures.join("\n"));
    }
}

#[test]
fn fallback_content_is_focusable_and_in_the_focus_order() {
    let page = page();
    let before = Element::create(&page.document, "button").unwrap();
    page.document
        .body()
        .insert_before(&before, page.canvas.element())
        .unwrap();
    page.b.focus().unwrap();
    assert!(page.b.has_focus().unwrap());
    before.focus().unwrap();
    page.document.advance_focus(1).unwrap();
    assert!(
        page.b.has_focus().unwrap(),
        "Tab enters the canvas's fallback"
    );
    page.document.advance_focus(1).unwrap();
    assert!(
        page.o.has_focus().unwrap(),
        "and leaves it after the last control"
    );
    page.document.advance_focus(-1).unwrap();
    assert!(page.b.has_focus().unwrap());
}

#[test]
fn fallback_content_is_in_the_accessibility_tree_under_the_canvas() {
    let page = page();
    let update = page.document.accessibility_update().unwrap();
    let canvas = update
        .nodes
        .iter()
        .find(|(_, node)| node.role() == div::AccessibilityRole::Canvas)
        .expect("a canvas node");
    let button = update
        .nodes
        .iter()
        .find(|(id, _)| canvas.1.children().contains(id))
        .expect("the canvas has a child");
    assert_eq!(button.1.role(), div::AccessibilityRole::Button);
    assert_eq!(button.1.label(), Some("Play"));
}
