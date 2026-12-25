//! Signals, memos, effects and scopes belong to the scope that created them
//! and are freed with it (RFC 0003, "Reactive ownership and re-entrancy").

use std::cell::{Cell, RefCell};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;

use div::prelude::*;
use div::runtime::live_counts;

fn app() -> HeadlessApp {
    HeadlessApp::new(ViewportMetrics::from_logical_size(64.0, 64.0, 1.0).unwrap()).unwrap()
}

/// A component with one of everything.
#[component]
fn Counter(start: i32) -> ViewNode {
    let count = create_signal(start);
    let doubled = create_memo(move || count.get() * 2);
    provide_context(count);
    create_effect(move || {
        let nested = create_signal(count.get());
        create_effect(move || drop(nested.get()));
        on_cleanup(move || nested.set(0));
    });
    on_cleanup(move || count.set(doubled.get()));
    view! { <p>{doubled.get()} <Label /></p> }
}

#[component]
fn Label() -> ViewNode {
    let count = expect_context::<Signal<i32>>();
    view! { <b>{count.get()}</b> }
}

#[test]
fn thousands_of_mounts_keep_the_slot_counts_flat() {
    let mut app = app();
    app.mount(|| view! { <div /> }).unwrap();
    let empty = live_counts();
    app.mount(|| view! { <Counter start=0 /> }).unwrap();
    let mounted = live_counts();
    assert!(mounted.0 >= empty.0 + 3 && mounted.1 > empty.1 && mounted.2 > empty.2);
    for start in 0..3_000 {
        app.mount(move || view! { <Counter start=start /> })
            .unwrap();
        assert_eq!(live_counts(), mounted);
    }
    app.mount(|| view! { <div /> }).unwrap();
    assert_eq!(live_counts(), empty);
}

#[test]
fn show_and_for_free_what_they_remove() {
    let mut app = app();
    let shown = create_signal(false);
    let items = create_signal(Vec::<i32>::new());
    app.mount(move || {
        view! {
            <div>
                {Show(move || shown.get(), || ViewNode::Empty, || view! { <Counter start=1 /> })}
                {For(
                    move || items.get(),
                    |item| *item,
                    |item| view! { <Counter start=item /> },
                )}
            </div>
        }
    })
    .unwrap();
    let empty = live_counts();
    for round in 0..500 {
        shown.set(true);
        items.set(vec![round, round + 1, round + 2]);
        items.set(vec![round + 2, round]);
        assert!(live_counts().0 > empty.0);
        shown.set(false);
        items.set(Vec::new());
        assert_eq!(live_counts(), empty);
    }
}

#[test]
fn a_row_for_keeps_its_state_when_the_list_changes() {
    let mut app = app();
    let items = create_signal(vec![1, 2]);
    let rows: Rc<RefCell<Vec<(i32, Signal<i32>)>>> = Rc::default();
    let made = rows.clone();
    app.mount(move || {
        For(
            move || items.get(),
            |item| *item,
            move |item| {
                let state = create_signal(item * 10);
                made.borrow_mut().push((item, state));
                view! { <i>{state.get()}</i> }
            },
        )
    })
    .unwrap();
    rows.borrow()[1].1.set(99);
    items.set(vec![3, 2]);
    let rows = rows.borrow();
    assert_eq!(rows.len(), 3, "row 2 was kept, not built again");
    assert_eq!(rows[0].1.try_get(), None, "row 1 is gone");
    assert_eq!(rows[1].1.get(), 99);
    assert_eq!(app.document().body().text_content().unwrap(), "3099");
}

#[test]
fn a_show_branch_lives_until_the_condition_changes() {
    let mut app = app();
    let level = create_signal(1);
    let builds = Rc::new(Cell::new(0));
    let state: Rc<Cell<Option<Signal<i32>>>> = Rc::default();
    let (count, slot) = (builds.clone(), state.clone());
    app.mount(move || {
        let (count, slot) = (count.clone(), slot.clone());
        Show(
            move || level.get() > 0,
            || ViewNode::Empty,
            move || {
                count.set(count.get() + 1);
                slot.set(Some(create_signal(5)));
                view! { <i /> }
            },
        )
    })
    .unwrap();
    // The effect in `Show` runs again; the branch and its signal stay.
    level.set(2);
    assert_eq!((builds.get(), state.get().unwrap().get()), (1, 5));
    level.set(0);
    assert_eq!(state.get().unwrap().try_get(), None);
}

