//! Pinned Chromium 147's printed pages (the `print-v1` fixture): page sizes,
//! breaks, `@page` rules, margin boxes and page numbers.
//!
//! The recording has each page as filled rectangles in painting order, read
//! from the PDF that Chromium writes. This test paints them, and every pixel
//! of Div's page that no edge goes through must be the same. `DIV_PRINT_CASE=name` prints the cases whose
//! names start with `name`, or with one of a list with commas; `DIV_PRINT_ORACLE=file` reads another recording.
//! `printed_pages_of_a_page_in_use_are_chromes` does the same with the
//! `print-state-v1` fixture: a contrast theme, a dark system, boxes with an
//! anchor, open popovers and dialogs, and scroll timelines.
//! `DIV_PRINT_PDFS=directory` writes each case as a PDF file, which
//! `tools/qualification/check_print_pdfs.py` compares with the same recording,
//! and its pages as PNG files.

#[path = "support/mac_print.rs"]
mod mac_print;
use std::collections::BTreeMap;

use std::cell::RefCell;
use std::rc::Rc;

use div::prelude::*;
use div::{ColorScheme, FontFaceDescriptor, ForcedColors, LinkTarget, PageMargins, PrintOptions};
use div::{StylePreset, StyleSheet};
use serde_json::Value;

const ORACLE: &str = include_str!("../../../tests/fidelity/fixtures/print-v1/chromium-linux.json");
const GAPS: &str = include_str!("../../../tests/fidelity/fixtures/print-v1/div-gaps.json");
const STATE_ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/print-state-v1/chromium-linux.json");
/// The cases of `STATE_ORACLE` with system colours, on a Mac.
const STATE_ON_A_MAC: &str =
    include_str!("../../../tests/fidelity/fixtures/print-state-v1/chromium-macos.json");
const STATE_GAPS: &str =
    include_str!("../../../tests/fidelity/fixtures/print-state-v1/div-gaps.json");
const AHEM: &[u8] = include_bytes!("../../div-text/fonts/Ahem.ttf");

fn append(document: &Document, parent: &Element, tree: &Value) {
    if let Some(text) = tree.as_str() {
        parent.append_text_node(text).unwrap();
        return;
    }
    let tree = tree.as_array().unwrap();
    let (tag, class) = match tree[0].as_str().unwrap().split_once('.') {
        Some((tag, class)) => (tag, class),
        None => (tree[0].as_str().unwrap(), ""),
    };
    let element = Element::create(document, tag).unwrap();
    if !class.is_empty() {
        element.set_attribute("class", class).unwrap();
    }
    if let Some(style) = tree[1].as_str() {
        element.set_attribute("style", style).unwrap();
    }
    for (name, value) in tree[1].as_object().into_iter().flatten() {
        element
            .set_attribute(name, value.as_str().unwrap())
            .unwrap();
    }
    parent.append_child(&element).unwrap();
    for child in &tree[2..] {
        append(document, &element, child);
    }
}

/// The case's page in a window of the size `oracle` names.
fn document(case: &Value, oracle: &Value) -> Document {
    let side = |index: usize| oracle["window"][index].as_f64();
    let (width, height) = (side(0).unwrap_or(800.0), side(1).unwrap_or(600.0));
    let viewport = ViewportMetrics::from_logical_size(width, height, 1.0).unwrap();
    let document = Document::with_viewport_metrics(viewport).unwrap();
    document.set_style_preset(StylePreset::BROWSER).unwrap();
    document
        .register_font_face(AHEM, FontFaceDescriptor::new("Ahem"))
        .unwrap();
    let (sheet, _) = StyleSheet::from_css(case["css"].as_str().unwrap());
    document.adopt_stylesheet(&sheet).unwrap();
    for child in case["body"].as_array().unwrap() {
        append(&document, &document.body(), child);
    }
    use_page(&document, &case["options"], oracle);
    document
}

