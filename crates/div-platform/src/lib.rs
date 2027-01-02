//! Feature-gated native platform runtime.

#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
mod desktop;
#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
mod frame_pacing;
#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
mod key_names;
#[cfg(all(feature = "macos", target_os = "macos"))]
mod macos;
#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
mod mouse_buttons;
#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
mod native_window_icon;
#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "windows", target_os = "windows")
))]
mod popup_windows;
#[cfg(all(feature = "startup-timing", feature = "windows", target_os = "windows"))]
#[doc(hidden)]
pub mod startup;
#[cfg(all(feature = "macos", target_os = "macos"))]
use macos::popup_windows;
// Its tests need no Mac, only the menu crate.
#[cfg(all(test, feature = "menu", target_os = "windows"))]
#[path = "macos/menu_keys.rs"]
mod macos_menu_keys;
mod scale;
mod window_drawing;
#[cfg(any(
    all(feature = "metal", target_os = "macos"),
    all(feature = "vulkan", any(target_os = "linux", target_os = "windows"))
))]
pub use window_drawing::DrawScene;
pub use window_drawing::{WindowDrawing, WindowWorkload};
mod window_icon;
#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
mod window_recovery;
#[cfg(any(all(feature = "linux", target_os = "linux"), test))]
mod x11;
pub use scale::initial_scale_factor;
pub use window_icon::WindowIcon;
pub mod tray;

pub mod clipboard_formats;
pub use clipboard_formats::ClipboardContent;
#[cfg(all(feature = "windows", target_os = "windows"))]
mod windows_clipboard;
#[cfg(all(feature = "windows", target_os = "windows"))]
pub mod windows_diagnostics;
#[cfg(all(feature = "linux", target_os = "linux"))]
mod x11_selection;

#[cfg(feature = "dialog")]
pub mod dialog;
#[cfg(all(
    feature = "notification",
    any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    )
))]
pub mod notification;

#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
pub use desktop::{run, run_windows};

#[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
pub use accesskit::{ActionRequest, TreeUpdate};

#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
mod local_clock;
/// Calls to the user's desktop and account, outside any window.
#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
pub mod paths;
#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
pub mod shell;
mod time_zone;
#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
pub use local_clock::utc_offset_seconds;
pub use time_zone::system_time_zone;

mod click;
mod text_input;
pub use click::DoubleClickLimits;
pub use text_input::{caret_blink_interval, TextInputArea};
mod wheel;
pub use wheel::{WheelDeltaMode, WheelDeltas, WheelSettings, WHEEL_PAGESCROLL};
mod linux_text_raster;
pub use linux_text_raster::fontconfig_raster_configuration;
mod text_raster;
pub use text_raster::system_raster_configuration;
mod preferences;
pub use preferences::{ContrastTheme, SystemColors, SystemPreferences, SystemScrollBars};
mod damage;
pub use damage::DamageRect;