#[test]
fn a_run_of_an_effect_owns_what_it_creates() {
    let source = create_signal(0);
    let log = Rc::new(RefCell::new(Vec::new()));
    let sink = log.clone();
    let inner_runs = Rc::new(Cell::new(0));
    let inner = inner_runs.clone();
    let scope = create_scope(|| {
        create_effect(move || {
            let value = source.get();
            sink.borrow_mut().push(format!("run {value}"));
            let sink = sink.clone();
            on_cleanup(move || sink.borrow_mut().push(format!("cleanup {value}")));
            let inner = inner.clone();
            create_effect(move || {
                source.get();
                inner.set(inner.get() + 1);
            });
            create_scope(|| drop(create_memo(move || source.get())));
        });
    });
    let first = live_counts();
    for value in 1..=1_000 {
        source.set(value);
        assert_eq!(live_counts(), first);
    }
    assert_eq!(inner_runs.get(), 1_001, "one inner effect at a time");
    assert_eq!(
        log.borrow()[..4],
        ["run 0", "cleanup 0", "run 1", "cleanup 1"]
    );
    dispose_scope(scope);
    assert_eq!(log.borrow().last().unwrap(), "cleanup 1000");
}

#[test]
fn a_cleanup_that_writes_what_the_effect_reads_does_not_loop() {
    let source = create_signal(0);
    let runs = Rc::new(Cell::new(0));
    let count = runs.clone();
    create_effect(move || {
        source.get();
        count.set(count.get() + 1);
        on_cleanup(move || source.set(0));
    });
    source.set(1);
    assert_eq!((runs.get(), source.get()), (2, 0));
}

#[test]
fn a_signal_that_outlives_its_scope_is_reported_by_name() {
    let slot = Rc::new(Cell::new(None));
    let sink = slot.clone();
    let line = line!() + 2;
    let scope = create_scope(|| {
        let signal = create_signal(1);
        sink.set(Some((signal, create_memo(move || signal.get()))));
    });
    dispose_scope(scope);
    let (signal, memo): (Signal<i32>, Memo<i32>) = slot.get().unwrap();
    // Take its slot, so a stale handle would find another value.
    let _other = create_signal(String::new());
    let attempts: [(&str, u32, &dyn Fn()); 8] = [
        ("Signal::get:", line, &|| drop(signal.get())),
        ("Signal::with:", line, &|| signal.with(|_| ())),
        ("Signal::get_untracked:", line, &|| {
            drop(signal.get_untracked())
        }),
        ("Signal::with_untracked:", line, &|| {
            signal.with_untracked(|_| ())
        }),
        ("Signal::update:", line, &|| signal.update(|_| ())),
        ("Memo::get:", line + 1, &|| drop(memo.get())),
        ("Memo::with:", line + 1, &|| memo.with(|_| ())),
        ("Memo::get_untracked:", line + 1, &|| {
            drop(memo.get_untracked())
        }),
    ];
    for (operation, line, attempt) in attempts {
        let panic = catch_unwind(AssertUnwindSafe(attempt)).expect_err(operation);
        let message = panic.downcast_ref::<String>().unwrap();
        assert!(message.starts_with(operation), "{message}");
        assert!(
            message.contains(&format!("reactive_ownership.rs:{line}:")),
            "{message}"
        );
        assert!(message.contains("is gone"), "{message}");
    }
    assert_eq!((signal.try_get(), memo.try_get()), (None, None));
    signal.set(2);
    assert_eq!(signal.try_get(), None);
}

#[test]
fn a_stale_scope_handle_does_not_dispose_a_later_scope() {
    let first = create_scope(|| ());
    dispose_scope(first);
    let cleaned = Rc::new(Cell::new(false));
    let flag = cleaned.clone();
    let second = create_scope(|| on_cleanup(move || flag.set(true)));
    dispose_scope(first);
    assert!(!cleaned.get());
    dispose_scope(second);
    assert!(cleaned.get());
}

#[cfg(feature = "async")]
#[test]
fn a_send_after_the_component_is_gone_does_nothing() {
    let mut app = app();
    let slot = Rc::new(Cell::new(None));
    let sink = slot.clone();
    let scope = create_scope(|| sink.set(Some(create_signal(1))));
    let signal: Signal<i32> = slot.get().unwrap();
    let sender = signal.sender();
    sender.send(2);
    app.run_ready_tasks().unwrap();
    assert_eq!(signal.get(), 2);
    sender.send(3);
    dispose_scope(scope);
    let other = create_signal(10);
    app.run_ready_tasks().unwrap();
    std::thread::spawn(move || sender.send(4)).join().unwrap();
    app.run_ready_tasks().unwrap();
    assert_eq!((signal.try_get(), other.get()), (None, 10));
}
