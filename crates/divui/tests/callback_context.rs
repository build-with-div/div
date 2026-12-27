//! What a callback the app registered runs in: event listeners, media query
//! `change` listeners and `spawn_local` tasks run with their own document
//! current, subscribe no effect to the signals they read, and see no scope,
//! whichever code caused them to run.

use std::cell::{Cell, RefCell};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;

use div::prelude::*;
use div::{create_scope, dispose_scope};

#[derive(Clone, Debug, PartialEq)]
struct Theme(&'static str);

type Log<T> = Rc<RefCell<Vec<T>>>;

fn document() -> Document {
    document_of_width(100.0)
}

fn document_of_width(width: f64) -> Document {
    Document::with_viewport_metrics(viewport(width)).unwrap()
}

fn viewport(width: f64) -> ViewportMetrics {
    ViewportMetrics::from_logical_size(width, 80.0, 1.0).unwrap()
}

/// Whether the current document is `document`, compared by its body. Panics
/// when no document is current.
fn is_current(document: &Document) -> bool {
    current_document()
        .body()
        .is_same_node(&document.body())
        .unwrap()
}

/// Whether no document is current.
fn none_is_current() -> bool {
    catch_unwind(current_document).is_err()
}

fn appended(document: &Document, tag: &str) -> Element {
    let element = Element::create(document, tag).unwrap();
    document.body().append_child(&element).unwrap();
    element
}

fn fire(document: &Document, target: &Element, event: &Event) -> bool {
    document.dispatch_event(target, event).unwrap()
}

fn custom() -> Event {
    Event::new("custom", true, true)
}

/// Create an effect that reads `before`, runs `cause`, reads `after`, and
/// counts its runs.
fn effect_around(
    before: Signal<i32>,
    cause: impl Fn() + 'static,
    after: Signal<i32>,
) -> Rc<Cell<u32>> {
    let runs = Rc::new(Cell::new(0));
    let counter = runs.clone();
    create_effect(move || {
        before.get();
        cause();
        after.get();
        counter.set(counter.get() + 1);
    });
    runs
}

/// Check that an effect which runs `cause` depends on its own signals only,
/// not on `read_by_callback`.
fn assert_subscribes_nothing(read_by_callback: Signal<i32>, cause: impl Fn() + 'static) {
    let (before, after) = (create_signal(0), create_signal(0));
    let runs = effect_around(before, cause, after);
    assert_eq!(runs.get(), 1);
    read_by_callback.set(read_by_callback.get() + 1);
    assert_eq!(runs.get(), 1, "the callback subscribed the effect");
    // The effect still tracks what it read before and after the callback.
    after.set(1);
    assert_eq!(runs.get(), 2);
    before.set(1);
    assert_eq!(runs.get(), 3);
}

// ─── Event listeners ───────────────────────────────────────────

#[test]
fn a_listener_builds_reactive_views() {
    let app = HeadlessApp::new(viewport(100.0)).unwrap();
    let document = app.document();
    let button = appended(document, "button");
    let count = create_signal(1);
    let shown = create_signal(true);
    button
        .on("click", move |_| {
            let view = view! {
                <p id="made">
                    {count.get()}
                    {Show(move || shown.get(), || "hidden", || "shown")}
                </p>
            };
            mount_view(&current_document().body(), view);
        })
        .unwrap();
    button.click().unwrap();
    let made = document.element_by_id("made").unwrap().unwrap();
    assert_eq!(made.text_content().unwrap(), "1shown");
    // The effects the view made keep running after the listener returned.
    count.set(2);
    shown.set(false);
    assert_eq!(made.text_content().unwrap(), "2hidden");
}

#[test]
fn every_phase_and_option_runs_with_the_document_current() {
    let document = document();
    let parent = appended(&document, "div");
    let child = Element::create(&document, "div").unwrap();
    parent.append_child(&child).unwrap();
    let log: Log<&'static str> = Rc::default();
    let logger = |name: &'static str| {
        let (log, document) = (log.clone(), document.clone());
        move |_: &Event| {
            assert!(is_current(&document), "{name}");
            log.borrow_mut().push(name);
        }
    };
    let options = |capture, once, passive| ListenerOptions {
        capture,
        once,
        passive,
    };
    document
        .on_capture("custom", logger("document capture"))
        .unwrap();
    parent.on_capture("custom", logger("capture")).unwrap();
    child
        .on_with(
            "custom",
            options(false, true, Some(true)),
            logger("once, passive"),
        )
        .unwrap();
    child.on("custom", logger("target")).unwrap();
    parent.on("custom", logger("bubble")).unwrap();
    document.on("custom", logger("document")).unwrap();
    fire(&document, &child, &custom());
    assert_eq!(
        *log.borrow(),
        [
            "document capture",
            "capture",
            "once, passive",
            "target",
            "bubble",
            "document"
        ]
    );
    assert!(none_is_current(), "no document is current afterwards");
}

