//! Tray icons in the notification area of the Windows taskbar.
//!
//! The icons send their messages to one hidden window on the event loop's
//! thread. It is an ordinary top-level window that is never shown, because
//! the taskbar announces that it has started (`TaskbarCreated`) only to
//! top-level windows. Windows drops every icon when the taskbar's process
//! ends, so that message puts them all back. Since Windows 10 it also comes
//! when the primary display's scale changes, which is when an icon needs a
//! picture of another size.
//!
//! The icons speak version 4 of the notification protocol: a click arrives
//! as `NIN_SELECT`, a request for the menu as `WM_CONTEXTMENU`, both with the
//! place to put a menu.

use super::{Notify, TrayCommand, TrayEvent, TrayId, TrayOptions};
use crate::{MenuEntry, PlatformError, WindowIcon};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::{Rc, Weak};
use windows_sys::w;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    MonitorFromRect, ScreenToClient, MONITOR_DEFAULTTOPRIMARY,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    GetDpiForMonitor, GetDpiForSystem, GetSystemMetricsForDpi, MDT_EFFECTIVE_DPI,
};
use windows_sys::Win32::UI::Shell::{
    SHAppBarMessage, Shell_NotifyIconW, ABM_GETTASKBARPOS, APPBARDATA, NIF_ICON, NIF_MESSAGE,
    NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETFOCUS, NIM_SETVERSION,
    NIN_SELECT, NOTIFYICONDATAW, NOTIFYICON_VERSION_4, NOTIFY_ICON_MESSAGE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    ChangeWindowMessageFilterEx, CreateIconFromResourceEx, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyWindow, EndMenu, GetForegroundWindow, KillTimer, PostMessageW,
    RegisterClassExW, RegisterWindowMessageW, SetTimer, HICON, LR_DEFAULTCOLOR, MSGFLT_ALLOW,
    SM_CXSMICON, WM_APP, WM_CLOSE, WM_CONTEXTMENU, WM_DISPLAYCHANGE, WM_DPICHANGED,
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_MBUTTONUP, WM_NULL, WM_SETTINGCHANGE, WM_TIMER,
    WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_POPUP,
};

/// What the icons send to the hidden window.
const ICON_MESSAGE: u32 = WM_APP + 1;
/// `NIN_SELECT | NINF_KEY`: the icon was chosen with the keyboard.
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
/// The hidden window's note to itself to look at the taskbar's scale.
const CHECK_SCALE: u32 = WM_APP + 2;
/// The taskbar does not take an icon while it starts, and its call can time
/// out under load. Ask again after this many milliseconds, this many times.
/// `TaskbarCreated` starts over.
const RETRY_MS: u32 = 2000;
const RETRIES: u32 = 15;
const RETRY_TIMER: usize = 1;

/// The calls that reach the user's taskbar and screen. Tests replace them.
trait Taskbar {
    fn notify(&self, message: NOTIFY_ICON_MESSAGE, data: &NOTIFYICONDATAW) -> bool;
    /// The size of a notification icon on the taskbar's monitor, in pixels.
    fn icon_size(&self) -> u32;
    /// Show `menu` at a point of the screen and wait until it closes. True
    /// if the user closed it with the keyboard and chose nothing.
    fn show_menu(&self, hwnd: HWND, tray: TrayId, menu: &[MenuEntry], at: (i32, i32)) -> bool;
    /// Close the menu that is open now, as if the user had chosen nothing.
    fn close_menu(&self);
}

/// The user's taskbar.
struct Desktop;

impl Taskbar for Desktop {
    fn notify(&self, message: NOTIFY_ICON_MESSAGE, data: &NOTIFYICONDATAW) -> bool {
        // SAFETY: `data` is a whole `NOTIFYICONDATAW` that says its size.
        unsafe { Shell_NotifyIconW(message, data) != 0 }
    }

