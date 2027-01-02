//! A select's list, a date picker and an element's menu open as windows of
//! their own beside a real window: input that the system delivers opens
//! them, they appear where the page has them, a choice in them reaches the
//! page, and they go away with a choice, a press outside, Escape and the
//! app's close.
//!
//! winit needs the main thread, so this test has its own `main`, and a second
//! thread plays the user: it knows the app only by the system's windows.
//!
//! On Windows the test runs on a desktop object of its own, so nothing
//! appears on the screen, no other window loses the focus, and the messages
//! go only to this test's windows. On X11 it moves the pointer and types, so
//! it opens a window only where `DIV_X11_INPUT` is set: on an X server of its
//! own with a window manager and xdotool, never on a desktop that somebody
//! works at:
//!
//! ```sh
//! DIV_X11_INPUT=1 xvfb-run --auto-servernum tools/platform/x11_window_manager.sh \
//!     cargo test --package divui --features "linux menu" --test popup_windows
//! ```
//!
//! On macOS it posts events to its own windows, so neither the pointer nor
//! another app is touched, but the window does come to the front.
//!
//! On Windows `DIV_POPUP_PICTURES` names a folder that gets what each popup
//! window drew, as `PrintWindow` returns it.

#[cfg(any(
    all(feature = "windows", target_os = "windows"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "linux", target_os = "linux")
))]
mod check {
    use crate::system;
    use div::{App, Document, Element, LogicalSize, StylePreset};
    use std::process::exit;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    pub const TITLE: &str = "Div popup windows";
    const SIZE: (f64, f64) = (300.0, 200.0);
    /// The controls' boxes in the page: left, top, width and height. The
    /// select and the date field are at the lower edge, so that their popups
    /// lie outside the window.
    const SELECT: [i32; 4] = [10, 170, 120, 20];
    const DATE: [i32; 4] = [150, 170, 130, 20];
    #[cfg(feature = "menu")]
    const TARGET: [i32; 4] = [10, 10, 100, 40];
    /// A point of the page with nothing on it.
    const OUTSIDE: (f64, f64) = (200.0, 60.0);

    /// A window's client area on the screen, in physical pixels.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Area {
        pub x: i32,
        pub y: i32,
        pub width: i32,
        pub height: i32,
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub enum Button {
        Left,
        #[cfg_attr(not(feature = "menu"), allow(dead_code))]
        Right,
    }

    /// What the page was told, in order.
    type Log = Arc<Mutex<Vec<String>>>;

    fn add(document: &Document, tag: &str, [left, top, width, height]: [i32; 4]) -> Element {
        let element = Element::create(document, tag).unwrap();
        let style = format!(
            "position: absolute; left: {left}px; top: {top}px; width: {width}px; \
             height: {height}px; box-sizing: border-box; margin: 0; background-color: #ddd"
        );
        element.set_attribute("style", &style).unwrap();
        document.body().append_child(&element).unwrap();
        element
    }

    fn log_changes(element: &Element, name: &'static str, log: &Log) {
        let (control, log) = (element.clone(), log.clone());
        element
            .on("change", move |_| {
                let value = control.control_value().unwrap().unwrap_or_default();
                log.lock().unwrap().push(format!("{name} {value}"));
            })
            .unwrap();
    }

