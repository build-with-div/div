//! `animation-timeline`, `animation-range`, `scroll-timeline`,
//! `view-timeline` and `timeline-scope` in style sheets. The expected values
//! are the progress that CSS Scroll-driven Animations 1 defines: the scroll
//! offset's place between the start and the end of the range.

use std::cell::Cell;
use std::collections::HashMap;

use div::prelude::*;
use div::stylesheet;
use div::typed_style::stylesheet::StyleSheet;

struct Page {
    document: Document,
    elements: HashMap<String, Element>,
    time: Cell<f64>,
}

/// `(id, parent)`, each parent before its children.
fn page(sheet: &StyleSheet, nodes: &[(&str, &str)]) -> Page {
    let document = Document::new(400, 400).unwrap();
    let body = document.body();
    body.set_attribute("style", "margin: 0px").unwrap();
    let mut elements = HashMap::from([(String::new(), body)]);
    for (id, parent) in nodes {
        let element = Element::create(&document, "div").unwrap();
        element.set_attribute("id", id).unwrap();
        elements[*parent].append_child(&element).unwrap();
        elements.insert((*id).to_owned(), element);
    }
    document.adopt_stylesheet(sheet).unwrap();
    let page = Page {
        document,
        elements,
        time: Cell::new(0.0),
    };
    page.frame(0.0);
    page
}

impl Page {
    fn frame(&self, time: f64) {
        self.time.set(time);
        self.document.begin_frame(time).unwrap();
    }

    fn style(&self) -> div::ComputedStyle {
        self.elements["t"].computed_style().unwrap()
    }

    fn width(&self) -> f32 {
        self.style().width.value()
    }
}

/// The widths of `#t` after scrolling `#s` to each offset.
fn widths(page: &Page, offsets: &[f64]) -> Vec<f32> {
    offsets
        .iter()
        .map(|offset| {
            page.elements["s"].scroll_to(0.0, *offset).unwrap();
            page.frame(page.time.get());
            page.width()
        })
        .collect()
}

const IN_SCROLLER: &[(&str, &str)] = &[("s", ""), ("t", "s"), ("tall", "s")];

stylesheet!(nearest {
    @keyframes grow { from { width: 0px } to { width: 100px } }
    #s { height: 100px; overflow: hidden }
    #tall { height: 290px }
    #t { height: 10px; animation: grow linear; animation-timeline: scroll() }
});

#[test]
fn a_scroll_timeline_follows_the_nearest_scroll_container() {
    let page = page(&nearest::SHEET, IN_SCROLLER);
    assert_eq!(widths(&page, &[0.0, 50.0, 150.0]), [0.0, 25.0, 75.0]);
    // Only scrolling moves it: no frames are asked for.
    assert!(!page.document.is_animating().unwrap());
    page.frame(60_000.0);
    assert_eq!(page.width(), 75.0);
}

stylesheet!(ranged {
    @keyframes grow { from { width: 0px } to { width: 100px } }
    #s { height: 100px; overflow: hidden }
    #tall { height: 290px }
    #t {
        height: 10px;
        animation: grow linear both;
        animation-timeline: scroll(y nearest);
        animation-range: 25% 9.375rem;
    }
});

#[test]
fn a_range_cuts_the_timeline_and_reads_relative_units() {
    let page = page(&ranged::SHEET, IN_SCROLLER);
    // From 50 to 150 of 200 pixels.
    assert_eq!(
        widths(&page, &[0.0, 50.0, 75.0, 150.0, 200.0]),
        [0.0, 0.0, 25.0, 100.0, 100.0]
    );
}

stylesheet!(viewed {
    @keyframes grow { from { width: 0px } to { width: 100px } }
    #s { height: 100px; overflow: hidden }
    #above { height: 200px }
    #t { height: 50px; animation: grow linear both; animation-timeline: view() }
    #below { height: 300px }
    #t.entry { animation-range: entry }
    #t.contain { animation-range: contain 0% contain 100% }
    #t.inset { animation-timeline: view(20px 30px) }
});