#[test]
fn a_listener_sees_its_own_document_and_the_callers_is_restored() {
    let (first, second) = (document(), document());
    let (in_first, in_second) = (appended(&first, "div"), appended(&second, "div"));
    let log: Log<&'static str> = Rc::default();
    {
        let (log, second) = (log.clone(), second.clone());
        in_second
            .on("custom", move |_| {
                assert!(is_current(&second));
                log.borrow_mut().push("second");
            })
            .unwrap();
    }
    {
        let (log, first, second) = (log.clone(), first.clone(), second.clone());
        in_first
            .on("custom", move |_| {
                assert!(is_current(&first));
                fire(&second, &in_second, &custom());
                assert!(is_current(&first), "restored after a nested dispatch");
                log.borrow_mut().push("first");
            })
            .unwrap();
    }
    with_document(&second, || {
        fire(&first, &in_first, &custom());
        assert!(is_current(&second));
    });
    assert_eq!(*log.borrow(), ["second", "first"]);
}

#[test]
fn a_listener_run_by_an_effect_does_not_subscribe_it() {
    let document = document();
    let input = appended(&document, "input");
    let read = create_signal(0);
    let calls = Rc::new(Cell::new(0));
    let counter = calls.clone();
    input
        .on("focus", move |_| {
            read.get();
            counter.set(counter.get() + 1);
        })
        .unwrap();
    assert_subscribes_nothing(read, move || {
        input.focus().unwrap();
        input.blur().unwrap();
    });
    assert_eq!(calls.get(), 3, "the listener ran in each run of the effect");
}

#[test]
fn an_effect_made_in_a_listener_tracks_its_own_reads() {
    let document = document();
    let node = appended(&document, "div");
    let value = create_signal(0);
    let seen: Log<i32> = Rc::default();
    {
        let seen = seen.clone();
        node.on("custom", move |_| {
            let seen = seen.clone();
            create_effect(move || seen.borrow_mut().push(value.get()));
        })
        .unwrap();
    }
    fire(&document, &node, &custom());
    value.set(1);
    assert_eq!(*seen.borrow(), [0, 1]);
}

#[test]
fn a_listener_sees_no_scope_even_when_a_component_runs_it() {
    let document = document();
    let node = appended(&document, "div");
    let value = create_signal(0);
    let found: Log<Option<Theme>> = Rc::default();
    let seen: Log<i32> = Rc::default();
    {
        let (found, seen) = (found.clone(), seen.clone());
        node.on("custom", move |_| {
            found.borrow_mut().push(use_context::<Theme>());
            let seen = seen.clone();
            create_effect(move || seen.borrow_mut().push(value.get()));
        })
        .unwrap();
    }
    let scope = create_scope(|| {
        provide_context(Theme("dark"));
        fire(&document, &node, &custom());
        assert_eq!(
            use_context::<Theme>(),
            Some(Theme("dark")),
            "the scope is restored"
        );
    });
    fire(&document, &node, &custom());
    assert_eq!(*found.borrow(), [None, None]);
    // The first call's effect does not belong to the scope that caused it.
    seen.borrow_mut().clear();
    dispose_scope(scope);
    value.set(1);
    assert_eq!(*seen.borrow(), [1, 1]);
}

#[test]
fn a_panicking_listener_leaves_nothing_set() {
    let document = document();
    let node = appended(&document, "div");
    let passive = ListenerOptions {
        passive: Some(true),
        ..ListenerOptions::default()
    };
    node.on_with("custom", passive, |event| {
        event.prevent_default();
        panic!("expected by the test");
    })
    .unwrap();

    let read = create_signal(0);
    let event = custom();
    let scope = {
        let event = event.clone();
        let document = document.clone();
        create_scope(move || {
            provide_context(Theme("dark"));
            let runs = effect_around(
                create_signal(0),
                move || {
                    let result = catch_unwind(AssertUnwindSafe(|| {
                        document.dispatch_event(&node, &event).map(|_| ())
                    }));
                    assert!(result.is_err(), "the panic reaches the caller");
                    assert_eq!(use_context::<Theme>(), Some(Theme("dark")));
                },
                read,
            );
            read.set(1);
            assert_eq!(runs.get(), 2, "the effect is current again");
        })
    };
    assert!(none_is_current());
    dispose_scope(scope);

    assert!(!event.default_prevented());
    event.prevent_default();
    assert!(
        event.default_prevented(),
        "the event is no longer in a passive listener"
    );
}