    fn icon_size(&self) -> u32 {
        // SAFETY: `bar` says its size and outlives the call. The other calls
        // take values, and `x` and `y` outlive the call that writes them.
        unsafe {
            let mut bar: APPBARDATA = std::mem::zeroed();
            bar.cbSize = std::mem::size_of::<APPBARDATA>() as u32;
            let (mut x, mut y) = (0, 0);
            let found = SHAppBarMessage(ABM_GETTASKBARPOS, &mut bar) != 0 && {
                let rect = bar.rc;
                let monitor = MonitorFromRect(&rect, MONITOR_DEFAULTTOPRIMARY);
                GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) >= 0
            };
            let dpi = if found { x } else { GetDpiForSystem() };
            u32::try_from(GetSystemMetricsForDpi(SM_CXSMICON, dpi))
                .ok()
                .filter(|size| *size > 0)
                .unwrap_or(16)
        }
    }

    fn show_menu(&self, hwnd: HWND, tray: TrayId, menu: &[MenuEntry], (x, y): (i32, i32)) -> bool {
        use muda::dpi::{PhysicalPosition, Position};
        use muda::ContextMenu;
        // Built for each showing, so check marks are always the app's.
        let menu = match crate::desktop::native_menu::for_tray(tray, menu) {
            Ok(menu) => menu,
            Err(error) => {
                crate::window_recovery::stderr("a tray menu", &error.to_string());
                return false;
            }
        };
        let mut at = POINT { x, y };
        // SAFETY: `hwnd` is the live hidden window of this thread, and `at`
        // outlives the call.
        unsafe { ScreenToClient(hwnd, &mut at) };
        let at = Position::Physical(PhysicalPosition::new(at.x, at.y));
        // muda brings the window to the front first. Otherwise the menu would
        // not close when the user clicks elsewhere.
        //
        // SAFETY: as above.
        let chosen = unsafe { menu.show_context_menu_for_hwnd(hwnd as isize, Some(at)) };
        // SAFETY: as above. The message makes the switch to this thread end
        // now, so that the next menu opens at once (`TrackPopupMenu`).
        unsafe { PostMessageW(hwnd, WM_NULL, 0, 0) };
        // A click on another window would have brought that one to the front.
        //
        // SAFETY: the call takes nothing.
        !chosen && unsafe { GetForegroundWindow() } == hwnd
    }

    fn close_menu(&self) {
        // SAFETY: the call takes nothing and ends a menu of this thread.
        unsafe { EndMenu() };
    }
}

fn blank(hwnd: HWND, uid: u16) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: u32::from(uid),
        ..NOTIFYICONDATAW::default()
    }
}

/// `text` for the 128 UTF-16 units of `szTip`, the last of which is 0. A
/// longer text ends at a whole character.
fn tip(text: &str) -> [u16; 128] {
    let mut tip = [0; 128];
    let mut used = 0;
    for character in text.chars().filter(|character| *character != '\0') {
        let length = character.len_utf16();
        if used + length > 127 {
            break;
        }
        character.encode_utf16(&mut tip[used..used + length]);
        used += length;
    }
    tip
}

/// An icon the process owns.
struct Icon(HICON);

impl Drop for Icon {
    fn drop(&mut self) {
        // SAFETY: `picture` made the icon and nothing else destroys it. The
        // taskbar keeps a copy of its own.
        unsafe { DestroyIcon(self.0) };
    }
}

/// The picture for `size` pixels, as an icon.
fn picture(icon: &WindowIcon, size: u32) -> Option<Icon> {
    let (side, rgba) = icon.at(f64::from(size));
    let bits = icon_image(*side, rgba);
    // SAFETY: `bits` is one whole icon image of the length given, in the
    // format 0x00030000.
    let handle = unsafe {
        CreateIconFromResourceEx(
            bits.as_ptr(),
            u32::try_from(bits.len()).ok()?,
            1,
            0x0003_0000,
            i32::try_from(size).ok()?,
            i32::try_from(size).ok()?,
            LR_DEFAULTCOLOR,
        )
    };
    (!handle.is_null()).then_some(Icon(handle))
}

