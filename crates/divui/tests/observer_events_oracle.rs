//! `IntersectionObserver`, `scrollend`, selector searches and custom events
//! against pinned Chromium 147, as
//! `tools/qualification/capture_observer_events_oracle.py` recorded them.

use div::prelude::*;
use div::{Namespace, ScrollToBehavior, ViewportMetrics};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/observer-events-v1/chromium-linux.json");

fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap()
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap()
}

struct Page {
    document: Document,
    time: Cell<f64>,
}

impl Page {
    fn new() -> Self {
        Self::at_scale(1.0)
    }

    fn at_scale(scale: f64) -> Self {
        let viewport = ViewportMetrics::from_logical_size(400.0, 300.0, scale).unwrap();
        let document = Document::with_viewport_metrics(viewport).unwrap();
        document.body().set_attribute("style", "margin:0").unwrap();
        Self {
            document,
            time: Cell::new(0.0),
        }
    }

    fn build(&self, tree: &Value, parent: &Element) {
        for node in tree.as_array().unwrap() {
            let element = match node[3].as_str() {
                Some(tag) => Element::create_ns(&self.document, Namespace::Svg, tag).unwrap(),
                None => Element::create(&self.document, "div").unwrap(),
            };
            for (name, value) in node[4].as_object().into_iter().flatten() {
                element.set_attribute(name, &value.to_string()).unwrap();
            }
            element.set_attribute("id", text(&node[0])).unwrap();
            element.set_attribute("style", text(&node[1])).unwrap();
            parent.append_child(&element).unwrap();
            self.build(&node[2], &element);
        }
    }

    /// The box with this id, or the `html` element, which scrolls the page.
    fn find(&self, id: &str) -> Element {
        if id.is_empty() {
            return self.document.document_element();
        }
        self.document.element_by_id(id).unwrap().unwrap()
    }

    /// Frames until nothing is left to do.
    fn settle(&self, frames: usize) {
        for _ in 0..frames {
            self.time.set(self.time.get() + 1000.0 / 60.0);
            self.document.begin_frame(self.time.get()).unwrap();
        }
    }
}

fn rect(value: &Value) -> [f32; 4] {
    [0, 1, 2, 3].map(|side| number(&value[side]) as f32)
}

#[derive(Debug, PartialEq)]
struct Report {
    id: String,
    intersecting: bool,
    ratio: f64,
    target: [f32; 4],
    shown: [f32; 4],
    root: [f32; 4],
}

type Calls = Vec<Vec<Report>>;

fn recorded_calls(value: &Value) -> Calls {
    let entry = |entry: &Value| Report {
        id: text(&entry["id"]).to_owned(),
        intersecting: entry["intersecting"].as_bool().unwrap(),
        ratio: number(&entry["ratio"]),
        target: rect(&entry["target"]),
        shown: rect(&entry["shown"]),
        root: rect(&entry["root"]),
    };
    let calls = value.as_array().unwrap();
    calls
        .iter()
        .map(|call| call.as_array().unwrap().iter().map(entry).collect())
        .collect()
}

fn own_report(entry: &IntersectionObserverEntry) -> Report {
    let sides = |rect: Rect| [rect.x, rect.y, rect.width, rect.height];
    Report {
        id: entry.target.get_attribute("id").unwrap().unwrap(),
        intersecting: entry.is_intersecting,
        ratio: entry.intersection_ratio,
        target: sides(entry.bounding_client_rect),
        shown: sides(entry.intersection_rect),
        root: sides(entry.root_bounds),
    }
}

fn thresholds(value: &Value) -> Vec<f64> {
    value
        .as_array()
        .map(|list| list.iter().map(number).collect())
        .unwrap_or_default()
}

