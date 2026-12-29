//! `IntersectionObserver`'s life cycle, by the Intersection Observer
//! specification: section 2.2 for the observer's methods and section 3.2 for
//! when reports are queued and delivered. What it measures is compared with
//! Chromium in `observer_events_oracle.rs`.

use div::prelude::*;
use div::testing::TestApp;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

struct Page {
    document: Document,
    time: Cell<f64>,
}

type Log = Rc<RefCell<Vec<String>>>;

impl Page {
    fn new() -> Self {
        Self {
            document: Document::new(400, 300).unwrap(),
            time: Cell::new(0.0),
        }
    }

    fn add(&self, id: &str, style: &str) -> Element {
        let element = Element::create(&self.document, "div").unwrap();
        element.set_attribute("id", id).unwrap();
        element.set_attribute("style", style).unwrap();
        self.document.body().append_child(&element).unwrap();
        element
    }

    fn frame(&self) {
        self.time.set(self.time.get() + 16.0);
        self.document.begin_frame(self.time.get()).unwrap();
    }

    /// A frame and the event turn that follows it.
    fn turn(&self) {
        self.frame();
        self.document.dispatch_pending_events().unwrap();
    }

    /// An observer that logs `name:` and `id+` or `id-` for each entry.
    fn observer(&self, name: &'static str, log: &Log) -> IntersectionObserver {
        let log = log.clone();
        IntersectionObserver::new(
            &self.document,
            IntersectionObserverInit::default(),
            move |entries, _| {
                log.borrow_mut()
                    .push(format!("{name}:{}", summary(entries)))
            },
        )
        .unwrap()
    }
}

fn summary(entries: &[IntersectionObserverEntry]) -> String {
    let word = |entry: &IntersectionObserverEntry| {
        let id = entry.target.get_attribute("id").unwrap().unwrap();
        let sign = if entry.is_intersecting { '+' } else { '-' };
        format!("{id}{sign}")
    };
    entries.iter().map(word).collect::<Vec<_>>().join(" ")
}

#[test]
fn observers_report_in_their_order_and_each_on_its_own() {
    let page = Page::new();
    let seen = page.add("seen", "height:50px");
    let below = page.add("below", "height:50px;margin-top:900px");
    let log = Log::default();
    let first = page.observer("first", &log);
    let second = page.observer("second", &log);
    second.observe(&below);
    first.observe(&below);
    first.observe(&seen);
    page.turn();
    assert_eq!(log.take(), ["first:below- seen+", "second:below-"]);

    page.document
        .document_element()
        .scroll_to(0.0, 900.0)
        .unwrap();
    page.turn();
    assert_eq!(log.take(), ["first:below+ seen-", "second:below+"]);

    // Observing the same target again is not a new observation, but
    // observing it after `unobserve` is.
    first.observe(&seen);
    page.turn();
    assert!(log.take().is_empty());
    first.unobserve(&seen);
    first.observe(&seen);
    page.turn();
    assert_eq!(log.take(), ["first:seen-"]);
}

/// The observers are measured together, so each must get its own answers.
#[test]
fn observers_with_other_roots_and_margins_get_their_own_answers() {
    let page = Page::new();
    let port = page.add("port", "height:100px;overflow:hidden");
    let rows = [10.0, 110.0, 310.0].map(|top| {
        let row = page.add("row", "");
        row.set_attribute("id", &format!("at{top}")).unwrap();
        row.set_attribute(
            "style",
            &format!("position:absolute;height:10px;width:10px;top:{top}px"),
        )
        .unwrap();
        row
    });
    port.set_attribute("style", "height:100px;overflow:hidden;position:relative")
        .unwrap();
    for row in &rows {
        port.append_child(row).unwrap();
    }
    let log = Log::default();
    let watch = |name: &'static str, root_margin: &str, targets: &[Element]| {
        let log = log.clone();
        let observer = IntersectionObserver::new(
            &page.document,
            IntersectionObserverInit {
                root: Some(port.clone()),
                root_margin: root_margin.into(),
                ..Default::default()
            },
            move |entries, _| {
                log.borrow_mut()
                    .push(format!("{name}:{}", summary(entries)))
            },
        )
        .unwrap();
        for target in targets {
            observer.observe(target);
        }
        observer
    };
    let _tight = watch("tight", "", &rows);
    let _idle = watch("idle", "", &[]);
    let _wide = watch("wide", "50px", &rows[1..]);
    let _widest = watch("widest", "500px", &rows[2..]);
    page.turn();
    assert_eq!(
        log.take(),
        [
            "tight:at10+ at110- at310-",
            "wide:at110+ at310-",
            "widest:at310+"
        ]
    );
}