pub use div_geometry::PixelBuffer;
use div_geometry::ViewportMetrics;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BackendPreference {
    #[default]
    Auto,
    OpenGl,
    Software,
    /// A retained scene from the application, with a software first frame.
    Vulkan,
    /// Try discrete hardware before integrated hardware.
    VulkanHighPerformance,
    /// As [`Self::Vulkan`], with the graphics interface of macOS.
    Metal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendStatus {
    pub active: BackendPreference,
    pub fallback_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WindowOptions {
    pub title: String,
    /// Initial inner size in logical pixels.
    pub width: f64,
    pub height: f64,
    pub backend: BackendPreference,
    /// Smallest and largest inner size in logical pixels.
    pub min_size: Option<(f64, f64)>,
    pub max_size: Option<(f64, f64)>,
    pub resizable: bool,
    pub decorations: bool,
    /// Open maximized, or filling the screen without a title bar.
    pub maximized: bool,
    pub fullscreen: bool,
    pub icon: Option<WindowIcon>,
    /// The app's reverse-DNS name. On Linux it is the window's class, by
    /// which a desktop finds the app's `.desktop` file and its icon.
    pub app_id: Option<String>,
}

impl Default for WindowOptions {
    fn default() -> Self {
        Self {
            title: String::new(),
            width: 800.0,
            height: 600.0,
            backend: BackendPreference::Auto,
            min_size: None,
            max_size: None,
            resizable: true,
            decorations: true,
            maximized: false,
            fullscreen: false,
            icon: None,
            app_id: None,
        }
    }
}

impl WindowOptions {
    /// `size` brought within [`Self::min_size`] and [`Self::max_size`]; the
    /// smallest size wins, as in CSS.
    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    pub(crate) fn within_limits(&self, (width, height): (f64, f64)) -> (f64, f64) {
        let (max_width, max_height) = self.max_size.unwrap_or((f64::INFINITY, f64::INFINITY));
        let (min_width, min_height) = self.min_size.unwrap_or((0.0, 0.0));
        (
            width.min(max_width).max(min_width),
            height.min(max_height).max(min_height),
        )
    }
}

/// Names a window for the life of the process. The controller chooses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WindowId(pub u64);

/// A change to the set of open windows, queued by a [`WindowController`].
pub enum WindowCommand {
    /// Open a window drawn by `application`. If `id` is already open, focus
    /// that window and drop `application`.
    Open {
        id: WindowId,
        options: WindowOptions,
        application: Box<dyn PlatformApplication>,
    },
    /// Close a window without asking its controller.
    Close(WindowId),
    Focus(WindowId),
    SetTitle(WindowId, String),
    /// Change the icon, or go back to the system's for `None`.
    SetIcon(WindowId, Option<WindowIcon>),
    /// Change the window's size, limits or state.
    Change(WindowId, WindowChange),
    /// Show `entries` as the window's native menu bar, replacing any
    /// earlier one; empty entries remove it. Ignored where
    /// [`NATIVE_MENU_BAR`] is false.
    SetMenu(WindowId, Vec<MenuEntry>),
    /// Show, change or remove one of the app's tray icons.
    Tray(tray::TrayId, tray::TrayCommand),
}

/// A change to an open window. Sizes are of the client area, in logical
/// pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WindowChange {
    /// Ask for a size, within the limits. The system may give another, and
    /// a maximized or fullscreen window may keep its own.
    Size(f64, f64),
    MinSize(Option<(f64, f64)>),
    MaxSize(Option<(f64, f64)>),
    /// Whether the user may resize the window.
    Resizable(bool),
    /// Whether the window has the system's title bar and borders.
    Decorations(bool),
    Maximize,
    Minimize,
    /// Leave the state on top: minimized, else fullscreen, else maximized.
    Restore,
    /// Fill the window's monitor without a title bar, or stop doing so.
    Fullscreen(bool),
}

/// What the system shows of a window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WindowStatus {
    pub maximized: bool,
    pub minimized: bool,
    pub fullscreen: bool,
    pub focused: bool,
}

/// Whether [`WindowCommand::SetMenu`] shows a native menu bar: on Windows, in
/// the window, and on macOS, at the top of the screen, both with the `menu`
/// feature. Elsewhere the app draws its own.
pub const NATIVE_MENU_BAR: bool = cfg!(all(
    feature = "menu",
    any(
        target_os = "windows",
        all(feature = "macos", target_os = "macos")
    )
));

/// One entry of a native menu bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuEntry {
    Submenu {
        /// `&` marks the mnemonic letter; `&&` is a literal ampersand.
        label: String,
        enabled: bool,
        entries: Vec<MenuEntry>,
    },
    /// Selecting it calls [`PlatformApplication::menu_selected`] with `id`.
    Item {
        id: u32,
        label: String,
        /// Shown beside the label, such as `Ctrl+N`. The app matches its
        /// own shortcuts; the menu only displays them. On macOS the menu bar
        /// also takes the keys itself and selects the item.
        accelerator: Option<String>,
        enabled: bool,
        /// `Some` for a check item.
        checked: Option<bool>,
    },
    Separator,
}

impl std::fmt::Debug for WindowCommand {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Open { id, options, .. } => formatter
                .debug_struct("Open")
                .field("id", id)
                .field("options", options)
                .finish_non_exhaustive(),
            Self::Close(id) => formatter.debug_tuple("Close").field(id).finish(),
            Self::Focus(id) => formatter.debug_tuple("Focus").field(id).finish(),
            Self::SetTitle(id, title) => formatter
                .debug_tuple("SetTitle")
                .field(id)
                .field(title)
                .finish(),
            Self::SetIcon(id, icon) => formatter
                .debug_tuple("SetIcon")
                .field(id)
                .field(icon)
                .finish(),
            Self::Change(id, change) => formatter
                .debug_tuple("Change")
                .field(id)
                .field(change)
                .finish(),
            Self::SetMenu(id, entries) => formatter
                .debug_tuple("SetMenu")
                .field(id)
                .field(entries)
                .finish(),
            Self::Tray(id, command) => formatter
                .debug_tuple("Tray")
                .field(id)
                .field(command)
                .finish(),
        }
    }
}