/// Run one recorded case and return what differs.
fn intersection_differences(name: &str, scale: f64, case: &Value, recorded: &Value) -> Vec<String> {
    let page = Page::at_scale(scale);
    if case["scrollbars"].as_bool() != Some(true) {
        let root = page.document.document_element();
        root.set_attribute("style", "scrollbar-width:none").unwrap();
    }
    page.build(&case["tree"], &page.document.body());
    let option = |key: &str| case[key].as_str().unwrap_or_default().to_owned();
    let calls: Rc<RefCell<Calls>> = Rc::default();
    let log = calls.clone();
    let observer = IntersectionObserver::new(
        &page.document,
        IntersectionObserverInit {
            root: case["root"].as_str().map(|id| page.find(id)),
            root_margin: option("root_margin"),
            scroll_margin: option("scroll_margin"),
            thresholds: thresholds(&case["thresholds"]),
        },
        move |entries, _| {
            log.borrow_mut()
                .push(entries.iter().map(own_report).collect());
        },
    )
    .unwrap();
    match case["targets"].as_array() {
        Some(targets) => {
            for target in targets {
                observer.observe(&page.find(text(target)));
            }
        }
        None => observer.observe(&page.find("target")),
    }
    page.settle(4);
    let mut own = vec![calls.take()];
    for step in case["steps"].as_array().unwrap() {
        let target = page.find(text(&step[1]));
        match text(&step[0]) {
            "scroll" => target
                .scroll_to(number(&step[2]), number(&step[3]))
                .unwrap(),
            "style" => target.set_attribute("style", text(&step[2])).unwrap(),
            // The DOM's `remove()` keeps the element, as `detach` does.
            "remove" => target.detach().unwrap(),
            other => panic!("unknown step {other}"),
        }
        page.settle(4);
        own.push(calls.take());
    }
    let recorded = recorded.as_array().unwrap();
    assert_eq!(own.len(), recorded.len(), "{name}");
    own.iter()
        .zip(recorded)
        .enumerate()
        .filter_map(|(step, (own, recorded))| {
            let recorded = recorded_calls(recorded);
            (*own != recorded).then(|| {
                format!("{name} at {scale}, step {step}:\n  Chrome {recorded:?}\n  Div    {own:?}")
            })
        })
        .collect()
}

/// Where Div still differs, by case and device scale. The causes only show at
/// a fractional scale and are at most half a device pixel large:
///
/// - Chrome scrolls the page to whole device pixels; Div keeps the fraction
///   (`viewport`, `threshold_only_half`, `threshold_with_no_exact_number`).
/// - Chrome places a transformed box on whole device pixels before it applies
///   the transform; Div does not (`rotated_target`).
/// - Chrome's coordinates of HTML in an `svg` differ in the last digit of
///   single precision, 80.00001 for 80 (`html_in_svg_in_a_scroller`).
///
/// Two differ at every scale:
///
/// - `clip` and `clip-path` cut the fixed boxes in an element too. Div draws
///   such a box whole and reports it so (`clip_and_positioned_targets`).
/// - While the observer has a `scrollMargin`, Chrome leaves out the `clip` of a
///   scroller that has a `clip-path` as well, and grows the `clip-path` by the
///   margin (`clip_and_clip_path_with_a_scroll_margin`).
const NAMED_GAPS: [(&str, f64); 15] = [
    ("clip_and_clip_path_with_a_scroll_margin", 1.0),
    ("clip_and_positioned_targets", 1.0),
    ("clip_and_clip_path_with_a_scroll_margin", 1.25),
    ("clip_and_positioned_targets", 1.25),
    ("rotated_target", 1.25),
    ("threshold_only_half", 1.25),
    ("threshold_with_no_exact_number", 1.25),
    ("viewport", 1.25),
    ("clip_and_clip_path_with_a_scroll_margin", 1.5),
    ("clip_and_positioned_targets", 1.5),
    ("html_in_svg_in_a_scroller", 1.5),
    ("threshold_with_no_exact_number", 1.5),
    ("viewport", 1.5),
    ("clip_and_clip_path_with_a_scroll_margin", 2.0),
    ("clip_and_positioned_targets", 2.0),
];