    fn page(document: &Document, log: &Log) {
        document.body().set_attribute("style", "margin: 0").unwrap();
        let select = add(document, "select", SELECT);
        for name in ["A", "B", "C"] {
            let option = Element::create(document, "option").unwrap();
            option.set_text(name).unwrap();
            select.append_child(&option).unwrap();
        }
        log_changes(&select, "select", log);
        let date = add(document, "input", DATE);
        date.set_attribute("type", "date").unwrap();
        date.set_attribute("value", "2026-01-14").unwrap();
        log_changes(&date, "date", log);
        #[cfg(feature = "menu")]
        {
            use div::menu::{Menu, MenuItem};
            let target = add(document, "div", TARGET);
            let log = log.clone();
            target
                .set_context_menu(move || {
                    let item = |name: &'static str| {
                        let log = log.clone();
                        MenuItem::new(name)
                            .on_select(move || log.lock().unwrap().push(format!("menu {name}")))
                    };
                    Menu::new().item(item("Copy")).item(item("Paste"))
                })
                .unwrap();
        }
        let log = log.clone();
        document.on_error(move |error| {
            log.lock()
                .unwrap()
                .push(format!("error: {}", error.message));
        });
    }

    /// The person at the window.
    struct User {
        owner: system::Window,
        log: Log,
        scale: f64,
    }

    impl User {
        /// Wait until `check` has an answer.
        fn until<T>(&self, what: &str, mut check: impl FnMut() -> Option<T>) -> T {
            let start = Instant::now();
            loop {
                if let Some(value) = check() {
                    return value;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(10),
                    "{what}: not within 10 s; windows {:?}, the page was told {:?}",
                    system::windows()
                        .into_iter()
                        .map(|window| (window, system::area(window)))
                        .collect::<Vec<_>>(),
                    self.log.lock().unwrap()
                );
                std::thread::sleep(Duration::from_millis(20));
            }
        }

        fn popups(&self) -> Vec<system::Window> {
            let mut windows = system::windows();
            windows.retain(|window| *window != self.owner);
            windows
        }

        /// Press and release at a point of the page.
        fn press(&self, button: Button, x: f64, y: f64) {
            let [x, y] = [x, y].map(|at| (at * self.scale).round() as i32);
            system::click(self.owner, button, x, y);
        }

        /// The one popup window that opens, and where it is from the owner's
        /// client area, in physical pixels.
        fn opened(&self, what: &str) -> (system::Window, Area) {
            let popup = self.until(&format!("{what} opens a window"), || {
                let popups = self.popups();
                assert!(popups.len() < 2, "{what}: {} popup windows", popups.len());
                popups.first().copied()
            });
            let (area, owner) = (system::area(popup), system::area(self.owner));
            let (area, owner) = (area.unwrap(), owner.unwrap());
            let area = Area {
                x: area.x - owner.x,
                y: area.y - owner.y,
                ..area
            };
            println!(
                "popup_windows: {what} opened {area:?}, scale {}",
                self.scale
            );
            system::check_popup(popup, self.owner, what);
            (popup, area)
        }

        fn closed(&self, how: &str) {
            self.until(&format!("{how} closes the popup's window"), || {
                self.popups().is_empty().then_some(())
            });
            println!("popup_windows: {how} closed it");
        }

        /// The page was told exactly this since the last time.
        fn told(&self, expected: &[&str]) {
            let what = format!("the page is told {expected:?}");
            self.until(&what, || {
                (self.log.lock().unwrap().len() >= expected.len()).then_some(())
            });
            assert_eq!(std::mem::take(&mut *self.log.lock().unwrap()), expected);
        }

        fn logical(&self, value: i32) -> i32 {
            (f64::from(value) * self.scale).round() as i32
        }

        /// Open the select's list; it is below the select, outside the window.
        fn open_list(&self) -> (system::Window, Area) {
            let [left, top, width, height] = SELECT;
            self.press(Button::Left, f64::from(left + 40), f64::from(top + 10));
            let (list, area) = self.opened("the select");
            assert_eq!(area.x, self.logical(left));
            assert_eq!(area.y, self.logical(top + height));
            assert_eq!(area.width, self.logical(width));
            (list, area)
        }

        fn run(&self) {
            let (list, area) = self.open_list();
            // The last of three options.
            system::click(list, Button::Left, area.width / 2, area.height * 5 / 6);
            self.closed("a choice");
            self.told(&["select C"]);

            self.open_list();
            self.press(Button::Left, OUTSIDE.0, OUTSIDE.1);
            self.closed("a press outside");
            self.open_list();
            system::escape(self.owner);
            self.closed("Escape");
            // The list would stay behind.
            self.open_list();
            let before = system::area(self.owner).unwrap();
            system::move_by(self.owner, 40, 30);
            self.closed("a move of the window");
            let after = system::area(self.owner).unwrap();
            assert_ne!((after.x, after.y), (before.x, before.y));
            self.told(&[]);

            let [left, top, width, height] = DATE;
            self.press(
                Button::Left,
                f64::from(left + width - 12),
                f64::from(top + 10),
            );
            let (picker, area) = self.opened("the date field");
            assert_eq!(area.x, self.logical(left));
            assert_eq!(area.y, self.logical(top + height));
            // The 14th is in the middle of January 2026; the 22nd is a week
            // and a day later, one row below and one column to the right.
            let (x, y) = (area.width / 2, area.height / 2);
            system::click(
                picker,
                Button::Left,
                x + self.logical(32),
                y + self.logical(28),
            );
            self.closed("a day");
            self.told(&["date 2026-01-22"]);

            #[cfg(feature = "menu")]
            {
                let (x, y) = (TARGET[0] + 30, TARGET[1] + 20);
                self.press(Button::Right, f64::from(x), f64::from(y));
                let (menu, area) = self.opened("the context menu");
                assert_eq!((area.x, area.y), (self.logical(x), self.logical(y)));
                // The last of two items.
                system::click(menu, Button::Left, area.width / 2, area.height * 3 / 4);
                self.closed("a menu item");
                self.told(&["menu Paste"]);
            }

            self.open_list();
            self.told(&[]);
            system::close(self.owner);
        }
    }

    /// The app ends normally or not at all.
    pub fn run() {
        system::prepare();
        let log = Log::default();
        let app = App::builder()
            .title(TITLE)
            .size(LogicalSize::new(SIZE.0, SIZE.1))
            .style_preset(StylePreset::BROWSER)
            .build()
            .unwrap();
        page(app.document(), &log);
        let user = {
            let log = log.clone();
            std::thread::spawn(move || {
                let played = std::panic::catch_unwind(|| {
                    system::prepare_user();
                    let start = Instant::now();
                    let owner = loop {
                        if let Some(owner) = system::ready() {
                            break owner;
                        }
                        assert!(start.elapsed() < Duration::from_secs(30), "no window");
                        std::thread::sleep(Duration::from_millis(20));
                    };
                    let scale = f64::from(system::area(owner).unwrap().width) / SIZE.0;
                    User { owner, log, scale }.run();
                    println!("popup_windows: asked the window to close");
                });
                if played.is_err() {
                    exit(1);
                }
                std::thread::sleep(Duration::from_secs(10));
                eprintln!("popup_windows: still running 10 s after the window was closed");
                exit(1);
            })
        };
        app.run_document().unwrap();
        assert!(!user.is_finished());
        assert_eq!(*log.lock().unwrap(), [""; 0]);
        let left: Vec<_> = system::windows()
            .into_iter()
            .map(|window| (window, system::area(window)))
            .collect();
        assert!(left.is_empty(), "windows are left: {left:?}");
        println!("popup_windows: ok");
    }
}

