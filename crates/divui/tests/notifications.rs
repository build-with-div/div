//! Notifications in a test app: the events and rules of the Notifications
//! API standard, with nothing on the desktop.

#![cfg(all(
    feature = "testing",
    feature = "notification",
    any(target_os = "linux", target_os = "windows")
))]

use div::notification::NotificationEventKind;
use div::prelude::*;
use div::task::spawn_local;
use div::testing::TestApp;
use div::{DomException, Notification, NotificationOptions, NotificationPermission};
use std::cell::RefCell;
use std::rc::Rc;

type Log = Rc<RefCell<Vec<String>>>;

fn app() -> TestApp {
    TestApp::new(LogicalSize::new(300.0, 200.0)).mount(|| view! { <p>"Mail"</p> })
}

fn granted() -> TestApp {
    let mut app = app();
    app.set_notification_permission(NotificationPermission::Granted);
    app
}

/// Show a notification that writes its events to `log`.
fn show(log: &Log, title: &str, options: NotificationOptions) -> Notification {
    let notification = Notification::new(title, options).unwrap();
    for kind in [
        NotificationEventKind::Show,
        NotificationEventKind::Click,
        NotificationEventKind::Error,
        NotificationEventKind::Close,
    ] {
        let log = log.clone();
        notification.on(kind, move |event| {
            assert_eq!(event.kind(), kind);
            let line = format!("{} {}", event.target().title(), kind.name());
            log.borrow_mut().push(line);
        });
    }
    notification
}

fn taken(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.borrow_mut())
}

fn tagged(tag: &str) -> NotificationOptions {
    NotificationOptions {
        tag: tag.into(),
        ..Default::default()
    }
}

#[test]
fn permission_is_asked_for_once() {
    for (answer, then) in [
        (None, NotificationPermission::Granted),
        (
            Some(NotificationPermission::Denied),
            NotificationPermission::Denied,
        ),
    ] {
        let mut app = app();
        if let Some(answer) = answer {
            app.answer_notification_permission(answer);
        }
        assert_eq!(Notification::permission(), NotificationPermission::Default);
        let answered = Rc::new(RefCell::new(Vec::new()));
        for _ in 0..2 {
            let answered = answered.clone();
            spawn_local(async move {
                let permission = Notification::request_permission().await;
                answered.borrow_mut().push(permission);
            })
            .detach();
        }
        app.run_until_idle();
        assert_eq!(*answered.borrow(), [then, then]);
        assert_eq!(Notification::permission(), then);
    }
}

#[test]
fn without_permission_there_is_an_error_event() {
    let mut app = app();
    let log = Log::default();
    let reason = Rc::new(RefCell::new(String::new()));
    let refused = show(&log, "a", NotificationOptions::default());
    let seen = reason.clone();
    refused.on_error(move |event| *seen.borrow_mut() = event.reason().unwrap().to_owned());
    assert!(taken(&log).is_empty(), "events come later");
    app.run_ready_tasks();
    assert_eq!(taken(&log), ["a error"]);
    assert!(reason.borrow().contains("permission"));
    assert!(app.notifications().is_empty());
}

#[test]
fn a_click_and_a_dismissal_are_heard() {
    let mut app = granted();
    let log = Log::default();
    let options = NotificationOptions {
        body: "from Ann".into(),
        silent: Some(true),
        require_interaction: true,
        ..Default::default()
    };
    let first = show(&log, "first", options);
    show(&log, "second", NotificationOptions::default());
    app.run_ready_tasks();
    assert_eq!(taken(&log), ["first show", "second show"]);

    let shown = app.notifications();
    assert_eq!(shown.len(), 2);
    assert_eq!(shown[0], first);
    assert_eq!(shown[0].body(), "from Ann");
    assert_eq!(shown[0].silent(), Some(true));
    assert!(shown[0].require_interaction());
    assert!(!shown[0].renotify());
    assert_eq!(shown[0].icon(), None);

    app.click_notification(&shown[0]);
    assert_eq!(taken(&log), ["first click", "first close"]);
    app.dismiss_notification(&shown[1]);
    assert_eq!(taken(&log), ["second close"]);
    assert!(app.notifications().is_empty());
}

