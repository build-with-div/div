//! User code may do anything to the reactive runtime from inside it: from an
//! effect, a memo, a cleanup, an `update` closure, and the `Clone`,
//! `PartialEq` and `Drop` of a value. These tests cover each of them, panics,
//! effects that trigger themselves, and how often memos and effects run
//! (RFC 0003, "Reactive ownership and re-entrancy").

use std::cell::{Cell, RefCell};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;

use div::prelude::*;

/// What a panicking closure said.
fn panic_message(f: impl FnOnce()) -> String {
    let panic = catch_unwind(AssertUnwindSafe(f)).expect_err("the closure panics");
    match panic.downcast::<String>() {
        Ok(message) => *message,
        Err(panic) => panic.downcast_ref::<&str>().unwrap().to_string(),
    }
}

fn log() -> (Rc<RefCell<Vec<String>>>, impl Fn(&str) + Clone + 'static) {
    let log = Rc::new(RefCell::new(Vec::new()));
    let sink = log.clone();
    (log, move |entry: &str| {
        sink.borrow_mut().push(entry.to_owned())
    })
}

/// Counts drops, and runs a closure on each.
struct OnDrop<F: Fn()>(F);

impl<F: Fn()> Drop for OnDrop<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

// ── User code in every place the runtime calls it ──────────────────

#[test]
fn a_cleanup_reads_and_writes_signals() {
    let outer = create_signal(1);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = seen.clone();
    create_effect(move || sink.borrow_mut().push(outer.get()));
    let scope = create_scope(|| {
        let own = create_signal(10);
        let doubled = create_memo(move || own.get() * 2);
        on_cleanup(move || {
            own.set(20);
            outer.set(outer.get() + own.get() + doubled.get());
        });
    });
    dispose_scope(scope);
    assert_eq!(*seen.borrow(), [1, 61]);
}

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
        create_scope(|| {
            let _ = create_signal(0);
        });
    });
    assert_eq!(*seen.borrow(), [4, 7]);
}

#[test]
fn an_update_closure_may_dispose_its_signal() {
    let signal = Rc::new(Cell::new(None));
    let slot = signal.clone();
    let scope = create_scope(|| slot.set(Some(create_signal(1))));
    let signal: Signal<i32> = signal.get().unwrap();
    signal.update(|value| {
        dispose_scope(scope);
        *value += 1;
        assert_eq!(*value, 2);
    });
    assert_eq!(signal.try_get(), None);
}

#[test]
fn a_signal_in_its_own_update_closure_is_reported_by_name() {
    let signal = create_signal(1);
    let line = line!() - 1;
    for (operation, message) in [
        (
            "update",
            panic_message(|| signal.update(|_| signal.update(|_| ()))),
        ),
        ("set", panic_message(|| signal.update(|_| signal.set(2)))),
        (
            "get",
            panic_message(|| {
                signal.update(|_| {
                    let _ = signal.get();
                })
            }),
        ),
        (
            "try_get",
            panic_message(|| {
                signal.update(|_| {
                    let _ = signal.try_get();
                })
            }),
        ),
    ] {
        assert!(
            message.starts_with(&format!("Signal::{operation}:")),
            "{message}"
        );
        assert!(
            message.contains(&format!("reactive_reentrancy.rs:{line}:")),
            "{message}"
        );
        assert!(
            message.contains("being changed by Signal::update"),
            "{message}"
        );
    }
    let message = panic_message(|| signal.with(|_| signal.update(|_| ())));
    assert!(message.contains("is being read"), "{message}");
    // It still works.
    signal.update(|value| *value += 1);
    assert_eq!(signal.get(), 2);
}

#[test]
fn a_value_may_be_replaced_while_it_is_read() {
    let signal = create_signal(vec![1, 2]);
    let old = signal.with(|value| {
        signal.set(vec![3]);
        value.clone()
    });
    assert_eq!((old, signal.get()), (vec![1, 2], vec![3]));
}

