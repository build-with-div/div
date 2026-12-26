//! The notification icons against a taskbar that only takes notes. No icon
//! reaches the user's taskbar, no menu opens, and the hidden window is on a
//! desktop of the test's own.

use super::*;
use std::sync::{Arc, Mutex};
use windows_sys::Win32::Graphics::Gdi::{DeleteObject, GetObjectW, BITMAP};
use windows_sys::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
use windows_sys::Win32::UI::Shell::{NIN_BALLOONSHOW, NIN_POPUPOPEN};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetIconInfo, IsWindow, IsWindowVisible, PeekMessageW, SendMessageW, ICONINFO,
    MSG, PM_REMOVE, WM_LBUTTONUP,
};

/// The taskbar's notes.
#[derive(Default)]
struct Notes {
    /// It takes no icon.
    down: Cell<bool>,
    /// Icons it has, by number: the picture's size and the tooltip.
    icons: RefCell<BTreeMap<u32, (i32, String)>>,
    calls: RefCell<Vec<NOTIFY_ICON_MESSAGE>>,
    size: Cell<u32>,
    /// Escape closes its menus.
    escaped: Cell<bool>,
    menus: RefCell<Vec<(TrayId, usize, (i32, i32))>>,
}

struct Fake(Rc<Notes>);

fn icon_side(icon: HICON) -> i32 {
    // SAFETY: `icon` is live, and the out values have the sizes given. The
    // bitmaps are the caller's to delete.
    unsafe {
        let mut info: ICONINFO = std::mem::zeroed();
        assert_ne!(GetIconInfo(icon, &mut info), 0);
        let mut bitmap: BITMAP = std::mem::zeroed();
        let size = std::mem::size_of::<BITMAP>() as i32;
        assert_ne!(
            GetObjectW(info.hbmColor, size, std::ptr::from_mut(&mut bitmap).cast()),
            0
        );
        DeleteObject(info.hbmColor);
        DeleteObject(info.hbmMask);
        assert_eq!(bitmap.bmWidth, bitmap.bmHeight);
        bitmap.bmWidth
    }
}

impl Taskbar for Fake {
    fn notify(&self, message: NOTIFY_ICON_MESSAGE, data: &NOTIFYICONDATAW) -> bool {
        self.0.calls.borrow_mut().push(message);
        if self.0.down.get() {
            return false;
        }
        let uid = data.uID;
        let mut icons = self.0.icons.borrow_mut();
        match message {
            NIM_ADD | NIM_MODIFY => {
                if (message == NIM_ADD) == icons.contains_key(&uid) {
                    return false;
                }
                let flags = data.uFlags;
                assert_eq!(
                    flags,
                    NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP | NIF_ICON,
                    "each call says everything"
                );
                let text = data.szTip;
                let end = text.iter().position(|unit| *unit == 0).expect("an end");
                let tip = String::from_utf16(&text[..end]).expect("whole characters");
                icons.insert(uid, (icon_side(data.hIcon), tip));
                true
            }
            NIM_SETVERSION => {
                // SAFETY: this message sets the version.
                assert_eq!(unsafe { data.Anonymous.uVersion }, NOTIFYICON_VERSION_4);
                icons.contains_key(&uid)
            }
            NIM_DELETE => icons.remove(&uid).is_some(),
            _ => false,
        }
    }

    fn icon_size(&self) -> u32 {
        self.0.size.get()
    }

    fn show_menu(&self, _: HWND, tray: TrayId, menu: &[MenuEntry], at: (i32, i32)) -> bool {
        self.0.menus.borrow_mut().push((tray, menu.len(), at));
        self.0.escaped.get()
    }
}

struct Test {
    notes: Rc<Notes>,
    told: Arc<Mutex<Vec<(u64, TrayEvent)>>>,
    trays: Trays,
}

