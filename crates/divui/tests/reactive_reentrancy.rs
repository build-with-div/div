//! User code may do anything to the reactive runtime from inside it: from an
//! effect, a memo, a cleanup, an `update` closure, and the `Clone`,
//! `PartialEq` and `Drop` of a value. These tests cover each of them, panics,
//! effects that trigger themselves, and how often memos and effects run
//! (RFC 0003, "Reactive ownership and re-entrancy").

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use div::prelude::*;

fn log() -> (Rc<RefCell<Vec<String>>>, impl Fn(&str) + Clone + 'static) {
    let log = Rc::new(RefCell::new(Vec::new()));
    let sink = log.clone();
    (log, move |entry: &str| {
        sink.borrow_mut().push(entry.to_owned())
    })
}

// ── User code in every place the runtime calls it ──────────────────

#[test]
fn a_cleanup_creates_and_disposes_scopes() {
    let (seen, log) = log();
    let other = create_scope(|| {
        let log = log.clone();
        on_cleanup(move || log("other"));
    });
    let scope = create_scope(|| {
        let log = log.clone();
        on_cleanup(move || {
            dispose_scope(other);
            let inner = create_scope(|| {
                let log = log.clone();
                on_cleanup(move || log("inner"));
            });
            dispose_scope(inner);
            log("outer");
        });
    });
    dispose_scope(scope);
    assert_eq!(*seen.borrow(), ["other", "inner", "outer"]);
}

#[test]
fn a_cleanup_that_disposes_its_own_scope_runs_once() {
    let runs = Rc::new(Cell::new(0));
    let id = Rc::new(Cell::new(None));
    let scope = create_scope(|| {
        for _ in 0..3 {
            let (runs, id) = (runs.clone(), id.clone());
            on_cleanup(move || {
                runs.set(runs.get() + 1);
                dispose_scope(id.get().unwrap());
            });
        }
    });
    id.set(Some(scope));
    dispose_scope(scope);
    dispose_scope(scope);
    assert_eq!(runs.get(), 3);
}

#[test]
fn no_effect_of_a_disposed_scope_runs_for_a_write_in_its_cleanups() {
    let runs = Rc::new(Cell::new(0));
    let count = runs.clone();
    let scope = create_scope(|| {
        let signal = create_signal(0);
        create_effect(move || {
            signal.get();
            count.set(count.get() + 1);
        });
        create_scope(|| on_cleanup(move || signal.set(1)));
    });
    dispose_scope(scope);
    assert_eq!(runs.get(), 1);
}

#[test]
fn an_update_closure_uses_other_signals() {
    let price = create_signal(3);
    let total = create_signal(4);
    let writes = create_signal(0);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = seen.clone();
    // Reads `total`, so it has to wait until `total` has its value back.
    create_effect(move || {
        writes.get();
        sink.borrow_mut().push(total.get());
    });
    total.update(|total| {
        *total += price.get();
        writes.update(|writes| *writes += 1);
        create_scope(|| drop(create_signal(0)));
    });
    assert_eq!(*seen.borrow(), [4, 7]);
}

// ── Effects that end themselves ────────────────────────────────────

#[test]
fn an_effect_hides_the_show_branch_it_is_in() {
    let mut app =
        HeadlessApp::new(ViewportMetrics::from_logical_size(64.0, 64.0, 1.0).unwrap()).unwrap();
    let shown = create_signal(true);
    let trigger = create_signal(false);
    let ends = Rc::new(Cell::new(0));
    let count = ends.clone();
    app.mount(move || {
        Show(
            move || shown.get(),
            || view! { <i id="off" /> },
            move || {
                let count = count.clone();
                let text = String::from("still here");
                create_effect(move || {
                    if trigger.get() {
                        shown.set(false);
                        assert_eq!(text, "still here");
                        count.set(count.get() + 1);
                    }
                });
                view! { <i id="on" /> }
            },
        )
    })
    .unwrap();
    assert!(app.document().element_by_id("on").unwrap().is_some());
    trigger.set(true);
    assert_eq!(ends.get(), 1);
    assert!(app.document().element_by_id("on").unwrap().is_none());
    assert!(app.document().element_by_id("off").unwrap().is_some());
}