/// A focusable element of `document` with a `focus` listener that uses no
/// signal, and the number of times the listener ran.
fn counting_focus(document: &Document) -> (Element, Rc<Cell<u32>>) {
    let input = appended(document, "input");
    let calls = Rc::new(Cell::new(0));
    let (counter, own) = (calls.clone(), document.body().downgrade());
    input
        .on("focus", move |_| {
            let body = current_document().body();
            assert!(body.is_same_node(&own.upgrade().unwrap()).unwrap());
            counter.set(counter.get() + 1);
        })
        .unwrap();
    (input, calls)
}

#[test]
fn a_listener_runs_when_a_scope_cleanup_causes_the_event() {
    let document = document();
    let (input, calls) = counting_focus(&document);
    let scope = create_scope(|| on_cleanup(move || input.focus().unwrap()));
    dispose_scope(scope);
    assert_eq!(calls.get(), 1);
}

#[test]
fn a_listener_runs_when_closing_a_show_gives_the_focus_back() {
    let document = document();
    let (trigger, calls) = counting_focus(&document);
    let open = create_signal(true);
    with_document(&document, || {
        let dialog = move || {
            let trigger = trigger.clone();
            on_cleanup(move || trigger.focus().unwrap());
            "dialog"
        };
        let view = view! { <div>{Show(move || open.get(), || "closed", dialog)}</div> };
        mount_view(&document.body(), view);
    });
    assert_eq!(calls.get(), 0);
    open.set(false);
    assert_eq!(calls.get(), 1);
}

#[test]
fn a_listener_runs_when_a_signal_update_causes_the_event() {
    let document = document();
    let (input, calls) = counting_focus(&document);
    let list = create_signal(vec![1]);
    list.update(|list| {
        list.push(2);
        input.focus().unwrap();
    });
    assert_eq!(calls.get(), 1);
    assert_eq!(list.get(), [1, 2]);
}

#[test]
fn a_view_made_in_a_disposed_scope_does_not_keep_its_document_alive() {
    let text = create_signal(1);
    let body = {
        let document = document();
        let node = appended(&document, "div");
        let made = Rc::new(Cell::new(None));
        let scope = made.clone();
        node.on("custom", move |_| {
            scope.set(Some(create_scope(|| {
                mount_view(&current_document().body(), view! { <p>{text.get()}</p> });
            })));
        })
        .unwrap();
        fire(&document, &node, &custom());
        dispose_scope(made.take().unwrap());
        document.body().downgrade()
    };
    assert!(body.upgrade().is_none());
}

// ─── Media query changes ───────────────────────────────────────

#[test]
fn a_media_query_listener_runs_with_its_document_current() {
    let document = document();
    let list = document.match_media("(min-width: 200px)").unwrap();
    let other = self::document();
    {
        let document = document.clone();
        list.on_change(move |event| {
            assert!(is_current(&document));
            assert_eq!(use_context::<Theme>(), None);
            let matches = event.matches().to_string();
            mount_view(
                &current_document().body(),
                view! { <p id="made">{matches.clone()}</p> },
            );
        })
        .unwrap();
    }
    document.set_viewport(viewport(300.0)).unwrap();
    create_scope(|| {
        provide_context(Theme("dark"));
        with_document(&other, || {
            document.begin_frame(16.0).unwrap();
            assert!(is_current(&other));
        });
        assert_eq!(use_context::<Theme>(), Some(Theme("dark")));
    });
    let made = document.element_by_id("made").unwrap().unwrap();
    assert_eq!(made.text_content().unwrap(), "true");
}

#[test]
fn a_media_query_listener_does_not_subscribe_the_effect_that_runs_the_frame() {
    let document = document();
    let list = document.match_media("(min-width: 200px)").unwrap();
    let read = create_signal(0);
    let calls = Rc::new(Cell::new(0));
    let counter = calls.clone();
    list.on_change(move |_| {
        read.get();
        counter.set(counter.get() + 1);
    })
    .unwrap();
    let frames = Cell::new(0);
    assert_subscribes_nothing(read, move || {
        frames.set(frames.get() + 1);
        let width = if frames.get() % 2 == 1 { 300.0 } else { 100.0 };
        document.set_viewport(viewport(width)).unwrap();
        document
            .begin_frame(16.0 * f64::from(frames.get()))
            .unwrap();
    });
    assert_eq!(calls.get(), 3, "each frame reported a change");
}