impl Test {
    /// Trays on a desktop named after the test, which nobody sees.
    fn new(name: &str) -> Self {
        let name: Vec<u16> = format!("div-tray-{name}-{}\0", std::process::id())
            .encode_utf16()
            .collect();
        // SAFETY: `name` is null-terminated and outlives the call, and this
        // thread has no window yet. The desktop lives until the process ends.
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
        let notes = Rc::new(Notes::default());
        notes.size.set(16);
        let told = Arc::new(Mutex::new(Vec::new()));
        let teller = told.clone();
        let trays = Trays::on(
            Box::new(Fake(notes.clone())),
            Arc::new(move |id: TrayId, event| teller.lock().unwrap().push((id.0, event))),
        )
        .expect("the hidden window opens");
        Self { notes, told, trays }
    }

    fn told(&self) -> Vec<(u64, TrayEvent)> {
        std::mem::take(&mut *self.told.lock().unwrap())
    }

    fn calls(&self) -> Vec<NOTIFY_ICON_MESSAGE> {
        self.notes.calls.take()
    }

    fn hwnd(&self) -> HWND {
        self.trays.0.hwnd.get()
    }

    /// Send a message to the hidden window, as Windows does.
    fn send(&self, message: u32, wparam: WPARAM, lparam: LPARAM) {
        // SAFETY: the window is live and this thread's own.
        unsafe { SendMessageW(self.hwnd(), message, wparam, lparam) };
    }

    /// The taskbar's message about icon `uid`, at the point (-20, 1060).
    fn icon(&self, uid: u16, message: u32) {
        let at = (1060usize << 16) | usize::from(-20i16 as u16);
        let what = (u32::from(uid) << 16) | message;
        self.send(ICON_MESSAGE, at, what as LPARAM);
    }

    /// Handle what is posted to the hidden window.
    fn pump(&self) {
        // SAFETY: `message` outlives the calls that use it.
        unsafe {
            let mut message: MSG = std::mem::zeroed();
            while PeekMessageW(&mut message, self.hwnd(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&message);
            }
        }
    }
}

fn icon() -> WindowIcon {
    let square = |size: u32| (size, [10, 20, 30, 255].repeat((size * size) as usize));
    WindowIcon::new(crate::tray::ICON_SIZES.map(square).to_vec()).expect("an icon")
}

fn options(tooltip: &str) -> TrayOptions {
    TrayOptions {
        icon: icon(),
        tooltip: tooltip.into(),
        title: "Test".into(),
        menu: Vec::new(),
        menu_on_click: false,
    }
}

fn entry(id: u32) -> MenuEntry {
    MenuEntry::Item {
        id,
        label: format!("Item {id}"),
        accelerator: None,
        enabled: true,
        checked: None,
    }
}

const ONE: TrayId = TrayId(41);

#[test]
fn an_icon_is_added_changed_and_removed() {
    let mut test = Test::new("life");
    // SAFETY: the handle is a live window's.
    assert_eq!(unsafe { IsWindowVisible(test.hwnd()) }, 0);
    test.trays.apply(ONE, TrayCommand::Show(options("Ready")));
    assert_eq!(test.calls(), [NIM_ADD, NIM_SETVERSION]);
    assert_eq!(test.told(), [(41, TrayEvent::Available(true))]);
    assert_eq!(test.notes.icons.borrow()[&1], (16, "Ready".into()));

    test.trays
        .apply(ONE, TrayCommand::SetTooltip("3 unread".into()));
    test.trays.apply(ONE, TrayCommand::SetIcon(icon()));
    assert_eq!(test.calls(), [NIM_MODIFY, NIM_MODIFY]);
    assert_eq!(test.notes.icons.borrow()[&1].1, "3 unread");
    test.trays.apply(ONE, TrayCommand::SetMenu(vec![entry(0)]));
    assert!(test.calls().is_empty(), "a menu is built when it opens");

    test.trays
        .apply(TrayId(42), TrayCommand::Show(options("Second")));
    assert_eq!(test.notes.icons.borrow()[&2].1, "Second");
    test.trays.apply(ONE, TrayCommand::Remove);
    assert_eq!(
        test.notes
            .icons
            .borrow()
            .keys()
            .copied()
            .collect::<Vec<_>>(),
        [2]
    );
    test.trays
        .apply(ONE, TrayCommand::SetTooltip("late".into()));
    assert_eq!(test.told(), [(42, TrayEvent::Available(true))]);

    let hwnd = test.hwnd();
    let notes = test.notes.clone();
    drop(test);
    assert!(notes.icons.borrow().is_empty(), "the end takes them away");
    // SAFETY: the call only looks the handle up.
    assert_eq!(unsafe { IsWindow(hwnd) }, 0);
}

