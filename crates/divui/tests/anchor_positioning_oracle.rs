//! Pinned Chromium 147's boxes placed against anchors (the
//! `anchor-positioning-v1` fixture) and its container query lengths
//! (`container-units-v1`).
//!
//! The trees are built from their CSS text through the public API, and every
//! box must have Chromium's rectangle, exactly. `div-gaps.json` beside a
//! recording names the cases that still differ, and those must differ.
//! `ANCHOR_CASE=name` prints the cases whose names start with `name`.

#[path = "support/recorded_fonts.rs"]
#[cfg(target_os = "linux")]
mod recorded_fonts;

use div::prelude::*;
use div::typed_style::stylesheet::StyleSheet;
use serde_json::Value;

const ANCHORS: &str =
    include_str!("../../../tests/fidelity/fixtures/anchor-positioning-v1/chromium-linux.json");
const ANCHOR_GAPS: &str =
    include_str!("../../../tests/fidelity/fixtures/anchor-positioning-v1/div-gaps.json");
const UNITS: &str =
    include_str!("../../../tests/fidelity/fixtures/container-units-v1/chromium-linux.json");
const UNIT_GAPS: &str =
    include_str!("../../../tests/fidelity/fixtures/container-units-v1/div-gaps.json");

/// The width and height that both recordings were made at.
const VIEWPORT: (f64, f64) = (640.0, 360.0);

fn append(document: &Document, parent: &Element, tree: &Value, boxes: &mut Vec<Element>) {
    let tree = tree.as_array().unwrap();
    let element = Element::create(document, "div").unwrap();
    for declaration in tree[0].as_str().unwrap().split(';') {
        if let Some((name, value)) = declaration.split_once(':') {
            // As in a style attribute, a declaration with an invalid value
            // has no effect; `values_are_kept_as_recorded` has those.
            let _ = element.set_style(name.trim(), value.trim());
        }
    }
    parent.append_child(&element).unwrap();
    boxes.push(element.clone());
    for child in &tree[1..] {
        append(document, &element, child, boxes);
    }
}

/// The boxes in a tree.
fn count(tree: &Value) -> usize {
    1 + tree.as_array().unwrap()[1..]
        .iter()
        .map(count)
        .sum::<usize>()
}

struct Page {
    app: HeadlessApp,
    boxes: Vec<Element>,
}

impl Page {
    fn new(case: &Value, sheet: Option<&str>) -> Self {
        let metrics = ViewportMetrics::from_logical_size(VIEWPORT.0, VIEWPORT.1, 1.0).unwrap();
        let mut app = HeadlessApp::new(metrics).unwrap();
        app.mount(|| view! { <div></div> }).unwrap();
        let document = app.document();
        if let Some(sheet) = sheet {
            document
                .adopt_stylesheet(&StyleSheet::from_css(sheet).0)
                .unwrap();
        }
        let body = document.body();
        body.set_style("margin", "0").unwrap();
        let wrapper = body.first_child().unwrap().unwrap();
        for (name, value) in [
            ("position", "absolute"),
            ("left", "0"),
            ("top", "0"),
            ("width", "600px"),
            ("height", "400px"),
        ] {
            wrapper.set_style(name, value).unwrap();
        }
        let mut boxes = Vec::new();
        append(&document, &wrapper, &case["tree"], &mut boxes);
        let mut page = Self { app, boxes };
        if let Some(scroll) = case["scroll"].as_object() {
            // The recording scrolls before its first frame, and that frame
            // decides where the positioned box starts out. Here every look
            // at the layout counts, so the box comes after the scrolling.
            let block = page.boxes[0].clone();
            let last = case["tree"].as_array().unwrap().last().unwrap();
            let last = page.boxes.len() - count(last);
            let scrolls_in_it = |index: &String| index.parse::<usize>().unwrap() >= last;
            let last = page.boxes[last].clone();
            if scroll.keys().any(scrolls_in_it) {
                page.scroll(&case["scroll"]);
            } else {
                last.detach().unwrap();
                page.scroll(&case["scroll"]);
                block.append_child(&last).unwrap();
            }
        }
        page
    }

    fn scroll(&mut self, offsets: &Value) {
        for (index, offset) in offsets.as_object().into_iter().flatten() {
            let element = &self.boxes[index.parse::<usize>().unwrap()];
            element
                .scroll_to(offset[0].as_f64().unwrap(), offset[1].as_f64().unwrap())
                .unwrap();
        }
    }

    fn rects(&self) -> Vec<[f64; 4]> {
        self.boxes
            .iter()
            .map(|element| {
                // Without a box, as with `display: none`, it is all zeros.
                element.bounding_rect().unwrap().map_or([0.0; 4], |rect| {
                    [rect.x, rect.y, rect.width, rect.height].map(f64::from)
                })
            })
            .collect()
    }
}

/// The box that is hit at the middle of each box.
fn hits(page: &Page) -> Vec<Option<usize>> {
    let document = page.app.document();
    page.rects()
        .iter()
        .map(|[x, y, width, height]| {
            let hit = document
                .hit_test((x + width / 2.0) as f32, (y + height / 2.0) as f32)
                .unwrap()?;
            page.boxes
                .iter()
                .position(|one| one.is_same_node(&hit).unwrap())
        })
        .collect()
}