#[test]
fn intersections_are_reported_as_in_chrome() {
    let oracle = oracle();
    let mut differences = Vec::new();
    let mut gaps = Vec::new();
    let mut scales = vec![(1.0, "intersections".to_owned())];
    for scale in oracle["scales"].as_array().unwrap() {
        scales.push((number(scale), format!("intersections_at_{scale}")));
    }
    assert!(scales.len() > 1);
    for (scale, results) in scales {
        for (name, case) in oracle["cases"].as_object().unwrap() {
            let recorded = &oracle["chromium_results"][&results][name];
            let found = intersection_differences(name, scale, case, recorded);
            match NAMED_GAPS
                .iter()
                .find(|gap| **gap == (name.as_str(), scale))
            {
                Some(gap) if !found.is_empty() => gaps.push(*gap),
                _ => differences.extend(found),
            }
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
    assert_eq!(gaps, NAMED_GAPS, "a gap is closed: take it off the list");
}

#[test]
fn options_are_accepted_and_refused_as_in_chrome() {
    let oracle = oracle();
    let results = &oracle["chromium_results"];
    let page = Page::new();
    let accepted = |init: IntersectionObserverInit| {
        IntersectionObserver::new(&page.document, init, |_, _| {})
            .map(|observer| observer.thresholds().to_vec())
            .ok()
    };
    let mut differences = Vec::new();
    let margins = oracle["margin_texts"].as_array().unwrap();
    for (index, margin) in margins.iter().enumerate() {
        let margin = text(margin).to_owned();
        let root = accepted(IntersectionObserverInit {
            root_margin: margin.clone(),
            ..Default::default()
        });
        let scroll = accepted(IntersectionObserverInit {
            scroll_margin: margin.clone(),
            ..Default::default()
        });
        for (own, key) in [(root, "margins"), (scroll, "scroll_margins")] {
            let recorded = &results[key][index];
            if own.is_some() != recorded["error"].is_null() {
                differences.push(format!("{key} {margin:?}: Chrome {recorded}"));
            }
        }
    }
    for (list, recorded) in oracle["threshold_lists"]
        .as_array()
        .unwrap()
        .iter()
        .zip(results["thresholds"].as_array().unwrap())
    {
        let own = accepted(IntersectionObserverInit {
            thresholds: thresholds(list),
            ..Default::default()
        });
        let recorded = recorded["error"]
            .is_null()
            .then(|| thresholds(&recorded["thresholds"]));
        if own != recorded {
            differences.push(format!(
                "thresholds {list}: Chrome {recorded:?}, Div {own:?}"
            ));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// The scroll events of one recorded case, with the frames between them.
fn scroll_log(style: &Value, steps: &Value, smooth: bool) -> Vec<Value> {
    let page = Page::new();
    let tree = serde_json::json!([
        ["box", style, [["tall", "height:900px", []]]],
        ["other", style, [["tall2", "height:900px", []]]],
        ["page", "height:2000px", []]
    ]);
    page.build(&tree, &page.document.body());
    page.settle(2);
    let log: Rc<RefCell<Vec<Value>>> = Rc::default();
    let next: Rc<RefCell<Vec<(String, Element, f64, f64)>>> = Rc::default();
    let page_scroller = page.document.document_element();
    for event_type in ["scroll", "scrollend"] {
        let (log, next, page_scroller) = (log.clone(), next.clone(), page_scroller.clone());
        page.document
            .on_with(
                event_type,
                ListenerOptions {
                    capture: true,
                    ..Default::default()
                },
                move |event: &Event| {
                    let target = event.target().unwrap();
                    // The page's own events have the document as their target.
                    let id = target.get_attribute("id").unwrap();
                    let scroller = if id.is_some() {
                        &target
                    } else {
                        &page_scroller
                    };
                    let top = scroller.scroll_top().unwrap();
                    log.borrow_mut().push(serde_json::json!([
                        event.event_type,
                        id.unwrap_or_default(),
                        event.bubbles(),
                        event.cancelable(),
                        "Event",
                        top,
                    ]));
                    let waiting = {
                        let mut next = next.borrow_mut();
                        let index = next.iter().position(|(kind, ..)| *kind == event.event_type);
                        index.map(|index| next.remove(index))
                    };
                    if let Some((_, element, left, top)) = waiting {
                        element.scroll_to(left, top).unwrap();
                    }
                },
            )
            .unwrap();
    }
    fn count(document: Document, log: Rc<RefCell<Vec<Value>>>) {
        let again = document.clone();
        document.request_animation_frame(move |_| {
            log.borrow_mut().push(serde_json::json!(["frame"]));
            count(again, log);
        });
    }
    count(page.document.clone(), log.clone());
    for step in steps.as_array().unwrap() {
        let kind = text(&step[0]);
        if kind == "settle" {
            page.settle(10);
            log.borrow_mut().clear();
            continue;
        }
        let target = page.find(text(&step[1]));
        match kind {
            "remove" => target.remove().unwrap(),
            "style" => target.set_attribute("style", text(&step[2])).unwrap(),
            "shrink" => page
                .find("tall")
                .set_attribute("style", "height:150px")
                .unwrap(),
            _ => {
                let (left, top) = (number(&step[2]), number(&step[3]));
                if let Some(event_type) = kind.strip_prefix("on_") {
                    next.borrow_mut()
                        .push((event_type.to_owned(), target, left, top));
                } else {
                    let behavior = if kind == "smooth" {
                        ScrollToBehavior::Smooth
                    } else {
                        ScrollToBehavior::Instant
                    };
                    target.scroll_to_with(left, top, behavior).unwrap();
                }
            }
        }
    }
    page.settle(60);
    let mut log = log.take();
    let is_frame = |entry: &Value| entry[0] == "frame";
    if smooth {
        log.retain(|entry| !is_frame(entry));
        for entry in &mut log {
            entry.as_array_mut().unwrap().truncate(5);
        }
        log.dedup();
    }
    let start = log.iter().position(|entry| !is_frame(entry));
    let end = log.iter().rposition(|entry| !is_frame(entry));
    match (start, end) {
        (Some(start), Some(end)) => log[start..=end].to_vec(),
        _ => Vec::new(),
    }
}

/// Numbers compare by value: a recorded offset is an integer.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
        }
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        _ => a == b,
    }
}

#[test]
fn a_scroll_ends_with_the_events_of_chrome() {
    let oracle = oracle();
    let mut differences = Vec::new();
    for (name, steps) in oracle["scroll_steps"].as_object().unwrap() {
        let recorded = &oracle["chromium_results"]["scroll_ends"][name];
        let own = Value::Array(scroll_log(
            &oracle["scroll_box"],
            steps,
            name.starts_with("smooth"),
        ));
        if !same(&own, recorded) {
            differences.push(format!("{name}:\n  Chrome {recorded}\n  Div    {own}"));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

/// The tree of the capture's `SELECTOR_TREE`.
fn selector_page() -> Page {
    let page = Page::new();
    let add = |parent: &Element, tag: &str, attributes: &[(&str, &str)], content: &str| {
        let element = Element::create(&page.document, tag).unwrap();
        for (name, value) in attributes {
            element.set_attribute(name, value).unwrap();
        }
        if !content.is_empty() {
            element.append_text_node(content).unwrap();
        }
        parent.append_child(&element).unwrap();
        element
    };
    let main = add(
        &page.document.body(),
        "main",
        &[("id", "main"), ("class", "page")],
        "",
    );
    let list = add(&main, "ul", &[("id", "list")], "");
    let one = add(&list, "li", &[("id", "one"), ("class", "row")], "");
    let deep = add(&one, "span", &[("id", "deep")], "");
    add(&deep, "b", &[("id", "bold")], "x");
    let two = add(
        &list,
        "li",
        &[("id", "two"), ("class", "row on"), ("data-row", "2")],
        "",
    );
    add(&two, "input", &[("id", "field"), ("disabled", "")], "");
    add(&list, "li", &[("id", "three"), ("lang", "de")], ":scope");
    add(&main, "p", &[("id", "last"), ("title", "a, b")], "y");
    page
}

#[test]
fn selectors_find_what_they_find_in_chrome() {
    let oracle = oracle();
    let input = &oracle["selector_input"];
    let results = &oracle["chromium_results"]["selectors"];
    let page = selector_page();
    let id = |element: &Element| element.get_attribute("id").unwrap().unwrap();
    let mut differences = Vec::new();
    let mut check = |kind: &str, run: &dyn Fn(&str, &str) -> Option<Value>| {
        let questions = input[kind].as_array().unwrap();
        for (question, recorded) in questions.iter().zip(results[kind].as_array().unwrap()) {
            // Chrome throws a `SyntaxError` where Div returns an error.
            let expected = recorded["error"].is_null().then(|| recorded.clone());
            let own = run(text(&question[0]), text(&question[1]));
            if own != expected {
                differences.push(format!("{kind} {question}: Chrome {recorded}, Div {own:?}"));
            }
        }
    };
    check("queries", &|from, selectors| {
        let (first, all) = if from.is_empty() {
            (
                page.document.query_selector(selectors),
                page.document.query_selector_all(selectors),
            )
        } else {
            let from = page.find(from);
            (
                from.query_selector(selectors),
                from.query_selector_all(selectors),
            )
        };
        let all = all.ok()?;
        let same = match (first.unwrap(), all.first()) {
            (Some(first), Some(all)) => first.is_same_node(all).unwrap(),
            (first, all) => first.is_none() && all.is_none(),
        };
        assert!(same, "{selectors}");
        // The page's own elements have no id; the capture leaves them out.
        let ids = all
            .iter()
            .filter_map(|found| found.get_attribute("id").unwrap());
        Some(ids.collect())
    });
    check("matches", &|from, selectors| {
        page.find(from).matches(selectors).ok().map(Value::from)
    });
    check("closest", &|from, selectors| {
        let found = page.find(from).closest(selectors).ok()?;
        Some(found.as_ref().map(id).into())
    });
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[test]
fn a_custom_event_carries_its_data() {
    #[derive(Debug, PartialEq)]
    struct Picked {
        color: u32,
    }
    let recorded = &oracle()["chromium_results"]["custom_event"];
    assert_eq!(recorded["seen"][0][0], "picked");
    assert_eq!(recorded["seen"][0][1], true);
    assert_eq!(recorded["without"], Value::Null);

    let page = Page::new();
    let child = Element::create(&page.document, "div").unwrap();
    page.document
        .document_element()
        .append_child(&child)
        .unwrap();
    let seen: Rc<Cell<usize>> = Rc::default();
    let count = seen.clone();
    page.document
        .document_element()
        .on("picked", move |event: &Event| {
            assert_eq!(event.detail(), Some(&Picked { color: 7 }));
            assert_eq!(event.detail::<u32>(), None);
            count.set(count.get() + 1);
        })
        .unwrap();
    let event = Event::new("picked", true, false).with_detail(Picked { color: 7 });
    let allowed = page.document.dispatch_event(&child, &event).unwrap();
    assert_eq!(Value::from(allowed), recorded["allowed"]);
    assert_eq!(seen.get(), 1);
    assert_eq!(Event::new("picked", true, false).detail::<Picked>(), None);
}

#[test]
fn nothing_is_measured_or_reported_while_nothing_moves() {
    let page = Page::new();
    let target = Element::create(&page.document, "div").unwrap();
    target.set_attribute("style", "height:50px").unwrap();
    page.document
        .document_element()
        .append_child(&target)
        .unwrap();
    let calls: Rc<Cell<usize>> = Rc::default();
    let count = calls.clone();
    let observer = IntersectionObserver::new(
        &page.document,
        IntersectionObserverInit::default(),
        move |_, _| count.set(count.get() + 1),
    )
    .unwrap();
    observer.observe(&target);
    observer.observe(&target);
    assert!(page.document.has_pending_intersection_observations());
    page.settle(1);
    // The callback waits for the event turn after the frame.
    assert!(!page.document.has_pending_intersection_observations());
    assert_eq!(calls.get(), 0);
    assert!(page.document.has_pending_events().unwrap());
    page.document.dispatch_pending_events().unwrap();
    assert_eq!(calls.get(), 1);
    assert!(!page.document.has_pending_events().unwrap());
    page.settle(3);
    assert_eq!(calls.get(), 1);

    // A dropped observer reports nothing more.
    drop(observer);
    target.set_attribute("style", "display:none").unwrap();
    page.settle(3);
    assert_eq!(calls.get(), 1);
}
