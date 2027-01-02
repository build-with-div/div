//! A real icon in a Mac's menu bar: what it shows, what its clicks mean and
//! what its menu does.
//!
//! An icon appears in the menu bar for about two seconds, and its menu opens
//! once. Without the features `macos` and `tray` on a Mac the test does
//! nothing.

#[cfg(all(feature = "macos", feature = "tray", target_os = "macos"))]
#[path = "support/mac_desktop.rs"]
mod mac_desktop;

#[cfg(all(feature = "macos", feature = "tray", target_os = "macos"))]
mod check {
    use crate::mac_desktop as mac;
    use div::menu::{Menu, MenuItem};
    use div::prelude::*;
    use div::tray::Tray;
    use div::{App, Image};
    use objc2::rc::Retained;
    use objc2::runtime::NSObject;
    use objc2::{class, define_class, msg_send, sel, MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::{
        NSApplication, NSButton, NSEvent, NSEventModifierFlags, NSEventType, NSMenu, NSView,
    };
    use objc2_foundation::{NSNotification, NSPoint, NSString};
    use std::cell::RefCell;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    const ICON: &[u8] = include_bytes!("../../../brand/icon/icon-64.png");

    thread_local! {
        /// The menu that is open.
        static OPEN: RefCell<Option<Retained<NSMenu>>> = const { RefCell::new(None) };
    }

    define_class!(
        // SAFETY: `NSObject` has no requirements for its subclasses, and this
        // one does not implement `Drop`.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        struct MenuWatcher;

        impl MenuWatcher {
            // SAFETY: an observer's method gets the notification, whose
            // object is the menu.
            #[unsafe(method(opened:))]
            fn opened(&self, notification: &NSNotification) {
                let menu = notification.object().and_then(|menu| menu.downcast().ok());
                OPEN.with(|open| *open.borrow_mut() = menu);
            }

            // SAFETY: as above.
            #[unsafe(method(closed:))]
            fn closed(&self, _: &NSNotification) {
                OPEN.with(|open| *open.borrow_mut() = None);
            }
        }
    );

    fn watch_menus(mtm: MainThreadMarker) {
        // SAFETY: the methods have these signatures, and the watcher lives as
        // long as the process.
        unsafe {
            let watcher: Retained<MenuWatcher> = msg_send![MenuWatcher::alloc(mtm), init];
            let center: Retained<NSObject> = msg_send![class!(NSNotificationCenter), defaultCenter];
            for (name, method) in [
                ("NSMenuDidBeginTrackingNotification", sel!(opened:)),
                ("NSMenuDidEndTrackingNotification", sel!(closed:)),
            ] {
                let _: () = msg_send![
                    &center,
                    addObserver: &*watcher,
                    selector: method,
                    name: &*NSString::from_str(name),
                    object: None::<&NSObject>,
                ];
            }
            std::mem::forget(watcher);
        }
    }

    /// What the icon's button shows.
    #[derive(Debug, Clone, PartialEq)]
    struct Shown {
        window: isize,
        tooltip: Option<String>,
        icon: Option<(f64, f64)>,
    }

    fn button_in(view: &NSView) -> Option<Retained<NSButton>> {
        view.subviews()
            .iter()
            .find_map(|child| match child.downcast::<NSButton>() {
                Ok(button) => Some(button),
                Err(view) => button_in(&view),
            })
    }

    fn shown() -> Option<Shown> {
        mac::on_main(|mtm| {
            let windows = NSApplication::sharedApplication(mtm).windows();
            let window = windows.iter().find(|window| {
                window
                    .class()
                    .name()
                    .to_bytes()
                    .ends_with(b"StatusBarWindow")
            })?;
            let content = window.contentView()?;
            let button = content
                .clone()
                .downcast::<NSButton>()
                .ok()
                .or_else(|| button_in(&content))?;
            Some(Shown {
                window: window.windowNumber(),
                tooltip: button.toolTip().map(|text| text.to_string()),
                icon: button
                    .image()
                    .map(|image| (image.size().width, image.size().height)),
            })
        })
    }

    /// Press and release a button of the mouse on the icon.
    fn click(window: isize, kinds: [NSEventType; 2]) {
        mac::with(window, |native, mtm| {
            let size = native.frame().size;
            for kind in kinds {
                let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
                    kind,
                    NSPoint::new(size.width / 2.0, size.height / 2.0),
                    NSEventModifierFlags::empty(),
                    0.0,
                    window,
                    None,
                    0,
                    1,
                    1.0,
                );
                NSApplication::sharedApplication(mtm).postEvent_atStart(&event.unwrap(), false);
            }
        })
        .expect("the icon's window");
    }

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