#[test]
fn a_view_timeline_follows_the_element_through_its_ranges() {
    let nodes = [("s", ""), ("above", "s"), ("t", "s"), ("below", "s")];
    let page = page(&viewed::SHEET, &nodes);
    // It comes in at 200 - 100 and is out at 250.
    assert_eq!(widths(&page, &[100.0, 175.0, 250.0]), [0.0, 50.0, 100.0]);
    let element = &page.elements["t"];
    element.set_class("entry").unwrap();
    assert_eq!(widths(&page, &[100.0, 125.0, 150.0]), [0.0, 50.0, 100.0]);
    element.set_class("contain").unwrap();
    assert_eq!(widths(&page, &[150.0, 175.0, 200.0]), [0.0, 50.0, 100.0]);
    // The view is 20 pixels shorter at its start and 30 at its end.
    element.set_class("inset").unwrap();
    assert_eq!(widths(&page, &[130.0, 180.0, 230.0]), [0.0, 50.0, 100.0]);
}

stylesheet!(named {
    @keyframes grow { from { width: 0px } to { width: 100px } }
    #s { height: 100px; overflow: hidden; scroll-timeline: --page }
    #tall { height: 300px }
    #t { height: 10px; animation: grow linear both; animation-timeline: --page }
    #scope { timeline-scope: --page }
});

#[test]
fn a_name_reaches_descendants_and_through_a_scope() {
    let inside = [("s", ""), ("tall", "s"), ("t", "tall")];
    assert_eq!(
        widths(&page(&named::SHEET, &inside), &[0.0, 100.0]),
        [0.0, 50.0]
    );
    // Outside the scroll container the name says nothing without a scope,
    // and an animation without a timeline has no effect.
    let outside = [("scope", ""), ("s", "scope"), ("tall", "s"), ("t", "scope")];
    assert_eq!(
        widths(&page(&named::SHEET, &outside), &[0.0, 100.0]),
        [0.0, 50.0]
    );
    let unscoped = [("s", ""), ("tall", "s"), ("t", "")];
    let page = page(&named::SHEET, &unscoped);
    let auto = page.style().width;
    assert!(auto.is_auto());
}

stylesheet!(switched {
    @keyframes grow { from { width: 0px } to { width: 100px } }
    #s { height: 100px; overflow: hidden }
    #tall { height: 290px }
    #t { height: 10px; animation: grow 1s linear both; animation-timeline: scroll() }
    #t.time { animation-timeline: auto }
    #t.none { animation-timeline: none }
    #t.paused { animation-play-state: paused }
    #t.delayed { animation-delay: 1s }
    #t.reset { animation: grow 1s linear both }
});

#[test]
fn an_animation_changes_between_time_and_scrolling() {
    let page = page(&switched::SHEET, IN_SCROLLER);
    let element = &page.elements["t"];
    assert_eq!(widths(&page, &[50.0]), [25.0]);
    // Back on time, it goes on from its progress.
    element.set_class("time").unwrap();
    page.frame(0.0);
    assert_eq!(page.width(), 25.0);
    assert!(page.document.is_animating().unwrap());
    page.frame(500.0);
    assert_eq!(page.width(), 75.0);
    // Without a timeline it stands still.
    element.set_class("none").unwrap();
    page.frame(500.0);
    page.frame(600.0);
    assert_eq!(page.width(), 75.0);
    assert!(!page.document.is_animating().unwrap());
    // A pause holds the place.
    element.set_class("").unwrap();
    assert_eq!(widths(&page, &[50.0]), [25.0]);
    element.set_class("paused").unwrap();
    page.frame(500.0);
    assert_eq!(widths(&page, &[50.0, 150.0]), [25.0, 25.0]);
    // One second of delay and one of duration share the range.
    element.set_class("delayed").unwrap();
    assert_eq!(widths(&page, &[100.0, 150.0]), [0.0, 50.0]);
    // The shorthand resets the timeline.
    element.set_class("reset").unwrap();
    page.frame(500.0);
    assert!(page.document.is_animating().unwrap());
}