/// Wakes the event loop from any thread so it runs queued UI tasks
/// ([`WindowController::run_tasks`]). Wakes coalesce until the loop handles
/// one.
#[derive(Clone)]
pub struct LoopWaker(std::sync::Arc<dyn Fn() + Send + Sync>);

impl LoopWaker {
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self(std::sync::Arc::new(wake))
    }

    pub fn wake(&self) {
        (self.0)();
    }
}

impl std::fmt::Debug for LoopWaker {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("LoopWaker")
    }
}

/// A native window's handle, which dialogs use as their owner. It can be
/// sent to other threads; it does not keep the window open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeWindow(NativeHandle);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
enum NativeHandle {
    Win32(isize),
    X11(u64),
    AppKit(isize),
    Other,
}

#[cfg_attr(not(feature = "dialog"), allow(dead_code))]
impl NativeWindow {
    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    pub(crate) fn from_raw(handle: raw_window_handle::RawWindowHandle) -> Self {
        use raw_window_handle::RawWindowHandle;
        Self(match handle {
            RawWindowHandle::Win32(handle) => NativeHandle::Win32(handle.hwnd.get()),
            RawWindowHandle::Xlib(handle) => NativeHandle::X11(handle.window as u64),
            RawWindowHandle::Xcb(handle) => NativeHandle::X11(u64::from(handle.window.get())),
            #[cfg(target_os = "macos")]
            RawWindowHandle::AppKit(handle) => {
                macos::window_number(&handle).map_or(NativeHandle::Other, NativeHandle::AppKit)
            }
            _ => NativeHandle::Other,
        })
    }

    /// The window's `HWND`, on Windows.
    pub fn win32(self) -> Option<isize> {
        match self.0 {
            NativeHandle::Win32(hwnd) => Some(hwnd),
            _ => None,
        }
    }

    /// The window's X11 window id, on X11.
    pub fn x11(self) -> Option<u64> {
        match self.0 {
            NativeHandle::X11(window) => Some(window),
            _ => None,
        }
    }

    /// The number macOS gave the window, `NSWindow.windowNumber`.
    pub fn appkit_window_number(self) -> Option<isize> {
        match self.0 {
            NativeHandle::AppKit(number) => Some(number),
            _ => None,
        }
    }

    #[cfg(all(test, target_os = "linux"))]
    pub(crate) fn x11_for_test(window: u64) -> Self {
        Self(NativeHandle::X11(window))
    }
}

/// The system clipboard while a native runtime runs. Use it on the
/// event-loop thread; it is not `Send`.
#[derive(Clone)]
pub struct Clipboard(std::rc::Weak<dyn ClipboardBackend>);

pub(crate) trait ClipboardBackend {
    fn load(&self) -> Result<String, PlatformError>;
    fn store(&self, text: String) -> Result<(), PlatformError>;
    fn load_content(&self) -> Result<ClipboardContent, PlatformError>;
    fn store_content(&self, content: ClipboardContent) -> Result<(), PlatformError>;
}

