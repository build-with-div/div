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
        create_effect(move || {
            let _ = nested.get();
        });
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
            create_scope(|| {
                let _ = create_memo(move || source.get());
            });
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

/// What a memo makes for one row of a list.
#[derive(Clone)]
struct Row {
    id: i32,
    selected: Signal<bool>,
}

impl PartialEq for Row {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

#[test]
fn what_a_memo_created_with_its_value_lives_as_long_as_the_value() {
    let source = create_signal(0);
    let log = Rc::new(RefCell::new(Vec::new()));
    let sink = log.clone();
    let scope_slot = Rc::new(Cell::new(None));
    let slot = scope_slot.clone();
    let scope = create_scope(|| {
        let row = create_memo(move || {
            let value = source.get();
            let sink = sink.clone();
            on_cleanup(move || sink.borrow_mut().push(value));
            assert!(value != 7, "seven");
            Row {
                id: value / 10,
                selected: create_signal(value == 0),
            }
        });
        slot.set(Some(row));
    });
    let row: Memo<Row> = scope_slot.get().unwrap();
    let counts = live_counts();

    // An equal result is not kept, and neither is what its run created.
    source.set(1);
    assert_eq!(*log.borrow(), [1]);
    assert!(row.get().selected.get());
    row.get().selected.set(false);
    // Nor what a run created that panicked.
    assert!(catch_unwind(AssertUnwindSafe(|| source.set(7))).is_err());
    source.set(2);
    assert_eq!(*log.borrow(), [1, 7, 2]);
    assert!(!row.get().selected.get());
    // A new value ends the old one's signals.
    let old = row.get();
    source.set(10);
    assert_eq!(*log.borrow(), [1, 7, 2, 0]);
    assert_eq!((row.get().id, row.get().selected.get()), (1, false));
    assert_eq!(old.selected.try_get(), None);

    for value in 11..1_000 {
        source.set(value);
        row.get().selected.get();
        assert_eq!(live_counts(), counts);
    }
    dispose_scope(scope);
    assert_eq!(
        log.borrow().len(),
        4 + 989 + 1,
        "each run is cleaned up once"
    );
    assert_eq!(log.borrow().last(), Some(&990));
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
        ("Signal::get:", line, &|| {
            let _ = signal.get();
        }),
        ("Signal::with:", line, &|| signal.with(|_| ())),
        ("Signal::get_untracked:", line, &|| {
            let _ = signal.get_untracked();
        }),
        ("Signal::with_untracked:", line, &|| {
            signal.with_untracked(|_| ())
        }),
        ("Signal::update:", line, &|| signal.update(|_| ())),
        ("Memo::get:", line + 1, &|| {
            let _ = memo.get();
        }),
        ("Memo::with:", line + 1, &|| memo.with(|_| ())),
        ("Memo::get_untracked:", line + 1, &|| {
            let _ = memo.get_untracked();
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

#[cfg(feature = "async")]
#[test]
fn a_resource_that_outlives_its_scope_is_reported_by_name() {
    let slot = Rc::new(Cell::new(None));
    let sink = slot.clone();
    let line = line!() + 2;
    let scope = create_scope(|| {
        sink.set(Some(div::create_resource(
            || 1,
            |value| async move { Ok::<i32, String>(value) },
        )));
    });
    dispose_scope(scope);
    let resource: div::Resource<i32, String> = slot.get().unwrap();
    resource.refetch();
    let attempts: [&dyn Fn(); 2] = [
        &|| {
            let _ = resource.get();
        },
        &|| {
            let _ = resource.loading();
        },
    ];
    for attempt in attempts {
        let panic = catch_unwind(AssertUnwindSafe(attempt)).expect_err("it is gone");
        let message = panic.downcast_ref::<String>().unwrap();
        assert!(
            message.contains(&format!("reactive_ownership.rs:{line}:")),
            "{message}"
        );
    }
}

#[test]
fn a_loop_in_a_view_names_the_line_of_the_view() {
    let mut app = app();
    let errors = Rc::new(RefCell::new(Vec::new()));
    let sink = errors.clone();
    app.document()
        .on_error(move |error| sink.borrow_mut().push(error.message.clone()));
    let next = |signal: Signal<u64>| {
        let value = signal.get();
        signal.set(value + 1);
        value
    };
    let line = line!() + 5;
    app.mount(move || {
        let counts = [0; 4].map(create_signal);
        let [show, each, child, text] = counts;
        view! { <div>
            {Show(move || next(show) > 0, || "", || "")}
            {For(move || vec![next(each)], |_| 0, |_| "")}
            {DynChild(move || next(child).to_string())}
            {next(text)}
        </div> }
    })
    .unwrap();
    let errors = errors.borrow();
    assert_eq!(errors.len(), 4, "{errors:?}");
    for (index, line) in [line, line + 1, line + 2].into_iter().enumerate() {
        assert!(
            errors[index].contains(&format!("reactive_ownership.rs:{line}:")),
            "{errors:?}"
        );
    }
    assert!(errors[3].contains("reactive_ownership.rs:"), "{errors:?}");
}
