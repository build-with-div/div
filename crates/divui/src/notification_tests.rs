//! What a notification does to the app's windows, and without an app.

use super::*;
use crate::window::{Request, WindowSpec};
use crate::{HeadlessApp, ViewportMetrics};

fn headless() -> HeadlessApp {
    CENTER.with_borrow_mut(|center| center.headless.permission = NotificationPermission::Granted);
    HeadlessApp::new(ViewportMetrics::from_logical_size(200.0, 100.0, 1.0).unwrap()).unwrap()
}

/// The windows that were asked to come to the front since the last call.
fn focused() -> Vec<u64> {
    window::take_requests()
        .into_iter()
        .filter_map(|request| match request {
            Request::Focus(id) => Some(id),
            _ => None,
        })
        .collect()
}

fn click(app: &mut HeadlessApp, notification: &Notification) {
    let key = notification.inner.key;
    queue(move || happened(key, platform::NotificationEvent::Clicked));
    app.run_ready_tasks().unwrap();
}

#[test]
fn a_click_runs_for_the_window_that_made_it_and_moves_none() {
    let mut app = headless();
    let _first = window::open(WindowSpec::new("first"), || "page");
    let second = window::open(WindowSpec::new("second"), || "page");
    let id = |window: &WindowHandle| window::id_of(window.key()).unwrap();
    let show = || Notification::new("mail", NotificationOptions::default()).unwrap();
    let made = window::with_current(second.key(), show);
    // As a task does, which runs for no window.
    let by_task = show();
    app.run_ready_tasks().unwrap();
    focused();

    let current = Rc::new(RefCell::new(Vec::new()));
    for notification in [&made, &by_task] {
        let seen = current.clone();
        notification.on_click(move |_| seen.borrow_mut().push(window::current()));
    }
    click(&mut app, &made);
    click(&mut app, &by_task);
    assert_eq!(current.take(), [Some(second.clone()), None]);
    // Chrome raises nothing by itself either: `click_raises_the_page` in
    // tests/fidelity/fixtures/notifications-v1.
    assert!(focused().is_empty());

    made.on_click(|_| window::current().unwrap().focus());
    click(&mut app, &made);
    assert_eq!(focused(), [id(&second)]);

    second.close();
    current.take();
    let seen = current.clone();
    let late = by_task.clone();
    late.on_click(move |_| seen.borrow_mut().push(window::current()));
    click(&mut app, &by_task);
    assert_eq!(current.take(), [None, None]);
    window::reset();
}

#[test]
fn a_notification_is_freed_with_its_listeners() {
    let mut app = headless();
    let shown = Notification::new("a", NotificationOptions::default()).unwrap();
    let itself = shown.clone();
    shown.on_click(move |_| itself.close());
    app.run_ready_tasks().unwrap();
    let weak = Rc::downgrade(&shown.inner);
    click(&mut app, &shown);
    drop(shown);
    assert!(weak.upgrade().is_none());

    // Also when it is still on the desktop at the end.
    let left = Notification::new("b", NotificationOptions::default()).unwrap();
    let itself = left.clone();
    left.on_click(move |_| itself.close());
    app.run_ready_tasks().unwrap();
    let weak = Rc::downgrade(&left.inner);
    drop(left);
    drop(app);
    assert!(weak.upgrade().is_none());
}

#[test]
fn without_an_app_there_is_no_permission() {
    assert_eq!(Notification::permission(), NotificationPermission::Denied);
    let reason = Rc::new(RefCell::new(None));
    let seen = reason.clone();
    Notification::new("a", NotificationOptions::default())
        .unwrap()
        .on_error(move |event| *seen.borrow_mut() = event.reason().map(str::to_owned));
    while crate::task::run_turn() {}
    assert!(reason.borrow().as_ref().unwrap().contains("App::new"));
}