/// Bring the page in the state that a case of `print-state-v1` names.
fn use_page(document: &Document, options: &Value, oracle: &Value) {
    if oracle["window"].is_array() {
        document.set_window_focus(false).unwrap();
    }
    let media = &options["media"];
    let scheme = media["prefers-color-scheme"].as_str().unwrap_or("light");
    if scheme == "dark" {
        document.set_color_scheme(ColorScheme::Dark).unwrap();
    }
    if media["forced-colors"] == "active" {
        let palette = &oracle["palettes"][scheme];
        let color = |name: &str| {
            [0, 1, 2].map(|channel| u8::try_from(palette[name][channel].as_u64().unwrap()).unwrap())
        };
        let theme = ForcedColors {
            canvas: color("Canvas"),
            canvas_text: color("CanvasText"),
            link_text: color("LinkText"),
            gray_text: color("GrayText"),
            highlight: color("Highlight"),
            highlight_text: color("HighlightText"),
            button_face: color("ButtonFace"),
            button_text: color("ButtonText"),
        };
        document.set_forced_colors(Some(theme)).unwrap();
    }
    let element = |id: &Value| {
        let id = id.as_str().unwrap();
        document.element_by_id(id).unwrap().expect(id)
    };
    for id in options["shown"].as_array().into_iter().flatten() {
        let element = element(id);
        if element.local_name().unwrap().as_deref() == Some("dialog") {
            element.show_modal().unwrap();
        } else {
            element.show_popover(None).unwrap();
        }
    }
    for id in options["closed"].as_array().into_iter().flatten() {
        document.begin_frame(0.0).unwrap();
        element(id).hide_popover().unwrap();
    }
    if let Some(scroll) = options["scroll"].as_array() {
        document.begin_frame(0.0).unwrap();
        let top = scroll[1].as_f64().unwrap();
        if scroll[0] == "" {
            document.document_element().scroll_to(0.0, top).unwrap();
        } else {
            element(&scroll[0]).scroll_to(0.0, top).unwrap();
        }
    }
    if options
        .as_object()
        .is_some_and(|options| !options.is_empty())
    {
        for frame in 1..4 {
            document.begin_frame(f64::from(frame) * 16.0).unwrap();
        }
    }
    if options["after"][2] == true {
        document.begin_frame(1.1e6).unwrap();
    }
}

fn options(case: &Value) -> PrintOptions {
    let mut options = PrintOptions::default();
    let set = &case["options"];
    options.landscape = set["landscape"].as_bool().unwrap_or(false);
    if let Some(margins) = set["margins"].as_array() {
        let side = |index: usize| margins[index].as_f64().unwrap() * 96.0;
        options.margins = PageMargins {
            top: side(0),
            right: side(1),
            bottom: side(2),
            left: side(3),
        };
    }
    options
}

fn color(text: &str) -> [u8; 4] {
    let part = |at: usize| u8::from_str_radix(&text[at..at + 2], 16).unwrap();
    [part(1), part(3), part(5), 255]
}

/// Chromium's page as pixels, with `None` for one that an edge goes through:
/// the PDF file has the edge where it is, and Div's page has whole pixels.
fn picture(page: &Value, width: usize, height: usize) -> Vec<Option<[u8; 4]>> {
    let mut pixels = vec![Some([255; 4]); width * height];
    for rect in page["rects"].as_array().unwrap() {
        let side = |index: usize| rect[index].as_f64().unwrap();
        let [left, top, across, down] = [side(0), side(1), side(2), side(3)];
        let (right, bottom) = (left + across, top + down);
        let color = Some(color(rect[4].as_str().unwrap()));
        let end = |edge: f64, limit: usize| (edge.ceil() as usize).min(limit);
        for y in top as usize..end(bottom, height) {
            for x in left as usize..end(right, width) {
                let is_covered = x as f64 >= left
                    && y as f64 >= top
                    && (x + 1) as f64 <= right
                    && (y + 1) as f64 <= bottom;
                let pixel = &mut pixels[y * width + x];
                if is_covered {
                    *pixel = color;
                } else if *pixel != color {
                    *pixel = None;
                }
            }
        }
    }
    pixels
}