#[test]
fn clone_eq_and_drop_of_a_value_use_the_runtime() {
    thread_local! {
        static USES: Cell<Option<Signal<u32>>> = const { Cell::new(None) };
    }
    fn touch() {
        let uses = USES.get().unwrap();
        uses.set(uses.get_untracked() + 1);
        dispose_scope(create_scope(|| {
            create_effect(move || {
                let _ = uses.get();
            })
        }));
    }
    struct Nosy(u32);
    impl Clone for Nosy {
        fn clone(&self) -> Self {
            touch();
            Self(self.0)
        }
    }
    impl PartialEq for Nosy {
        fn eq(&self, other: &Self) -> bool {
            touch();
            self.0 == other.0
        }
    }
    impl Drop for Nosy {
        fn drop(&mut self) {
            touch();
        }
    }
    let uses = create_signal(0);
    USES.set(Some(uses));
    let used = || std::mem::take(&mut uses.get()).max(0);

    let scope = create_scope(|| {
        let signal = create_signal(Nosy(1));
        drop(signal.get());
        assert_eq!(used(), 2, "clone, drop of the clone");
        signal.set(Nosy(2));
        assert_eq!(used(), 3, "drop of the replaced value");
        let memo = create_memo(move || Nosy(signal.with(|value| value.0)));
        assert_eq!(used(), 3);
        signal.set(Nosy(2));
        assert_eq!(used(), 6, "replaced value, equal memo value and its drop");
        assert_eq!(memo.with(|value| value.0), 2);
        provide_context(Nosy(3));
        provide_context(Nosy(4));
        assert_eq!(used(), 7, "replaced context value");
        create_effect({
            let captured = Nosy(5);
            move || {
                let _value = captured.0;
            }
        });
    });
    dispose_scope(scope);
    assert_eq!(used(), 11, "signal, memo, context and captured value");

    let dropped = catch_unwind(AssertUnwindSafe(|| provide_context(Nosy(6))));
    assert!(dropped.is_err(), "there is no scope to provide it to");
    assert_eq!(used(), 12);
}