#[test]
fn the_icons_return_when_the_taskbar_starts_again() {
    let mut test = Test::new("restart");
    let created = test.trays.0.taskbar_created;
    test.trays.apply(ONE, TrayCommand::Show(options("One")));
    test.trays
        .apply(TrayId(42), TrayCommand::Show(options("Two")));
    test.told();
    test.calls();

    // Its process ended, and the icons with it.
    test.notes.icons.borrow_mut().clear();
    test.notes.size.set(24);
    test.send(created, 0, 0);
    assert_eq!(
        *test.notes.icons.borrow(),
        BTreeMap::from([(1, (24, "One".into())), (2, (24, "Two".into()))])
    );
    assert_eq!(
        test.calls(),
        [NIM_ADD, NIM_SETVERSION, NIM_ADD, NIM_SETVERSION]
    );
    assert!(test.told().is_empty(), "they can be seen, as before");

    // The same message announces a new scale. Then the icons are still there.
    test.notes.size.set(32);
    test.send(created, 0, 0);
    assert_eq!(test.notes.icons.borrow()[&2], (32, "Two".into()));
}

#[test]
fn a_taskbar_that_is_not_ready_is_asked_again() {
    let mut test = Test::new("retry");
    test.notes.down.set(true);
    test.trays.apply(ONE, TrayCommand::Show(options("One")));
    assert_eq!(test.told(), [(41, TrayEvent::Available(false))]);
    test.send(WM_TIMER, RETRY_TIMER, 0);
    assert!(test.told().is_empty(), "only a new answer is reported");

    test.notes.down.set(false);
    test.send(WM_TIMER, RETRY_TIMER, 0);
    assert_eq!(test.told(), [(41, TrayEvent::Available(true))]);
    test.calls();
    test.send(WM_TIMER, RETRY_TIMER, 0);
    assert!(test.calls().is_empty(), "it has the icon");

    // It stops answering while the icon is shown.
    test.notes.down.set(true);
    test.trays.apply(ONE, TrayCommand::SetTooltip("x".into()));
    assert_eq!(test.told(), [(41, TrayEvent::Available(false))]);
}

#[test]
fn a_new_scale_gives_the_icon_another_picture() {
    let mut test = Test::new("scale");
    test.trays.apply(ONE, TrayCommand::Show(options("One")));
    test.calls();
    for message in [WM_DISPLAYCHANGE, WM_SETTINGCHANGE] {
        test.send(message, 0, 0);
        test.pump();
    }
    assert!(test.calls().is_empty(), "the scale is the same");
    // 125 %, 150 %, 175 % and 200 %.
    for size in [20, 24, 28, 32] {
        test.notes.size.set(size);
        test.send(WM_SETTINGCHANGE, 0, 0);
        test.pump();
        assert_eq!(test.notes.icons.borrow()[&1].0, size as i32);
    }
}