/// One image of an icon resource: a `BITMAPINFOHEADER` with twice the height,
/// the colours as BGRA from the bottom row up, then the one-bit mask, whose
/// rows fill 32-bit units. The mask is empty since the colours have alpha.
fn icon_image(side: u32, rgba: &[u8]) -> Vec<u8> {
    let mask = (side.div_ceil(32) * 4 * side) as usize;
    let mut image = Vec::with_capacity(40 + rgba.len() + mask);
    image.extend(40u32.to_le_bytes());
    image.extend(side.to_le_bytes());
    image.extend((side * 2).to_le_bytes());
    image.extend(1u16.to_le_bytes());
    image.extend(32u16.to_le_bytes());
    image.extend([0; 24]);
    for row in rgba.chunks_exact(side as usize * 4).rev() {
        for pixel in row.chunks_exact(4) {
            image.extend([pixel[2], pixel[1], pixel[0], pixel[3]]);
        }
    }
    image.resize(image.len() + mask, 0);
    image
}

/// One icon of the app.
struct Item {
    uid: u16,
    options: TrayOptions,
    picture: Option<Icon>,
    /// The taskbar has taken it.
    added: bool,
    /// What the app was told last.
    reported: Option<bool>,
    /// A double click was reported, so the click that ends it is not.
    doubled: bool,
}

/// The app's icons, shared with the hidden window's procedure.
struct Shared {
    hwnd: Cell<HWND>,
    taskbar: Box<dyn Taskbar>,
    notify: Notify,
    /// `TaskbarCreated`'s number in this session.
    taskbar_created: u32,
    items: RefCell<BTreeMap<TrayId, Item>>,
    /// The size the pictures were made for.
    size: Cell<u32>,
    retries: Cell<u32>,
    /// The icon whose menu is open.
    open_menu: Cell<Option<TrayId>>,
}

impl Shared {
    /// Hand an icon to the taskbar, or change it there.
    fn sync(&self, id: TrayId, item: &mut Item) {
        let mut data = blank(self.hwnd.get(), item.uid);
        data.uFlags = NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        data.uCallbackMessage = ICON_MESSAGE;
        data.szTip = tip(&item.options.tooltip);
        if let Some(picture) = &item.picture {
            data.uFlags |= NIF_ICON;
            data.hIcon = picture.0;
        }
        if item.added {
            item.added = self.taskbar.notify(NIM_MODIFY, &data);
        }
        if !item.added {
            // An icon that cannot be added may be there already: when a call
            // timed out, or when the taskbar announced a change of scale.
            item.added =
                self.taskbar.notify(NIM_ADD, &data) || self.taskbar.notify(NIM_MODIFY, &data);
            if item.added {
                data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                self.taskbar.notify(NIM_SETVERSION, &data);
            }
        }
        if item.reported != Some(item.added) {
            item.reported = Some(item.added);
            (self.notify)(id, TrayEvent::Available(item.added));
        }
        if !item.added && self.retries.get() < RETRIES {
            // SAFETY: the timer is one of this thread's own window.
            unsafe { SetTimer(self.hwnd.get(), RETRY_TIMER, RETRY_MS, None) };
        }
    }

    fn apply(&self, id: TrayId, command: TrayCommand) {
        let mut items = self.items.borrow_mut();
        match command {
            TrayCommand::Show(options) => {
                self.retries.set(0);
                let picture = picture(&options.icon, self.size.get());
                if let Some(item) = items.get_mut(&id) {
                    item.options = options;
                    item.picture = picture;
                    self.sync(id, item);
                    return;
                }
                // The taskbar's messages have 16 bits for the number.
                let Some(uid) =
                    (1..=u16::MAX).find(|uid| items.values().all(|item| item.uid != *uid))
                else {
                    (self.notify)(id, TrayEvent::Available(false));
                    return;
                };
                let item = items.entry(id).or_insert(Item {
                    uid,
                    options,
                    picture,
                    added: false,
                    reported: None,
                    doubled: false,
                });
                self.sync(id, item);
            }
            TrayCommand::Remove => {
                if let Some(item) = items.remove(&id) {
                    self.taskbar
                        .notify(NIM_DELETE, &blank(self.hwnd.get(), item.uid));
                }
                drop(items);
                if self.open_menu.get() == Some(id) {
                    self.taskbar.close_menu();
                }
            }
            command => {
                let Some(item) = items.get_mut(&id) else {
                    return;
                };
                let visible = match &command {
                    TrayCommand::SetIcon(icon) => {
                        item.picture = picture(icon, self.size.get());
                        true
                    }
                    // The menu is built when it opens.
                    TrayCommand::SetMenu(_) => false,
                    _ => true,
                };
                item.options.change(command);
                if visible {
                    self.sync(id, item);
                }
            }
        }
    }