#[test]
fn a_tag_replaces_in_place() {
    let mut app = granted();
    let log = Log::default();
    show(&log, "one", tagged("a"));
    show(&log, "two", NotificationOptions::default());
    app.run_ready_tasks();
    taken(&log);
    show(&log, "three", tagged("a"));
    show(&log, "four", tagged("b"));
    app.run_ready_tasks();
    // The old one closes before the new one is shown.
    assert_eq!(taken(&log), ["one close", "three show", "four show"]);
    let titles: Vec<_> = app
        .notifications()
        .iter()
        .map(|shown| shown.title().to_owned())
        .collect();
    assert_eq!(titles, ["three", "two", "four"]);
}

#[test]
fn renotify_needs_a_tag() {
    let mut app = granted();
    let options = NotificationOptions {
        renotify: true,
        ..Default::default()
    };
    assert_eq!(
        Notification::new("a", options.clone()).unwrap_err(),
        DomException::TYPE
    );
    let tag = String::from("t");
    let options = NotificationOptions { tag, ..options };
    assert!(Notification::new("a", options).unwrap().renotify());
    app.run_ready_tasks();
    assert_eq!(app.notifications().len(), 1);
}

#[test]
fn the_app_closes_a_notification() {
    let mut app = granted();
    let log = Log::default();
    let shown = show(&log, "shown", NotificationOptions::default());
    app.run_ready_tasks();
    taken(&log);
    shown.close();
    shown.close();
    assert!(app.notifications().is_empty());
    assert!(taken(&log).is_empty(), "the event comes later");
    app.run_ready_tasks();
    assert_eq!(taken(&log), ["shown close"]);

    // Closed before the desktop has it.
    show(&log, "early", NotificationOptions::default()).close();
    app.run_until_idle();
    assert_eq!(taken(&log), ["early show", "early close"]);
    assert!(app.notifications().is_empty());

    // Closed by its own click.
    let clicked = show(&log, "clicked", NotificationOptions::default());
    clicked.on_click(|event| event.target().close());
    app.run_ready_tasks();
    app.click_notification(&clicked);
    app.run_until_idle();
    assert_eq!(
        taken(&log),
        ["clicked show", "clicked click", "clicked close"]
    );
}

#[test]
fn only_a_click_has_a_default_action() {
    let mut app = granted();
    let prevented = Rc::new(RefCell::new(Vec::new()));
    let notification = Notification::new("a", NotificationOptions::default()).unwrap();
    for kind in [
        NotificationEventKind::Show,
        NotificationEventKind::Click,
        NotificationEventKind::Close,
    ] {
        let prevented = prevented.clone();
        notification.on(kind, move |event| {
            event.prevent_default();
            prevented.borrow_mut().push(event.default_prevented());
        });
    }
    app.run_ready_tasks();
    app.click_notification(&notification);
    assert_eq!(*prevented.borrow(), [false, true, false]);
}

#[test]
fn a_listener_changes_the_page() {
    let clicks = create_signal(0);
    let mut app = TestApp::new(LogicalSize::new(300.0, 200.0)).mount(move || {
        let ask = move |_: &Event| {
            spawn_local(async move {
                Notification::request_permission().await;
                let mail = Notification::new("New mail", NotificationOptions::default()).unwrap();
                mail.on_click(move |_| clicks.update(|clicks| *clicks += 1));
            })
            .detach();
        };
        view! {
            <div>
                <button on:click={ask}>"Notify me"</button>
                <p id="clicks">{clicks.get()}</p>
            </div>
        }
    });
    app.click(&app.by_role("button", "Notify me"));
    app.run_until_idle();
    let shown = app.notifications();
    assert_eq!(shown.len(), 1);
    app.click_notification(&shown[0]);
    assert_eq!(app.by_id("clicks").text_content().unwrap(), "1");
}

#[test]
fn another_app_starts_with_an_empty_desktop() {
    let mut first = granted();
    Notification::new("a", NotificationOptions::default()).unwrap();
    first.run_ready_tasks();
    assert_eq!(first.notifications().len(), 1);
    drop(first);
    assert!(app().notifications().is_empty());
    let _app = app();
    assert_eq!(Notification::permission(), NotificationPermission::Default);
}