#[test]
fn clicks_reach_the_app() {
    let mut test = Test::new("clicks");
    test.trays.apply(ONE, TrayCommand::Show(options("One")));
    test.told();
    for message in [WM_LBUTTONDOWN, WM_LBUTTONUP, NIN_SELECT] {
        test.icon(1, message);
    }
    assert_eq!(test.told(), [(41, TrayEvent::Click)]);
    for message in [
        WM_LBUTTONDOWN,
        WM_LBUTTONUP,
        NIN_SELECT,
        WM_LBUTTONDBLCLK,
        WM_LBUTTONUP,
        NIN_SELECT,
    ] {
        test.icon(1, message);
    }
    assert_eq!(
        test.told(),
        [(41, TrayEvent::Click), (41, TrayEvent::DoubleClick)]
    );
    test.icon(1, NIN_KEYSELECT);
    test.icon(1, WM_MBUTTONUP);
    test.icon(1, WM_CONTEXTMENU);
    assert_eq!(
        test.told(),
        [
            (41, TrayEvent::Click),
            (41, TrayEvent::MiddleClick),
            (41, TrayEvent::SecondaryClick)
        ]
    );
    for message in [NIN_POPUPOPEN, NIN_BALLOONSHOW] {
        test.icon(1, message);
    }
    test.icon(9, NIN_SELECT);
    assert!(test.told().is_empty(), "nothing of the app's");
    assert!(test.notes.menus.borrow().is_empty());
}

#[test]
fn a_menu_opens_where_the_taskbar_says() {
    let mut test = Test::new("menu");
    let mut shown = options("One");
    shown.menu = vec![entry(0), MenuEntry::Separator, entry(1)];
    test.trays.apply(ONE, TrayCommand::Show(shown.clone()));
    test.told();
    test.icon(1, NIN_SELECT);
    assert_eq!(test.told(), [(41, TrayEvent::Click)]);
    test.icon(1, WM_CONTEXTMENU);
    assert_eq!(test.notes.menus.take(), [(ONE, 3, (-20, 1060))]);
    assert!(!test.calls().contains(&NIM_SETFOCUS));
    test.notes.escaped.set(true);
    test.icon(1, WM_CONTEXTMENU);
    assert_eq!(test.calls(), [NIM_SETFOCUS]);
    test.notes.menus.take();

    shown.menu_on_click = true;
    test.trays.apply(ONE, TrayCommand::Show(shown));
    test.icon(1, NIN_SELECT);
    test.icon(1, NIN_KEYSELECT);
    assert_eq!(test.notes.menus.take().len(), 2);
    assert!(
        test.told().is_empty(),
        "the menu is the answer to the click"
    );
}

#[test]
fn a_message_during_a_call_to_the_taskbar_waits() {
    let mut test = Test::new("busy");
    test.trays.apply(ONE, TrayCommand::Show(options("One")));
    test.told();
    let shared = test.trays.0.clone();
    let calling = shared.items.borrow_mut();
    test.icon(1, NIN_SELECT);
    assert!(test.told().is_empty());
    drop(calling);
    test.pump();
    assert_eq!(test.told(), [(41, TrayEvent::Click)]);
}

#[test]
fn a_long_tooltip_ends_at_a_whole_character() {
    let units = |text: &str| {
        let tip = tip(text);
        let end = tip.iter().position(|unit| *unit == 0).expect("an end");
        String::from_utf16(&tip[..end]).expect("whole characters")
    };
    assert_eq!(units("Two\nlines"), "Two\nlines");
    assert_eq!(units(&"a".repeat(200)), "a".repeat(127));
    // The 127th unit would be half of the last one.
    assert_eq!(units(&"\u{1f642}".repeat(100)), "\u{1f642}".repeat(63));
}

#[test]
fn an_icon_image_has_its_rows_bottom_up_and_an_empty_mask() {
    // Red over blue in the left column, half transparent on the right.
    let rgba = [
        [255, 0, 0, 255],
        [1, 2, 3, 128],
        [0, 0, 255, 255],
        [4, 5, 6, 128],
    ];
    let image = icon_image(2, &rgba.concat());
    assert_eq!(image[..4], 40u32.to_le_bytes());
    assert_eq!(image[4..8], 2u32.to_le_bytes(), "the width");
    assert_eq!(image[8..12], 4u32.to_le_bytes(), "the height, twice");
    assert_eq!(
        image[40..56],
        [255, 0, 0, 255, 6, 5, 4, 128, 0, 0, 255, 255, 3, 2, 1, 128]
    );
    assert_eq!(image[56..], [0; 8], "two mask rows of 32 bits");
}