impl Clipboard {
    #[cfg_attr(
        not(any(
            all(feature = "linux", target_os = "linux"),
            all(feature = "macos", target_os = "macos"),
            all(feature = "windows", target_os = "windows")
        )),
        allow(dead_code)
    )]
    pub(crate) fn new(backend: std::rc::Weak<dyn ClipboardBackend>) -> Self {
        Self(backend)
    }

    /// The clipboard's text. Fails if it holds no text, another program is
    /// using it, or the runtime has ended.
    pub fn read_text(&self) -> Result<String, PlatformError> {
        self.0.upgrade().ok_or(PlatformError::Unavailable)?.load()
    }

    /// Replace the clipboard's contents with `text`. Fails if another program
    /// keeps using the clipboard, or the runtime has ended.
    pub fn write_text(&self, text: impl Into<String>) -> Result<(), PlatformError> {
        self.0
            .upgrade()
            .ok_or(PlatformError::Unavailable)?
            .store(text.into())
    }

    /// The clipboard's text and HTML. A format it does not hold is `None`.
    /// The HTML is all that the clipboard has, with what the system's format
    /// puts around the copied part.
    /// Fails if another program is using it or the runtime has ended.
    pub fn read_content(&self) -> Result<ClipboardContent, PlatformError> {
        self.0
            .upgrade()
            .ok_or(PlatformError::Unavailable)?
            .load_content()
    }

    /// Replace the clipboard's contents with all formats of `content`. Fails
    /// if another program keeps using the clipboard, or the runtime has ended.
    pub fn write_content(&self, content: ClipboardContent) -> Result<(), PlatformError> {
        self.0
            .upgrade()
            .ok_or(PlatformError::Unavailable)?
            .store_content(content)
    }
}

impl std::fmt::Debug for Clipboard {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Clipboard")
    }
}

/// Owns the set of windows in [`run_windows`]. Every method runs on the
/// event-loop thread between window events, never inside one.
pub trait WindowController: 'static {
    /// The user opens files or links with the app, which may be why it
    /// starts: then the call comes after its first windows are there. An
    /// error is written to stderr, and the loop goes on. Only macOS sends
    /// them; elsewhere the program is started again with them as arguments.
    fn open_requested(&mut self, _requests: Vec<OpenRequest>) -> Result<(), String> {
        Err("the app has no handler for them".into())
    }

    /// Commands queued since the last call, applied in order. Called when
    /// the loop starts, after every event and before the loop waits, and
    /// again until it returns none, so return each command only once.
    fn take_commands(&mut self) -> Result<Vec<WindowCommand>, String>;

    /// Called once, before any window opens, with a waker for this loop.
    fn started(&mut self, _waker: LoopWaker) {}

    /// Called once, before any window opens, with the system clipboard.
    fn clipboard(&mut self, _clipboard: Clipboard) {}

    /// `id` opened; `native` is its handle for parenting native dialogs.
    fn window_opened(&mut self, _id: WindowId, _native: NativeWindow) {}

    /// Run queued UI tasks for one bounded turn and return whether more are
    /// queued. Called after a [`LoopWaker::wake`] and before the loop waits.
    fn run_tasks(&mut self) -> Result<bool, String> {
        Ok(false)
    }

    /// The user asked to close `id`; its application has already received
    /// [`PlatformEvent::CloseRequested`]. Return false to keep it open.
    fn close_requested(&mut self, _id: WindowId) -> Result<bool, String> {
        Ok(true)
    }

    /// `id` was destroyed and its application dropped.
    fn window_closed(&mut self, _id: WindowId) -> Result<(), String> {
        Ok(())
    }

    /// Something happened to the tray icon `id`. An error is written to
    /// stderr, and the loop goes on.
    fn tray_event(&mut self, _id: tray::TrayId, _event: tray::TrayEvent) -> Result<(), String> {
        Ok(())
    }

    /// Whether to end the loop with `open_windows` windows open. Any
    /// window's [`PlatformApplication::exit_requested`] also ends it.
    fn exit_requested(&self, open_windows: usize) -> bool {
        open_windows == 0
    }
}

