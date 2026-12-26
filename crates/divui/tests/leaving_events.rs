//! The last events of elements that leave. Taking a focused field away sends
//! it `change`, `blur` and `focusout` first, and its listeners use the state
//! they were made with: a field that saves on `blur` keeps what was typed when
//! a `Show`, `DynChild`, `For`, `PresenceFor`, `ErrorBoundary` or a new root
//! view replaces it.

use std::cell::RefCell;
use std::rc::Rc;

use div::prelude::*;
use div::{create_memo, use_error_boundary, PresenceFor, PresenceMode, PresenceShow};

type Log = Rc<RefCell<Vec<String>>>;

fn headless() -> HeadlessApp {
    HeadlessApp::new(ViewportMetrics::from_logical_size(200.0, 100.0, 1.0).unwrap()).unwrap()
}

fn find(app: &HeadlessApp, id: &str) -> Option<Element> {
    app.document().element_by_id(id).unwrap()
}

/// A listener that writes down the event with `text`.
fn write(log: &Log, name: &'static str, text: Memo<String>) -> impl Fn(&Event) + 'static {
    let log = log.clone();
    move |event| {
        log.borrow_mut()
            .push(format!("{name} {} {}", event.event_type, text.get()));
    }
}

/// An inline editor: a field whose draft lives as long as the field does.
/// The memo is read in the last events only, so it is computed there.
fn editor(log: &Log) -> ViewNode {
    let draft = create_signal(String::new());
    let title = create_memo(move || draft.get().to_uppercase());
    let ended = log.clone();
    on_cleanup(move || ended.borrow_mut().push(format!("cleanup {}", title.get())));
    view! {
        <p>
            <input
                id="field"
                on:input={move |event: &Event| {
                    draft.set(event.target().unwrap().control_value().unwrap().unwrap_or_default());
                }}
                on:change={write(log, "field", title)}
                on:blur={write(log, "field", title)}
                on:focusout={write(log, "field", title)}
            />
        </p>
    }
}

const LAST_EVENTS: [&str; 4] = [
    "field change NEW",
    "field blur NEW",
    "field focusout NEW",
    "cleanup NEW",
];

/// Type in the editor of `view`, close it, and return what was written down.
fn typed_and_closed(view: impl FnOnce(Signal<bool>, Log) -> ViewNode) -> Vec<String> {
    let mut app = headless();
    let open = create_signal(true);
    let log = Log::default();
    let written = log.clone();
    app.mount(move || view(open, written)).unwrap();
    app.advance_frame(16.0).unwrap();
    find(&app, "field").unwrap().focus().unwrap();
    app.document().dispatch_text_input("new").unwrap();
    open.set(false);
    assert!(find(&app, "field").is_none(), "the editor is gone");
    assert!(app.document().focused_element().unwrap().is_none());
    let log = log.borrow().clone();
    log
}

#[test]
fn a_show_branch_saves_on_blur() {
    let log = typed_and_closed(|open, log| {
        Show(move || open.get(), || ViewNode::Empty, move || editor(&log))
    });
    assert_eq!(log, LAST_EVENTS);
}

#[test]
fn a_dyn_child_saves_on_blur() {
    let log = typed_and_closed(|open, log| {
        DynChild(move || {
            if open.get() {
                editor(&log)
            } else {
                ViewNode::Empty
            }
        })
    });
    assert_eq!(log, LAST_EVENTS);
}

#[test]
fn a_row_saves_on_blur() {
    let log = typed_and_closed(|open, log| {
        For(
            move || if open.get() { vec![1, 2] } else { vec![2] },
            |id| *id,
            move |id| match id {
                1 => editor(&log),
                _ => view! { <p>"row"</p> },
            },
        )
    });
    assert_eq!(log, LAST_EVENTS);
}

#[test]
fn a_presence_child_saves_on_blur() {
    let log = typed_and_closed(|open, log| PresenceShow(move || open.get(), move || editor(&log)));
    assert_eq!(log, LAST_EVENTS);

    let log = typed_and_closed(|open, log| {
        PresenceFor(
            move || if open.get() { vec![1] } else { vec![2] },
            |id| *id,
            move |id| match id {
                1 => editor(&log),
                _ => view! { <p>"row"</p> },
            },
            PresenceMode::Wait,
        )
    });
    assert_eq!(log, LAST_EVENTS);
}

#[test]
fn the_content_of_an_error_boundary_saves_on_blur() {
    let log = typed_and_closed(|open, log| {
        ErrorBoundary(
            |error, _| view! { <p>{error.message}</p> },
            move || {
                let boundary = use_error_boundary().unwrap();
                create_effect(move || {
                    if !open.get() {
                        boundary.fail("closed");
                    }
                });
                editor(&log)
            },
        )
    });
    assert_eq!(log, LAST_EVENTS);
}

#[test]
fn a_replaced_root_view_saves_on_blur() {
    let mut app = headless();
    let log = Log::default();
    let written = log.clone();
    app.mount(move || editor(&written)).unwrap();
    app.advance_frame(16.0).unwrap();
    find(&app, "field").unwrap().focus().unwrap();
    app.document().dispatch_text_input("new").unwrap();
    app.mount(|| view! { <p>"next"</p> }).unwrap();
    assert_eq!(*log.borrow(), LAST_EVENTS);
    assert_eq!(app.document().body().text_content().unwrap(), "next");
}

/// The branch that goes can hold other branches, each with its own state.
#[test]
fn a_branch_inside_a_branch_saves_on_blur() {
    let log = typed_and_closed(|open, log| {
        let inner = move || {
            let log = log.clone();
            DynChild(move || {
                let log = log.clone();
                Show(|| true, || ViewNode::Empty, move || editor(&log))
            })
        };
        Show(move || open.get(), || ViewNode::Empty, inner)
    });
    assert_eq!(log, LAST_EVENTS);
}

/// Two fields; `blur` of the first or the end of the content gives the second
/// the focus, whose own last events come while the draft still exists.
fn pair(log: &Log, from_cleanup: bool) -> ViewNode {
    let draft = create_signal("draft".to_owned());
    let text = create_memo(move || draft.get());
    let second: Rc<RefCell<Option<Element>>> = Rc::default();
    let focus = {
        let second = second.clone();
        move || second.borrow().as_ref().unwrap().focus().unwrap()
    };
    let blurred = write(log, "field", text);
    if from_cleanup {
        on_cleanup(focus.clone());
    }
    let node = view! {
        <p>
            <input id="field" on:blur={move |event: &Event| {
                blurred(event);
                if !from_cleanup {
                    focus();
                }
            }} />
            <input id="second" on:blur={write(log, "second", text)} />
        </p>
    };
    if let ViewNode::Element(row) = &node {
        let first = row.first_child().unwrap().unwrap();
        second.replace(first.next_sibling().unwrap());
    }
    node
}

#[test]
fn focus_that_moves_inside_the_leaving_content_ends_with_the_state_alive() {
    for from_cleanup in [false, true] {
        let mut logs = vec![
            typed_and_closed(move |open, log| {
                let content = move || pair(&log, from_cleanup);
                Show(move || open.get(), || ViewNode::Empty, content)
            }),
            typed_and_closed(move |open, log| {
                DynChild(move || {
                    if open.get() {
                        pair(&log, from_cleanup)
                    } else {
                        ViewNode::Empty
                    }
                })
            }),
            typed_and_closed(move |open, log| {
                PresenceShow(move || open.get(), move || pair(&log, from_cleanup))
            }),
        ];
        let mut app = headless();
        let log = Log::default();
        let written = log.clone();
        app.mount(move || pair(&written, from_cleanup)).unwrap();
        app.advance_frame(16.0).unwrap();
        find(&app, "field").unwrap().focus().unwrap();
        app.mount(|| ViewNode::Empty).unwrap();
        logs.push(log.borrow().clone());
        for log in logs {
            assert_eq!(log, ["field blur draft", "second blur draft"]);
        }
    }
}

/// A panic in a last event or a cleanup is reported to whoever caused the
/// change, and the content goes all the same, with its state.
#[test]
fn a_panic_does_not_keep_leaving_content() {
    for from_cleanup in [false, true] {
        let mut app = headless();
        let open = create_signal(true);
        app.mount(move || {
            Show(
                move || open.get(),
                || view! { <p>"closed"</p> },
                move || {
                    let draft = create_signal(1);
                    if from_cleanup {
                        on_cleanup(move || panic!("cleanup {}", draft.get()));
                    }
                    view! { <input id="field" on:blur={move |_| {
                        assert!(from_cleanup, "blur {}", draft.get());
                    }} /> }
                },
            )
        })
        .unwrap();
        app.advance_frame(16.0).unwrap();
        find(&app, "field").unwrap().focus().unwrap();
        let mounted = div::runtime::live_counts().0;
        let close = std::panic::AssertUnwindSafe(|| open.set(false));
        let panic = std::panic::catch_unwind(close).unwrap_err();
        let expected = if from_cleanup { "cleanup 1" } else { "blur 1" };
        assert_eq!(panic.downcast_ref::<String>().unwrap(), expected);
        assert!(find(&app, "field").is_none());
        assert_eq!(div::runtime::live_counts().0, mounted - 1);
        app.mount(|| view! { <p>"next"</p> }).unwrap();
        assert_eq!(app.document().body().text_content().unwrap(), "next");
    }
}

/// What a listener reads in its last events is not a reason to build the
/// content again, and the state of each content goes with it.
#[test]
fn a_dyn_child_frees_each_content_once() {
    let mut app = headless();
    let step = create_signal(0);
    let builds = Rc::new(RefCell::new(0));
    let built = builds.clone();
    let log = Log::default();
    let written = log.clone();
    app.mount(move || {
        DynChild(move || {
            step.get();
            *built.borrow_mut() += 1;
            editor(&written)
        })
    })
    .unwrap();
    let mounted = div::runtime::live_counts();
    for count in 1..5 {
        app.advance_frame(16.0).unwrap();
        find(&app, "field").unwrap().focus().unwrap();
        step.set(count);
        assert_eq!(div::runtime::live_counts(), mounted);
    }
    assert_eq!(*builds.borrow(), 5);
    let cleanups = |log: &Log| {
        log.borrow()
            .iter()
            .filter(|line| line.starts_with("cleanup"))
            .count()
    };
    assert_eq!(cleanups(&log), 4);
    app.mount(|| ViewNode::Empty).unwrap();
    assert_eq!(cleanups(&log), 5);
}

/// A `DynChild` whose last content panics in a cleanup or a last event still
/// builds the next one: without that run it would follow no signal any more.
#[test]
fn a_dyn_child_goes_on_after_a_panic_in_its_last_content() {
    let shown_after_a_panic = |from_cleanup: bool| {
        let mut app = headless();
        let step = create_signal(0);
        app.mount(move || {
            DynChild(move || {
                let now = step.get();
                if from_cleanup && now == 0 {
                    on_cleanup(|| panic!("last"));
                }
                view! {
                    <p>{format!("step {now}")}</p>
                    <input id="field" on:blur={move |_| assert!(from_cleanup || now > 0, "last")} />
                }
            })
        })
        .unwrap();
        app.advance_frame(16.0).unwrap();
        find(&app, "field").unwrap().focus().unwrap();
        let change = std::panic::AssertUnwindSafe(|| step.set(1));
        let panic = std::panic::catch_unwind(change).unwrap_err();
        assert_eq!(*panic.downcast_ref::<&str>().unwrap(), "last");
        let first = app.document().body().text_content().unwrap();
        step.set(2);
        (first, app.document().body().text_content().unwrap())
    };
    let expected = ("step 1".to_owned(), "step 2".to_owned());
    let shown = [true, false].map(shown_after_a_panic);
    assert_eq!(shown, [expected.clone(), expected]);
}
