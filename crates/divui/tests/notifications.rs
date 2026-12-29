//! Notifications in a test app, with nothing on the desktop: the events and
//! attributes that the pinned Chrome gives a page
//! (`tests/fidelity/fixtures/notifications-v1`), and what is Div's own.

#![cfg(all(
    feature = "testing",
    feature = "notification",
    any(target_os = "linux", target_os = "macos", target_os = "windows")
))]

use div::notification::NotificationEventKind;
use div::prelude::*;
use div::task::spawn_local;
use div::testing::TestApp;
use div::{DomException, Notification, NotificationOptions, NotificationPermission};
use serde_json::Value;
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
        silent: true,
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
    assert!(shown[0].silent());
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

    // Before the desktop has it there is nothing to close, as in Chrome.
    let early = show(&log, "early", NotificationOptions::default());
    early.close();
    app.run_until_idle();
    assert_eq!(taken(&log), ["early show"]);
    early.close();
    app.run_until_idle();
    assert_eq!(taken(&log), ["early close"]);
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

fn recorded() -> Value {
    serde_json::from_str(include_str!(
        "../../../tests/fidelity/fixtures/notifications-v1/chromium-linux.json"
    ))
    .unwrap()
}

/// The page's `make`, `made` and `log` in the recording's scripts.
#[derive(Default)]
struct Page {
    made: Vec<Notification>,
    log: Log,
}

impl Page {
    fn make(&mut self, name: &'static str, title: &str, options: NotificationOptions) {
        let notification = Notification::new(title, options).unwrap();
        for kind in [
            NotificationEventKind::Show,
            NotificationEventKind::Click,
            NotificationEventKind::Error,
            NotificationEventKind::Close,
        ] {
            let log = self.log.clone();
            notification.on(kind, move |_| {
                log.borrow_mut().push(format!("{name} {}", kind.name()));
            });
        }
        self.made.push(notification);
    }

    /// Do what `script` does on the page, and return its value.
    fn run(&mut self, app: &mut TestApp, script: &str) -> Value {
        let plain = NotificationOptions::default;
        match script {
            "make('one', 'first'), 0" | "make('one', 'first'), log.length" => {
                self.make("one", "first", plain());
            }
            "make('one', 'first', {body: 'from Ann'}), log.length" => {
                let body = "from Ann".into();
                self.make("one", "first", NotificationOptions { body, ..plain() });
            }
            "make('one', 'first', {tag: 'a'}), 0" => self.make("one", "first", tagged("a")),
            "make('one', 'first', {tag: 'a'}), make('two', 'second'), 0" => {
                self.make("one", "first", tagged("a"));
                self.make("two", "second", plain());
            }
            "make('two', 'second', {tag: 'a', renotify: true}), 0" => {
                let renotify = true;
                let options = NotificationOptions {
                    renotify,
                    ..tagged("a")
                };
                self.make("two", "second", options);
            }
            "make('three', 'third', {tag: 'a'}), 0" => self.make("three", "third", tagged("a")),
            "make('three', 'third', {tag: 'a', renotify: true, silent: true}), 0" => {
                let options = NotificationOptions {
                    renotify: true,
                    silent: true,
                    ..tagged("a")
                };
                self.make("three", "third", options);
            }
            "make('one', 'first').addEventListener('click', event => event.target.close()), 0" => {
                self.make("one", "first", plain());
                self.made[0].on_click(|event| event.target().close());
            }
            "make('two', 'second').close(), log.length" => {
                self.make("two", "second", plain());
                self.made[1].close();
            }
            "made.one.close(), made.one.close(), log.length" => {
                self.made[0].close();
                self.made[0].close();
            }
            "made.one.close()" => {
                self.made[0].close();
                return Value::Null;
            }
            "made.two.close()" => {
                self.made[1].close();
                return Value::Null;
            }
            "Notification.permission" => return permission_name(Notification::permission()),
            "Notification.requestPermission()" => {
                let answer = Rc::new(RefCell::new(None));
                let answered = answer.clone();
                spawn_local(async move {
                    *answered.borrow_mut() = Some(Notification::request_permission().await);
                })
                .detach();
                app.run_until_idle();
                let answer = answer.take();
                return permission_name(answer.unwrap());
            }
            _ => panic!("this test does not know the script {script:?}"),
        }
        // Each of these scripts returns the number of events so far, or 0.
        self.log.borrow().len().into()
    }
}

fn permission_name(permission: NotificationPermission) -> Value {
    match permission {
        NotificationPermission::Default => "default",
        NotificationPermission::Granted => "granted",
        NotificationPermission::Denied => "denied",
    }
    .into()
}