/// What is different on a page, or `None`.
fn difference(found: &div::PrintedPage, expected: &Value) -> Option<String> {
    let size = |index: usize| expected["size"][index].as_f64().unwrap();
    // A PDF of Chromium has pages of whole 1/300 inches, so only a size that
    // is one can be compared as it is.
    let same = |found: f64, recorded: f64| {
        if found.fract() == 0.0 && (found * 3.125).fract() == 0.0 {
            found == recorded
        } else {
            (found - recorded).abs() < 1.0
        }
    };
    let (width, height) = found.size;
    if !(same(width, size(0)) && same(height, size(1))) {
        return Some(format!(
            "size {:?}, Chrome {}",
            found.size, expected["size"]
        ));
    }
    let bitmap = found.rasterize().unwrap();
    let (width, height) = (bitmap.width as usize, bitmap.height as usize);
    let expected_pixels = picture(expected, width, height);
    let wrong: Vec<_> = (0..width * height)
        .filter(|&at| {
            expected_pixels[at].is_some_and(|pixel| bitmap.pixels[at * 4..at * 4 + 4] != pixel)
        })
        .collect();
    let (first, last) = (wrong.first()?, wrong.last()?);
    let left = wrong.iter().map(|at| at % width).min()?;
    let right = wrong.iter().map(|at| at % width).max()?;
    let at = first * 4;
    Some(format!(
        "{} pixels in {left},{} to {right},{}, the first {:?}, Chrome {:?}",
        wrong.len(),
        first / width,
        last / width,
        &bitmap.pixels[at..at + 4],
        expected_pixels[*first].unwrap_or_default(),
    ))
}

/// For each target, how much of each pixel its links cover: 0 for nothing, 1
/// for a part and 2 for all of it. The links are cut in more or fewer pieces.
type Links = BTreeMap<String, Vec<u8>>;

fn links(links: Vec<([f64; 4], String)>, width: usize, height: usize) -> Links {
    let mut covered = Links::new();
    for ([left, top, across, down], target) in links {
        let pixels = covered
            .entry(target)
            .or_insert_with(|| vec![0; width * height]);
        let (right, bottom) = (left + across, top + down);
        for y in top.max(0.0) as usize..(bottom.ceil() as usize).min(height) {
            for x in left.max(0.0) as usize..(right.ceil() as usize).min(width) {
                let is_whole = x as f64 >= left
                    && y as f64 >= top
                    && (x + 1) as f64 <= right
                    && (y + 1) as f64 <= bottom;
                let pixel = &mut pixels[y * width + x];
                *pixel = (*pixel).max(1 + u8::from(is_whole));
            }
        }
    }
    covered
}

fn different_links(page: &div::PrintedPage, expected: &Value) -> Option<String> {
    let place = |number: u64, top: f64| format!("page {number} at {top:.1}");
    let found = page.links.iter().map(|link| {
        let rect = link.rect;
        let target = match &link.target {
            LinkTarget::Address(address) => address.clone(),
            LinkTarget::Page { number, top } => place(*number as u64, *top),
        };
        (
            [rect.x, rect.y, rect.width, rect.height].map(f64::from),
            target,
        )
    });
    // A link of Chromium that goes nowhere has no target.
    let recorded = expected["links"].as_array().into_iter().flatten();
    let recorded = recorded.filter(|link| !link[4].is_null()).map(|link| {
        let target = match link[4].as_str() {
            Some(address) => address.to_owned(),
            None => place(link[4][0].as_u64().unwrap(), link[4][1].as_f64().unwrap()),
        };
        (
            [0, 1, 2, 3].map(|side| link[side].as_f64().unwrap()),
            target,
        )
    });
    let (width, height) = (page.size.0.ceil() as usize, page.size.1.ceil() as usize);
    let recorded = links(recorded.collect(), width, height);
    let ours = links(found.collect(), width, height);
    let is_same = recorded.len() == ours.len()
        && recorded
            .iter()
            .zip(&ours)
            .all(|((target, one), (other, two))| {
                target == other && one.iter().zip(two).all(|(one, two)| one.abs_diff(*two) < 2)
            });
    (!is_same).then(|| format!("links {:?}, Chrome {}", page.links, expected["links"]))
}

