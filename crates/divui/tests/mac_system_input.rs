//! What macOS sends an app apart from keys and clicks: text from the emoji
//! picker or from dictation, and a request to quit, as a logout makes.
//!
//! The window comes to the front for about a second. Without the feature
//! `macos` on a Mac the test does nothing.

#[cfg(all(feature = "macos", target_os = "macos"))]
#[path = "support/mac_desktop.rs"]
mod mac_desktop;

#[cfg(all(feature = "macos", target_os = "macos"))]
mod check {
    use crate::mac_desktop as mac;
    use div::prelude::*;
    use div::App;
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    use objc2_foundation::{NSNotFound, NSRange, NSString};
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    const TITLE: &str = "Div system input";
    /// The argument with which the test asks another process to quit.
    pub const QUIT: &str = "--ask-to-quit";

    fn wait_for<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
        let start = Instant::now();
        loop {
            if let Some(found) = look() {
                return found;
            }
            assert!(start.elapsed() < Duration::from_secs(10), "no {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Hand `text` to the window as the system does, composing it first or
    /// not.
    fn insert(window: mac::Window, text: &str, composed: bool) {
        mac::with(window, |native, _| {
            let view = native.contentView().unwrap();
            let text = NSString::from_str(text);
            let nowhere = NSRange::new(NSNotFound as usize, 0);
            // SAFETY: the view is an `NSTextInputClient`, whose methods take
            // a string and ranges.
            unsafe {
                if composed {
                    let _: () = msg_send![
                        &view,
                        setMarkedText: &*text,
                        selectedRange: NSRange::new(0, 1),
                        replacementRange: nowhere,
                    ];
                }
                let _: () = msg_send![&view, insertText: &*text, replacementRange: nowhere];
            }
        })
        .unwrap();
    }

    fn play(value: &Mutex<String>, stays: &AtomicBool, asked: &AtomicU32) {
        let window = wait_for("window", || {
            mac::windows().into_iter().find(|w| mac::title(*w) == TITLE)
        });
        let shows = |text: &str| {
            let start = Instant::now();
            while *value.lock().unwrap() != text {
                let found = value.lock().unwrap().clone();
                let waited = start.elapsed() < Duration::from_secs(5);
                assert!(waited, "{text:?} expected, {found:?} found");
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        // AppKit drops a press on a window that has only just appeared.
        std::thread::sleep(Duration::from_millis(400));
        mac::click(window, false, 40, 40);
        mac::press(window, "a", 0);
        shows("a");
        insert(window, "👋🏽", false);
        shows("a👋🏽");
        insert(window, "é", true);
        shows("a👋🏽é");
        mac::press(window, "b", 11);
        shows("a👋🏽éb");
        // Nothing came twice, or late.
        std::thread::sleep(Duration::from_millis(150));
        shows("a👋🏽éb");
        println!("mac_system_input: text: ok");

        ask_to_quit();
        wait_for("question to the window", || {
            (asked.load(Ordering::SeqCst) == 1).then_some(())
        });
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(mac::title(window), TITLE, "the window stays");
        // The next request is a new one.
        ask_to_quit();
        wait_for("second question", || {
            (asked.load(Ordering::SeqCst) == 2).then_some(())
        });
        println!("mac_system_input: an app that stays: ok");
        stays.store(false, Ordering::SeqCst);
        ask_to_quit();
    }

    /// Ask the app to quit from another process, as a logout does.
    fn ask_to_quit() {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([QUIT, &std::process::id().to_string()])
            .status()
            .unwrap();
        assert!(status.success(), "the request to quit: {status}");
    }

    /// The other process.
    pub fn quit(process: i32) {
        // SAFETY: both methods have the signatures that AppKit documents.
        let sent: bool = unsafe {
            let app: Option<Retained<AnyObject>> = msg_send![
                class!(NSRunningApplication),
                runningApplicationWithProcessIdentifier: process,
            ];
            msg_send![&*app.expect("the app runs"), terminate]
        };
        assert!(sent, "macOS did not send the request");
    }

    /// Say why the test may have failed: behind a locked screen macOS makes no
    /// app the active one, and composed text reaches only that one.
    fn name_a_locked_screen() {
        // SAFETY: both methods have the signatures that AppKit documents, and
        // any thread may call them.
        let active: bool = unsafe {
            let app: Retained<AnyObject> =
                msg_send![class!(NSRunningApplication), currentApplication];
            msg_send![&*app, isActive]
        };
        if !active {
            eprintln!("mac_system_input: the app is not the active one. Is the screen locked?");
        }
    }

    pub fn run() {
        let value = Arc::new(Mutex::new(String::new()));
        let stays = Arc::new(AtomicBool::new(true));
        let asked = Arc::new(AtomicU32::new(0));
        let user = {
            let (value, stays, asked) = (value.clone(), stays.clone(), asked.clone());
            std::thread::spawn(move || {
                if std::panic::catch_unwind(|| play(&value, &stays, &asked)).is_err() {
                    name_a_locked_screen();
                    std::process::exit(1);
                }
            })
        };
        let window = WindowSpec::new("main")
            .title(TITLE)
            .size(320.0, 160.0)
            .on_close_requested(move || {
                asked.fetch_add(1, Ordering::SeqCst);
                if stays.load(Ordering::SeqCst) {
                    Close::Prevent
                } else {
                    Close::Allow
                }
            });
        App::new("dev.example.system-input")
            .window(window, move || {
                let value = value.clone();
                view! {
                    <input
                        style="position:absolute;left:10px;top:10px;width:200px;height:40px"
                        on:input={move |event: &div::Event| {
                            let field = event.current_target().unwrap();
                            let text = field.control_value().unwrap().unwrap_or_default();
                            *value.lock().unwrap() = text;
                        }}
                    />
                }
            })
            .run()
            .unwrap();
        user.join().unwrap();
        println!("mac_system_input: quit: ok");
    }
}

#[cfg(all(feature = "macos", target_os = "macos"))]
fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.as_slice() {
        [name, process] if name == check::QUIT => check::quit(process.parse().unwrap()),
        _ => check::run(),
    }
}

#[cfg(not(all(feature = "macos", target_os = "macos")))]
fn main() {}