// ─── Tasks ─────────────────────────────────────────────────────

#[cfg(feature = "async")]
mod tasks {
    use super::*;
    use div::task::{spawn, spawn_local, time};
    use std::time::Duration;

    fn app() -> HeadlessApp {
        HeadlessApp::new(viewport(100.0)).unwrap()
    }

    /// Wait for a timer and for background work, so the task is polled again
    /// from the run queue.
    async fn suspend() {
        time::sleep(Duration::from_millis(1)).await;
        spawn(async {}).await;
    }

    #[test]
    fn a_task_from_a_component_or_a_listener_builds_views_after_an_await() {
        let mut app = app();
        let document = app.document().clone();
        app.mount(|| {
            spawn_local(async {
                suspend().await;
                let view = view! { <p id="from-component">"component"</p> };
                mount_view(&current_document().body(), view);
            })
            .detach();
            view! {
                <button id="button" on:click={|_| {
                    spawn_local(async {
                        suspend().await;
                        let view = view! { <p id="from-listener">"listener"</p> };
                        mount_view(&current_document().body(), view);
                    })
                    .detach();
                }}></button>
            }
        })
        .unwrap();
        let button = document.element_by_id("button").unwrap().unwrap();
        button.click().unwrap();
        app.run_until_idle().unwrap();
        for id in ["from-component", "from-listener"] {
            assert!(document.element_by_id(id).unwrap().is_some(), "{id}");
        }
        assert!(none_is_current());
    }

    #[test]
    fn tasks_of_two_documents_each_see_their_own() {
        let mut app = app();
        let documents = [document(), document()];
        let done = Rc::new(Cell::new(0));
        for document in &documents {
            let (task_document, done) = (document.clone(), done.clone());
            with_document(document, || {
                spawn_local(async move {
                    for _ in 0..3 {
                        assert!(is_current(&task_document));
                        suspend().await;
                    }
                    // A task a task spawns has the same document.
                    let nested = task_document.clone();
                    spawn_local(async move {
                        suspend().await;
                        assert!(is_current(&nested));
                    })
                    .await;
                    assert!(is_current(&task_document));
                    done.set(done.get() + 1);
                })
                .detach();
            });
        }
        app.run_until_idle().unwrap();
        assert_eq!(done.get(), 2);
    }

    #[test]
    fn a_task_does_not_keep_its_document_alive_and_runs_on_without_it() {
        let mut app = app();
        let finished = Rc::new(Cell::new(false));
        let body = {
            let document = document();
            let finished = finished.clone();
            with_document(&document, || {
                spawn_local(async move {
                    current_document();
                    suspend().await;
                    assert!(none_is_current());
                    finished.set(true);
                })
                .detach();
            });
            app.run_ready_tasks().unwrap();
            document.body().downgrade()
        };
        assert!(body.upgrade().is_none(), "the task holds it weakly");
        app.run_until_idle().unwrap();
        assert!(finished.get());
    }

    #[test]
    fn a_task_polled_inside_an_effect_does_not_subscribe_it() {
        let app = Rc::new(RefCell::new(app()));
        let read = create_signal(0);
        let polls = Rc::new(Cell::new(0));
        let counter = polls.clone();
        // One task with a scope and one without, and with no document.
        assert_subscribes_nothing(read, move || {
            for scoped in [true, false] {
                let counter = counter.clone();
                let start = move || {
                    spawn_local(async move {
                        read.get();
                        counter.set(counter.get() + 1);
                    })
                    .detach();
                };
                if scoped {
                    create_scope(start);
                } else {
                    start();
                }
            }
            app.borrow_mut().run_ready_tasks().unwrap();
        });
        assert_eq!(polls.get(), 6);
    }

    #[test]
    fn a_task_sees_no_scope() {
        let mut app = app();
        let found: Log<Option<Theme>> = Rc::default();
        create_scope(|| {
            provide_context(Theme("dark"));
            let found = found.clone();
            spawn_local(async move {
                found.borrow_mut().push(use_context::<Theme>());
                suspend().await;
                found.borrow_mut().push(use_context::<Theme>());
            })
            .detach();
            // Polled first while the scope is current.
            app.run_ready_tasks().unwrap();
            assert_eq!(use_context::<Theme>(), Some(Theme("dark")));
        });
        app.run_until_idle().unwrap();
        assert_eq!(*found.borrow(), [None, None]);
    }
}
