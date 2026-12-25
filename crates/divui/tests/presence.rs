//! `PresenceFor`, `PresenceShow` and `use_presence`: a removed child stays
//! mounted, with its state, until its holds are released.

use std::cell::RefCell;
use std::rc::Rc;

use div::prelude::*;
use div::{use_presence, PresenceFor, PresenceHold, PresenceMode, PresenceShow};

type Holds = Rc<RefCell<Vec<(u32, PresenceHold)>>>;

fn headless() -> HeadlessApp {
    HeadlessApp::new(ViewportMetrics::from_logical_size(64.0, 64.0, 1.0).unwrap()).unwrap()
}

fn text(app: &HeadlessApp) -> String {
    app.document().body().text_content().unwrap()
}

/// Release the hold of the child `key`.
fn release(holds: &Holds, key: u32) {
    let at = holds.borrow().iter().position(|(held, _)| *held == key);
    let (_, hold) = holds.borrow_mut().remove(at.expect("a held child"));
    hold.release();
}

/// A list of numbers whose children hold themselves and show whether they
/// are present.
fn mount(items: Signal<Vec<u32>>, mode: PresenceMode) -> (HeadlessApp, Holds) {
    let mut app = headless();
    let holds = Holds::default();
    let kept = holds.clone();
    app.mount(move || {
        PresenceFor(
            move || items.get(),
            |item| *item,
            move |item| {
                let presence = use_presence().expect("inside a presence");
                kept.borrow_mut().push((item, presence.hold()));
                view! { <p>{item}{if presence.is_present() { " " } else { "- " }}</p> }
            },
            mode,
        )
    })
    .unwrap();
    (app, holds)
}

#[test]
fn a_removed_child_stays_in_place_until_it_is_released() {
    let items = create_signal(vec![1, 2, 3]);
    let (app, holds) = mount(items, PresenceMode::Sync);
    assert_eq!(text(&app), "1 2 3 ");
    items.set(vec![3, 1, 4]);
    assert_eq!(text(&app), "3 1 2- 4 ");
    release(&holds, 2);
    assert_eq!(text(&app), "3 1 4 ");
}

#[test]
fn a_child_that_comes_back_is_the_same_child_and_can_leave_again() {
    let items = create_signal(vec![1, 2]);
    let (app, holds) = mount(items, PresenceMode::Sync);
    items.set(vec![2]);
    items.set(vec![1, 2]);
    assert_eq!(text(&app), "1 2 ");
    assert_eq!(holds.borrow().len(), 2, "no child was built again");
    items.set(vec![2]);
    assert_eq!(text(&app), "1- 2 ");
    release(&holds, 1);
    assert_eq!(text(&app), "2 ");
}

#[test]
fn wait_builds_the_next_child_when_the_last_one_is_gone() {
    let items = create_signal(vec![1]);
    let (app, holds) = mount(items, PresenceMode::Wait);
    items.set(vec![2]);
    assert_eq!(text(&app), "1- ");
    release(&holds, 1);
    assert_eq!(text(&app), "2 ");
}

#[test]
fn a_child_without_a_hold_goes_at_once_and_frees_its_state() {
    let shown = create_signal(true);
    let cleaned = create_signal(false);
    let mut app = headless();
    app.mount(move || {
        PresenceShow(
            move || shown.get(),
            move || {
                on_cleanup(move || cleaned.set(true));
                view! { <p>"here"</p> }
            },
        )
    })
    .unwrap();
    assert_eq!(text(&app), "here");
    shown.set(false);
    assert_eq!(text(&app), "");
    assert!(cleaned.get());
    assert!(use_presence().is_none());
}