/// The same steps as on the recording's page give the same events in the same
/// order. The recording's desktop leaves a clicked notification where it is
/// until the next step dismisses it; the test app's takes it away itself.
#[test]
fn an_app_hears_what_a_page_in_chrome_hears() {
    let recorded = recorded();
    for name in [
        "click_then_dismiss",
        "replaced_by_tag",
        "replaced_again",
        "closed_by_the_page",
        "closed_by_its_click",
        "denied",
        "nobody_asked",
        "asking_when_granted",
    ] {
        let scenario = &recorded["scenarios"][name];
        let mut app = app();
        app.set_notification_permission(match scenario["permission"].as_str().unwrap() {
            "granted" => NotificationPermission::Granted,
            "denied" => NotificationPermission::Denied,
            _ => NotificationPermission::Default,
        });
        let mut page = Page::default();
        let (mut ours, mut chrome) = (Vec::new(), Vec::new());
        let steps = scenario["steps"].as_array().unwrap();
        let records = scenario["records"].as_array().unwrap();
        assert_eq!(steps.len(), records.len());
        for (step, record) in steps.iter().zip(records) {
            let argument = step[1].as_str().unwrap();
            let on_desktop = |app: &TestApp| {
                let mut shown = app.notifications().into_iter();
                shown.find(|shown| shown.title() == argument)
            };
            match step[0].as_str().unwrap() {
                "run" => {
                    let value = page.run(&mut app, argument);
                    assert_eq!(value, record["value"], "{name}: {argument}");
                }
                "click" => {
                    let clicked = on_desktop(&app).unwrap();
                    app.click_notification(&clicked);
                }
                "dismiss" => {
                    if let Some(shown) = on_desktop(&app) {
                        app.dismiss_notification(&shown);
                    }
                }
                other => panic!("this test does not know the step {other:?}"),
            }
            app.run_until_idle();
            ours.append(&mut page.log.borrow_mut());
            for event in record["log"].as_array().unwrap() {
                // No event can be canceled, and each has its notification as
                // the target.
                assert_eq!((&event[2], &event[3]), (&false.into(), &true.into()));
                let text = |index: usize| event[index].as_str().unwrap();
                chrome.push(format!("{} {}", text(0), text(1)));
            }
        }
        assert_eq!(ours, chrome, "{name}");
    }
}

#[test]
fn attributes_are_those_of_chrome() {
    let _app = granted();
    let recorded = recorded();
    let scenario = &recorded["scenarios"]["attributes"];
    let everything = NotificationOptions {
        body: "x\ny".into(),
        tag: "t".into(),
        renotify: true,
        silent: true,
        require_interaction: true,
        ..Default::default()
    };
    let renotify = NotificationOptions {
        renotify: true,
        ..Default::default()
    };
    // The first script reads the constructor, and the last leaves the title
    // out, which does not compile here.
    let made = [
        ("a", NotificationOptions::default()),
        ("", NotificationOptions::default()),
        ("b", everything),
        ("c", NotificationOptions::default()),
        ("d", renotify.clone()),
        ("e", renotify),
    ];
    let records = scenario["records"].as_array().unwrap();
    assert_eq!(records.len(), made.len() + 2);
    for ((title, options), record) in made.into_iter().zip(&records[1..]) {
        let chrome = &record["value"];
        match Notification::new(title, options) {
            Err(error) => {
                assert_eq!(error, DomException::TYPE);
                assert_eq!(chrome[0], "TypeError", "{title}");
            }
            Ok(ours) => {
                assert_eq!(chrome["title"], ours.title());
                assert_eq!(chrome["body"], ours.body());
                assert_eq!(chrome["tag"], ours.tag());
                assert_eq!(chrome["renotify"], ours.renotify());
                assert_eq!(chrome["silent"], ours.silent());
                assert_eq!(chrome["requireInteraction"], ours.require_interaction());
                assert_eq!(chrome["icon"] == "", ours.icon().is_none());
            }
        }
    }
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

/// What a listener owns may use the API when it goes with the app.
#[test]
fn a_listener_s_value_closes_a_notification_when_the_app_ends() {
    struct Closes(Notification, Rc<RefCell<Option<NotificationPermission>>>);
    impl Drop for Closes {
        fn drop(&mut self) {
            self.0.close();
            *self.1.borrow_mut() = Some(Notification::permission());
        }
    }
    let mut app = granted();
    let options = NotificationOptions::default;
    let progress = Notification::new("progress", options()).unwrap();
    let done = Notification::new("done", options()).unwrap();
    let dropped = Rc::new(RefCell::new(None));
    let owned = Closes(progress, dropped.clone());
    done.on_click(move |_| owned.0.close());
    app.run_ready_tasks();
    assert_eq!(app.notifications().len(), 2);
    drop(app);
    // No app is left to have a permission.
    assert_eq!(dropped.take(), Some(NotificationPermission::Denied));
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
