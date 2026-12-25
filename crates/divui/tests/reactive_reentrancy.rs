//! User code may do anything to the reactive runtime from inside it: from an
//! effect, a memo, a cleanup, an `update` closure, and the `Clone`,
//! `PartialEq` and `Drop` of a value. These tests cover each of them, panics,
//! effects that trigger themselves, and how often memos and effects run
//! (RFC 0003, "Reactive ownership and re-entrancy").

use std::cell::Cell;
use std::rc::Rc;

use div::prelude::*;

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