fn different(name: &str, case: &Value, oracle: &Value) -> Vec<String> {
    let document = document(case, oracle);
    let mut wrong = Vec::new();
    let shown = case["options"]["shown"].as_array().into_iter().flatten();
    let places = case["places"].as_array().into_iter().flatten();
    for (id, place) in shown.zip(places) {
        let element = document.element_by_id(id.as_str().unwrap()).unwrap();
        let rect = element.unwrap().bounding_rect().unwrap().unwrap();
        let found = serde_json::json!([rect.x, rect.y, rect.width, rect.height]);
        if [0, 1, 2, 3]
            .iter()
            .any(|&at| found[at].as_f64() != place[at].as_f64())
        {
            wrong.push(format!("{id} in the window: {found}, Chrome {place}"));
        }
    }
    let printed = match document.print(&options(case)) {
        Ok(printed) => printed,
        Err(error) => return vec![error.to_string()],
    };
    if let Ok(directory) = std::env::var("DIV_PRINT_PDFS") {
        let file = format!("{directory}/{}", name.replace(':', "="));
        std::fs::write(format!("{file}.pdf"), printed.to_pdf(name).unwrap()).unwrap();
        for page in &printed.pages {
            let picture = format!("{file}-{}.png", page.number);
            std::fs::write(picture, page.to_png().unwrap()).unwrap();
        }
    }
    let expected = case["pages"].as_array().unwrap();
    if printed.pages.len() != expected.len() {
        wrong.push(format!(
            "{} pages, Chrome {}",
            printed.pages.len(),
            expected.len()
        ));
    }
    for (index, (page, expected)) in printed.pages.iter().zip(expected).enumerate() {
        let sample = difference(page, expected);
        if let Some(recorded) = mac_print::pixels(oracle.get("window").is_some(), name, index + 1) {
            if sample.as_ref() != Some(&recorded) {
                wrong.push(format!(
                    "page {}: {sample:?}, M1 measured {recorded}",
                    index + 1
                ));
            }
        } else if let Some(difference) = sample {
            wrong.push(format!("page {}: {difference}", index + 1));
        }
        if let Some(difference) = different_links(page, expected) {
            wrong.push(format!("page {}: {difference}", index + 1));
        }
        let mut text: Vec<char> = (page.margin_text() + &page.text()).chars().collect();
        let mut recorded: Vec<char> = expected["text"].as_str().unwrap().chars().collect();
        for one in [&mut text, &mut recorded] {
            one.retain(|character| !character.is_whitespace());
            one.sort_unstable();
        }
        if text != recorded {
            wrong.push(format!(
                "page {}: text {:?} {:?}, Chrome {}",
                index + 1,
                page.margin_text(),
                page.text(),
                expected["text"]
            ));
        }
    }
    wrong
}