#[cfg(all(feature = "windows", target_os = "windows"))]
mod system {
    use crate::check::{Area, Button, TITLE};
    use std::sync::OnceLock;
    use windows::core::{w, BOOL};
    use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        ClientToScreen, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject,
        BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS,
    };
    use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
    use windows::Win32::System::StationsAndDesktops::{
        CreateDesktopW, EnumDesktopWindows, SetThreadDesktop, DESKTOP_CONTROL_FLAGS, HDESK,
    };
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetClientRect, GetForegroundWindow, GetWindow, GetWindowLongPtrW,
        GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, PostMessageW,
        SetWindowPos, GWL_EXSTYLE, GW_OWNER, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, WM_CLOSE,
        WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONDOWN,
        WM_RBUTTONUP, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };

    /// A window's handle, which other threads may use.
    pub type Window = isize;

    static DESKTOP: OnceLock<isize> = OnceLock::new();

    fn hwnd(window: Window) -> HWND {
        HWND(window as _)
    }

    /// Give the test a desktop of its own before it has a window.
    pub fn prepare() {
        // SAFETY: the name is a static string and the other pointers are
        // absent. The desktop lives until the process ends.
        let desktop = unsafe {
            CreateDesktopW(
                w!("div-popup-windows-test"),
                None,
                None,
                DESKTOP_CONTROL_FLAGS(0),
                0x1000_0000, // GENERIC_ALL
                None,
            )
        };
        DESKTOP
            .set(desktop.expect("a desktop of its own").0 as isize)
            .unwrap();
        prepare_user();
    }

    fn desktop() -> HDESK {
        HDESK(*DESKTOP.get().expect("the test's desktop") as _)
    }

    /// Each thread is put on a desktop by itself.
    pub fn prepare_user() {
        // SAFETY: the desktop is open, and this thread has no window yet.
        unsafe { SetThreadDesktop(desktop()) }.expect("the thread is on the test's desktop");
    }

    /// The visible windows that winit made for this process.
    pub fn windows() -> Vec<Window> {
        unsafe extern "system" fn each(window: HWND, found: LPARAM) -> BOOL {
            let (mut process, mut class) = (0, [0u16; 64]);
            // SAFETY: the calls write only to the locals passed, and `found`
            // is the list of the caller, which waits for this.
            unsafe {
                GetWindowThreadProcessId(window, Some(&mut process));
                let length = GetClassNameW(window, &mut class) as usize;
                if process == GetCurrentProcessId()
                    && IsWindowVisible(window).as_bool()
                    && String::from_utf16_lossy(&class[..length]) == "Window Class"
                {
                    (*(found.0 as *mut Vec<Window>)).push(window.0 as isize);
                }
            }
            true.into()
        }
        let mut found: Vec<Window> = Vec::new();
        // SAFETY: `each` gets the list while this call runs. An empty desktop
        // counts as an error, which leaves the list empty.
        let _ = unsafe {
            EnumDesktopWindows(Some(desktop()), Some(each), LPARAM(&raw mut found as isize))
        };
        found
    }

    /// The app's window once it is there.
    pub fn ready() -> Option<Window> {
        windows().into_iter().find(|window| {
            let mut title = [0u16; 64];
            // SAFETY: the call writes only to the array.
            let length = unsafe { GetWindowTextW(hwnd(*window), &mut title) } as usize;
            String::from_utf16_lossy(&title[..length]) == TITLE && drawn(&picture(*window))
        })
    }

    pub fn area(window: Window) -> Option<Area> {
        let (mut origin, mut size) = (POINT::default(), RECT::default());
        // SAFETY: the calls write only to the locals passed.
        unsafe {
            GetClientRect(hwnd(window), &mut size).ok()?;
            ClientToScreen(hwnd(window), &mut origin).ok().ok()?;
        }
        Some(Area {
            x: origin.x,
            y: origin.y,
            width: size.right,
            height: size.bottom,
        })
    }

    fn post(window: Window, message: u32, key: usize, bits: isize) {
        // SAFETY: the message carries plain values to this process's window.
        unsafe { PostMessageW(Some(hwnd(window)), message, WPARAM(key), LPARAM(bits)) }
            .expect("post a message");
    }

    pub fn click(window: Window, button: Button, x: i32, y: i32) {
        let at = ((y as isize) << 16) | (x as isize & 0xFFFF);
        let (down, up, held) = match button {
            Button::Left => (WM_LBUTTONDOWN, WM_LBUTTONUP, 1),
            Button::Right => (WM_RBUTTONDOWN, WM_RBUTTONUP, 2),
        };
        post(window, WM_MOUSEMOVE, 0, at);
        post(window, down, held, at);
        post(window, up, 0, at);
    }

    pub fn escape(window: Window) {
        post(window, WM_KEYDOWN, 0x1B, 0x0001_0001);
        post(window, WM_KEYUP, 0x1B, 0xC001_0001_u32 as i32 as isize);
    }

    /// Move the window as its title bar does, without activating it.
    pub fn move_by(window: Window, x: i32, y: i32) {
        let mut at = RECT::default();
        // SAFETY: the calls read and write only the local and the window.
        unsafe {
            GetWindowRect(hwnd(window), &mut at).unwrap();
            let flags = SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER;
            SetWindowPos(hwnd(window), None, at.left + x, at.top + y, 0, 0, flags).unwrap();
        }
    }

    pub fn close(window: Window) {
        post(window, WM_CLOSE, 0, 0);
    }

    /// What the window draws into a bitmap of the test's own: width, height
    /// and BGRX pixels.
    type Picture = (i32, i32, Vec<[u8; 4]>);

    fn picture(window: Window) -> Picture {
        let Some(Area { width, height, .. }) = area(window) else {
            return (0, 0, Vec::new());
        };
        if width == 0 || height == 0 {
            return (0, 0, Vec::new());
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        // SAFETY: the bitmap has width * height pixels of four bytes, which
        // are read before it is deleted. PW_CLIENTONLY is 1.
        unsafe {
            let context = CreateCompatibleDC(None);
            let bitmap =
                CreateDIBSection(Some(context), &info, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
            let before = SelectObject(context, bitmap.into());
            let printed = PrintWindow(hwnd(window), context, PRINT_WINDOW_FLAGS(1)).as_bool();
            let length = if printed { width * height } else { 0 };
            let pixels =
                std::slice::from_raw_parts(bits.cast::<[u8; 4]>(), length as usize).to_vec();
            SelectObject(context, before);
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(context);
            (width, height, pixels)
        }
    }

    /// The bitmap starts black, and the page is not.
    fn drawn((_, _, pixels): &Picture) -> bool {
        pixels
            .iter()
            .any(|pixel| pixel[..3].iter().any(|channel| *channel > 200))
    }

    fn save(folder: &str, what: &str, (width, height, pixels): &Picture) {
        let mut file = Vec::from(*b"BM");
        for value in [54 + pixels.len() as u32 * 4, 0, 54, 40] {
            file.extend(value.to_le_bytes());
        }
        for value in [*width, -height, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
            file.extend(value.to_le_bytes());
        }
        file.extend(pixels.as_flattened());
        let name = format!("{}.bmp", what.replace(' ', "-"));
        std::fs::write(std::path::Path::new(folder).join(name), file).unwrap();
    }

    /// The popup belongs to its owner, takes no activation and shows its
    /// content.
    pub fn check_popup(popup: Window, owner: Window, what: &str) {
        // SAFETY: reads properties of this process's windows.
        let (belongs_to, style, active) = unsafe {
            (
                GetWindow(hwnd(popup), GW_OWNER).unwrap_or_default(),
                GetWindowLongPtrW(hwnd(popup), GWL_EXSTYLE) as u32,
                GetForegroundWindow(),
            )
        };
        assert_eq!(belongs_to, hwnd(owner), "{what}: the popup's owner");
        let wanted = WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0;
        assert_eq!(style & wanted, wanted, "{what}: {style:#x}");
        assert_ne!(active, hwnd(popup), "{what}: the popup is active");
        let picture = picture(popup);
        if let Ok(folder) = std::env::var("DIV_POPUP_PICTURES") {
            save(&folder, what, &picture);
            save(&folder, &format!("{what} page"), &self::picture(owner));
        }
        assert!(drawn(&picture), "{what}: the popup's window is blank");
        // Text: dark pixels on a light ground.
        let dark = |pixel: &&[u8; 4]| pixel[..3].iter().all(|channel| *channel < 110);
        let dark = picture.2.iter().filter(dark).count();
        assert!(dark > 10, "{what}: {dark} dark pixels");
        assert!(dark < picture.2.len() / 2, "{what}: {dark} dark pixels");
    }
}

#[cfg(all(feature = "macos", target_os = "macos"))]
#[path = "support/mac_desktop.rs"]
mod mac_desktop;

#[cfg(all(feature = "macos", target_os = "macos"))]
mod system {
    use crate::check::{Area, Button, TITLE};
    use crate::mac_desktop as mac;

    pub type Window = mac::Window;

    pub fn prepare() {}

    pub fn prepare_user() {}

    pub fn windows() -> Vec<Window> {
        mac::windows()
    }

    /// The app's window once it shows a frame.
    pub fn ready() -> Option<Window> {
        mac::windows()
            .into_iter()
            .find(|window| mac::title(*window) == TITLE && mac::shows_a_frame(*window))
    }

    pub fn area(window: Window) -> Option<Area> {
        mac::area(window).map(|[x, y, width, height]| Area {
            x,
            y,
            width,
            height,
        })
    }

    pub fn click(window: Window, button: Button, x: i32, y: i32) {
        // AppKit drops a press on a window that has only just appeared. A
        // person takes longer to get there.
        std::thread::sleep(std::time::Duration::from_millis(150));
        // An event made for the right button has the number of the left one.
        // On a Mac the left one with Control held is a right click too.
        mac::click(window, button == Button::Right, x, y);
    }

    pub fn escape(window: Window) {
        mac::press(window, "\u{1b}", 53);
    }

    pub fn move_by(window: Window, x: i32, y: i32) {
        mac::move_by(window, x, y);
    }

    pub fn close(window: Window) {
        mac::close(window);
    }

    /// The popup belongs to its owner, cannot take the keyboard and shows its
    /// content.
    pub fn check_popup(popup: Window, owner: Window, what: &str) {
        assert_eq!(mac::parent(popup), Some(owner), "{what}: the popup's owner");
        assert!(
            !mac::can_take_the_keyboard(popup),
            "{what}: the popup can take the keyboard"
        );
        // Text: dark pixels on a light ground.
        let (_, _, pixels) = mac::frame(popup);
        let dark = |pixel: &&[u8; 4]| pixel[..3].iter().all(|channel| *channel < 110);
        let dark = pixels.iter().filter(dark).count();
        assert!(dark > 10, "{what}: {dark} dark pixels");
        assert!(dark < pixels.len() / 2, "{what}: {dark} dark pixels");
    }
}

#[cfg(all(feature = "linux", target_os = "linux"))]
mod system {
    use crate::check::{Area, Button, TITLE};
    use std::process::Command;

    /// A window's XID as xdotool prints it.
    pub type Window = u64;

    fn xdotool(arguments: &[&str]) -> Option<String> {
        let output = Command::new("xdotool").args(arguments).output();
        let output = output.expect("run xdotool");
        output
            .status
            .success()
            .then(|| String::from_utf8(output.stdout).unwrap().trim().to_owned())
    }

    fn act(arguments: &[&str]) {
        assert!(xdotool(arguments).is_some(), "xdotool {arguments:?}");
    }

    pub fn prepare() {}

    pub fn prepare_user() {}

    /// The visible windows of this process.
    pub fn windows() -> Vec<Window> {
        let process = std::process::id().to_string();
        // It fails when it finds none.
        let found = xdotool(&["search", "--all", "--onlyvisible", "--pid", &process]);
        found
            .unwrap_or_default()
            .lines()
            .map(|line| line.parse().unwrap())
            .collect()
    }

    /// The app's window once it has the X server's keyboard focus.
    pub fn ready() -> Option<Window> {
        let window = xdotool(&["getwindowfocus"])?;
        let ours = xdotool(&["getwindowname", &window])? == TITLE;
        ours.then(|| window.parse().unwrap())
    }

    pub fn area(window: Window) -> Option<Area> {
        let shell = xdotool(&["getwindowgeometry", "--shell", &window.to_string()])?;
        let value = |name: &str| {
            let mut lines = shell.lines();
            lines.find_map(|line| line.strip_prefix(name)?.parse().ok())
        };
        // The position of a window that a manager has put in a frame is not
        // reliable there: ask where the pointer goes.
        act(&["mousemove", "--window", &window.to_string(), "0", "0"]);
        let pointer = xdotool(&["getmouselocation", "--shell"])?;
        let at = |name: &str| {
            let mut lines = pointer.lines();
            lines.find_map(|line| line.strip_prefix(name)?.parse().ok())
        };
        Some(Area {
            x: at("X=")?,
            y: at("Y=")?,
            width: value("WIDTH=")?,
            height: value("HEIGHT=")?,
        })
    }

    pub fn click(window: Window, button: Button, x: i32, y: i32) {
        let button = match button {
            Button::Left => "1",
            Button::Right => "3",
        };
        let (window, x, y) = (window.to_string(), x.to_string(), y.to_string());
        act(&["mousemove", "--window", &window, &x, &y, "click", button]);
    }

    pub fn escape(_owner: Window) {
        act(&["key", "Escape"]);
    }

    pub fn move_by(window: Window, x: i32, y: i32) {
        let (window, x, y) = (window.to_string(), x.to_string(), y.to_string());
        act(&["windowmove", "--relative", &window, &x, &y]);
    }

    /// The window manager's key for it.
    pub fn close(_owner: Window) {
        act(&["key", "alt+F4"]);
    }

    /// The keyboard's focus stays with the owner.
    pub fn check_popup(_popup: Window, owner: Window, what: &str) {
        let focus = xdotool(&["getwindowfocus"]);
        assert_eq!(focus, Some(owner.to_string()), "{what}: the focus");
    }
}

fn main() {
    #[cfg(all(feature = "windows", target_os = "windows"))]
    check::run();
    #[cfg(all(feature = "linux", target_os = "linux"))]
    if std::env::var_os("DIV_X11_INPUT").is_some() {
        check::run();
    } else {
        println!("popup_windows: skipped, DIV_X11_INPUT is not set");
    }
    #[cfg(all(feature = "macos", target_os = "macos"))]
    check::run();
    #[cfg(not(any(
        all(feature = "windows", target_os = "windows"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "linux", target_os = "linux")
    )))]
    println!("popup_windows: skipped, it needs the feature of its system's desktop");
}
