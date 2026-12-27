//! The report-and-continue event policy follows the DOM Standard, §2.9
//! ("inner invoke": report an exception and continue the listener loop).
//! Error views and retries follow the contracts of Div's `ErrorBoundary`
//! and `Document::set_error_view`; Rust callbacks have no Chrome analogue.

use div::prelude::*;
use std::{cell::RefCell, rc::Rc};

fn headless() -> HeadlessApp {
    HeadlessApp::new(ViewportMetrics::from_physical_size(200, 100, 1.0).unwrap()).unwrap()
}

#[test]
fn a_bad_listener_does_not_interrupt_dispatch() {
    let doc = Document::new(200, 100).unwrap();
    doc.set_panic_policy(PanicPolicy::Report);
    let log = Rc::new(RefCell::new(Vec::new()));
    let reports = Rc::clone(&log);
    doc.on_error(move |error| reports.borrow_mut().push(error.message.clone()));
    let button = Element::create(&doc, "button").unwrap();
    doc.body().append_child(&button).unwrap();
    button.on("click", |_| panic!("bad listener")).unwrap();
    let calls = Rc::clone(&log);
    button
        .on("click", move |_| {
            calls.borrow_mut().push("next listener".into())
        })
        .unwrap();
    button.dispatch_click_event().unwrap();
    assert_eq!(*log.borrow(), ["bad listener", "next listener"]);
}

#[test]
fn boundary_replaces_failed_content_and_retries_without_unmounting_its_siblings() {
    let mut app = headless();
    let mode = create_signal(0);
    let attempts = Rc::new(RefCell::new(Vec::new()));
    let reports = Rc::clone(&attempts);
    app.document()
        .on_error(move |error| reports.borrow_mut().push(error.message.clone()));
    let retry = create_node_ref();
    let fail = create_node_ref();
    app.mount(move || {
        view! {
            <main>
                <p>"Still here"</p>
                {ErrorBoundary(
                    move |error, handle| view! {
                        <button ref=retry on:click=move |_| handle.retry()>{error.message}</button>
                    },
                    move || {
                        if untrack(|| mode.get()) == 0 {
                            panic!("component failed");
                        }
                        create_effect(move || {
                            if mode.get() == 2 {
                                panic!("effect failed");
                            }
                        });
                        view! {
                            <button ref=fail on:click=|_| panic!("click failed")>"Ready"</button>
                        }
                    },
                )}
            </main>
        }
    })
    .unwrap();
    let body = app.document().body();
    assert_eq!(body.text_content().unwrap(), "Still herecomponent failed");
    mode.set(1);
    retry.get().unwrap().dispatch_click_event().unwrap();
    assert_eq!(body.text_content().unwrap(), "Still hereReady");
    mode.set(2);
    assert_eq!(body.text_content().unwrap(), "Still hereeffect failed");
    mode.set(1);
    retry.get().unwrap().dispatch_click_event().unwrap();
    fail.get().unwrap().dispatch_click_event().unwrap();
    assert_eq!(body.text_content().unwrap(), "Still hereclick failed");
    assert_eq!(
        *attempts.borrow(),
        ["component failed", "effect failed", "click failed"]
    );
}

#[test]
fn a_failed_root_can_display_a_document_error_view() {
    let mut app = headless();
    let doc = app.document().clone();
    doc.set_panic_policy(PanicPolicy::Report);
    doc.set_error_view(|error| view! { <p>{error.message.clone()}</p> });
    app.mount(|| -> ViewNode { panic!("root failed") }).unwrap();
    assert_eq!(doc.body().text_content().unwrap(), "root failed");
    app.mount(|| "New root").unwrap();
    assert_eq!(doc.body().text_content().unwrap(), "New root");
}

#[cfg(feature = "async")]
#[test]
fn a_failed_task_does_not_skip_the_next_ui_task() {
    let mut app = headless();
    let doc = app.document().clone();
    doc.set_panic_policy(PanicPolicy::Report);
    let log = Rc::new(RefCell::new(Vec::new()));
    let reports = Rc::clone(&log);
    doc.on_error(move |error| reports.borrow_mut().push(error.message.clone()));
    let next = Rc::clone(&log);
    app.mount(move || {
        div::task::spawn_local(async { panic!("task failed") }).detach();
        div::task::spawn_local(async move { next.borrow_mut().push("next task".into()) }).detach();
        "App"
    })
    .unwrap();
    app.run_ready_tasks().unwrap();
    assert_eq!(*log.borrow(), ["task failed", "next task"]);
}

#[cfg(any(
    all(feature = "windows", windows),
    all(feature = "linux", target_os = "linux")
))]
#[test]
fn unsupported_and_stale_accessibility_actions_are_ignored() {
    use div_engine::{AccessibilityPlatformAction as Action, AccessibilityRole as Role};
    use div_platform::{ActionRequest, PlatformApplication};

    let mut app = App::builder().build().unwrap();
    let doc = app.document().clone();
    let button = Element::create(&doc, "button").unwrap();
    doc.body().append_child(&button).unwrap();
    let calls = Rc::new(std::cell::Cell::new(0));
    let count = Rc::clone(&calls);
    button
        .on("click", move |_| count.set(count.get() + 1))
        .unwrap();
    let tree = app.accessibility_update().unwrap();
    let node = tree
        .nodes
        .iter()
        .find(|(_, node)| node.role() == Role::Button)
        .unwrap()
        .0;
    let request = |action| ActionRequest {
        action,
        target_tree: tree.tree_id,
        target_node: node,
        data: None,
    };
    app.accessibility_action(request(Action::Click)).unwrap();
    assert_eq!(calls.get(), 1);
    app.accessibility_action(request(Action::CustomAction))
        .unwrap();
    button.remove().unwrap();
    app.accessibility_action(request(Action::Click)).unwrap();
    assert_eq!(calls.get(), 1);
}

#[test]
fn a_cleanup_that_panics_while_its_app_closes_is_reported() {
    let mut app = headless();
    let document = app.document().clone();
    document.set_panic_policy(PanicPolicy::Report);
    let log = Rc::new(RefCell::new(Vec::new()));
    let reports = Rc::clone(&log);
    document.on_error(move |error| reports.borrow_mut().push(error.message.clone()));
    let calls = Rc::clone(&log);
    app.mount(move || {
        on_cleanup(move || calls.borrow_mut().push("other cleanup".into()));
        on_cleanup(|| panic!("bad cleanup"));
        "text"
    })
    .unwrap();
    drop(app);
    let mut log = log.take();
    log.sort_unstable();
    assert_eq!(log, ["bad cleanup", "other cleanup"]);
}