    /// Make the pictures again if the taskbar's scale has changed.
    fn follow_scale(&self) -> bool {
        let size = self.taskbar.icon_size();
        if self.size.replace(size) == size {
            return false;
        }
        for item in self.items.borrow_mut().values_mut() {
            item.picture = picture(&item.options.icon, size);
        }
        true
    }

    fn sync_all(&self, wanted: impl Fn(&Item) -> bool) {
        for (id, item) in self.items.borrow_mut().iter_mut() {
            if wanted(item) {
                self.sync(*id, item);
            }
        }
    }

    fn post(&self, message: u32, wparam: WPARAM, lparam: LPARAM) {
        // SAFETY: the window is this thread's own, and the messages posted
        // carry numbers only.
        unsafe { PostMessageW(self.hwnd.get(), message, wparam, lparam) };
    }

    /// Answer a message of the hidden window; `None` leaves it to Windows.
    fn message(&self, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        // While a call to the taskbar waits, Windows delivers messages that
        // other processes send. They wait for the call to end.
        let ours = matches!(message, ICON_MESSAGE | CHECK_SCALE | WM_TIMER)
            || message == self.taskbar_created;
        if ours && self.items.try_borrow_mut().is_err() {
            self.post(message, wparam, lparam);
            return Some(0);
        }
        match message {
            ICON_MESSAGE => {
                let place = |value: usize| i32::from(value as u16 as i16);
                self.icon_message(
                    (lparam as usize >> 16) as u16,
                    lparam as usize as u32 & 0xffff,
                    (place(wparam), place(wparam >> 16)),
                );
                Some(0)
            }
            message if message == self.taskbar_created => {
                self.follow_scale();
                self.retries.set(0);
                for item in self.items.borrow_mut().values_mut() {
                    item.added = false;
                }
                self.sync_all(|_| true);
                Some(0)
            }
            WM_DPICHANGED | WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
                self.post(CHECK_SCALE, 0, 0);
                None
            }
            CHECK_SCALE => {
                if self.follow_scale() {
                    self.sync_all(|_| true);
                }
                Some(0)
            }
            WM_TIMER if wparam == RETRY_TIMER => {
                self.retries.set(self.retries.get() + 1);
                // SAFETY: the timer is one of this thread's own window.
                unsafe { KillTimer(self.hwnd.get(), RETRY_TIMER) };
                self.sync_all(|item| !item.added);
                Some(0)
            }
            // `taskkill` and installers ask every top-level window to close,
            // hidden ones too. Windows would destroy this one, and an app
            // that goes on would have lost its icons for good.
            WM_CLOSE => Some(0),
            _ => None,
        }
    }

    fn icon_message(&self, uid: u16, message: u32, at: (i32, i32)) {
        let mut items = self.items.borrow_mut();
        let Some((id, item)) = items.iter_mut().find(|(_, item)| item.uid == uid) else {
            return;
        };
        let id = *id;
        let has_menu = !item.options.menu.is_empty();
        let click_opens = has_menu && item.options.menu_on_click;
        let event = match message {
            // A pair of clicks is: down, select, double click, select.
            WM_LBUTTONDOWN => {
                item.doubled = false;
                return;
            }
            WM_LBUTTONDBLCLK if !click_opens => {
                item.doubled = true;
                TrayEvent::DoubleClick
            }
            NIN_SELECT if item.doubled => {
                item.doubled = false;
                return;
            }
            NIN_SELECT | NIN_KEYSELECT if !click_opens => TrayEvent::Click,
            WM_MBUTTONUP => TrayEvent::MiddleClick,
            WM_CONTEXTMENU if !has_menu => TrayEvent::SecondaryClick,
            NIN_SELECT | NIN_KEYSELECT | WM_CONTEXTMENU => {
                let menu = item.options.menu.clone();
                // The menu runs a message loop, in which the app may change
                // its icons.
                drop(items);
                // Windows shows one menu at a time. The click that asks for
                // another one closes the first.
                if self.open_menu.get().is_some() {
                    return;
                }
                let hwnd = self.hwnd.get();
                self.open_menu.set(Some(id));
                let escaped = self.taskbar.show_menu(hwnd, id, &menu, at);
                self.open_menu.set(None);
                if escaped {
                    // The keyboard goes back to the icon.
                    self.taskbar.notify(NIM_SETFOCUS, &blank(hwnd, uid));
                }
                return;
            }
            _ => return,
        };
        drop(items);
        (self.notify)(id, event);
    }
}