fn recorded(rects: &Value) -> Vec<[f64; 4]> {
    let rects = rects.as_array().unwrap();
    rects
        .iter()
        .map(|rect| [0, 1, 2, 3].map(|index| rect[index].as_f64().unwrap()))
        .collect()
}

/// Compare every case, and return the names of those that differ.
fn differing(recording: &Value, sheet: Option<&str>) -> Vec<String> {
    let shown = std::env::var("ANCHOR_CASE").ok();
    let mut failed = Vec::new();
    for (name, case) in recording["cases"].as_object().unwrap() {
        if shown
            .as_ref()
            .is_some_and(|shown| !name.starts_with(shown.as_str()))
        {
            continue;
        }
        let compared = std::panic::catch_unwind(|| {
            let mut page = Page::new(case, sheet);
            let mut found = vec![page.rects()];
            let mut wanted = vec![recorded(&case["rects"])];
            for (offsets, rects) in case["then"]
                .as_array()
                .into_iter()
                .flatten()
                .zip(case["later"].as_array().into_iter().flatten())
            {
                page.scroll(offsets);
                found.push(page.rects());
                wanted.push(recorded(rects));
            }
            (found, wanted)
        });
        let Ok((found, wanted)) = compared else {
            println!("{name} stops: {}", case["tree"]);
            failed.push(name.clone());
            continue;
        };
        // Rectangles are floats of layout units on both sides.
        let same = found
            .iter()
            .flatten()
            .flatten()
            .map(|side| (side * 64.0).round())
            .eq(wanted
                .iter()
                .flatten()
                .flatten()
                .map(|side| (side * 64.0).round()));
        if shown.is_some() {
            println!(
                "{name} {}\n  tree {}\n  chromium {wanted:?}\n  div      {found:?}",
                if same { "same" } else { "DIFFERS" },
                case["tree"]
            );
        }
        if !same {
            failed.push(name.clone());
        }
    }
    failed
}

fn check(recording: &Value, sheet: Option<&str>, gaps: &str) {
    let failed = differing(recording, sheet);
    if std::env::var_os("ANCHOR_CASE").is_some() {
        return;
    }
    let gaps: Value = serde_json::from_str(gaps).unwrap();
    let names = |list: &Value| -> Vec<String> {
        let names = list["cases"].as_array().into_iter().flatten();
        names
            .map(|name| name.as_str().unwrap().to_owned())
            .collect()
    };
    let mut known = names(&gaps);
    if !cfg!(target_os = "linux") {
        known.extend(names(&gaps["off_linux"]));
    }
    let new: Vec<_> = failed.iter().filter(|name| !known.contains(name)).collect();
    let mended: Vec<_> = known.iter().filter(|name| !failed.contains(name)).collect();
    let all = recording["cases"].as_object().unwrap().len();
    println!("{} of {all} cases are Chromium's", all - failed.len());
    assert!(new.is_empty(), "{} cases differ: {new:?}", new.len());
    assert!(mended.is_empty(), "no longer gaps: {mended:?}");
}

#[test]
fn boxes_with_anchors_are_where_chromium_has_them() {
    let recording: Value = serde_json::from_str(ANCHORS).unwrap();
    let sheet = recording["sheet"].as_str().unwrap();
    check(&recording, Some(sheet), ANCHOR_GAPS);
}

#[test]
fn container_query_lengths_come_to_chromiums_sizes() {
    let recording: Value = serde_json::from_str(UNITS).unwrap();
    check(&recording, None, UNIT_GAPS);
}

/// A box is hidden while its anchor is scrolled out of view or while it has
/// no room, as `position-visibility` says.
#[test]
fn boxes_hide_with_their_anchors_as_recorded() {
    let recording: Value = serde_json::from_str(ANCHORS).unwrap();
    let sheet = recording["sheet"].as_str().unwrap();
    let mut wrong = Vec::new();
    let mut hidden = 0;
    for (name, case) in recording["cases"].as_object().unwrap() {
        if !["scroll-", "shown-", "which-invisible"]
            .iter()
            .any(|start| name.starts_with(start))
            // Chromium has this box elsewhere; see `div-gaps.json`.
            || name.starts_with("scroll-one-axis")
        {
            continue;
        }
        let page = Page::new(case, Some(sheet));
        let wanted: Vec<_> = case["hits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|hit| usize::try_from(hit.as_i64().unwrap()).ok())
            .collect();
        hidden += usize::from(wanted.last() != Some(&Some(wanted.len() - 1)));
        let found = hits(&page);
        if found.last() != wanted.last() {
            wrong.push(format!("{name}: {found:?}, not {wanted:?}"));
        }
    }
    assert!(hidden > 10, "only {hidden} hidden boxes were compared");
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Which values Chromium keeps, and which it drops as invalid.
#[test]
fn values_are_kept_as_recorded() {
    let recording: Value = serde_json::from_str(ANCHORS).unwrap();
    let mut wrong = Vec::new();
    for (property, values) in recording["values"].as_object().unwrap() {
        let metrics = ViewportMetrics::from_logical_size(VIEWPORT.0, VIEWPORT.1, 1.0).unwrap();
        let mut app = HeadlessApp::new(metrics).unwrap();
        app.mount(|| view! { <div></div> }).unwrap();
        let element = Element::create(&app.document(), "div").unwrap();
        for (value, kept) in values.as_object().unwrap() {
            if element.set_style(property, value).is_ok() == kept.is_null() {
                wrong.push(format!("{property}: {value}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