    type Log = Arc<Mutex<Vec<String>>>;

    fn play(log: &Log) {
        let logged = |what: &str| {
            wait_for(what, || {
                log.lock()
                    .unwrap()
                    .iter()
                    .any(|line| line == what)
                    .then_some(())
            });
        };
        logged("available");
        mac::on_main(watch_menus);
        let icon = wait_for("icon", || {
            shown().filter(|shown| shown.tooltip.as_deref() == Some("0 unread"))
        });
        assert_eq!(icon.icon, Some((18.0, 18.0)), "the icon's size in points");
        println!("mac_tray: an icon with a tooltip: ok");

        // AppKit drops a press on a window that has only just appeared.
        std::thread::sleep(Duration::from_millis(400));
        click(
            icon.window,
            [NSEventType::LeftMouseDown, NSEventType::LeftMouseUp],
        );
        logged("click");
        wait_for("new tooltip", || {
            shown().filter(|shown| shown.tooltip.as_deref() == Some("1 unread"))
        });
        println!("mac_tray: a click and a change: ok");

        click(
            icon.window,
            [NSEventType::RightMouseDown, NSEventType::RightMouseUp],
        );
        let titles = wait_for("menu", || {
            mac::on_main(|_| {
                OPEN.with(|open| {
                    let open = open.borrow();
                    let items = open.as_ref()?.itemArray();
                    Some(
                        items
                            .iter()
                            .map(|item| item.title().to_string())
                            .collect::<Vec<_>>(),
                    )
                })
            })
        });
        assert_eq!(titles, ["Mark all as read", "Quit"]);
        mac::on_main(|_| {
            let menu = OPEN.with(|open| open.borrow().clone()).unwrap();
            menu.cancelTracking();
            menu.performActionForItemAtIndex(0);
        });
        logged("read");
        wait_for("tooltip after the menu", || {
            shown().filter(|shown| shown.tooltip.as_deref() == Some("0 unread"))
        });
        wait_for("closed menu", || {
            mac::on_main(|_| OPEN.with(|open| open.borrow().is_none())).then_some(())
        });
        assert_eq!(
            *log.lock().unwrap(),
            ["available", "click", "read"],
            "each once, and a secondary click opens the menu and nothing else"
        );
        println!("mac_tray: the menu: ok");
        mac::on_main(|mtm| {
            for window in NSApplication::sharedApplication(mtm).windows() {
                if window.title().to_string() == "Div tray test" {
                    window.performClose(None);
                }
            }
        });
    }

    pub fn run() {
        let log = Log::default();
        let user = {
            let log = log.clone();
            std::thread::spawn(move || {
                if std::panic::catch_unwind(|| play(&log)).is_err() {
                    eprintln!("mac_tray: the app was told {:?}", log.lock().unwrap());
                    std::process::exit(1);
                }
            })
        };
        let unread = create_signal(0);
        let note = move |log: &Log, line: &str| log.lock().unwrap().push(line.into());
        let (clicks, reads) = (log.clone(), log.clone());
        let tray = Tray::new(Image::from_bytes(ICON).unwrap())
            .tooltip("0 unread")
            .on_click(move || {
                note(&clicks, "click");
                unread.update(|count| *count += 1);
            })
            .menu(move || {
                let reads = reads.clone();
                Menu::new()
                    .item(MenuItem::new("Mark all as &read").on_select(move || {
                        note(&reads, "read");
                        unread.set(0);
                    }))
                    .item(MenuItem::new("&Quit"))
            })
            .show()
            .unwrap();
        create_effect(move || tray.set_tooltip(format!("{} unread", unread.get())));
        create_effect(move || {
            if tray.is_available() {
                note(&log, "available");
            }
        });
        App::new("dev.example.tray-test")
            .window(
                WindowSpec::new("main")
                    .title("Div tray test")
                    .size(240.0, 120.0),
                || view! { <p>"The icon is in the menu bar."</p> },
            )
            .run()
            .unwrap();
        user.join().unwrap();
        println!("mac_tray: the end: ok");
    }
}

#[cfg(all(feature = "macos", feature = "tray", target_os = "macos"))]
fn main() {
    check::run();
}

#[cfg(not(all(feature = "macos", feature = "tray", target_os = "macos")))]
fn main() {}