#[test]
fn waiting_reports_are_taken_or_still_delivered() {
    let page = Page::new();
    let target = page.add("target", "height:50px");
    let log = Log::default();
    let observer = page.observer("observer", &log);
    observer.observe(&target);
    page.frame();
    assert_eq!(summary(&observer.take_records()), "target+");
    assert!(observer.take_records().is_empty());
    page.document.dispatch_pending_events().unwrap();
    assert!(log.take().is_empty());

    // `disconnect` ends the observations, not the reports that wait.
    target.set_attribute("style", "display:none").unwrap();
    page.frame();
    observer.disconnect();
    page.document.dispatch_pending_events().unwrap();
    assert_eq!(log.take(), ["observer:target-"]);
    target.set_attribute("style", "height:50px").unwrap();
    page.turn();
    assert!(log.take().is_empty());
}

#[test]
fn an_entry_has_the_time_of_its_frame() {
    let page = Page::new();
    let target = page.add("target", "height:50px");
    let observer = page.observer("observer", &Log::default());
    observer.observe(&target);
    page.frame();
    assert_eq!(observer.take_records()[0].time, page.time.get());
}

#[test]
fn a_callback_may_use_its_observer_and_change_the_page() {
    let page = Page::new();
    let image = page.add("image", "height:50px");
    let calls: Rc<Cell<usize>> = Rc::default();
    let count = calls.clone();
    let observer = IntersectionObserver::new(
        &page.document,
        IntersectionObserverInit::default(),
        move |entries, observer| {
            count.set(count.get() + 1);
            for entry in entries {
                // As a picture that loads once it shows.
                observer.unobserve(&entry.target);
                entry.target.set_attribute("data-loaded", "").unwrap();
                entry.target.set_attribute("style", "display:none").unwrap();
            }
        },
    )
    .unwrap();
    observer.observe(&image);
    for _ in 0..3 {
        page.turn();
    }
    assert_eq!(calls.get(), 1);
    assert_eq!(
        image.get_attribute("data-loaded").unwrap().as_deref(),
        Some("")
    );
}

#[test]
fn a_removed_target_and_a_removed_root_do_no_harm() {
    let page = Page::new();
    let target = page.add("target", "height:50px");
    let other = page.add("other", "height:50px");
    let log = Log::default();
    let observer = page.observer("observer", &log);
    observer.observe(&target);
    observer.observe(&other);
    page.turn();
    assert_eq!(log.take(), ["observer:target+ other+"]);
    target.remove().unwrap();
    other.detach().unwrap();
    page.turn();
    assert_eq!(log.take(), ["observer:other-"]);

    let root = page.add("root", "height:50px;overflow:hidden");
    let inner = page.add("inner", "height:20px");
    root.append_child(&inner).unwrap();
    let sizes: Rc<RefCell<Vec<bool>>> = Rc::default();
    let seen = sizes.clone();
    let observer = IntersectionObserver::new(
        &page.document,
        IntersectionObserverInit {
            root: Some(root.clone()),
            ..Default::default()
        },
        move |entries, _| {
            seen.borrow_mut()
                .extend(entries.iter().map(|entry| entry.is_intersecting));
        },
    )
    .unwrap();
    observer.observe(&inner);
    page.turn();
    inner.detach().unwrap();
    root.remove().unwrap();
    page.document.body().append_child(&inner).unwrap();
    page.turn();
    assert_eq!(sizes.take(), [true, false]);
}

#[test]
fn a_root_of_another_document_is_refused() {
    let (page, other) = (Page::new(), Page::new());
    let root = other.add("root", "height:50px");
    let init = IntersectionObserverInit {
        root: Some(root),
        ..Default::default()
    };
    assert!(IntersectionObserver::new(&page.document, init, |_, _| {}).is_err());
}

/// An app as in the guide: a list that loads more when its end comes near.
#[test]
fn a_list_loads_more_when_its_end_comes_near() {
    let rows = create_signal(4);
    let mut app = TestApp::new(LogicalSize::new(400.0, 300.0)).mount(move || {
        let observer = IntersectionObserver::new(
            &current_document(),
            IntersectionObserverInit {
                root_margin: "100px".into(),
                ..Default::default()
            },
            move |entries, _| {
                if entries.iter().any(|entry| entry.is_intersecting) {
                    rows.update(|rows| *rows += 8);
                }
            },
        )
        .unwrap();
        let watched = observer.clone();
        on_cleanup(move || observer.disconnect());
        view! {
            <main>
                {For(
                    move || (0..rows.get()).collect::<Vec<_>>(),
                    |row| *row,
                    |_| view! { <p style="height:50px;margin:0"></p> },
                )}
                <div ref={move |end: &Element| watched.observe(end)} style="height:1px"></div>
            </main>
        }
    });
    let count = |app: &TestApp| app.document().query_selector_all("main p").unwrap().len();
    let turns = |app: &mut TestApp| {
        for _ in 0..4 {
            app.advance_frame(16.0);
            app.run_until_idle();
        }
    };
    assert_eq!(count(&app), 4);
    // The end is 200 px down, inside the 300 px of the window and the margin.
    turns(&mut app);
    assert_eq!(count(&app), 12);
    // Now it is 600 px down: 350 px of scrolling bring it to 250 px.
    app.document()
        .document_element()
        .scroll_to(0.0, 350.0)
        .unwrap();
    turns(&mut app);
    assert_eq!(count(&app), 20);
}