/// What is different in each case, by its name. A few threads share the work.
fn differences(cases: Vec<(&String, &Value)>, oracle: &Value) -> BTreeMap<String, Vec<String>> {
    const THREADS: usize = 4;
    let cases = &cases;
    std::thread::scope(|scope| {
        let threads: Vec<_> = (0..THREADS)
            .map(|start| {
                scope.spawn(move || {
                    let part = cases.iter().skip(start).step_by(THREADS);
                    part.map(|(name, case)| (name.to_string(), different(name, case, oracle)))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        let found = threads.into_iter().flat_map(|one| one.join().unwrap());
        found.collect()
    })
}

#[test]
fn printed_pages_are_chromes() {
    let other =
        std::env::var("DIV_PRINT_ORACLE").map(|path| std::fs::read_to_string(path).unwrap());
    compare(other.as_deref().unwrap_or(ORACLE), GAPS);
}

#[test]
fn printed_pages_of_a_page_in_use_are_chromes() {
    let mut oracle: Value = serde_json::from_str(STATE_ORACLE).unwrap();
    if cfg!(target_os = "macos") {
        let mac: Value = serde_json::from_str(STATE_ON_A_MAC).unwrap();
        assert_eq!(mac["chromium"], oracle["chromium"]);
        for (name, case) in mac["cases"].as_object().unwrap() {
            let replaced = &mut oracle["cases"][name];
            assert_eq!(case["body"], replaced["body"], "{name}");
            *replaced = case.clone();
        }
    }
    compare(&oracle.to_string(), STATE_GAPS);
}

/// Print every case of `oracle`; those that differ must be the ones in `gaps`.
fn compare(oracle: &str, gaps: &str) {
    let oracle: Value = serde_json::from_str(oracle).unwrap();
    let gaps: Value = serde_json::from_str(gaps).unwrap();
    let only = std::env::var("DIV_PRINT_CASE").ok();
    let cases = oracle["cases"].as_object().unwrap().iter();
    let is_asked = |name: &str| {
        only.as_ref()
            .is_none_or(|only| only.split(',').any(|one| name.starts_with(one)))
    };
    let found = differences(cases.filter(|(name, _)| is_asked(name)).collect(), &oracle);
    let mut unexpected = Vec::new();
    for (name, wrong) in &found {
        if only.is_some() {
            println!("{name}: {}", wrong.join("; "));
        }
        match (wrong.is_empty(), gaps["cases"].get(name).is_some()) {
            (true, true) => unexpected.push(format!(
                "{name} is Chrome's now: take it out of div-gaps.json"
            )),
            (false, false) => unexpected.push(format!("{name}: {}", wrong.join("; "))),
            _ => {}
        }
    }
    let same = found.values().filter(|wrong| wrong.is_empty()).count();
    println!("{same} cases are Chrome's");
    assert!(unexpected.is_empty(), "{}", unexpected.join("\n"));
}

/// The cases of `print-state-v1` with an element to watch: what of its
/// transition or animation goes on in the window after printing, and which
/// events it gets.
#[test]
fn what_runs_in_the_window_goes_on_as_in_chrome() {
    let oracle: Value = serde_json::from_str(STATE_ORACLE).unwrap();
    let gaps: Value = serde_json::from_str(STATE_GAPS).unwrap();
    let mut wrong = Vec::new();
    let mut count = 0;
    for (name, case) in oracle["cases"].as_object().unwrap() {
        let Some(watched) = case["options"]["after"].as_array() else {
            continue;
        };
        count += 1;
        let (id, pseudo) = (watched[0].as_str().unwrap(), watched[1].as_str().unwrap());
        let mut unused = case.clone();
        unused["options"] = serde_json::json!({});
        let document = document(&unused, &oracle);
        let element = document.element_by_id(id).unwrap().unwrap();
        let events: Rc<RefCell<Vec<&str>>> = Rc::default();
        for kind in [
            "animationstart",
            "animationcancel",
            "animationend",
            "transitionrun",
            "transitionstart",
            "transitioncancel",
            "transitionend",
        ] {
            let (log, pseudo) = (events.clone(), pseudo.to_owned());
            element
                .on(kind, move |event| {
                    if event.animation_info().unwrap().pseudo_element == pseudo {
                        log.borrow_mut().push(kind);
                    }
                })
                .unwrap();
        }
        use_page(&document, &case["options"], &oracle);
        let mut time = if watched[2] == true { 1.2e6 } else { 100.0 };
        let mut look = || {
            for _ in 0..3 {
                time += 16.0;
                document.begin_frame(time).unwrap();
                document.dispatch_pending_events().unwrap();
            }
            let color = match pseudo {
                "" => Some(element.computed_style().unwrap().background_color),
                "::backdrop" => Some(element.backdrop_style().unwrap().unwrap().background_color),
                // There is no way to ask for the style of a `::before`.
                _ => None,
            };
            let color = color.map(|color| {
                let channel = |value: f32| (value * 255.0).round();
                format!(
                    "rgb({}, {}, {})",
                    channel(color.r),
                    channel(color.g),
                    channel(color.b)
                )
            });
            (color, document.is_animating().unwrap(), events.take())
        };
        let known = gaps["after"].get(name).is_some();
        let mut differs = false;
        let before = look();
        document.print(&PrintOptions::default()).unwrap();
        let after = look();
        for (when, found) in [("before", before), ("after", after)] {
            let recorded = &case[when];
            let color = recorded["color"].as_str().unwrap();
            let is_running = recorded["running"].as_u64().unwrap() > 0;
            let same = found.0.as_deref().is_none_or(|found| found == color)
                && found.1 == is_running
                && recorded["events"] == serde_json::json!(found.2);
            differs |= !same;
            if !same && !known {
                wrong.push(format!("{name}, {when}: {found:?}, Chrome {recorded}"));
            }
        }
        if known && !differs {
            wrong.push(format!(
                "{name} is Chrome's now: take it out of div-gaps.json"
            ));
        }
    }
    assert!(count > 30, "{count} cases");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