thread_local! {
    /// The icons of each hidden window of this thread, by its handle.
    static WINDOWS: RefCell<HashMap<isize, Weak<Shared>>> = RefCell::new(HashMap::new());
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let shared = WINDOWS
        .try_with(|windows| {
            let windows = windows.try_borrow().ok()?;
            windows.get(&(hwnd as isize)).and_then(Weak::upgrade)
        })
        .ok()
        .flatten();
    // Held through the call, which may run a menu's message loop.
    if let Some(answer) = shared.and_then(|shared| shared.message(message, wparam, lparam)) {
        return answer;
    }
    // SAFETY: these are the arguments Windows gave.
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

/// The app's tray icons. Dropping it takes them off the taskbar.
pub(crate) struct Trays(Rc<Shared>);

impl Trays {
    /// `notify` hears from the icons. Call it on the event loop's thread.
    pub(crate) fn new(notify: Notify) -> Result<Self, PlatformError> {
        // A unit test never reaches the user's taskbar.
        #[cfg(test)]
        let taskbar = tests::stand_in();
        #[cfg(not(test))]
        let taskbar = Box::new(Desktop);
        Self::on(taskbar, notify)
    }

    fn on(taskbar: Box<dyn Taskbar>, notify: Notify) -> Result<Self, PlatformError> {
        let failed = |what: &str| {
            PlatformError::Window(format!("tray: {what}: {}", std::io::Error::last_os_error()))
        };
        // SAFETY: the strings and the class outlive the calls that read them,
        // `window_proc` is a window procedure, and the window is this
        // thread's own.
        let (hwnd, taskbar_created) = unsafe {
            let module = GetModuleHandleW(std::ptr::null());
            let class = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(window_proc),
                hInstance: module,
                lpszClassName: w!("DivTray"),
                ..std::mem::zeroed()
            };
            // It fails when the class is there already; then the window
            // opens all the same.
            RegisterClassExW(&class);
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                w!("DivTray"),
                w!(""),
                WS_POPUP,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                module,
                std::ptr::null(),
            );
            if hwnd.is_null() {
                return Err(failed("the hidden window did not open"));
            }
            let created = RegisterWindowMessageW(w!("TaskbarCreated"));
            // An app that runs as administrator does not get messages from
            // the taskbar otherwise.
            ChangeWindowMessageFilterEx(hwnd, created, MSGFLT_ALLOW, std::ptr::null_mut());
            (hwnd, created)
        };
        let shared = Rc::new(Shared {
            hwnd: Cell::new(hwnd),
            size: Cell::new(taskbar.icon_size()),
            taskbar,
            notify,
            taskbar_created,
            items: RefCell::default(),
            retries: Cell::new(0),
            open_menu: Cell::new(None),
        });
        WINDOWS.with_borrow_mut(|windows| {
            windows.insert(hwnd as isize, Rc::downgrade(&shared));
        });
        Ok(Self(shared))
    }

    pub(crate) fn apply(&mut self, id: TrayId, command: TrayCommand) {
        self.0.apply(id, command);
    }

    /// Close an icon's open menu. The event loop cannot end before.
    pub(crate) fn close_menu(&self) {
        if self.0.open_menu.get().is_some() {
            self.0.taskbar.close_menu();
        }
    }
}

impl Drop for Trays {
    fn drop(&mut self) {
        let hwnd = self.0.hwnd.get();
        for item in self.0.items.take().into_values() {
            self.0.taskbar.notify(NIM_DELETE, &blank(hwnd, item.uid));
        }
        // It can go after this thread's locals.
        let _ = WINDOWS.try_with(|windows| windows.borrow_mut().remove(&(hwnd as isize)));
        // SAFETY: the window is this thread's own, and its timers go with it.
        unsafe { DestroyWindow(hwnd) };
    }
}

#[cfg(test)]
#[path = "windows_tests.rs"]
mod tests;