#[test]
fn a_drop_belongs_to_no_effect_and_no_scope() {
    // Each value below reads a signal when it is dropped. The effect that
    // causes the drop must not depend on that signal.
    let live = create_signal(10);
    // (Some are dropped when the thread ends and `live` is gone.)
    let end = move || {
        if let Some(count) = live.try_get() {
            live.set(count - 1);
        }
    };
    let guard = move || Rc::new(OnDrop(end));
    let go = create_signal(0);
    let runs = Rc::new(RefCell::new([0; 4]));
    let count = |case: usize| {
        let runs = runs.clone();
        move || runs.borrow_mut()[case] += 1
    };

    // Captured by an effect in a scope that is disposed.
    let captured = guard();
    let scope = create_scope(move || {
        create_effect(move || {
            let _ = &captured;
        })
    });
    let ran = count(0);
    create_effect(move || {
        ran();
        if go.get() == 1 {
            dispose_scope(scope);
        }
    });

    // Replaced by `set`.
    let slot = create_signal(Some(guard()));
    let ran = count(1);
    create_effect(move || {
        ran();
        if go.get() == 1 {
            slot.set(None);
        }
    });

    // Replaced while it is read, so the reader drops it.
    let slot = create_signal(Some(guard()));
    let ran = count(2);
    create_effect(move || {
        ran();
        if go.get() == 1 {
            slot.with_untracked(|_| slot.set(None));
        }
    });

    // The results of a memo: both the replaced one and one that is not kept.
    struct Result(i32, #[allow(dead_code)] OnDrop<Box<dyn Fn()>>);
    impl PartialEq for Result {
        fn eq(&self, other: &Self) -> bool {
            self.0 == other.0
        }
    }
    let ran = count(3);
    let memo = create_memo(move || {
        ran();
        Result(go.get() / 2, OnDrop(Box::new(end)))
    });

    go.set(1);
    assert_eq!((live.get(), *runs.borrow()), (6, [2, 2, 2, 2]));
    go.set(2);
    assert_eq!((live.get(), *runs.borrow()), (5, [3, 3, 3, 3]));
    memo.with(|result| assert_eq!(result.0, 1));
}

#[test]
fn effects_triggered_while_a_value_is_read_wait_for_the_read() {
    let list = create_signal(vec![7]);
    let selected = create_signal(0);
    create_effect(move || {
        let selected = selected.get();
        if selected > 0 {
            list.update(|list| list.push(selected));
        }
    });
    list.with(|list| {
        selected.set(list[0]);
        assert_eq!(*list, [7]);
    });
    assert_eq!(list.get(), [7, 7]);
    list.with_untracked(|_| selected.set(8));
    assert_eq!(list.get(), [7, 7, 8]);
    // Also when the closure panics.
    let message = panic_message(|| {
        list.with(|_| {
            selected.set(9);
            panic!("in with")
        })
    });
    assert_eq!(
        (message.as_str(), list.get()),
        ("in with", vec![7, 7, 8, 9])
    );

    // And while it is cloned.
    struct WritesOnClone(Signal<i32>);
    impl Clone for WritesOnClone {
        fn clone(&self) -> Self {
            self.0.set(1);
            Self(self.0)
        }
    }
    let trigger = create_signal(0);
    let value = create_signal(WritesOnClone(trigger));
    let updates = Rc::new(Cell::new(0));
    let count = updates.clone();
    create_effect(move || {
        if trigger.get() > 0 {
            value.update(|_| count.set(count.get() + 1));
        }
    });
    value.get();
    value.get_untracked();
    value.try_get();
    assert_eq!(updates.get(), 3);
}

#[test]
fn values_dropped_when_the_thread_ends_may_use_the_runtime() {
    std::thread::spawn(|| {
        let other = create_signal(1);
        let value = OnDrop(move || {
            other.set(2);
            assert_eq!(other.try_get(), None);
            let late = create_signal(3);
            assert_eq!(late.try_get(), None);
            dispose_scope(create_scope(|| ()));
        });
        create_signal(value);
    })
    .join()
    .unwrap();
}

// ── Effects that end themselves ────────────────────────────────────

#[test]
fn an_effect_disposes_its_own_scope_and_goes_on() {
    let signal = create_signal(0);
    let scope = Rc::new(Cell::new(None));
    let (seen, log) = log();
    let own = scope.clone();
    let id = create_scope(|| {
        let captured = String::from("captured");
        let drops = log.clone();
        let guard = OnDrop(move || drops("dropped"));
        create_effect(move || {
            let _guard = &guard;
            if signal.get() == 1 {
                dispose_scope(own.get().unwrap());
                // Everything the closure captured is still there, and what
                // it creates now works until the run ends.
                let late = create_signal(captured.len());
                let log = log.clone();
                on_cleanup(move || log("late cleanup"));
                assert_eq!(late.get(), 8);
                let log = log_len(&captured);
                assert_eq!(log, 8);
            }
        });
    });
    fn log_len(text: &str) -> usize {
        text.len()
    }
    scope.set(Some(id));
    let before = div::runtime::live_counts();
    signal.set(1);
    assert_eq!(*seen.borrow(), ["late cleanup", "dropped"]);
    let after = div::runtime::live_counts();
    assert_eq!(after, (before.0, before.1 - 1, before.2 - 1));
    signal.set(2);
    assert_eq!(seen.borrow().len(), 2);
}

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

// ── Panics ─────────────────────────────────────────────────────────

#[test]
fn a_panic_restores_scope_effect_and_batch() {
    let signal = create_signal(0);
    let runs = Rc::new(Cell::new(0));
    let count = runs.clone();
    create_effect(move || {
        signal.get();
        count.set(count.get() + 1);
    });
    let expected = |run: &mut dyn FnMut()| {
        let before = div::runtime::live_counts();
        assert_eq!(panic_message(run), "expected");
        assert_eq!(
            div::runtime::live_counts(),
            before,
            "nothing is left behind"
        );
        // No scope is current, so a context value has nowhere to go.
        assert!(catch_unwind(|| provide_context(1_u8)).is_err());
        // No batch is open and no effect is running.
        let runs_before = runs.get();
        let value = signal.get() + 1;
        signal.set(value);
        assert_eq!(runs.get(), runs_before + 1);
    };
    expected(&mut || batch(|| panic!("expected")));
    expected(&mut || create_effect(|| panic!("expected")));
    expected(&mut || {
        create_scope(|| {
            create_signal(0);
            create_effect(|| {
                create_scope(|| panic!("expected"));
            });
        });
    });
    expected(&mut || {
        let _ = create_memo(|| -> i32 { panic!("expected") });
    });
    expected(&mut || untrack(|| panic!("expected")));
    let updated = create_signal(0);
    expected(&mut || {
        updated.update(|value| {
            *value += 1;
            panic!("expected")
        })
    });
    assert_eq!(updated.get(), 1, "the value is back");
}

#[test]
fn a_batch_that_panics_still_applies_what_it_wrote() {
    let signal = create_signal(0);
    let seen = Rc::new(Cell::new(0));
    let sink = seen.clone();
    create_effect(move || sink.set(signal.get()));
    let result = catch_unwind(AssertUnwindSafe(|| {
        batch(|| {
            signal.set(5);
            panic!("expected");
        })
    }));
    assert!(result.is_err());
    assert_eq!(seen.get(), 5);
}

#[test]
fn a_panicking_effect_does_not_stop_the_others() {
    let signal = create_signal(0);
    let (seen, log) = log();
    let first = log.clone();
    create_effect(move || {
        first("first");
        assert_ne!(signal.get(), 1, "expected");
    });
    create_effect(move || {
        signal.get();
        log("second");
    });
    assert!(panic_message(|| signal.set(1)).contains("expected"));
    assert_eq!(*seen.borrow(), ["first", "second", "first", "second"]);
    signal.set(2);
    assert_eq!(seen.borrow().len(), 6, "both still run");
}

#[test]
fn a_panicking_cleanup_does_not_stop_the_disposal() {
    let (seen, log) = log();
    let before = div::runtime::live_counts();
    let scope = create_scope(|| {
        create_signal(0);
        let first = log.clone();
        on_cleanup(move || {
            first("first");
            panic!("expected");
        });
        on_cleanup(move || log("second"));
    });
    assert_eq!(panic_message(|| dispose_scope(scope)), "expected");
    assert_eq!(*seen.borrow(), ["first", "second"]);
    assert_eq!(div::runtime::live_counts(), before);
}

#[test]
fn a_memo_that_panicked_works_again_after_a_change() {
    let divisor = create_signal(1);
    let quotient = create_memo(move || 12 / divisor.get());
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = seen.clone();
    create_effect(move || {
        let value = catch_unwind(AssertUnwindSafe(|| quotient.get()));
        sink.borrow_mut().push(value.ok());
    });
    let _ = catch_unwind(AssertUnwindSafe(|| divisor.set(0)));
    assert!(catch_unwind(AssertUnwindSafe(|| quotient.get())).is_err());
    divisor.set(4);
    assert_eq!(quotient.get(), 3);
    assert_eq!(*seen.borrow(), [Some(12), None, Some(3)]);
}

#[test]
fn a_memo_that_panics_again_reports_every_change() {
    let source = create_signal(0);
    let computed = Rc::new(Cell::new(0));
    let count = computed.clone();
    let memo = create_memo(move || {
        count.set(count.get() + 1);
        let value = source.get();
        assert!(value < 1, "the value is {value}");
        value
    });
    let runs = Rc::new(RefCell::new([0, 0]));
    for reader in 0..2 {
        let runs = runs.clone();
        create_effect(move || {
            runs.borrow_mut()[reader] += 1;
            memo.get();
        });
    }
    for value in 1..=3 {
        assert_eq!(
            panic_message(|| source.set(value)),
            format!("the value is {value}")
        );
        assert_eq!(*runs.borrow(), [value + 1, value + 1]);
        assert_eq!(computed.get(), value + 1, "a failed memo is not retried");
    }
    let message = panic_message(|| {
        let _ = memo.get();
    });
    assert!(message.contains("computing it panicked"), "{message}");
    assert!(message.contains("reactive_reentrancy.rs:"), "{message}");
    source.set(0);
    assert_eq!(memo.get(), 0);
    assert_eq!(*runs.borrow(), [5, 5]);
}

#[test]
fn the_panic_of_a_memo_nobody_reads_any_more_is_not_lost() {
    let source = create_signal(0);
    let memo = create_memo(move || assert!(source.get() < 1, "too large"));
    let read = Rc::new(Cell::new(true));
    let reads = read.clone();
    create_effect(move || {
        if reads.get() {
            memo.get();
        }
    });
    read.set(false);
    assert_eq!(panic_message(|| source.set(1)), "too large");
}

#[test]
fn a_long_chain_of_failed_memos_does_not_use_up_the_stack() {
    let source = create_signal(0);
    let mut last = create_memo(move || {
        assert!(source.get() < 1, "too large");
        0
    });
    for _ in 0..5_000 {
        let previous = last;
        last = create_memo(move || previous.get() + 1);
    }
    create_effect(move || {
        let _ = last.get();
    });
    for value in 1..=2 {
        assert_eq!(panic_message(|| source.set(value)), "too large");
    }
    source.set(0);
    assert_eq!(last.get(), 5_000);
}

// ── Effects are queued, with a limit ───────────────────────────────

#[test]
fn a_write_in_an_effect_waits_for_the_effect_to_end() {
    let first = create_signal(0);
    let second = create_signal(0);
    let (seen, log) = log();
    let writer = log.clone();
    create_effect(move || {
        writer("begin");
        second.set(first.get());
        writer("end");
    });
    create_effect(move || log(&format!("second {}", second.get())));
    seen.borrow_mut().clear();
    first.set(7);
    assert_eq!(*seen.borrow(), ["begin", "end", "second 7"]);
}

#[test]
fn effects_run_in_creation_order() {
    let signals: Vec<_> = (0..3).map(|_| create_signal(0)).collect();
    let (seen, log) = log();
    for (index, signal) in signals.iter().copied().enumerate() {
        let log = log.clone();
        create_effect(move || {
            signal.get();
            log(&index.to_string());
        });
    }
    // Neither the order of the writes nor who ran last matters.
    signals[0].set(1);
    seen.borrow_mut().clear();
    batch(|| signals.iter().rev().for_each(|signal| signal.set(2)));
    assert_eq!(*seen.borrow(), ["0", "1", "2"]);
}

#[test]
fn an_effect_may_settle_by_writing_what_it_reads() {
    let signal = create_signal(0);
    create_effect(move || {
        if signal.get() < 50 {
            signal.set(signal.get() + 1);
        }
    });
    assert_eq!(signal.get(), 50);
}

#[test]
fn an_effect_that_keeps_triggering_itself_is_stopped_and_reported() {
    let app =
        HeadlessApp::new(ViewportMetrics::from_logical_size(64.0, 64.0, 1.0).unwrap()).unwrap();
    let document = app.document().clone();
    let errors = Rc::new(RefCell::new(Vec::new()));
    let sink = errors.clone();
    let enabled = create_signal(false);
    document.on_error(move |error| {
        sink.borrow_mut().push(error.message.clone());
        // A handler that writes what the effect reads does not start it again.
        enabled.set(true);
    });
    let count = create_signal(0);
    let runs = Rc::new(Cell::new(0));
    let ran = runs.clone();
    let line = line!() + 2;
    div::with_document(&document, || {
        create_effect(move || {
            ran.set(ran.get() + 1);
            if enabled.get() {
                count.set(count.get() + 1);
            }
        })
    });
    // Another effect, triggered by the same change, still runs.
    let last = Rc::new(Cell::new(0));
    let sink = last.clone();
    create_effect(move || sink.set(count.get()));
    runs.set(0);
    enabled.set(true);
    assert_eq!(runs.get(), 100);
    assert_eq!((count.get(), last.get()), (100, 100));
    let message = errors.borrow()[0].clone();
    assert_eq!(errors.borrow().len(), 1);
    assert!(
        message.contains(&format!("reactive_reentrancy.rs:{line}:")),
        "{message}"
    );
    assert!(message.starts_with("the effect created at"), "{message}");
    assert!(message.contains("it ran 100 times"), "{message}");

    // It is not dead: a later change runs it again.
    enabled.set(false);
    assert_eq!(runs.get(), 101);
}

#[test]
fn loops_through_several_effects_and_memos_end() {
    // Two effects that trigger each other.
    let (a, b) = (create_signal(0_u64), create_signal(0_u64));
    create_effect(move || b.set(a.get() + 1));
    create_effect(move || a.set(b.get() + 1));
    assert!(a.get() > 90);

    // An effect that triggers itself through a memo.
    let source = create_signal(0_u64);
    let memo = create_memo(move || source.get() + 1);
    create_effect(move || source.set(memo.get()));
    assert!(source.get() > 90);

    // A memo that writes what it reads, in an untracked closure.
    let own = create_signal(0_u64);
    let memo = create_memo(move || {
        let value = own.get();
        untrack(|| own.set(value + 1));
    });
    memo.get();
    assert!(own.get() > 90);

    // A memo that creates an effect which writes what the memo reads. Its
    // own value never changes, so its reader never runs again.
    let source = create_signal(0_u64);
    let memo = create_memo(move || {
        source.get();
        create_effect(move || source.set(source.get_untracked() + 1));
    });
    create_effect(move || memo.get());
    assert!(source.get() > 90);

    // The runtime still works.
    let runs = Rc::new(Cell::new(0));
    let count = runs.clone();
    let signal = create_signal(0);
    create_effect(move || {
        signal.get();
        count.set(count.get() + 1);
    });
    signal.set(1);
    assert_eq!(runs.get(), 2);
}

#[test]
fn the_limit_of_a_memo_does_not_grow_with_the_app() {
    for _ in 0..2_000 {
        create_effect(|| ());
    }
    let own = create_signal(0);
    let enabled = create_signal(false);
    let memo = create_memo(move || {
        let value = own.get();
        if enabled.get() {
            untrack(|| own.set(value + 1));
        }
    });
    enabled.set(true);
    assert_eq!(own.get(), 100);
    // It runs again for a later change.
    enabled.set(false);
    memo.get();
    enabled.set(true);
    assert_eq!(own.get(), 200);
}

#[test]
fn a_memo_many_effects_write_to_is_not_a_loop() {
    let app =
        HeadlessApp::new(ViewportMetrics::from_logical_size(64.0, 64.0, 1.0).unwrap()).unwrap();
    let errors = Rc::new(Cell::new(0));
    let count = errors.clone();
    app.document().on_error(move |_| count.set(count.get() + 1));
    div::with_document(app.document(), || {
        let total = create_signal(0);
        let doubled = create_memo(move || total.get() * 2);
        let runs = Rc::new(Cell::new(0));
        let count = runs.clone();
        create_effect(move || {
            doubled.get();
            count.set(count.get() + 1);
        });
        let go = create_signal(false);
        for _ in 0..500 {
            create_effect(move || {
                if go.get() {
                    untrack(|| total.update(|total| *total += 1));
                    untrack(|| doubled.get());
                }
            });
        }
        go.set(true);
        assert_eq!(doubled.get(), 1000);
        assert_eq!(
            runs.get(),
            3,
            "at creation, for the first write, for the rest"
        );
    });
    assert_eq!(errors.get(), 0);
}

// ── Memos ──────────────────────────────────────────────────────────

#[test]
fn a_memo_computes_once_for_each_change() {
    let source = create_signal(1);
    let runs = Rc::new(Cell::new(0));
    let count = runs.clone();
    let outer_runs = Rc::new(Cell::new(0));
    let outer = outer_runs.clone();
    let memo = Rc::new(Cell::new(None));
    let slot = memo.clone();
    create_effect(move || {
        outer.set(outer.get() + 1);
        let count = count.clone();
        slot.set(Some(create_memo(move || {
            count.set(count.get() + 1);
            source.get() * 2
        })));
    });
    let memo: Memo<i32> = memo.get().unwrap();
    assert_eq!((runs.get(), memo.get()), (1, 2));
    source.set(5);
    assert_eq!(runs.get(), 2, "computed without a reader too");
    assert_eq!(memo.get(), 10);
    assert_eq!(runs.get(), 2);
    assert_eq!(
        outer_runs.get(),
        1,
        "the memo's reads are not its creator's"
    );
}

#[test]
fn a_diamond_runs_once_and_never_sees_a_stale_memo() {
    let source = create_signal(1);
    let left = create_memo(move || source.get() + 1);
    let right = create_memo(move || source.get() * 10);
    let sum = create_memo(move || left.get() + right.get());
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = seen.clone();
    create_effect(move || {
        // Reads the source first, and memos at two depths.
        sink.borrow_mut()
            .push((source.get(), left.get(), right.get(), sum.get()));
    });
    source.set(2);
    batch(|| {
        source.set(3);
        assert_eq!(sum.get(), 34, "up to date inside the batch");
        source.set(4);
    });
    assert_eq!(
        *seen.borrow(),
        [(1, 2, 10, 12), (2, 3, 20, 23), (4, 5, 40, 45)]
    );
}

#[test]
fn an_unchanged_memo_runs_nothing() {
    let source = create_signal(1);
    let parity = create_memo(move || source.get() % 2);
    let label = create_memo(move || parity.get().to_string());
    let runs = Rc::new(Cell::new(0));
    let count = runs.clone();
    create_effect(move || {
        label.with(|label| assert!(!label.is_empty()));
        count.set(count.get() + 1);
    });
    source.set(3);
    source.set(5);
    assert_eq!(runs.get(), 1);
    source.set(6);
    assert_eq!(runs.get(), 2);
}

#[test]
fn a_long_chain_of_memos_that_all_read_one_signal_does_not_use_up_the_stack() {
    let source = create_signal(0_u32);
    let mut last = create_memo(move || source.get());
    let runs = Rc::new(Cell::new(0));
    for _ in 0..20_000 {
        let (previous, runs) = (last, runs.clone());
        last = create_memo(move || {
            runs.set(runs.get() + 1);
            source.get() + previous.get()
        });
    }
    let seen = Rc::new(Cell::new(0));
    let sink = seen.clone();
    create_effect(move || sink.set(last.get()));
    source.set(1);
    assert_eq!(seen.get(), 20_001);
    batch(|| {
        source.set(2);
        assert_eq!(last.get(), 40_002);
    });
    assert_eq!(runs.get(), 3 * 20_000, "each once for each change");
}

#[test]
fn a_long_chain_of_memos_does_not_use_up_the_stack() {
    let source = create_signal(0_u32);
    let mut last = create_memo(move || source.get());
    for _ in 0..20_000 {
        let previous = last;
        last = create_memo(move || previous.get() + 1);
    }
    assert_eq!(last.get(), 20_000);
    batch(|| {
        source.set(1);
        assert_eq!(last.get(), 20_001, "read before the memos were run");
    });
}

#[test]
fn a_memo_that_reads_itself_is_reported() {
    let own: Rc<Cell<Option<Memo<i32>>>> = Rc::default();
    let slot = own.clone();
    let source = create_signal(0);
    own.set(Some(create_memo(move || {
        source.get() + slot.get().map_or(0, |memo| memo.get())
    })));
    let message = panic_message(|| source.set(1));
    assert!(message.contains("its value depends on itself"), "{message}");
}

#[test]
fn an_effect_in_a_show_branch_never_runs_after_its_condition_ended() {
    let mut app =
        HeadlessApp::new(ViewportMetrics::from_logical_size(64.0, 64.0, 1.0).unwrap()).unwrap();
    let item = create_signal(Some(1));
    let go = create_signal(false);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = seen.clone();
    app.mount(move || {
        // Between the effect of `Show` and the one in its branch, this one
        // ends the condition.
        let show = Show(
            move || {
                go.get();
                item.with(Option::is_some)
            },
            || ViewNode::Empty,
            move || {
                let sink = sink.clone();
                ViewNode::MountFn(Box::new(move |_| {
                    create_effect(move || {
                        go.get();
                        sink.borrow_mut().push(item.get().expect("an item"));
                    });
                }))
            },
        );
        create_effect(move || {
            if go.get() {
                item.set(None);
            }
        });
        item.set(None);
        item.set(Some(2));
        show
    })
    .unwrap();
    assert_eq!(
        *seen.borrow(),
        [1, 2],
        "the branch is newer than the writer"
    );
    go.set(true);
    assert_eq!(*seen.borrow(), [1, 2]);
}

#[test]
fn an_outer_effect_runs_before_the_effects_it_owns() {
    let item = create_signal(Some(1));
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = seen.clone();
    create_effect(move || {
        // Subscribes the inner effect first.
        let sink = sink.clone();
        if item.with_untracked(Option::is_some) {
            create_effect(move || sink.borrow_mut().push(item.get().expect("an item")));
        }
        item.get();
    });
    item.set(Some(2));
    item.set(None);
    assert_eq!(*seen.borrow(), [1, 2]);
}

// ── Reading without subscribing, or without cloning ────────────────

#[test]
fn untracked_reads_do_not_subscribe() {
    let tracked = create_signal(1);
    let other = create_signal(1);
    let memo = create_memo(move || other.get() * 2);
    let runs = Rc::new(Cell::new(0));
    let count = runs.clone();
    create_effect(move || {
        count.set(count.get() + 1);
        other.get_untracked();
        other.with_untracked(|_| ());
        memo.get_untracked();
        memo.with_untracked(|_| ());
        assert_eq!(
            untrack(|| other.get() + memo.get()),
            other.get_untracked() * 3
        );
        // The closure itself is tracked as usual.
        other.with_untracked(|_| tracked.get());
    });
    other.set(2);
    assert_eq!(runs.get(), 1);
    tracked.set(2);
    assert_eq!(runs.get(), 2);
}

#[test]
fn with_and_try_get_subscribe() {
    struct NotClone(i32);
    let signal = create_signal(NotClone(1));
    let number = create_signal(1);
    let memo = create_memo(move || signal.with(|value| value.0));
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = seen.clone();
    create_effect(move || {
        sink.borrow_mut()
            .push((memo.with(|value| *value), number.try_get(), memo.try_get()));
    });
    signal.set(NotClone(2));
    number.set(3);
    assert_eq!(
        *seen.borrow(),
        [
            (1, Some(1), Some(1)),
            (2, Some(1), Some(2)),
            (2, Some(3), Some(2))
        ]
    );
}