/// What the user opens with the app from outside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenRequest {
    /// A file or a folder.
    File(PathBuf),
    /// A link with a scheme of the app's, as the system gives it.
    Link(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerPhase {
    Move,
    Down,
    Up,
    Cancel,
    Leave,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerButton {
    Left,
    Middle,
    Right,
    Other(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CursorIcon {
    #[default]
    Default,
    Pointer,
    Text,
    Move,
    NotAllowed,
    /// No cursor is drawn.
    None,
    ContextMenu,
    Help,
    Progress,
    Wait,
    Cell,
    Crosshair,
    VerticalText,
    Alias,
    Copy,
    NoDrop,
    Grab,
    Grabbing,
    EResize,
    NResize,
    NeResize,
    NwResize,
    SResize,
    SeResize,
    SwResize,
    WResize,
    EwResize,
    NsResize,
    NeswResize,
    NwseResize,
    ColResize,
    RowResize,
    AllScroll,
    ZoomIn,
    ZoomOut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyPhase {
    Down,
    Up,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub control: bool,
    pub alt: bool,
    pub meta: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PlatformEvent {
    BackendChanged(BackendStatus),
    Resized(ViewportMetrics),
    Pointer {
        pointer_id: u64,
        phase: PointerPhase,
        x: f32,
        y: f32,
        button: PointerButton,
        modifiers: Modifiers,
    },
    /// The mouse buttons pressed in this window came up elsewhere, as over
    /// another program that took the mouse. The mouse is at the point now.
    MouseReleaseMissed {
        x: f32,
        y: f32,
        modifiers: Modifiers,
    },
    /// A wheel or touchpad scroll at a point, with the DOM's deltas:
    /// positive scrolls right or down, in `delta_mode`'s unit.
    Wheel {
        x: f32,
        y: f32,
        delta_x: f32,
        delta_y: f32,
        delta_mode: WheelDeltaMode,
        modifiers: Modifiers,
    },
    Key {
        phase: KeyPhase,
        key_code: i32,
        text: Option<String>,
        modifiers: Modifiers,
        repeat: bool,
    },
    TextInput(String),
    CompositionStart,
    CompositionUpdate(String),
    CompositionEnd(String),
    Focused(bool),
    DroppedFile(PathBuf),
    HoveredFile(PathBuf),
    /// Files dragged in from outside are over the window at this point, in
    /// logical pixels. Sent before `HoveredFile` and `DroppedFile`, and while
    /// files hover where the system reports where they are.
    FileDragMoved {
        x: f32,
        y: f32,
    },
    /// Where popups may go: the work area of the window's monitor, in
    /// logical pixels from the window's client area. Sent where popups are
    /// windows of their own (Windows, X11), when the window opens, moves or
    /// changes size or scale. Without it popups stay inside the window.
    ScreenArea {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
    },
    HoveredFileCancelled,
    Presented {
        frame_number: u64,
        time_ms: f64,
    },
    CloseRequested,
    /// The window was maximized, minimized, made fullscreen, restored or
    /// focused, by the user or the application. Sent when it opens and then
    /// only when something changed.
    StatusChanged(WindowStatus),
    /// The user changed the operating system's color scheme or motion
    /// preference. Carries all of them, as they are now.
    SystemPreferencesChanged(SystemPreferences),
}

/// Which of the keys with the same meaning was pressed, as the DOM's
/// `KeyboardEvent.location`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum KeyLocation {
    #[default]
    Standard,
    Left,
    Right,
    Numpad,
}

/// The key that was pressed, whatever the keyboard layout makes of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PhysicalKey {
    /// The DOM's `KeyboardEvent.code`, such as `"KeyA"` or `"ShiftLeft"`;
    /// empty when the system does not identify the key.
    pub code: String,
    pub location: KeyLocation,
}

/// A native key notification and its separately supplied committed text.
/// Logical key names such as `Escape` must never become text input.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyboardInput {
    pub phase: KeyPhase,
    pub key_code: i32,
    pub key_text: Option<String>,
    pub text: Option<String>,
    /// Includes the key itself: set on the keydown of Shift, clear on its
    /// keyup.
    pub modifiers: Modifiers,
    pub repeat: bool,
    pub physical: PhysicalKey,
}

impl KeyboardInput {
    pub fn key_event(&self) -> PlatformEvent {
        PlatformEvent::Key {
            phase: self.phase,
            key_code: self.key_code,
            text: self.key_text.clone(),
            modifiers: self.modifiers,
            repeat: self.repeat,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SoftwareFrame {
    pub width: u32,
    pub height: u32,
    pub viewport: ViewportMetrics,
    pub stride: usize,
    /// Rows of RGBA. The application may still share them: a presenter reads
    /// them and drops the frame once it is shown.
    pub pixels: PixelBuffer,
    /// The rects whose pixels can differ from the frame the application
    /// returned before this one, or `None` when any pixel can. A presenter
    /// that still shows that frame may present only these rects (RFC 0006
    /// A3).
    pub damage: Option<Vec<DamageRect>>,
}

/// A popup the application shows in a window of its own: a select's list, a
/// picker or a menu.
#[derive(Debug, Clone)]
pub struct PopupFrame {
    /// Stays the same while the popup is open.
    pub id: u64,
    /// Where it is, in logical pixels from the owner's client area. It may
    /// be outside the owner, within the last [`PlatformEvent::ScreenArea`].
    pub x: f32,
    pub y: f32,
    /// What it shows, at the owner's scale.
    pub frame: SoftwareFrame,
}

/// Application-side contract used by the owned native event loop.
///
/// What draws one native window and gets its events. An implementation that
/// wraps another must pass on every method: most have a default, which would
/// answer instead of the wrapped application without an error.
pub trait PlatformApplication: 'static {
    fn event(&mut self, event: PlatformEvent) -> Result<(), String>;

    /// Replace the IME preview. Cursor endpoints are UTF-8 byte offsets in
    /// this preview. Applications handling only text keep the old event.
    fn preedit(&mut self, text: String, _cursor: Option<(usize, usize)>) -> Result<(), String> {
        self.event(PlatformEvent::CompositionUpdate(text))
    }

    /// Report a recoverable error from this window's application. The
    /// event loop continues. The default writes a diagnostic to stderr.
    fn report_application_error(&mut self, operation: &str, message: &str) {
        use std::io::Write;
        let _ = writeln!(std::io::stderr(), "div: {operation} failed: {message}");
    }

    /// The user chose the item `id` of this window's native menu bar.
    fn menu_selected(&mut self, _id: u32) -> Result<(), String> {
        Ok(())
    }
    fn render(&mut self, time_ms: f64) -> Result<SoftwareFrame, String>;

    /// Applications supporting retained window drawing provide this to Auto.
    fn window_workload(&self) -> Option<WindowWorkload> {
        None
    }

    /// Last completed software recording for asynchronous pipeline setup.
    #[cfg(any(
        all(feature = "metal", target_os = "macos"),
        all(feature = "vulkan", windows)
    ))]
    fn window_recording(&self) -> Option<div_compositor::SceneSnapshot> {
        None
    }

    /// Present a retained recording or rasterize it if the window cannot use it.
    /// `allow_skip` has the meaning it has in [`Self::render_frame`].
    #[cfg(any(
        all(feature = "metal", target_os = "macos"),
        all(feature = "vulkan", any(target_os = "linux", target_os = "windows"))
    ))]
    fn render_window(
        &mut self,
        time_ms: f64,
        _allow_skip: bool,
        _draw: &mut DrawScene<'_>,
    ) -> Result<WindowDrawing, String> {
        self.render(time_ms).map(WindowDrawing::Software)
    }

    /// Whether an animation callback is waiting for a frame. The runtime
    /// can schedule these callbacks independently of native repaint requests.
    fn has_frame_callbacks(&self) -> bool {
        false
    }

    /// Run a frame. Only a callback tick between native repaints may
    /// return `None`, when the window can keep its last presentation.
    fn render_frame(
        &mut self,
        time_ms: f64,
        _allow_skip: bool,
    ) -> Result<Option<SoftwareFrame>, String> {
        self.render(time_ms).map(Some)
    }

    fn exit_requested(&self) -> bool;

    /// The default preserves the legacy key notification. Implementations with
    /// cancellable keyboard defaults can process logical keys and committed
    /// text separately; Div's Rust App implements that shared path.
    fn key_input(&mut self, input: KeyboardInput) -> Result<(), String> {
        self.event(PlatformEvent::Key {
            phase: input.phase,
            key_code: input.key_code,
            text: input.text.or(input.key_text),
            modifiers: input.modifiers,
            repeat: input.repeat,
        })
    }

    /// Run one bounded owning-thread native task turn. Return true when
    /// another turn is pending. The default preserves existing applications.
    fn dispatch_pending_events(&mut self) -> Result<bool, String> {
        Ok(false)
    }

    /// When the application needs [`Self::dispatch_pending_events`] again
    /// even if nothing happens, for example to blink a caret.
    fn next_wakeup(&mut self) -> Option<std::time::Instant> {
        None
    }

    /// The caret of the focused text field. Input methods are on while there
    /// is one. Asked for after every frame.
    fn text_input_area(&mut self) -> Result<Option<TextInputArea>, String> {
        Ok(None)
    }

    /// Stable identity of the focused editor within this window. Change it
    /// when focus moves between fields, even when their caret areas match.
    /// Applications with a single editor can keep the default.
    fn text_input_id(&self) -> Option<u128> {
        Some(0)
    }

    fn is_animating(&self) -> bool {
        false
    }

    /// The popups to show in windows of their own after a frame, the
    /// innermost last, or `None` when they are the same as the last time.
    /// Pointer input over them reaches [`Self::event`] in the owner's
    /// coordinates.
    fn popup_frames(&mut self) -> Result<Option<Vec<PopupFrame>>, String> {
        Ok(None)
    }

    fn needs_redraw(&self) -> bool {
        false
    }

    /// Whether a frame drawn now would be the last one again and would tell
    /// the system nothing new, such as another focused element. The window
    /// asks after a pointer move, and then draws nothing. The default draws
    /// a frame after every move.
    fn is_settled(&self) -> bool {
        false
    }

    fn cursor_icon(&mut self, _x: f32, _y: f32) -> Result<CursorIcon, String> {
        Ok(CursorIcon::Default)
    }

    /// A screen reader starts to look at the window, for the first time or
    /// again. It knows nothing yet, so the next [`Self::accessibility_update`]
    /// holds the whole tree.
    #[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
    fn accessibility_requested(&mut self) -> Result<(), String> {
        Ok(())
    }

    /// Whether the last [`Self::accessibility_update`] is out of date. A
    /// change for a screen reader alone needs no frame.
    #[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
    fn accessibility_changed(&self) -> bool {
        false
    }

    #[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
    fn accessibility_update(&mut self) -> Result<TreeUpdate, String>;

    #[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
    fn accessibility_action(&mut self, request: ActionRequest) -> Result<(), String>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlatformError {
    Unavailable,
    Initialization(String),
    Window(String),
    Presentation(String),
    Application(String),
    Dialog(String),
}

