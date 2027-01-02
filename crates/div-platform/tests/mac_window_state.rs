//! One real window on macOS whose size and state the application changes, and
//! whether windows leave the screen with the event loop. `window_state.rs` has
//! the same steps for Windows.
//!
//! Small windows show for about three seconds, and one goes to the Dock and
//! back. Maximizing and fullscreen run with `DIV_WINDOW_STATE=all` only: a
//! person's screen should not be taken by a test. Without the feature `macos`
//! on a Mac the test does nothing.

#[cfg(all(feature = "macos", target_os = "macos"))]
mod macos {
    use div_platform::{
        ActionRequest, BackendPreference, LoopWaker, NativeWindow, PlatformApplication,
        PlatformEvent, SoftwareFrame, TreeUpdate, WindowChange, WindowCommand, WindowController,
        WindowId, WindowOptions, WindowStatus,
    };
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send, MainThreadMarker};
    use objc2_app_kit::NSApplication;
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;
    use std::time::Duration;

    const WINDOW: WindowId = WindowId(1);
    /// Opened for the end of the loop, which it outlasts.
    const LEFT_OPEN: WindowId = WindowId(2);
    const TITLE: &str = "div mac_window_state test";

    /// What the window's application was told.
    #[derive(Default)]
    struct Told {
        size: (f64, f64),
        status: Option<WindowStatus>,
        presented: bool,
        was_maximized: bool,
    }

    impl Told {
        fn status(&self) -> WindowStatus {
            self.status.unwrap_or_default()
        }
    }

    struct Painter {
        told: Rc<RefCell<Told>>,
        viewport: Option<div_geometry::ViewportMetrics>,
    }

    impl PlatformApplication for Painter {
        fn event(&mut self, event: PlatformEvent) -> Result<(), String> {
            let mut told = self.told.borrow_mut();
            match event {
                PlatformEvent::Resized(viewport) => {
                    self.viewport = Some(viewport);
                    told.size = (viewport.logical_width(), viewport.logical_height());
                }
                PlatformEvent::StatusChanged(status) => {
                    assert_ne!(told.status, Some(status), "a status that did not change");
                    eprintln!("mac_window_state: told of {status:?}");
                    told.was_maximized |= status.maximized;
                    told.status = Some(status);
                }
                PlatformEvent::Presented { .. } => told.presented = true,
                _ => {}
            }
            Ok(())
        }

        fn render(&mut self, _time_ms: f64) -> Result<SoftwareFrame, String> {
            let viewport = self.viewport.ok_or("no size yet")?;
            let (width, height) = (viewport.physical_width(), viewport.physical_height());
            let stride = width as usize * 4;
            Ok(SoftwareFrame {
                width,
                height,
                viewport,
                stride,
                pixels: vec![0xff; stride * height as usize].into(),
                damage: None,
            })
        }

        fn exit_requested(&self) -> bool {
            false
        }

        fn accessibility_update(&mut self) -> Result<TreeUpdate, String> {
            Err("no accessibility tree".into())
        }

        fn accessibility_action(&mut self, _request: ActionRequest) -> Result<(), String> {
            Ok(())
        }
    }

    type Check = Box<dyn Fn(&Told) -> bool>;

    enum Step {
        Change(WindowChange),
        /// Wait until the application was told this.
        Until(&'static str, Check),
    }

    fn until(what: &'static str, check: impl Fn(&Told) -> bool + 'static) -> Step {
        Step::Until(what, Box::new(check))
    }

    struct Script {
        steps: VecDeque<Step>,
        told: Rc<RefCell<Told>>,
        opened: bool,
        closing: bool,
    }

    impl WindowController for Script {
        fn started(&mut self, waker: LoopWaker) {
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_millis(5));
                waker.wake();
            });
        }

        fn window_opened(&mut self, id: WindowId, _native: NativeWindow) {
            assert!(visible() > 0, "{id:?} shows");
        }

        fn take_commands(&mut self) -> Result<Vec<WindowCommand>, String> {
            if !self.opened {
                self.opened = true;
                return Ok(vec![open(WINDOW, self.told.clone())]);
            }
            let Some(step) = self.steps.pop_front() else {
                if std::mem::replace(&mut self.closing, true) {
                    return Ok(Vec::new());
                }
                return Ok(vec![
                    open(LEFT_OPEN, Rc::default()),
                    WindowCommand::Close(WINDOW),
                ]);
            };
            Ok(match step {
                Step::Change(change) => {
                    eprintln!("mac_window_state: {change:?}");
                    vec![WindowCommand::Change(WINDOW, change)]
                }
                Step::Until(what, check) => {
                    if check(&self.told.borrow()) {
                        eprintln!("mac_window_state: {what}");
                    } else {
                        self.steps.push_front(Step::Until(what, check));
                    }
                    Vec::new()
                }
            })
        }

        /// End the loop with one window just closed and one still open.
        fn exit_requested(&self, open_windows: usize) -> bool {
            self.closing && open_windows == 1
        }
    }

    fn open(id: WindowId, told: Rc<RefCell<Told>>) -> WindowCommand {
        WindowCommand::Open {
            id,
            options: WindowOptions {
                title: TITLE.into(),
                width: 400.0,
                height: 300.0,
                backend: BackendPreference::Software,
                ..WindowOptions::default()
            },
            application: Box::new(Painter {
                told,
                viewport: None,
            }),
        }
    }

    /// How many of the test's windows are on the screen.
    fn visible() -> usize {
        let mtm = MainThreadMarker::new().expect("the main thread");
        let windows = NSApplication::sharedApplication(mtm).windows();
        windows
            .iter()
            .filter(|window| window.isVisible() && window.title().to_string() == TITLE)
            .count()
    }

    /// Say why the test may have failed: behind a locked screen macOS makes no
    /// app the active one, and minimizes none.
    fn name_a_locked_screen() {
        // SAFETY: both methods have the signatures that AppKit documents, and
        // any thread may call them.
        let active: bool = unsafe {
            let app: Retained<AnyObject> =
                msg_send![class!(NSRunningApplication), currentApplication];
            msg_send![&*app, isActive]
        };
        if !active {
            eprintln!("mac_window_state: the app is not the active one. Is the screen locked?");
        }
    }

    pub fn run() {
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(50));
            eprintln!("mac_window_state: timed out after 50 s");
            name_a_locked_screen();
            std::process::exit(1);
        });
        let mut steps = VecDeque::from([
            until("shown at the size asked for", |told| {
                told.presented && told.size == (400.0, 300.0) && !told.status().minimized
            }),
            Step::Change(WindowChange::Size(500.0, 350.0)),
            until("resized", |told| told.size == (500.0, 350.0)),
            Step::Change(WindowChange::MinSize(Some((450.0, 320.0)))),
            Step::Change(WindowChange::Size(100.0, 100.0)),
            until("no smaller than its limit", |told| {
                told.size == (450.0, 320.0)
            }),
            Step::Change(WindowChange::MinSize(None)),
            Step::Change(WindowChange::MaxSize(Some((420.0, 310.0)))),
            until("shrunk to a new limit", |told| told.size == (420.0, 310.0)),
            Step::Change(WindowChange::MaxSize(None)),
            Step::Change(WindowChange::Size(500.0, 350.0)),
            until("resized back", |told| told.size == (500.0, 350.0)),
            Step::Change(WindowChange::Minimize),
            until("minimized", |told| told.status().minimized),
            Step::Change(WindowChange::Restore),
            until("restored with its size", |told| {
                // Not even at its largest size was it maximized.
                assert!(
                    !told.was_maximized,
                    "a window at its limit is not maximized"
                );
                !told.status().minimized && told.size == (500.0, 350.0)
            }),
        ]);
        if std::env::var("DIV_WINDOW_STATE").as_deref() == Ok("all") {
            steps.extend([
                Step::Change(WindowChange::Maximize),
                until("maximized", |told| {
                    told.status().maximized && told.size.0 > 500.0
                }),
                Step::Change(WindowChange::Fullscreen(true)),
                until("fullscreen", |told| told.status().fullscreen),
                Step::Change(WindowChange::Restore),
                until("maximized again", |told| {
                    told.status().maximized && !told.status().fullscreen
                }),
                Step::Change(WindowChange::Restore),
                until("back to its size", |told| {
                    let status = told.status();
                    !(status.maximized || status.minimized || status.fullscreen)
                        && told.size == (500.0, 350.0)
                }),
            ]);
        }
        div_platform::run_windows(Script {
            steps,
            told: Rc::default(),
            opened: false,
            closing: false,
        })
        .expect("the event loop ran without error");
        // An app may work on after the loop. Neither the window that closed
        // last nor one that was still open may stay on the screen until then.
        assert_eq!(visible(), 0, "a window outlived the loop on the screen");
        println!("mac_window_state: ok");
    }
}

fn main() {
    #[cfg(all(feature = "macos", target_os = "macos"))]
    macos::run();
    #[cfg(not(all(feature = "macos", target_os = "macos")))]
    println!("mac_window_state: skipped, it needs macOS and the `macos` feature");
}
