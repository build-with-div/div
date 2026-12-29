//! One real window whose size and state the application changes, whether
//! windows leave the screen with the event loop, and keys as Windows sends
//! them, compared with what pinned Chromium 147 calls the same keys
//! (`tests/fidelity/fixtures/native-keys-v1`).
//!
//! The test runs on a desktop object of its own, so nothing appears on the
//! screen, no other window loses the focus, and the keys reach only this
//! window. Maximizing and fullscreen run with `DIV_WINDOW_STATE=all` only: a
//! person's screen should not be taken by a test. Windows only.

#[cfg(all(feature = "windows", target_os = "windows"))]
mod windows {
    use div_platform::{
        ActionRequest, BackendPreference, KeyPhase, KeyboardInput, LoopWaker, NativeWindow,
        PlatformApplication, PlatformEvent, SoftwareFrame, TreeUpdate, WindowChange, WindowCommand,
        WindowController, WindowId, WindowOptions, WindowStatus,
    };
    use serde_json::Value;
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::rc::Rc;
    use std::time::Duration;
    use windows_sys::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetKeyboardState;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsWindowVisible, PostMessageW, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
    };

    const WINDOW: WindowId = WindowId(1);
    /// Opened for the end of the loop, which it outlasts.
    const LEFT_OPEN: WindowId = WindowId(2);

    /// What the window's application was told.
    #[derive(Default)]
    struct Told {
        size: (f64, f64),
        status: Option<WindowStatus>,
        presented: bool,
        keys: Vec<KeyboardInput>,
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
                    eprintln!("window_state: told of the size {:?}", told.size);
                }
                PlatformEvent::StatusChanged(status) => {
                    assert_ne!(told.status, Some(status), "a status that did not change");
                    told.status = Some(status);
                }
                PlatformEvent::Presented { .. } => told.presented = true,
                _ => {}
            }
            Ok(())
        }

        fn key_input(&mut self, input: KeyboardInput) -> Result<(), String> {
            self.told.borrow_mut().keys.push(input);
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
                pixels: vec![0x80; stride * height as usize].into(),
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
        /// A group and row of the capture: press and release the key.
        Key(String, Value),
    }

    fn until(what: &'static str, check: impl Fn(&Told) -> bool + 'static) -> Step {
        Step::Until(what, Box::new(check))
    }

    fn status(told: &Told) -> WindowStatus {
        told.status.unwrap_or_default()
    }

    struct Script {
        steps: VecDeque<Step>,
        told: Rc<RefCell<Told>>,
        window: isize,
        /// The handle of every window that opened.
        handles: Rc<RefCell<Vec<isize>>>,
        opened: bool,
        closing: bool,
        /// The keyup the script waits for, with its row.
        pressed: Option<(String, Value)>,
        keys: Rc<RefCell<usize>>,
    }

    impl Script {
        /// Set this thread's keyboard as the group has it and post one key.
        fn press(&self, group: &str, row: &Value) {
            let (vk, scan) = (
                row["vk"].as_u64().unwrap() as usize,
                row["scan"].as_u64().unwrap() as u32,
            );
            let mut keyboard = [0u8; 256];
            match group {
                "control" => (keyboard[0x11], keyboard[0xA2]) = (0x80, 0x80),
                _ => {}
            }
            let alt = group == "alt";
            if alt {
                (keyboard[0x12], keyboard[0xA4]) = (0x80, 0x80);
            }
            let extended = u32::from(scan >> 8 == 0xE0);
            let down = 1 | (scan & 0xFF) << 16 | extended << 24 | u32::from(alt) << 29;
            let messages = if alt {
                [WM_SYSKEYDOWN, WM_SYSKEYUP]
            } else {
                [WM_KEYDOWN, WM_KEYUP]
            };
            // SAFETY: the array has the 256 bytes the call reads, and the
            // messages carry plain values to this process's own window.
            unsafe {
                assert_ne!(SetKeyboardState(keyboard.as_ptr()), 0);
                for (message, bits) in messages.into_iter().zip([down, down | 3 << 30]) {
                    assert_ne!(
                        PostMessageW(self.window as _, message, vk, bits as i32 as isize),
                        0
                    );
                }
            }
        }

        /// The window's application saw the key as Chromium's page does.
        fn compare(group: &str, row: &Value, keys: &[KeyboardInput]) {
            let events = row["events"].as_array().unwrap();
            let seen: Vec<Value> = keys
                .iter()
                .map(|key| {
                    serde_json::json!([
                        if key.phase == KeyPhase::Down {
                            "keydown"
                        } else {
                            "keyup"
                        },
                        key.key_text,
                        key.physical.code,
                        key.key_code,
                        key.physical.location as i32,
                    ])
                })
                .collect();
            let expected: Vec<Value> = events
                .iter()
                .map(|event| Value::Array(event.as_array().unwrap()[..5].to_vec()))
                .collect();
            assert_eq!(seen, expected, "{group} {row}");
        }
    }

    impl WindowController for Script {
        fn started(&mut self, waker: LoopWaker) {
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_millis(5));
                waker.wake();
            });
        }

        fn window_opened(&mut self, id: WindowId, native: NativeWindow) {
            let handle = native.win32().expect("a Win32 window");
            // SAFETY: only reads the state of a live window.
            assert_ne!(unsafe { IsWindowVisible(handle as _) }, 0, "{id:?} shows");
            self.handles.borrow_mut().push(handle);
            if id == WINDOW {
                self.window = handle;
            }
        }

        fn take_commands(&mut self) -> Result<Vec<WindowCommand>, String> {
            if !self.opened {
                self.opened = true;
                return Ok(vec![open(WINDOW, self.told.clone())]);
            }
            if let Some((group, row)) = &self.pressed {
                let mut told = self.told.borrow_mut();
                if !told.keys.iter().any(|key| key.phase == KeyPhase::Up) {
                    return Ok(Vec::new());
                }
                Self::compare(group, row, &std::mem::take(&mut told.keys));
                *self.keys.borrow_mut() += 1;
                drop(told);
                self.pressed = None;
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
                    eprintln!("window_state: {change:?}");
                    vec![WindowCommand::Change(WINDOW, change)]
                }
                Step::Until(what, check) => {
                    if !check(&self.told.borrow()) {
                        self.steps.push_front(Step::Until(what, check));
                    } else {
                        eprintln!("window_state: {what}");
                    }
                    Vec::new()
                }
                Step::Key(group, row) => {
                    self.told.borrow_mut().keys.clear();
                    eprintln!("window_state: {group} {row}");
                    self.press(&group, &row);
                    self.pressed = Some((group, row));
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
                title: "div window_state test".into(),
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

    pub fn run() {
        let name: Vec<u16> = "div-window-state-test\0".encode_utf16().collect();
        // SAFETY: the name ends in a zero, the unused pointers are null, and
        // this thread has no window yet. The desktop lives until the process
        // ends.
        unsafe {
            let desktop = CreateDesktopW(
                name.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                0,
                0x1000_0000, // GENERIC_ALL
                std::ptr::null(),
            );
            assert!(!desktop.is_null(), "a desktop of its own");
            assert_ne!(SetThreadDesktop(desktop), 0, "the test runs on it");
        }
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(50));
            eprintln!("window_state: timed out after 50 s");
            std::process::exit(1);
        });

        let mut steps = VecDeque::from([
            until("shown at the size asked for", |told| {
                told.presented && told.size == (400.0, 300.0) && !status(told).minimized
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
            until("minimized", |told| status(told).minimized),
            Step::Change(WindowChange::Restore),
            until("restored with its size", |told| {
                !status(told).minimized && told.size == (500.0, 350.0)
            }),
        ]);
        if std::env::var("DIV_WINDOW_STATE").as_deref() == Ok("all") {
            steps.extend([
                Step::Change(WindowChange::Maximize),
                until("maximized", |told| {
                    status(told).maximized && told.size.0 > 500.0
                }),
                Step::Change(WindowChange::Fullscreen(true)),
                until("fullscreen", |told| status(told).fullscreen),
                Step::Change(WindowChange::Restore),
                until("maximized again", |told| {
                    status(told).maximized && !status(told).fullscreen
                }),
                Step::Change(WindowChange::Restore),
                until("back to its size", |told| {
                    status(told)
                        == WindowStatus {
                            focused: status(told).focused,
                            ..Default::default()
                        }
                        && told.size == (500.0, 350.0)
                }),
            ]);
        }
        let capture: Value = serde_json::from_str(include_str!(
            "../../../tests/fidelity/fixtures/native-keys-v1/chromium-windows.json"
        ))
        .unwrap();
        // The capture's layout decides what the keys type.
        // SAFETY: reads this thread's keyboard layout.
        let layout =
            unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout(0) }
                as usize;
        if layout >> 16 == 0x0409 {
            for (group, rows) in capture["groups"].as_object().unwrap() {
                // The system types a posted key without the Shift, Caps Lock
                // and Num Lock set for this thread, and a repeat needs the
                // key down for longer than one message; `key_names` has unit
                // tests for those groups.
                if ["plain", "control", "alt", "num_lock_off"].contains(&group.as_str()) {
                    let keys = rows.as_array().unwrap().iter();
                    steps.extend(keys.map(|row| Step::Key(group.clone(), row.clone())));
                }
            }
        } else {
            eprintln!("window_state: no keys, the capture has a US keyboard");
        }
        let wanted = steps
            .iter()
            .filter(|step| matches!(step, Step::Key(..)))
            .count();
        let keys = Rc::new(RefCell::new(0));
        let handles = Rc::new(RefCell::new(Vec::new()));
        div_platform::run_windows(Script {
            steps,
            told: Rc::default(),
            window: 0,
            handles: handles.clone(),
            opened: false,
            closing: false,
            pressed: None,
            keys: keys.clone(),
        })
        .expect("the event loop ran without error");
        assert_eq!(*keys.borrow(), wanted, "every key was compared");
        // An app may work on after the loop. Neither the window that closed
        // last nor one that was still open may stay on the screen until then.
        let handles = handles.borrow();
        assert_eq!(handles.len(), 2, "both windows opened");
        for handle in handles.iter() {
            // SAFETY: the call takes any value; a destroyed window is not
            // visible.
            let visible = unsafe { IsWindowVisible(*handle as _) };
            assert_eq!(visible, 0, "a window outlived the loop on the screen");
        }
        println!("window_state: ok, {wanted} keys");
    }
}

fn main() {
    #[cfg(all(feature = "windows", target_os = "windows"))]
    windows::run();
    #[cfg(not(all(feature = "windows", target_os = "windows")))]
    println!("window_state: skipped, it needs Windows and the `windows` feature");
}