impl std::fmt::Display for PlatformError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable => formatter.write_str("the native platform runtime is unavailable"),
            Self::Initialization(message) => {
                write!(formatter, "platform initialization failed: {message}")
            }
            Self::Window(message) => write!(formatter, "window operation failed: {message}"),
            Self::Presentation(message) => {
                write!(formatter, "frame presentation failed: {message}")
            }
            Self::Application(message) => {
                write!(formatter, "application callback failed: {message}")
            }
            Self::Dialog(message) => write!(formatter, "file dialog failed: {message}"),
        }
    }
}

impl std::error::Error for PlatformError {}

/// Decode `HKCU\Software\Microsoft\Windows\DWM\AccentColor` (0xAABBGGRR)
/// into RGB.
pub fn accent_from_dwm_value(value: u32) -> [u8; 3] {
    [value as u8, (value >> 8) as u8, (value >> 16) as u8]
}

/// The operating system's accent color, which Chromium's native theme uses for
/// form controls. Windows reports the DWM accent; other platforms report none,
/// so documents keep Chromium's default accent.
pub fn system_accent_color() -> Option<[u8; 3]> {
    #[cfg(all(feature = "windows", target_os = "windows"))]
    {
        use windows_sys::Win32::System::Registry::{
            RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD,
        };
        let wide = |text: &str| {
            text.encode_utf16()
                .chain(std::iter::once(0))
                .collect::<Vec<u16>>()
        };
        let key = wide(r"Software\Microsoft\Windows\DWM");
        let name = wide("AccentColor");
        let mut value = 0u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        // SAFETY: the key and value names are NUL-terminated UTF-16 buffers
        // and the output buffer is a u32 whose size is passed in `size`.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                (&mut value as *mut u32).cast(),
                &mut size,
            )
        };
        if status == 0 {
            return Some(accent_from_dwm_value(value));
        }
    }
    None
}

#[cfg(test)]
mod accent_tests {
    #[test]
    fn dwm_accent_value_is_abgr() {
        assert_eq!(
            super::accent_from_dwm_value(0xFFD4_7800),
            [0x00, 0x78, 0xd4]
        );
    }
}

#[cfg(all(
    test,
    not(any(feature = "linux", feature = "macos", feature = "windows"))
))]
mod tests {
    use super::*;

    #[test]
    fn headless_build_has_no_native_default_feature() {
        assert!(!cfg!(feature = "linux") && !cfg!(feature = "macos") && !cfg!(feature = "windows"));
        assert_eq!(BackendPreference::default(), BackendPreference::Auto);
    }
}
