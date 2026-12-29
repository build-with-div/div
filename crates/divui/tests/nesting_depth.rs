//! How deeply elements may nest on the 8 MiB main-thread stack that a new
//! app reserves. Style, layout, paint and the accessibility tree descend one
//! call per level, so a deeper tree ends the program.
//!
//! `DIV_TEST_NESTING=blocks:200` draws 200 nested blocks instead, to measure
//! where that happens: the process dies of a stack overflow.

use div::prelude::*;

/// What `div new` reserves for the main thread (`build.rs` of its templates).
const STACK: usize = 8 * 1024 * 1024;

/// The depth the documentation promises: see `Document`, "Nesting".
const DEPTH: usize = if cfg!(debug_assertions) { 32 } else { 128 };

/// The kinds of box that take more stack for each level, and the depth
/// `Document` gives for them. Their layout used to take twice as long with
/// each level.
const TALL_KINDS: &[&str] = &["cells", "multicol"];
const TALL_DEPTH: usize = 20;

/// A name, the tags of the levels in turn, and their style.
const KINDS: &[(&str, &str, &str)] = &[
    ("blocks", "div", "padding: 1px"),
    ("columns", "div", "display: flex; flex-direction: column"),
    ("rows", "div", "display: flex"),
    ("grids", "div", "display: grid"),
    ("tables", "div", "display: table"),
    ("inline flex", "div", "display: inline-flex"),
    ("inline grids", "div", "display: inline-grid"),
    ("table elements", "table tbody tr td", "padding: 0"),
    (
        "list items",
        "div",
        "display: list-item; list-style: decimal inside",
    ),
    ("inline blocks", "div", "display: inline-block"),
    ("floats", "div", "float: left"),
    ("positioned", "div", "position: absolute"),
    ("scrollers", "div", "overflow: auto"),
    ("inlines", "span", "color: black"),
    ("cells", "div", "display: table-cell"),
    ("multicol", "div", "columns: 2"),
];

fn draw(kind: &str, depth: usize) {
    let (_, tags, style) = *KINDS.iter().find(|(name, ..)| *name == kind).unwrap();
    let mut tags = tags.split(' ').cycle();
    let mut create = |document| Element::create(document, tags.next().unwrap()).unwrap();
    let app =
        HeadlessApp::new(ViewportMetrics::from_logical_size(200.0, 100.0, 1.0).unwrap()).unwrap();
    let document = app.document().clone();
    // Built detached: only drawing the whole is measured.
    let root = create(&document);
    let mut last = root.clone();
    last.set_attribute("style", style).unwrap();
    for _ in 1..depth {
        let next = create(&document);
        next.set_attribute("style", style).unwrap();
        last.append_child(&next).unwrap();
        last = next;
    }
    last.set_text("reply").unwrap();
    document.body().append_child(&root).unwrap();
    document.update_all().unwrap();
    app.render(RenderOptions::default()).unwrap();
    document.accessibility_update().unwrap();
    assert!(last.bounding_rect().unwrap().unwrap().height > 0.0);
}

fn on_main_thread_stack(kind: String, depth: usize) {
    std::thread::Builder::new()
        .stack_size(STACK)
        .spawn(move || draw(&kind, depth))
        .unwrap()
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
}

#[test]
fn the_documented_depth_draws_on_the_stack_of_a_new_app() {
    if let Ok(asked) = std::env::var("DIV_TEST_NESTING") {
        let (kind, depth) = asked.split_once(':').expect("kind:depth");
        return on_main_thread_stack(kind.to_owned(), depth.parse().unwrap());
    }
    for (kind, ..) in KINDS {
        let depth = if TALL_KINDS.contains(kind) {
            TALL_DEPTH
        } else {
            DEPTH
        };
        on_main_thread_stack((*kind).to_owned(), depth);
    }
}
