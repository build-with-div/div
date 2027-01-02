//! Fallible application and deterministic headless lifecycle APIs.

#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
mod window_drawing;

pub use crate::app_spec::Opened;
use crate::context::with_document;
use crate::scope::{create_scope, dispose_scope};
use crate::style::{Bitmap, Error};
use crate::view_node::IntoView;
use crate::{Document, ScopeId};
use div_engine::{EngineOptions, ViewportMetrics};
use std::cell::Cell;
#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
use std::cell::RefCell;
use std::rc::Rc;

/// Environment variable naming a PNG file: when set, [`App::run`] renders
/// a still there after up to three seconds of simulated startup animation.
pub const RENDER_PNG_ENV: &str = "DIV_RENDER_PNG";

/// A size in logical CSS pixels, independent of the display scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LogicalSize {
    /// Horizontal extent in logical pixels.
    pub width: f64,
    /// Vertical extent in logical pixels.
    pub height: f64,
}

impl LogicalSize {
    /// Store a width and height in logical pixels. The viewport checks them when built.
    pub const fn new(width: f64, height: f64) -> Self {
        Self { width, height }
    }
}

/// Preference for the backend used to present a native window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BackendPreference {
    /// Choose an available backend automatically.
    #[default]
    Auto,
    /// Prefer the display adapter on Windows, then integrated graphics.
    /// Use the processor if Vulkan is unavailable. macOS draws with Metal
    /// instead.
    Vulkan,
    /// Prefer discrete Vulkan hardware, with automatic processor fallback.
    /// Metal on macOS, whose Macs with Apple silicon have one graphics card.
    VulkanHighPerformance,
    /// Present processor-drawn frames through OpenGL.
    OpenGl,
    /// Request the software backend.
    Software,
}

/// Options for the title, logical size and presentation backend of a window.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowOptions {
    /// Text shown in the window's title bar.
    pub title: String,
    /// Initial logical size of the window's content area.
    pub size: LogicalSize,
    /// Backend preference used when opening the window.
    pub backend: BackendPreference,
    /// The icon of the window, the task bar and the window switcher.
    pub icon: Option<crate::Image>,
}

impl Default for WindowOptions {
    fn default() -> Self {
        Self {
            title: "Div".to_owned(),
            size: LogicalSize::new(800.0, 600.0),
            backend: BackendPreference::Auto,
            icon: None,
        }
    }
}

/// Builder for the single-window [`App`] API. Use [`App::new`] to declare named windows.
#[derive(Debug, Clone, Default)]
pub struct AppBuilder {
    options: WindowOptions,
    /// The app's explicit choice; `None` means the windowed default
    /// ([`windowed_engine_options`]).
    engine_options: Option<EngineOptions>,
    style_preset: crate::StylePreset,
}

/// Cloneable shutdown request for the application's owning UI thread.
#[derive(Clone, Default)]
pub struct AppExitHandle(Rc<Cell<bool>>);

impl AppExitHandle {
    /// Request that the owning application exit its window loop.
    pub fn request_exit(&self) {
        self.0.set(true);
    }
}

impl AppBuilder {
    /// Set the window's title bar text.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.options.title = title.into();
        self
    }

    /// Set the initial size in logical pixels.
    pub fn size(mut self, size: LogicalSize) -> Self {
        self.options.size = size;
        self
    }

    /// Choose how the window presents rendered frames.
    pub fn backend(mut self, backend: BackendPreference) -> Self {
        self.options.backend = backend;
        self
    }

    /// The icon of the window, the task bar and the window switcher: a PNG,
    /// JPEG or GIF image, best square and 128 pixels or more.
    pub fn icon(mut self, icon: crate::Image) -> Self {
        self.options.icon = Some(icon);
        self
    }

    /// Select immutable engine options independently of window presentation.
    ///
    /// Without this call, a Windows app's documents use the system's text
    /// raster configuration (RFC 0012); with it, `options` always win,
    /// `EngineOptions::default()` included.
    pub fn engine_options(mut self, options: EngineOptions) -> Self {
        self.engine_options = Some(options);
        self
    }

    /// The document's starting style. The default is
    /// [`StylePreset::NONE`](crate::StylePreset::NONE).
    pub fn style_preset(mut self, preset: crate::StylePreset) -> Self {
        self.style_preset = preset;
        self
    }

    /// Build the app and its document without opening a window. Invalid viewport dimensions are
    /// an error.
    pub fn build(self) -> Result<App, Error> {
        crate::run_main(|| self.build_app())
    }

    fn build_app(self) -> Result<App, Error> {
        let viewport = ViewportMetrics::from_logical_size(
            self.options.size.width,
            self.options.size.height,
            1.0,
        )?;
        let app = App {
            document: Document::with_options(
                viewport,
                windowed_engine_options(self.engine_options),
            )?,
            options: self.options,
            engine_options: self.engine_options,
            root_scope: None,
            owns_document: true,
            exit_requested: AppExitHandle::default(),
            #[cfg(any(
                all(feature = "linux", target_os = "linux"),
                all(feature = "macos", target_os = "macos"),
                all(feature = "windows", target_os = "windows")
            ))]
            window_raster_time: std::time::Duration::ZERO,
            #[cfg(any(
                all(feature = "linux", target_os = "linux"),
                all(feature = "macos", target_os = "macos"),
                all(feature = "windows", target_os = "windows")
            ))]
            software_compositor: RefCell::new(div_compositor::SoftwareCompositor::default()),
            #[cfg(any(
                all(feature = "linux", target_os = "linux"),
                all(feature = "macos", target_os = "macos"),
                all(feature = "windows", target_os = "windows")
            ))]
            platform_event_handler: None,
            #[cfg(any(
                all(feature = "linux", target_os = "linux"),
                all(feature = "macos", target_os = "macos"),
                all(feature = "windows", target_os = "windows")
            ))]
            shown: Cell::new(None),
            #[cfg(any(
                all(feature = "linux", target_os = "linux"),
                all(feature = "macos", target_os = "macos"),
                all(feature = "windows", target_os = "windows")
            ))]
            caret_blink: Default::default(),
            #[cfg(any(
                all(feature = "linux", target_os = "linux"),
                all(feature = "macos", target_os = "macos"),
                all(feature = "windows", target_os = "windows")
            ))]
            pointer_ids: PlatformPointerIds::default(),
            #[cfg(any(
                all(feature = "linux", target_os = "linux"),
                all(feature = "macos", target_os = "macos"),
                all(feature = "windows", target_os = "windows")
            ))]
            file_drag: FileDrag::default(),
        };
        app.document.use_platform_word_navigation()?;
        // The document starts with the operating system's color scheme and
        // motion preference, before any view mounts, as a page starts with
        // them in Chromium; so a list `match_media` creates while mounting
        // reports no change in the first frame. A first-frame PNG keeps the
        // defaults, so it does not depend on the system theme.
        #[cfg(any(
            all(feature = "linux", target_os = "linux"),
            all(feature = "macos", target_os = "macos"),
            all(feature = "windows", target_os = "windows")
        ))]
        if std::env::var_os(RENDER_PNG_ENV).is_none() {
            apply_system_preferences(&app.document, div_platform::SystemPreferences::system())?;
        }
        app.document.set_style_preset(self.style_preset)?;
        Ok(app)
    }
}

/// Apply the operating system's preferences to `document`'s media queries.
///
/// Reduced motion goes first. Its setter evaluates `matchMedia()` lists at
/// once, while a color scheme change waits for the frame's report, which a
/// read before the frame can suppress (`match-media-v1`). Applying the scheme
/// last keeps that measured timing when both change together; Chromium's
/// order for one notification that changes both is not recorded.
#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
pub(crate) fn apply_system_preferences(
    document: &Document,
    preferences: div_platform::SystemPreferences,
) -> Result<(), Error> {
    document.set_prefers_reduced_motion(preferences.reduced_motion)?;
    document.set_prefers_reduced_transparency(preferences.reduced_transparency)?;
    document.set_prefers_contrast(if preferences.more_contrast {
        crate::ContrastPreference::More
    } else {
        crate::ContrastPreference::NoPreference
    })?;
    document.set_forced_colors(preferences.contrast_theme.map(|theme| crate::ForcedColors {
        canvas: theme.window,
        canvas_text: theme.window_text,
        link_text: theme.hot_light,
        gray_text: theme.gray_text,
        highlight: theme.highlight,
        highlight_text: theme.highlight_text,
        button_face: theme.button_face,
        button_text: theme.button_text,
    }))?;
    if let Some(colors) = preferences.colors {
        document.with_engine_mut(|engine| {
            engine.set_platform_colors(div_style::PlatformColors {
                accent: colors.accent,
                selected_text: colors.selected_text,
            });
            Ok(())
        })?;
    }
    if let Some(bars) = preferences.scroll_bars {
        document.set_mac_scroll_bars(bars.overlay, bars.track_jumps)?;
    }
    document.set_color_scheme(if preferences.dark {
        crate::ColorScheme::Dark
    } else {
        crate::ColorScheme::Light
    })
}

/// Owns a document and a root view; can present it in a native window.
pub struct App {
    document: Document,
    options: WindowOptions,
    /// The engine options the app chose explicitly, which windows it opens
    /// later get too. Read when a window opens.
    #[cfg_attr(
        not(any(
            all(feature = "linux", target_os = "linux"),
            all(feature = "macos", target_os = "macos"),
            all(feature = "windows", target_os = "windows")
        )),
        allow(dead_code)
    )]
    engine_options: Option<EngineOptions>,
    root_scope: Option<ScopeId>,
    /// The app made the document, so the document ends with it.
    owns_document: bool,
    exit_requested: AppExitHandle,
    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    window_raster_time: std::time::Duration,
    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    software_compositor: RefCell<div_compositor::SoftwareCompositor>,
    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    platform_event_handler: Option<Box<dyn FnMut(&div_platform::PlatformEvent)>>,
    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    shown: Cell<Option<Shown>>,
    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    caret_blink: crate::caret_blink::CaretBlink,
    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    pointer_ids: PlatformPointerIds,
    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    file_drag: FileDrag,
}

/// Files dragged in from outside the window: where they are, which are
/// hovering, and which the system dropped, sent to the document together.
#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
#[derive(Debug, Default)]
struct FileDrag {
    point: (f32, f32),
    hovered: Vec<std::path::PathBuf>,
    dropped: Vec<std::path::PathBuf>,
}

/// The web's pointer ids for the platform's: the mouse (platform id 0) is
/// [`PointerId::MOUSE`](crate::PointerId::MOUSE), and each touch contact
/// gets the lowest id above it that no active contact uses (RFC 0007
/// section 4), so a touch never shares the mouse's id.
#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
#[derive(Debug, Default)]
struct PlatformPointerIds {
    touches: std::collections::HashMap<u64, crate::PointerId>,
}

#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
impl PlatformPointerIds {
    fn map(
        &mut self,
        platform: u64,
        kind: crate::pointer::PointerInputKind,
    ) -> (crate::PointerId, crate::pointer::PointerType) {
        use crate::pointer::{PointerInputKind, PointerType};
        if platform == 0 {
            return (crate::PointerId::MOUSE, PointerType::Mouse);
        }
        let id = match self.touches.get(&platform) {
            Some(id) => *id,
            None => {
                let mut id = crate::PointerId::MOUSE.0 + 1;
                while self.touches.values().any(|used| used.0 == id) {
                    id += 1;
                }
                let id = crate::PointerId(id);
                self.touches.insert(platform, id);
                id
            }
        };
        if matches!(
            kind,
            PointerInputKind::Up | PointerInputKind::Cancel | PointerInputKind::Leave
        ) {
            self.touches.remove(&platform);
        }
        (id, PointerType::Touch)
    }
}

impl App {
    /// Create a single-window app builder with default window options.
    pub fn builder() -> AppBuilder {
        AppBuilder::default()
    }

    /// Read the options configured for the window.
    pub fn options(&self) -> &WindowOptions {
        &self.options
    }

    /// Borrow the app's document for DOM operations.
    ///
    /// When the app goes away, at the latest when its window closes, the
    /// document ends: its listeners, effects and content are removed. A
    /// document given to [`from_document`](Self::from_document) keeps them.
    pub fn document(&self) -> &Document {
        &self.document
    }

    /// Present an existing retained document, preserving its nodes and listeners.
    ///
    /// Its window applies the operating system's color scheme and motion
    /// preference when it opens, so the document's `matchMedia()` lists may
    /// report a change in the first frame.
    pub fn from_document(document: Document, options: WindowOptions) -> Result<Self, Error> {
        ViewportMetrics::from_logical_size(options.size.width, options.size.height, 1.0)?;
        document.use_platform_word_navigation()?;
        // The document's options are the app's choice: windows it opens
        // later get the same raster configuration.
        let engine_options = Some(EngineOptions {
            raster_configuration: document.raster_configuration()?,
        });
        Ok(Self {
            document,
            options,
            engine_options,
            root_scope: None,
            owns_document: false,
            exit_requested: AppExitHandle::default(),
            #[cfg(any(
                all(feature = "linux", target_os = "linux"),
                all(feature = "macos", target_os = "macos"),
                all(feature = "windows", target_os = "windows")
            ))]
            window_raster_time: std::time::Duration::ZERO,
            #[cfg(any(
                all(feature = "linux", target_os = "linux"),
                all(feature = "macos", target_os = "macos"),
                all(feature = "windows", target_os = "windows")
            ))]
            software_compositor: RefCell::new(div_compositor::SoftwareCompositor::default()),
            #[cfg(any(
                all(feature = "linux", target_os = "linux"),
                all(feature = "macos", target_os = "macos"),
                all(feature = "windows", target_os = "windows")
            ))]
            platform_event_handler: None,
            #[cfg(any(
                all(feature = "linux", target_os = "linux"),
                all(feature = "macos", target_os = "macos"),
                all(feature = "windows", target_os = "windows")
            ))]
            shown: Cell::new(None),
            #[cfg(any(
                all(feature = "linux", target_os = "linux"),
                all(feature = "macos", target_os = "macos"),
                all(feature = "windows", target_os = "windows")
            ))]
            caret_blink: Default::default(),
            #[cfg(any(
                all(feature = "linux", target_os = "linux"),
                all(feature = "macos", target_os = "macos"),
                all(feature = "windows", target_os = "windows")
            ))]
            pointer_ids: PlatformPointerIds::default(),
            #[cfg(any(
                all(feature = "linux", target_os = "linux"),
                all(feature = "macos", target_os = "macos"),
                all(feature = "windows", target_os = "windows")
            ))]
            file_drag: FileDrag::default(),
        })
    }

    /// Clone a UI-thread handle for requesting app shutdown.
    pub fn exit_handle(&self) -> AppExitHandle {
        self.exit_requested.clone()
    }

    /// Observe platform events after document processing and all engine borrows.
    /// The callback runs on the UI thread, may use retained handles, and ends
    /// when the blocking run returns. It must not start another native run.
    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    pub fn on_platform_event(
        &mut self,
        handler: impl FnMut(&div_platform::PlatformEvent) + 'static,
    ) {
        self.platform_event_handler = Some(Box::new(handler));
    }

    /// Build a view in this document, replacing the previously mounted root and its reactive
    /// scope.
    pub fn mount<V: IntoView>(&mut self, view: impl FnOnce() -> V) -> Result<(), Error> {
        let document = self.document.clone();
        let body = document.body();
        let shown = document.with_engine(|engine| engine.children(body.handle))??;
        let mut left = Ok(());
        let mut removed = Ok(());
        // The document is current, as it is for a cleanup that runs while the
        // app does.
        with_document(&document, || {
            crate::runtime::end_content(
                self.root_scope.take(),
                || left = document.blur_nodes(&shown),
                || removed = body.remove_all_children(),
            );
        });
        left.and(removed)?;
        let (scope, content) = with_document(&document, || {
            crate::error_boundary::build_region(
                &document,
                |build| create_scope(build),
                || view().into_view(),
            )
        });
        self.root_scope = Some(scope);
        content.append_to(&document.body())?;
        self.document.update_all()
    }

    /// [`Self::mount`] for a window that opens afterwards: what the view
    /// focuses gets its `focus` event when the system activates the window.
    pub(crate) fn mount_in_window<V: IntoView>(
        &mut self,
        view: impl FnOnce() -> V,
    ) -> Result<(), Error> {
        self.document.enter_window()?;
        #[cfg(any(
            all(feature = "linux", target_os = "linux"),
            all(feature = "macos", target_os = "macos"),
            all(feature = "windows", target_os = "windows")
        ))]
        if std::env::var_os(RENDER_PNG_ENV).is_none() {
            self.expect_window_scale(div_platform::initial_scale_factor())?;
        }
        self.mount(view)
    }

    /// Lay the page out for a window at `scale` from the start, so that the
    /// window's first size changes nothing when it opens there.
    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    fn expect_window_scale(&self, scale: f64) -> Result<(), Error> {
        let size = self.options.size;
        self.document
            .set_viewport(ViewportMetrics::from_logical_size(
                size.width,
                size.height,
                scale,
            )?)
    }

    /// Run the owned native event loop.
    ///
    /// A panic in the view, a listener or an effect does not end the app: see
    /// [`PanicPolicy::Report`](crate::PanicPolicy::Report).
    pub fn run<V: IntoView>(mut self, view: impl FnOnce() -> V) -> Result<(), Error> {
        crate::run_main(|| {
            let _report = crate::app_spec::report_panics();
            self.mount_in_window(view)?;
            self.run_mounted()
        })
    }

    /// Block in the native event loop using the document already attached.
    ///
    /// When `DIV_RENDER_PNG` names a file, render a still there without
    /// opening a window and return. Finite animations advance by up to
    /// three seconds of document time. Loops stay on the first frame.
    /// Smoke tests and the CLI use this to check an app's output on
    /// machines without a display. It uses the
    /// default form-control accent, so the image does not depend on the
    /// system theme.
    ///
    /// The document has the focus once the system activates the window. From
    /// this call until then `Element::focus` moves the focus without events,
    /// as in a browser window behind another one. An element focused before
    /// this call has had its `focus` event and gets no second one.
    pub fn run_document(self) -> Result<(), Error> {
        crate::run_main(|| self.run_mounted())
    }

    fn run_mounted(self) -> Result<(), Error> {
        self.document.enter_window()?;
        self.document.update_all()?;
        if let Some(path) = std::env::var_os(RENDER_PNG_ENV) {
            return self.render_first_frame_to(path);
        }
        #[cfg(any(
            all(feature = "linux", target_os = "linux"),
            all(feature = "macos", target_os = "macos"),
            all(feature = "windows", target_os = "windows")
        ))]
        {
            // The single window runs on the same runtime as `App::new`, so
            // `window::open` works here too. The runtime applies the
            // operating system's form-control accent, as Chromium's native
            // theme does.
            let defaults = crate::app_spec::Defaults {
                title: self.options.title.clone(),
                id: None,
                icon: self.options.icon.clone(),
                backend: self.options.backend,
                engine_options: self.engine_options,
                style_preset: self.document.style_preset(),
                #[cfg(feature = "menu")]
                menu: None,
                on_open: None,
            };
            crate::window::adopt(self);
            crate::app_spec::run_windows(defaults, true)
        }
        #[cfg(not(any(
            all(feature = "linux", target_os = "linux"),
            all(feature = "macos", target_os = "macos"),
            all(feature = "windows", target_os = "windows")
        )))]
        Err(Error::PlatformUnavailable)
    }

    pub(crate) fn render_first_frame_to(
        &self,
        path: impl AsRef<std::path::Path>,
    ) -> Result<(), Error> {
        // The image shows the window as the active one.
        self.document.set_window_focus(true)?;
        self.document.prepare_png_frame()?;
        self.document.render_to_png(path)
    }

    /// Request that this app exit its window loop.
    pub fn request_exit(&self) {
        self.exit_requested.request_exit();
    }

    /// Read whether the app has a pending exit request.
    pub fn exit_requested(&self) -> bool {
        self.exit_requested.0.get()
    }
}

#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
#[path = "platform_observer.rs"]
mod platform_observer;
#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
#[path = "text_input_id.rs"]
mod text_input_id;

#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
#[path = "callback_frame.rs"]
mod callback_frame;

#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
impl div_platform::PlatformApplication for App {
    fn report_application_error(&mut self, operation: &str, message: &str) {
        self.document.report(&crate::ReportedError {
            context: Some(operation.to_owned()),
            ..crate::ReportedError::new(message)
        });
    }

    fn event(&mut self, event: div_platform::PlatformEvent) -> Result<(), String> {
        use crate::pointer::{PointerInput, PointerInputKind};
        use div_platform::{PlatformEvent, PointerButton, PointerPhase};

        let button = |value: PointerButton| match value {
            PointerButton::Left => Some(crate::MouseButton::Main),
            PointerButton::Middle => Some(crate::MouseButton::Auxiliary),
            PointerButton::Right => Some(crate::MouseButton::Secondary),
            PointerButton::Other(4) => Some(crate::MouseButton::Back),
            PointerButton::Other(5) => Some(crate::MouseButton::Forward),
            PointerButton::Other(_) => None,
        };
        let result = match &event {
            PlatformEvent::BackendChanged(status) => {
                if let Some(reason) = &status.fallback_reason {
                    crate::reported_error::write_stderr(&format_args!(
                        "the window is drawn without the graphics card, which is slower: {reason}"
                    ));
                }
                Ok(())
            }
            PlatformEvent::Resized(viewport) => self.document.set_viewport(*viewport),
            PlatformEvent::Pointer {
                pointer_id,
                phase,
                x,
                y,
                button: pointer,
                modifiers: keys,
            } => {
                let kind = match phase {
                    PointerPhase::Move => PointerInputKind::Move,
                    PointerPhase::Down => PointerInputKind::Down,
                    PointerPhase::Up => PointerInputKind::Up,
                    PointerPhase::Cancel => PointerInputKind::Cancel,
                    PointerPhase::Leave => PointerInputKind::Leave,
                };
                let pressed = button(*pointer);
                // A press or release of a button the web does not number
                // fires nothing, as in Chromium.
                if matches!(kind, PointerInputKind::Down | PointerInputKind::Up)
                    && pressed.is_none()
                {
                    Ok(())
                } else {
                    let (id, pointer_type) = self.pointer_ids.map(*pointer_id, kind);
                    // Read for every input, as Windows Chromium reads them
                    // for every mouse message.
                    let limits = div_platform::DoubleClickLimits::system();
                    let settings = crate::click_count::DoubleClickSettings {
                        time: std::time::Duration::from_millis(u64::from(limits.time_ms)),
                        width: limits.width,
                        height: limits.height,
                    };
                    let document = &self.document;
                    document.set_double_click_settings(settings).and_then(|()| {
                        document.dispatch_pointer_input(PointerInput {
                            pointer_id: id,
                            pointer_type,
                            kind,
                            x: *x,
                            y: *y,
                            button: pressed.unwrap_or(crate::MouseButton::Main),
                            modifiers: platform_modifiers(*keys),
                            pressure: None,
                            click_count: None,
                            time_ms: None,
                        })
                    })
                }
            }
            PlatformEvent::MouseReleaseMissed {
                x,
                y,
                modifiers: keys,
            } => {
                let input = PointerInput::mouse(PointerInputKind::ReleaseMissed, *x, *y)
                    .with_modifiers(platform_modifiers(*keys));
                self.document.dispatch_pointer_input(input)
            }
            PlatformEvent::Wheel {
                x,
                y,
                delta_x,
                delta_y,
                delta_mode,
                modifiers: keys,
            } => self.document.dispatch_wheel_event_with_mode(
                *x,
                *y,
                *delta_x,
                *delta_y,
                match delta_mode {
                    div_platform::WheelDeltaMode::Pixel => crate::WheelDeltaMode::Pixel,
                    div_platform::WheelDeltaMode::Line => crate::WheelDeltaMode::Line,
                    div_platform::WheelDeltaMode::Page => crate::WheelDeltaMode::Page,
                },
                platform_modifiers(*keys),
            ),
            PlatformEvent::Key {
                phase,
                key_code,
                text,
                modifiers: keys,
                repeat,
            } => {
                // Compatibility injection: navigation keys have no committed
                // text. The native adapter supplies both fields explicitly.
                return self.key_input(div_platform::KeyboardInput {
                    phase: *phase,
                    key_code: *key_code,
                    key_text: text.clone(),
                    text: text
                        .clone()
                        .filter(|_| !matches!(*key_code, 8 | 9 | 13 | 27 | 33..=40 | 46)),
                    modifiers: *keys,
                    repeat: *repeat,
                    physical: Default::default(),
                });
            }
            PlatformEvent::TextInput(text) => self.document.dispatch_text_input(&text),
            PlatformEvent::CompositionStart => self.document.dispatch_composition_start(),
            PlatformEvent::CompositionUpdate(text) => {
                self.document.dispatch_composition_update(&text)
            }
            PlatformEvent::CompositionEnd(text) => self.document.dispatch_composition_end(&text),
            PlatformEvent::Focused(focused) => self.document.set_window_focus(*focused),
            PlatformEvent::SystemPreferencesChanged(preferences) => {
                apply_system_preferences(&self.document, *preferences)
            }
            PlatformEvent::StatusChanged(status) => {
                self.document.set_visibility_state(if status.minimized {
                    crate::VisibilityState::Hidden
                } else {
                    crate::VisibilityState::Visible
                })
            }
            PlatformEvent::ScreenArea {
                x,
                y,
                width,
                height,
            } => self
                .document
                .set_popup_screen(Some(crate::native_popup::Place {
                    x: *x,
                    y: *y,
                    width: *width,
                    height: *height,
                })),
            PlatformEvent::FileDragMoved { x, y } => {
                self.file_drag.point = (*x, *y);
                if self.file_drag.hovered.is_empty() {
                    Ok(())
                } else {
                    self.document.dispatch_file_drag_move(
                        *x,
                        *y,
                        &self.file_drag.hovered,
                        crate::Modifiers::NONE,
                    )
                }
            }
            PlatformEvent::HoveredFile(path) => {
                self.file_drag.hovered.push(path.clone());
                let (x, y) = self.file_drag.point;
                self.document.dispatch_file_drag_move(
                    x,
                    y,
                    &self.file_drag.hovered,
                    crate::Modifiers::NONE,
                )
            }
            // The system sends one event per file, so the drop goes to the
            // document with the next pending events (dispatch_pending_events).
            PlatformEvent::DroppedFile(path) => {
                self.file_drag.dropped.push(path.clone());
                Ok(())
            }
            PlatformEvent::HoveredFileCancelled => {
                self.file_drag.hovered.clear();
                self.file_drag.dropped.clear();
                self.document.dispatch_file_drag_cancel()
            }
            PlatformEvent::Presented { .. } | PlatformEvent::CloseRequested => Ok(()),
        };
        result.map_err(|error| error.to_string())?;
        self.observe_platform_event(event);
        Ok(())
    }

    fn preedit(&mut self, text: String, cursor: Option<(usize, usize)>) -> Result<(), String> {
        self.deliver_preedit(text, cursor)
    }

    fn key_input(&mut self, input: div_platform::KeyboardInput) -> Result<(), String> {
        use div_platform::KeyPhase;
        let physical = if input.physical == div_platform::PhysicalKey::default() {
            crate::keyboard::PhysicalKey::on_us_keyboard(input.key_code, input.key_text.as_deref())
        } else {
            crate::keyboard::PhysicalKey {
                code: input.physical.code.clone(),
                location: match input.physical.location {
                    div_platform::KeyLocation::Standard => crate::KeyLocation::Standard,
                    div_platform::KeyLocation::Left => crate::KeyLocation::Left,
                    div_platform::KeyLocation::Right => crate::KeyLocation::Right,
                    div_platform::KeyLocation::Numpad => crate::KeyLocation::Numpad,
                },
            }
        };
        self.document
            .dispatch_native_key(
                match input.phase {
                    KeyPhase::Down => crate::KeyEventType::Down,
                    KeyPhase::Up => crate::KeyEventType::Up,
                },
                input.key_code,
                input.key_text.as_deref(),
                input.text.as_deref(),
                platform_modifiers(input.modifiers),
                input.repeat,
                &physical,
            )
            .map_err(|error| error.to_string())?;
        if let Some(handler) = self.platform_event_handler.as_mut() {
            crate::context::run_callback(
                &self.document,
                || "a platform keyboard handler".into(),
                || handler(&input.key_event()),
            );
        }
        Ok(())
    }

    #[cfg(any(target_os = "macos", windows))]
    fn window_recording(&self) -> Option<div_compositor::SceneSnapshot> {
        self.software_compositor.borrow().last_window_recording()
    }

    fn window_workload(&self) -> Option<div_platform::WindowWorkload> {
        Some(self.drawing_workload())
    }

    fn render(&mut self, time_ms: f64) -> Result<div_platform::SoftwareFrame, String> {
        self.render_frame(time_ms, false)?
            .ok_or_else(|| "a native repaint needs a frame".into())
    }

    fn has_frame_callbacks(&self) -> bool {
        self.document.has_animation_frame_callbacks()
    }

    fn render_frame(
        &mut self,
        time_ms: f64,
        allow_skip: bool,
    ) -> Result<Option<div_platform::SoftwareFrame>, String> {
        self.prepare_scene(time_ms, allow_skip)?
            .map(|scene| self.software_frame(&scene))
            .transpose()
    }

    fn render_window(
        &mut self,
        time_ms: f64,
        allow_skip: bool,
        draw: &mut div_platform::DrawScene<'_>,
    ) -> Result<div_platform::WindowDrawing, String> {
        self.draw_window(time_ms, allow_skip, draw)
    }

    fn exit_requested(&self) -> bool {
        self.exit_requested()
    }

    fn next_wakeup(&mut self) -> Option<std::time::Instant> {
        let caret = self.caret_blink.advance(
            &self.document,
            std::time::Instant::now(),
            div_platform::caret_blink_interval,
        );
        caret
            .into_iter()
            .chain(self.document.image_frame_wakeup())
            .min()
    }

    fn text_input_area(&mut self) -> Result<Option<div_platform::TextInputArea>, String> {
        self.document
            .text_input_area()
            .map_err(|error| error.to_string())
    }

    fn text_input_id(&self) -> Option<u128> {
        self.document.text_input_id()
    }

    fn dispatch_pending_events(&mut self) -> Result<bool, String> {
        if !self.file_drag.dropped.is_empty() {
            let dropped = std::mem::take(&mut self.file_drag.dropped);
            self.file_drag.hovered.clear();
            let (x, y) = self.file_drag.point;
            self.document
                .dispatch_file_drop(x, y, &dropped, crate::Modifiers::NONE)
                .map_err(|error| error.to_string())?;
        }
        self.document
            .dispatch_pending_events()
            .map_err(|error| error.to_string())?;
        self.document
            .has_pending_events()
            .map_err(|error| error.to_string())
    }

    fn is_animating(&self) -> bool {
        self.document.is_animating().unwrap_or(false)
            || self.document.is_spinning()
            || self.document.has_animation_frame_callbacks()
            || self.document.has_pending_resize_observations()
            || self.document.has_pending_intersection_observations()
            || self.document.has_pending_media_query_report()
    }

    fn needs_redraw(&self) -> bool {
        self.document
            .with_engine(visual_generations)
            .is_ok_and(|generations| {
                self.shown.get().map(|shown| shown.visual) != Some(generations)
            })
            || self.document.popups_need_redraw()
            || self.document.image_frame_is_due()
            || self.document.has_new_video_frame()
            || self
                .document
                .with_engine(|engine| engine.has_uncommitted_canvas_frames())
                .unwrap_or(false)
    }

    fn is_settled(&self) -> bool {
        !self.is_animating() && self.unchanged_frame()
    }

    fn popup_frames(&mut self) -> Result<Option<Vec<div_platform::PopupFrame>>, String> {
        let Some(popups) = self
            .document
            .popup_windows()
            .map_err(|error| error.to_string())?
        else {
            return Ok(None);
        };
        Ok(Some(
            popups
                .into_iter()
                .map(|(id, place, bitmap)| div_platform::PopupFrame {
                    id,
                    x: place.x,
                    y: place.y,
                    frame: div_platform::SoftwareFrame {
                        viewport: bitmap.viewport,
                        width: bitmap.width,
                        height: bitmap.height,
                        stride: bitmap.stride,
                        pixels: bitmap.pixels,
                        damage: None,
                    },
                })
                .collect(),
        ))
    }

    fn cursor_icon(&mut self, x: f32, y: f32) -> Result<div_platform::CursorIcon, String> {
        if self.document.is_over_popup(x, y)
            || self
                .scroll_bar_has_cursor()
                .map_err(|error| error.to_string())?
        {
            return Ok(div_platform::CursorIcon::Default);
        }
        self.document
            .with_engine_mut(|engine| {
                let Some(target) = engine.hit_test(x, y)? else {
                    return Ok(div_platform::CursorIcon::Default);
                };
                Ok(match engine.cursor(target)? {
                    div_style::Cursor::Auto if engine.auto_cursor_is_text(target, x, y)? => {
                        div_platform::CursorIcon::Text
                    }
                    div_style::Cursor::Auto | div_style::Cursor::Default => {
                        div_platform::CursorIcon::Default
                    }
                    div_style::Cursor::Pointer => div_platform::CursorIcon::Pointer,
                    div_style::Cursor::Text => div_platform::CursorIcon::Text,
                    div_style::Cursor::Move => div_platform::CursorIcon::Move,
                    div_style::Cursor::NotAllowed => div_platform::CursorIcon::NotAllowed,
                    div_style::Cursor::None => div_platform::CursorIcon::None,
                    div_style::Cursor::ContextMenu => div_platform::CursorIcon::ContextMenu,
                    div_style::Cursor::Help => div_platform::CursorIcon::Help,
                    div_style::Cursor::Progress => div_platform::CursorIcon::Progress,
                    div_style::Cursor::Wait => div_platform::CursorIcon::Wait,
                    div_style::Cursor::Cell => div_platform::CursorIcon::Cell,
                    div_style::Cursor::Crosshair => div_platform::CursorIcon::Crosshair,
                    div_style::Cursor::VerticalText => div_platform::CursorIcon::VerticalText,
                    div_style::Cursor::Alias => div_platform::CursorIcon::Alias,
                    div_style::Cursor::Copy => div_platform::CursorIcon::Copy,
                    div_style::Cursor::NoDrop => div_platform::CursorIcon::NoDrop,
                    div_style::Cursor::Grab => div_platform::CursorIcon::Grab,
                    div_style::Cursor::Grabbing => div_platform::CursorIcon::Grabbing,
                    div_style::Cursor::EResize => div_platform::CursorIcon::EResize,
                    div_style::Cursor::NResize => div_platform::CursorIcon::NResize,
                    div_style::Cursor::NeResize => div_platform::CursorIcon::NeResize,
                    div_style::Cursor::NwResize => div_platform::CursorIcon::NwResize,
                    div_style::Cursor::SResize => div_platform::CursorIcon::SResize,
                    div_style::Cursor::SeResize => div_platform::CursorIcon::SeResize,
                    div_style::Cursor::SwResize => div_platform::CursorIcon::SwResize,
                    div_style::Cursor::WResize => div_platform::CursorIcon::WResize,
                    div_style::Cursor::EwResize => div_platform::CursorIcon::EwResize,
                    div_style::Cursor::NsResize => div_platform::CursorIcon::NsResize,
                    div_style::Cursor::NeswResize => div_platform::CursorIcon::NeswResize,
                    div_style::Cursor::NwseResize => div_platform::CursorIcon::NwseResize,
                    div_style::Cursor::ColResize => div_platform::CursorIcon::ColResize,
                    div_style::Cursor::RowResize => div_platform::CursorIcon::RowResize,
                    div_style::Cursor::AllScroll => div_platform::CursorIcon::AllScroll,
                    div_style::Cursor::ZoomIn => div_platform::CursorIcon::ZoomIn,
                    div_style::Cursor::ZoomOut => div_platform::CursorIcon::ZoomOut,
                })
            })
            .map_err(|error| error.to_string())
    }

    fn accessibility_requested(&mut self) -> Result<(), String> {
        self.document
            .with_engine_mut(|engine| {
                engine.restart_accessibility_updates();
                Ok(())
            })
            .map_err(|error| error.to_string())
    }

    fn accessibility_changed(&self) -> bool {
        self.document.field_menu_accessibility_changed()
            || self
                .document
                .with_engine(div_engine::Engine::has_accessibility_changes)
                .unwrap_or(false)
    }

    fn accessibility_update(&mut self) -> Result<div_platform::TreeUpdate, String> {
        self.document
            .accessibility_update()
            .map_err(|error| error.to_string())
    }

    fn accessibility_action(&mut self, request: div_platform::ActionRequest) -> Result<(), String> {
        use div_engine::EngineError;
        if self
            .document
            .field_menu_action(&request)
            .map_err(|error| error.to_string())?
        {
            return Ok(());
        }
        let target_action = self
            .document
            .with_engine(|engine| engine.accessibility_action_from_request(&request))
            .map_err(|error| error.to_string())?;
        let (target, action) = match target_action {
            Ok(pair) => pair,
            // Requests are made against a snapshot, and AccessKit can send
            // actions that Div doesn't advertise or implement.
            Err(
                EngineError::StaleHandle
                | EngineError::InvalidInput(_)
                | EngineError::NotEditable
                | EngineError::InvalidSelection,
            ) => return Ok(()),
            Err(error) => return Err(error.to_string()),
        };
        match self.document.perform_accessibility_action(target, action) {
            Err(Error::Engine(
                EngineError::StaleHandle
                | EngineError::NotFocusable
                | EngineError::NotEditable
                | EngineError::NotAControl
                | EngineError::InvalidSelection,
            )) => Ok(()),
            result => result.map_err(|error| error.to_string()),
        }
    }
}

/// Exit the app from anywhere on the UI thread, after the current event.
pub fn exit() {
    crate::window::request_exit();
}

#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
pub(crate) fn platform_backend(backend: BackendPreference) -> div_platform::BackendPreference {
    window_drawing::preference(backend)
}

#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
fn platform_modifiers(value: div_platform::Modifiers) -> crate::Modifiers {
    let mut result = crate::Modifiers::NONE;
    if value.shift {
        result |= crate::Modifiers::SHIFT;
    }
    if value.control {
        result |= crate::Modifiers::CTRL;
    }
    if value.alt {
        result |= crate::Modifiers::ALT;
    }
    if value.meta {
        result |= crate::Modifiers::META;
    }
    result
}

/// What the last frame of a window showed, and told the system.
#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
#[derive(Debug, Clone, Copy, PartialEq)]
struct Shown {
    scene: div_compositor::SceneGeneration,
    visual: [u64; 5],
    accessibility: u64,
    focused: Option<div_engine::NodeHandle>,
}

#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
impl Shown {
    fn now(engine: &div_engine::Engine, scene: div_compositor::SceneGeneration) -> Self {
        Self {
            scene,
            visual: visual_generations(engine),
            accessibility: engine.dirty_generations().accessibility,
            focused: engine.focused(),
        }
    }
}

#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
fn visual_generations(engine: &div_engine::Engine) -> [u64; 5] {
    let generations = engine.dirty_generations();
    [
        generations.tree,
        generations.intrinsic,
        generations.layout,
        generations.paint,
        generations.compositing,
    ]
}

/// The window has closed. Its view's cleanups run first, on the whole page.
/// Then the document ends, if the app made it: a listener that holds an
/// element or the document would keep both in memory. An app that its thread
/// drops at the very end, as one an effect owns, leaves that to the thread.
impl Drop for App {
    fn drop(&mut self) {
        let mut panics = crate::runtime::FirstPanic::default();
        if let Some(scope) = self.root_scope.take() {
            // The other windows go on when a cleanup of this one panics.
            panics.run(|| {
                with_document(&self.document, || {
                    crate::panics::guard(
                        Some(&self.document),
                        || "a cleanup of the closing window".into(),
                        || dispose_scope(scope),
                    );
                });
            });
        }
        if self.owns_document && !crate::context::thread_is_ending() {
            panics.run(|| {
                with_document(&self.document, || {
                    crate::panics::guard(
                        Some(&self.document),
                        || "a value the closing window dropped".into(),
                        || self.document.tear_down(),
                    );
                });
            });
        }
        // A second panic while one unwinds would end the process.
        if !std::thread::panicking() {
            panics.resume();
        }
    }
}

/// Frame parameters for a headless render.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RenderOptions {
    /// Document time for the frame, in milliseconds.
    pub time_ms: f64,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self { time_ms: 0.0 }
    }
}

/// The engine options for a windowed document (RFC 0012): the app's
/// explicit choice, else the system's text raster configuration where the
/// platform reports one (Windows) or has a fixed one (macOS), else the
/// default. A `DIV_RENDER_PNG`
/// first-frame render keeps the default, so its image does not depend on
/// the machine.
pub(crate) fn windowed_engine_options(explicit: Option<EngineOptions>) -> EngineOptions {
    resolve_engine_options(
        explicit,
        std::env::var_os(RENDER_PNG_ENV).is_some(),
        system_raster_configuration(),
    )
}

fn resolve_engine_options(
    explicit: Option<EngineOptions>,
    rendering_png: bool,
    system: Option<div_engine::RasterConfiguration>,
) -> EngineOptions {
    explicit.unwrap_or_else(|| match system {
        Some(raster_configuration) if !rendering_png => EngineOptions {
            raster_configuration,
        },
        _ => EngineOptions::default(),
    })
}

fn system_raster_configuration() -> Option<div_engine::RasterConfiguration> {
    #[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
    {
        if cfg!(target_os = "macos") {
            return Some(div_engine::RasterConfiguration::macos_grayscale());
        }
        div_platform::system_raster_configuration()
    }
    #[cfg(not(any(feature = "linux", feature = "macos", feature = "windows")))]
    {
        None
    }
}

/// Run the same view and document APIs without opening a native window.
pub struct HeadlessApp {
    app: App,
    // After `app`, whose cleanup can still open something.
    _keep_opened: crate::shell::Keep,
}

impl HeadlessApp {
    /// Create a headless document with explicit viewport metrics.
    pub fn new(viewport: ViewportMetrics) -> Result<Self, Error> {
        Self::with_options(viewport, EngineOptions::default())
    }

    /// Create a headless application with explicit, immutable engine options.
    pub fn with_options(viewport: ViewportMetrics, options: EngineOptions) -> Result<Self, Error> {
        let keep_opened = crate::shell::Keep::new();
        let document = Document::with_options(viewport, options)?;
        document.use_platform_word_navigation()?;
        Ok(Self {
            _keep_opened: keep_opened,
            app: App {
                document,
                options: WindowOptions {
                    size: LogicalSize::new(viewport.logical_width(), viewport.logical_height()),
                    ..WindowOptions::default()
                },
                root_scope: None,
                owns_document: true,
                exit_requested: AppExitHandle::default(),
                engine_options: Some(options),
                #[cfg(any(
                    all(feature = "linux", target_os = "linux"),
                    all(feature = "macos", target_os = "macos"),
                    all(feature = "windows", target_os = "windows")
                ))]
                window_raster_time: std::time::Duration::ZERO,
                #[cfg(any(
                    all(feature = "linux", target_os = "linux"),
                    all(feature = "macos", target_os = "macos"),
                    all(feature = "windows", target_os = "windows")
                ))]
                software_compositor: RefCell::new(div_compositor::SoftwareCompositor::default()),
                #[cfg(any(
                    all(feature = "linux", target_os = "linux"),
                    all(feature = "macos", target_os = "macos"),
                    all(feature = "windows", target_os = "windows")
                ))]
                platform_event_handler: None,
                #[cfg(any(
                    all(feature = "linux", target_os = "linux"),
                    all(feature = "macos", target_os = "macos"),
                    all(feature = "windows", target_os = "windows")
                ))]
                shown: Cell::new(None),
                #[cfg(any(
                    all(feature = "linux", target_os = "linux"),
                    all(feature = "macos", target_os = "macos"),
                    all(feature = "windows", target_os = "windows")
                ))]
                caret_blink: Default::default(),
                #[cfg(any(
                    all(feature = "linux", target_os = "linux"),
                    all(feature = "macos", target_os = "macos"),
                    all(feature = "windows", target_os = "windows")
                ))]
                pointer_ids: PlatformPointerIds::default(),
                #[cfg(any(
                    all(feature = "linux", target_os = "linux"),
                    all(feature = "macos", target_os = "macos"),
                    all(feature = "windows", target_os = "windows")
                ))]
                file_drag: FileDrag::default(),
            },
        })
    }

    /// Replace the root view of this headless app.
    pub fn mount<V: IntoView>(&mut self, view: impl FnOnce() -> V) -> Result<(), Error> {
        self.app.mount(view)
    }

    /// Borrow the headless app's document.
    pub fn document(&self) -> &Document {
        self.app.document()
    }

    /// The links and files that [`shell`](crate::shell) calls on this thread
    /// would have opened since the last call.
    pub fn take_opened(&self) -> Vec<crate::shell::Opened> {
        crate::shell::take_kept()
    }

    /// Run the UI tasks that are ready now, without waiting for timers or
    /// background work.
    #[cfg(feature = "async")]
    pub fn run_ready_tasks(&mut self) -> Result<(), Error> {
        while crate::task::run_turn() {}
        self.app.document.update_all()
    }

    /// Run UI tasks ([`task::spawn_local`](crate::task::spawn_local)) until
    /// none is queued or alive, waiting for the timers and background tasks
    /// they await. Fails if tasks are still running after 30 s, for example
    /// one that waits for input.
    #[cfg(feature = "async")]
    pub fn run_until_idle(&mut self) -> Result<(), Error> {
        crate::task::run_until_idle(std::time::Duration::from_secs(30))
            .map_err(Error::TasksStillRunning)?;
        self.app.document.update_all()
    }

    /// Run one frame `delta_ms` after the document's current animation time,
    /// without painting: animations and their events, the animation frame
    /// callbacks, then style and layout, as
    /// [`Document::begin_frame`] runs them.
    pub fn advance_frame(&self, delta_ms: f64) -> Result<(), Error> {
        if !delta_ms.is_finite() || delta_ms < 0.0 {
            return Err(Error::InvalidArgument(
                "frame delta must be finite and not negative",
            ));
        }
        let document = &self.app.document;
        document.begin_frame(document.get_time()? + delta_ms)
    }

    /// Run `count` frames, each `delta_ms` after the one before.
    pub fn advance_frames(&self, count: usize, delta_ms: f64) -> Result<(), Error> {
        for _ in 0..count {
            self.advance_frame(delta_ms)?;
        }
        Ok(())
    }

    /// Advance the document to the requested frame time and render a bitmap.
    pub fn render(&self, options: RenderOptions) -> Result<Bitmap, Error> {
        self.app.document.begin_frame(options.time_ms)?;
        self.app.document.render_to_bitmap()
    }

    /// Render a bitmap at the given document time in milliseconds.
    pub fn render_at(&self, time_ms: f64) -> Result<Bitmap, Error> {
        self.render(RenderOptions { time_ms })
    }

    /// Render encoded PNG bytes at the given document time in milliseconds.
    pub fn render_png_at(&self, time_ms: f64) -> Result<Vec<u8>, Error> {
        self.app.document.begin_frame(time_ms)?;
        self.app.document.render_to_png_buffer()
    }

    /// Render a PNG to a file at the given document time, returning rendering or I/O errors.
    pub fn render_png_to(
        &self,
        time_ms: f64,
        path: impl AsRef<std::path::Path>,
    ) -> Result<(), Error> {
        self.app.document.begin_frame(time_ms)?;
        self.app.document.render_to_png(path)
    }
}

#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
mod scroll_bar_cursor;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{create_signal, view, For, Modifiers, MouseButton, MouseEventType, Show};

    /// RFC 0012: an explicit choice always wins, the default included; with
    /// none, windows use the system configuration, except a
    /// `DIV_RENDER_PNG` render.
    #[test]
    fn windowed_engine_options_follow_rfc_0012() {
        let system = div_engine::RasterConfiguration::chromium_windows_lcd();
        let explicit = EngineOptions::default();
        assert_eq!(
            resolve_engine_options(Some(explicit), false, Some(system)),
            explicit
        );
        assert_eq!(
            resolve_engine_options(None, false, Some(system)).raster_configuration,
            system
        );
        assert_eq!(
            resolve_engine_options(None, true, Some(system)),
            EngineOptions::default()
        );
        assert_eq!(
            resolve_engine_options(None, false, None),
            EngineOptions::default()
        );
    }

    #[test]
    fn invalid_builder_size_is_fallible() {
        assert!(App::builder()
            .size(LogicalSize::new(0.0, 10.0))
            .build()
            .is_err());
    }

    #[test]
    fn headless_app_mounts_and_renders_the_typed_view_path() {
        let mut app =
            HeadlessApp::new(ViewportMetrics::from_logical_size(64.0, 64.0, 1.0).unwrap()).unwrap();
        app.mount(|| {
            view! {
                <div style:width="32px" style:height="32px" style:background-color="red">
                    "native"
                </div>
            }
        })
        .unwrap();
        let first = app.render_at(0.0).unwrap();
        let second = app.render_at(0.0).unwrap();
        assert_eq!((first.width(), first.height()), (64, 64));
        assert_eq!(first.pixels(), second.pixels());
        assert!(first.pixels().iter().any(|channel| *channel != 255));
    }

    #[test]
    fn render_png_hook_matches_the_headless_first_frame() {
        let red_box = || {
            view! {
                <div style:width="32px" style:height="16px" style:background-color="red">
                    "native"
                </div>
            }
        };
        // With `DIV_RENDER_PNG` set, `build()` chooses the default options
        // (`windowed_engine_options_follow_rfc_0012`). This test calls the
        // hook directly, without the variable, so it chooses them itself:
        // otherwise a Windows app would take the system's LCD text.
        let mut app = App::builder()
            .size(LogicalSize::new(64.0, 48.0))
            .engine_options(EngineOptions::default())
            .build()
            .unwrap();
        app.mount(red_box).unwrap();
        let path =
            std::env::temp_dir().join(format!("div-render-png-hook-{}.png", std::process::id()));
        app.render_first_frame_to(&path).unwrap();
        let written = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);

        let mut headless =
            HeadlessApp::new(ViewportMetrics::from_logical_size(64.0, 48.0, 1.0).unwrap()).unwrap();
        headless.mount(red_box).unwrap();
        assert_eq!(written, headless.render_png_at(0.0).unwrap());
        assert!(written.starts_with(b"\x89PNG\r\n\x1a\n"));
    }

    #[test]
    fn app_from_document_retains_existing_nodes_and_exit_handle() {
        let document = Document::new(80, 40).unwrap();
        let element = crate::Element::create(&document, "button").unwrap();
        document.body().append_child(&element).unwrap();
        element.set_attribute("id", "retained").unwrap();
        let app = App::from_document(document, WindowOptions::default()).unwrap();
        assert!(app.document().element_by_id("retained").unwrap().is_some());
        let exit = app.exit_handle();
        assert!(!app.exit_requested());
        exit.request_exit();
        assert!(app.exit_requested());
    }

    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    #[test]
    fn a_pending_animation_frame_callback_asks_the_window_for_a_frame() {
        use div_platform::PlatformApplication;
        let document = Document::new(80, 40).unwrap();
        let ran = std::rc::Rc::new(Cell::new(None));
        let seen = ran.clone();
        document.request_animation_frame(move |time_ms| seen.set(Some(time_ms)));
        let mut app = App::from_document(document, WindowOptions::default()).unwrap();
        assert!(app.is_animating());
        app.render(25.0).unwrap();
        assert_eq!(ran.get(), Some(25.0));
        assert!(!app.is_animating());
    }

    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    #[test]
    fn platform_observer_can_mutate_and_request_exit_after_render_borrows() {
        use div_platform::{PlatformApplication, PlatformEvent};
        let document = Document::new(80, 40).unwrap();
        let element = crate::Element::create(&document, "div").unwrap();
        document.body().append_child(&element).unwrap();
        let mut app = App::from_document(document, WindowOptions::default()).unwrap();
        let exit = app.exit_handle();
        app.on_platform_event(move |event| {
            if matches!(event, PlatformEvent::Presented { .. }) {
                element.set_text("next frame").unwrap();
                exit.request_exit();
            }
        });
        assert!(app.needs_redraw());
        let first = app.render(0.0).unwrap();
        assert!(!app.needs_redraw());
        app.event(PlatformEvent::Presented {
            frame_number: 1,
            time_ms: 0.0,
        })
        .unwrap();
        assert!(app.exit_requested());
        assert!(app.needs_redraw());
        let second = app.render(0.0).unwrap();
        assert_ne!(first.pixels, second.pixels);
        assert!(!app.needs_redraw());
        let unchanged = app.render(0.0).unwrap();
        assert_eq!(second.pixels, unchanged.pixels);
        assert!(!app.needs_redraw());
    }

    /// What only a screen reader gets, such as the end of a task in the
    /// background, doesn't wait for the next frame. One that is turned off and
    /// on again gets the whole tree, without which its adapter would panic.
    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    #[test]
    fn a_screen_reader_is_told_without_a_frame_and_after_a_restart() {
        use div_platform::PlatformApplication;
        let document = Document::new(80, 40).unwrap();
        let mut app = App::from_document(document.clone(), WindowOptions::default()).unwrap();
        app.render(0.0).unwrap();
        app.accessibility_requested().unwrap();
        assert!(app.accessibility_update().unwrap().tree.is_some());
        assert!(!app.accessibility_changed());

        document.aria_notify("Copied").unwrap();
        assert!(!app.needs_redraw());
        assert!(app.accessibility_changed());
        let told = app.accessibility_update().unwrap();
        assert!(told.tree.is_none());
        assert!(told
            .nodes
            .iter()
            .any(|(_, node)| node.value() == Some("Copied")));
        assert!(!app.accessibility_changed());

        app.accessibility_requested().unwrap();
        let again = app.accessibility_update().unwrap();
        let root = again.tree.unwrap().root;
        assert!(again.nodes.iter().any(|(id, _)| *id == root));
    }

    /// A task or a timer moves the focus while the window is idle: only this
    /// makes the loop draw the ring.
    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    #[test]
    fn a_focus_from_code_asks_for_one_redraw() {
        use crate::Element;
        use div_platform::PlatformApplication;
        let document = Document::new(80, 60).unwrap();
        let preset = crate::StylePreset::BROWSER;
        document.set_style_preset(preset).unwrap();
        let button = Element::create(&document, "button").unwrap();
        button
            .set_attribute("style", "width: 30px; height: 20px")
            .unwrap();
        document.body().append_child(&button).unwrap();
        let mut app = App::from_document(document.clone(), WindowOptions::default()).unwrap();
        let mut drawn = app.render(0.0).unwrap().pixels.to_vec();
        let changes: [(&str, &dyn Fn()); 4] = [
            ("focus", &|| button.focus().unwrap()),
            ("the window loses it", &|| {
                document.set_window_focus(false).unwrap()
            }),
            ("and has it again", &|| {
                document.set_window_focus(true).unwrap()
            }),
            ("blur", &|| button.blur().unwrap()),
        ];
        for (name, change) in changes {
            assert!(!app.needs_redraw(), "before {name}");
            change();
            assert!(app.needs_redraw(), "{name}");
            let now = app.render(0.0).unwrap().pixels.to_vec();
            assert!(now != drawn, "{name} shows");
            drawn = now;
        }
        // Nothing has the focus: a window that loses it looks the same.
        document.set_window_focus(false).unwrap();
        assert!(!app.needs_redraw());
    }

    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    #[test]
    fn a_new_video_frame_asks_for_one_redraw() {
        use crate::video::{HtmlVideoElement, VideoFrame, VideoSource};
        use div_platform::PlatformApplication;
        let document = Document::new(40, 40).unwrap();
        let video = HtmlVideoElement::create(&document).unwrap();
        let style = "display: block; width: 10px; height: 10px";
        video.element().set_attribute("style", style).unwrap();
        document.body().append_child(video.element()).unwrap();
        let source = VideoSource::new();
        video.set_src_object(Some(&source)).unwrap();
        let mut app = App::from_document(document, WindowOptions::default()).unwrap();
        app.render(0.0).unwrap();
        for shade in [10, 200] {
            assert!(!app.needs_redraw());
            source.push(VideoFrame::rgba(1, 1, &[shade, 0, 0, 255]).unwrap());
            assert!(app.needs_redraw());
            let shown = app.render(0.0).unwrap();
            assert_eq!(shown.pixels[..4], [shade, 0, 0, 255]);
        }
        // A frame for an element that is gone asks for nothing.
        video.element().remove().unwrap();
        app.render(0.0).unwrap();
        source.push(VideoFrame::rgba(1, 1, &[0, 0, 0, 255]).unwrap());
        assert!(!app.needs_redraw());
    }

    /// The start of a window on X11 without a window manager: the system maps
    /// it and says that it does not have the focus. The events are those of
    /// tests/fidelity/fixtures/app-services-v1/window-open-linux.json.
    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    #[test]
    fn a_window_without_the_focus_moves_it_silently_and_still_draws_a_handlers_change() {
        use div_platform::{PlatformApplication, PlatformEvent};
        let presented = |frame_number| PlatformEvent::Presented {
            frame_number,
            time_ms: 0.0,
        };
        let log = Rc::new(RefCell::new(Vec::new()));
        let mut app = App::builder().build().unwrap();
        let document = app.document().clone();
        let capture = crate::ListenerOptions {
            capture: true,
            ..Default::default()
        };
        for event_type in ["focus", "blur", "focusin", "focusout", "change"] {
            let log = log.clone();
            document
                .on_with(event_type, capture, move |event| {
                    let id = event.target().unwrap().get_attribute("id").unwrap();
                    log.borrow_mut()
                        .push((event_type, id.unwrap_or_else(|| "window".into())));
                })
                .unwrap();
        }
        app.mount_in_window(|| "text").unwrap();
        let [field, other] = ["field", "other"].map(|id| {
            let input = crate::Element::create(&document, "input").unwrap();
            input.set_id(id).unwrap();
            document.body().append_child(&input).unwrap();
            input
        });
        field.focus().unwrap();
        app.event(PlatformEvent::Focused(false)).unwrap();
        let first = app.render(0.0).unwrap();
        assert!(!app.needs_redraw());
        app.on_platform_event({
            let (field, other) = (field.clone(), other.clone());
            move |event| {
                if matches!(event, PlatformEvent::Presented { .. }) {
                    other.focus().unwrap();
                    other.blur().unwrap();
                    field.focus().unwrap();
                    other.set_control_value("changed").unwrap();
                }
            }
        });
        app.event(presented(1)).unwrap();
        assert!(!document.has_focus());
        assert!(field.has_focus().unwrap());
        assert!(app.needs_redraw());
        let second = app.render(0.0).unwrap();
        assert_ne!(first.pixels, second.pixels);
        assert_eq!(*log.borrow(), []);
        app.event(PlatformEvent::Focused(true)).unwrap();
        let expected = [
            ("focus", "window"),
            ("focus", "field"),
            ("focusin", "field"),
        ];
        assert_eq!(
            *log.borrow(),
            expected.map(|(event, target)| (event, target.to_owned()))
        );
        // The loop draws after every change of the focus; now with the ring.
        assert_ne!(second.pixels, app.render(0.0).unwrap().pixels);
    }

    /// A window's frames show a select's list, and their damage covers it
    /// when it opens and when it closes.
    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    #[test]
    fn frames_show_an_open_select_and_report_where() {
        use div_platform::PlatformApplication;
        let document = Document::new(800, 600).unwrap();
        let select = crate::Element::create(&document, "select").unwrap();
        for name in ["One", "Two"] {
            let option = crate::Element::create(&document, "option").unwrap();
            option.set_text(name).unwrap();
            select.append_child(&option).unwrap();
        }
        document.body().append_child(&select).unwrap();
        let mut app = App::from_document(document.clone(), WindowOptions::default()).unwrap();
        select.focus().unwrap();
        let mut before = app.render(0.0).unwrap().pixels;
        for key in [crate::Key::Enter, crate::Key::Escape] {
            assert!(!app.needs_redraw());
            document
                .dispatch_key(crate::KeyEventType::Down, key, Modifiers::NONE, false)
                .unwrap();
            assert_eq!(document.has_open_popup(), key == crate::Key::Enter);
            assert!(app.needs_redraw());
            let frame = app.render(0.0).unwrap();
            let damage = frame.damage.unwrap();
            let mut differ = 0;
            for (at, (now, then)) in frame.pixels.chunks(4).zip(before.chunks(4)).enumerate() {
                let (x, y) = (at as u32 % frame.width, at as u32 / frame.width);
                if now != then {
                    differ += 1;
                    assert!(damage.iter().any(|area| {
                        (area.x..area.x + area.width).contains(&x)
                            && (area.y..area.y + area.height).contains(&y)
                    }));
                }
            }
            assert!(differ > 500, "{differ}");
            before = frame.pixels;
        }
        // A bitmap in between doesn't take the frame's place.
        document
            .dispatch_key(
                crate::KeyEventType::Down,
                crate::Key::Enter,
                Modifiers::NONE,
                false,
            )
            .unwrap();
        document.render_to_bitmap().unwrap();
        assert!(app.needs_redraw());
        assert_ne!(app.render(0.0).unwrap().pixels, before);
    }

    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    #[test]
    fn system_preferences_apply_reduced_motion_before_the_color_scheme() {
        use div_platform::{PlatformApplication, PlatformEvent, SystemPreferences};
        let document = Document::new(80, 40).unwrap();
        let dark = document
            .match_media("(prefers-color-scheme: dark)")
            .unwrap();
        let motion = document.match_media("(prefers-reduced-motion)").unwrap();
        let fired = std::rc::Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
        for list in [&dark, &motion] {
            let sink = fired.clone();
            list.on_change(move |event| sink.borrow_mut().push(event.media().to_owned()))
                .unwrap();
        }
        // `from_document` leaves the preferences to the window, which this
        // test never opens, so the system's own do not leak in.
        let mut app = App::from_document(document.clone(), WindowOptions::default()).unwrap();
        app.render(0.0).unwrap();
        assert!(!app.is_animating());

        app.event(PlatformEvent::SystemPreferencesChanged(SystemPreferences {
            dark: true,
            reduced_motion: true,
            ..SystemPreferences::default()
        }))
        .unwrap();
        assert_eq!(document.color_scheme().unwrap(), crate::ColorScheme::Dark);
        assert!(document.prefers_reduced_motion().unwrap());
        assert!(
            app.is_animating(),
            "a frame is due to report the change, though no style reads it"
        );
        // The scheme was applied after reduced motion, so it waits for the
        // report and this read suppresses its event; the motion list was
        // evaluated at once and still reports.
        assert!(dark.matches().unwrap());
        app.render(16.0).unwrap();
        assert_eq!(*fired.borrow(), ["(prefers-reduced-motion)"]);
        assert!(!app.is_animating());
    }

    #[test]
    fn event_driven_signal_updates_retarget_the_native_text_node() {
        let count = create_signal(0_i32);
        let mut app =
            HeadlessApp::new(ViewportMetrics::from_logical_size(100.0, 50.0, 1.0).unwrap())
                .unwrap();
        app.mount(move || {
            view! {
                <button style:width="100px" style:height="50px"
                    on:click={move |_| count.update(|value| *value += 1)}>
                    {count.get()}
                </button>
            }
        })
        .unwrap();
        let before = app.render_at(0.0).unwrap();
        for kind in [MouseEventType::Down, MouseEventType::Up] {
            app.document()
                .dispatch_mouse_event(kind, 5.0, 5.0, MouseButton::Main, Modifiers::NONE)
                .unwrap();
        }
        let after = app.render_at(0.0).unwrap();
        assert_eq!(count.get(), 1);
        assert_ne!(before.pixels(), after.pixels());
    }

    #[test]
    fn show_and_keyed_for_mutate_retained_nodes() {
        let visible = create_signal(true);
        let items = create_signal(vec![1_i32, 2, 3]);
        let mut app =
            HeadlessApp::new(ViewportMetrics::from_logical_size(120.0, 80.0, 1.0).unwrap())
                .unwrap();
        app.mount(move || {
            vec![
                Show(
                    move || visible.get(),
                    || view! { <div style:color="red">"hidden"</div> },
                    || view! { <div style:color="blue">"visible"</div> },
                ),
                For(
                    move || items.get(),
                    |item| *item,
                    |item| view! { <span>{item}</span> },
                ),
            ]
        })
        .unwrap();
        let before = app.render_at(0.0).unwrap();
        visible.set(false);
        items.set(vec![3, 1, 4]);
        let after = app.render_at(0.0).unwrap();
        assert_ne!(before.pixels(), after.pixels());
    }

    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    #[test]
    fn a_pointer_move_that_changes_nothing_needs_no_frame() {
        use div_platform::{PlatformApplication, PlatformEvent, PointerButton, PointerPhase};

        let mut app = App::builder()
            .size(LogicalSize::new(200.0, 200.0))
            .build()
            .unwrap();
        let document = app.document().clone();
        let sheet = "div { height: 40px } #hover:hover { background: red }";
        document
            .adopt_stylesheet(&div_style::stylesheet::StyleSheet::parse(sheet).unwrap())
            .unwrap();
        let ids = ["plain", "hover", "listens", "field"];
        let [plain, hover, listens, field] = ids.map(|id| {
            let element = crate::Element::create(&document, "div").unwrap();
            element.set_attribute("id", id).unwrap();
            document.body().append_child(&element).unwrap();
            element
        });
        field.set_attribute("tabindex", "0").unwrap();
        field.set_attribute("style", "outline: none").unwrap();
        // The window looks the cursor up after each move, which updates the
        // page, and then asks.
        let move_to = |app: &mut App, element: &crate::Element, dx: f32| {
            let at = element.bounding_rect().unwrap().unwrap();
            let (x, y) = (at.x + 20.0 + dx, at.y + 20.0);
            app.event(PlatformEvent::Pointer {
                pointer_id: 0,
                phase: PointerPhase::Move,
                x,
                y,
                button: PointerButton::Other(0),
                modifiers: Default::default(),
            })
            .unwrap();
            app.cursor_icon(x, y).unwrap();
            app.is_settled()
        };
        assert!(!app.is_settled(), "nothing was drawn yet");
        app.render(0.0).unwrap();
        assert!(app.is_settled());

        app.render(16.0).unwrap();
        assert!(move_to(&mut app, &plain, 0.0));
        assert!(move_to(&mut app, &plain, 5.0));
        // Onto an element with a hover style, within it, and off it.
        assert!(!move_to(&mut app, &hover, 0.0));
        let red = app.render(32.0).unwrap();
        assert!(move_to(&mut app, &hover, 5.0));
        assert_eq!(app.render(48.0).unwrap().pixels, red.pixels);
        assert!(!move_to(&mut app, &plain, 0.0));
        app.render(64.0).unwrap();
        assert!(app.is_settled());

        // What a listener changes: a name for screen readers, the focused
        // element without a visible ring, and a requested frame.
        let step = std::rc::Rc::new(Cell::new(0));
        let (now, target, page) = (step.clone(), field.clone(), document.clone());
        listens
            .on("pointermove", move |_| match now.get() {
                1 => target.set_attribute("aria-label", "Name").unwrap(),
                2 => target.focus().unwrap(),
                3 => {
                    page.request_animation_frame(|_| {});
                }
                _ => {}
            })
            .unwrap();
        for (at, settled) in [(0, true), (1, false), (2, false), (3, false), (4, true)] {
            step.set(at);
            assert_eq!(move_to(&mut app, &listens, at as f32), settled, "step {at}");
            app.render(80.0 + f64::from(at) * 16.0).unwrap();
            assert!(app.is_settled(), "after step {at}");
        }
    }

    /// An open popup is drawn over the page, so a move over it can change
    /// the frame though the page stays as it is.
    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    #[test]
    fn a_pointer_move_over_an_open_popup_draws_what_it_hovers() {
        use div_platform::{PlatformApplication, PlatformEvent, PointerButton, PointerPhase};

        let mut app = App::builder()
            .size(LogicalSize::new(400.0, 500.0))
            .style_preset(crate::StylePreset::BROWSER)
            .build()
            .unwrap();
        let document = app.document().clone();
        let field = crate::Element::create(&document, "input").unwrap();
        field.set_attribute("type", "date").unwrap();
        field.set_attribute("value", "2026-12-15").unwrap();
        document.body().append_child(&field).unwrap();
        let checkbox = crate::Element::create(&document, "input").unwrap();
        checkbox.set_attribute("type", "checkbox").unwrap();
        let style = "position: absolute; left: 350px; top: 20px; margin: 0";
        checkbox.set_attribute("style", style).unwrap();
        document.body().append_child(&checkbox).unwrap();
        let box_at = (356.0, 26.0);
        let pointer = |app: &mut App, phase, button, x: f32, y: f32| {
            app.event(PlatformEvent::Pointer {
                pointer_id: 0,
                phase,
                x,
                y,
                button,
                modifiers: Default::default(),
            })
            .unwrap();
        };
        let move_to = |app: &mut App, x: f32, y: f32| {
            pointer(app, PointerPhase::Move, PointerButton::Other(0), x, y);
            app.cursor_icon(x, y).unwrap();
            app.is_settled()
        };
        app.render(0.0).unwrap();
        // A picker opens only after the user pressed something.
        for phase in [PointerPhase::Down, PointerPhase::Up] {
            pointer(&mut app, phase, PointerButton::Left, 300.0, 400.0);
        }
        field.show_picker().unwrap();
        app.render(16.0).unwrap();
        assert!(document.has_open_popup());

        // Over one row of days after the other, and between them onto a check
        // box of the page, or past everything. What is under the pointer, in
        // the popup or on the page, is drawn in another colour.
        let mut last = app.render(32.0).unwrap();
        let mut changed = 0;
        let mut time = 48.0;
        for step in 0..10_u8 {
            let y = 60.0 + 20.0 * f32::from(step);
            let beside = if step % 2 == 0 {
                box_at
            } else {
                (300.0, 400.0)
            };
            for (x, y) in [(60.0, y), beside, (60.0, y)] {
                let settled = move_to(&mut app, x, y);
                let frame = app.render(time).unwrap();
                time += 16.0;
                if frame.pixels != last.pixels {
                    assert!(!settled, "the frame at {x}, {y} would not be drawn");
                    changed += 1;
                }
                last = frame;
            }
        }
        assert!(changed > 9, "{changed} moves changed the picture");
    }

    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    #[test]
    fn a_window_that_opens_at_the_expected_scale_lays_nothing_out_again() {
        use div_platform::{PlatformApplication, PlatformEvent};

        let layouts = |app: &App| {
            app.document()
                .with_engine(|engine| engine.stats().layouts)
                .unwrap()
        };
        for (expected, opened, again) in [(1.25, 1.25, 0), (1.0, 1.25, 1), (1.0, 1.0, 0)] {
            let mut app = App::builder()
                .size(LogicalSize::new(200.0, 100.0))
                .build()
                .unwrap();
            app.expect_window_scale(expected).unwrap();
            app.mount(|| "text").unwrap();
            let mounted = layouts(&app);
            let (width, height) = ((200.0 * opened) as u32, (100.0 * opened) as u32);
            let window = ViewportMetrics::from_physical_size(width, height, opened).unwrap();
            app.event(PlatformEvent::Resized(window)).unwrap();
            let frame = app.render(0.0).unwrap();
            assert_eq!((frame.width, frame.height), (width, height));
            assert_eq!(layouts(&app) - mounted, again, "{expected} then {opened}");
        }
    }

    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    #[test]
    fn a_frame_shares_its_pixels_and_keeps_them_when_the_next_one_differs() {
        use div_platform::PlatformApplication;

        let document = Document::new(80, 40).unwrap();
        document
            .body()
            .set_attribute("style", "background: red")
            .unwrap();
        let mut app = App::from_document(document.clone(), WindowOptions::default()).unwrap();
        let first = app.render(0.0).unwrap();
        let same = app.render(0.0).unwrap();
        assert_eq!(first.pixels.as_ptr(), same.pixels.as_ptr());
        let red = first.pixels.to_vec();

        document
            .body()
            .set_attribute("style", "background: blue")
            .unwrap();
        let second = app.render(0.0).unwrap();
        assert_eq!(first.pixels, red);
        assert_ne!(second.pixels, red);

        // Once every presenter is done with a frame, the next is written
        // where it was.
        let at = second.pixels.as_ptr();
        drop((first, same, second));
        document
            .body()
            .set_attribute("style", "background: red")
            .unwrap();
        let third = app.render(0.0).unwrap();
        assert_eq!(third.pixels.as_ptr(), at);
        assert_eq!(third.pixels, red);
    }

    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    #[test]
    fn leaving_the_window_dispatches_pointerleave_not_pointercancel() {
        use crate::prelude::{LengthValue, StyleProperty};
        use div_platform::{
            Modifiers as PlatformModifiers, PlatformApplication, PlatformEvent, PointerButton,
            PointerPhase,
        };
        use std::cell::RefCell;
        use std::rc::Rc;

        let mut app = App::builder()
            .size(LogicalSize::new(100.0, 50.0))
            .build()
            .unwrap();
        let document = app.document().clone();
        let outer = crate::Element::create(&document, "div").unwrap();
        let inner = crate::Element::create(&document, "div").unwrap();
        for element in [&outer, &inner] {
            element
                .set_property(StyleProperty::Height, LengthValue::px(40.0).into())
                .unwrap();
        }
        outer.append_child(&inner).unwrap();
        document.body().append_child(&outer).unwrap();
        document.update_all().unwrap();
        let log = Rc::new(RefCell::new(Vec::new()));
        for (name, element) in [("outer", &outer), ("inner", &inner)] {
            for event in ["pointerleave", "pointercancel"] {
                let log = log.clone();
                element
                    .on(event, move |_| {
                        log.borrow_mut().push(format!("{event} {name}"))
                    })
                    .unwrap();
            }
        }
        // The desktop adapter reports both for its cursor, pointer 0, with the
        // last position, which is still over `inner`. The other ids are
        // touches, which never hover.
        let pointer = |phase| PlatformEvent::Pointer {
            pointer_id: 0,
            phase,
            x: 10.0,
            y: 10.0,
            button: PointerButton::Other(0),
            modifiers: PlatformModifiers::default(),
        };
        PlatformApplication::event(&mut app, pointer(PointerPhase::Move)).unwrap();
        assert!(inner.is_hovered().unwrap());
        PlatformApplication::event(&mut app, pointer(PointerPhase::Leave)).unwrap();
        assert_eq!(*log.borrow(), ["pointerleave inner", "pointerleave outer"]);
        assert!(!inner.is_hovered().unwrap());
        assert!(!outer.is_hovered().unwrap());
    }

    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    #[test]
    fn normalized_platform_events_drive_the_headless_reference_path() {
        use div_platform::{
            KeyPhase, Modifiers as PlatformModifiers, PlatformApplication, PlatformEvent,
        };

        let mut app = App::builder()
            .size(LogicalSize::new(100.0, 50.0))
            .build()
            .unwrap();
        let input = crate::Element::create(app.document(), "input").unwrap();
        app.document().body().append_child(&input).unwrap();
        input.focus().unwrap();
        PlatformApplication::event(
            &mut app,
            PlatformEvent::Key {
                phase: KeyPhase::Down,
                key_code: 'a' as i32,
                text: Some("a".into()),
                modifiers: PlatformModifiers::default(),
                repeat: false,
            },
        )
        .unwrap();
        assert_eq!(input.control_value().unwrap().as_deref(), Some("a"));
        PlatformApplication::event(
            &mut app,
            PlatformEvent::Resized(ViewportMetrics::from_physical_size(480, 240, 2.0).unwrap()),
        )
        .unwrap();
        let frame = PlatformApplication::render(&mut app, 0.0).unwrap();
        assert_eq!((frame.width, frame.height), (480, 240));
    }

    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    #[test]
    fn native_ime_commits_after_empty_preview_and_cancels_on_window_focus_loss() {
        use div_platform::{PlatformApplication, PlatformEvent};
        let mut app = App::builder().build().unwrap();
        let input = crate::Element::create(app.document(), "input").unwrap();
        app.document().body().append_child(&input).unwrap();
        input.focus().unwrap();
        for event in [
            PlatformEvent::CompositionStart,
            PlatformEvent::CompositionUpdate("e".into()),
            PlatformEvent::CompositionUpdate(String::new()),
            PlatformEvent::CompositionEnd("é".into()),
        ] {
            app.event(event).unwrap();
        }
        assert_eq!(input.control_value().unwrap().as_deref(), Some("é"));
        app.render(0.0).unwrap();
        app.event(PlatformEvent::CompositionStart).unwrap();
        app.event(PlatformEvent::CompositionUpdate("preview".into()))
            .unwrap();
        app.render(0.0).unwrap();
        assert!(!app.needs_redraw());
        app.event(PlatformEvent::Focused(false)).unwrap();
        assert!(app.needs_redraw());
        app.render(0.0).unwrap();
        // The preview stays, as Chromium shows in the `composing` scenario of
        // tests/fidelity/fixtures/app-services-v1/window-focus-linux.json.
        assert_eq!(input.control_value().unwrap().as_deref(), Some("épreview"));
        assert!(!app.needs_redraw());
        app.event(PlatformEvent::CompositionEnd("late commit".into()))
            .unwrap();
        assert_eq!(input.control_value().unwrap().as_deref(), Some("épreview"));
    }

    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    #[test]
    fn native_key_repeat_reaches_keydown_listeners() {
        use div_platform::{KeyPhase, KeyboardInput, PlatformApplication};
        let mut app = App::builder().build().unwrap();
        let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        for event_type in ["keydown", "keyup"] {
            let seen = seen.clone();
            app.document()
                .body()
                .on(event_type, move |event| {
                    seen.borrow_mut().push((event.key(), event.repeat));
                })
                .unwrap();
        }
        let input = crate::Element::create(app.document(), "input").unwrap();
        app.document().body().append_child(&input).unwrap();
        input.focus().unwrap();
        for (phase, repeat) in [
            (KeyPhase::Down, false),
            (KeyPhase::Down, true),
            (KeyPhase::Up, false),
        ] {
            app.key_input(KeyboardInput {
                phase,
                key_code: 39,
                key_text: Some("ArrowRight".into()),
                text: None,
                modifiers: div_platform::Modifiers::default(),
                repeat,
                physical: Default::default(),
            })
            .unwrap();
        }
        let right = Some(crate::Key::ArrowRight);
        assert_eq!(
            *seen.borrow(),
            [(right, false), (right, true), (right, false)]
        );
    }

    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    #[test]
    fn cancelled_native_keydown_does_not_insert_committed_text() {
        use div_platform::{KeyPhase, KeyboardInput, PlatformApplication};
        let mut app = App::builder().build().unwrap();
        let input = crate::Element::create(app.document(), "input").unwrap();
        app.document().body().append_child(&input).unwrap();
        input.focus().unwrap();
        let callback_input = input.clone();
        input
            .on("keydown", move |event| {
                callback_input.set_control_value("callback").unwrap();
                event.prevent_default();
            })
            .unwrap();
        app.key_input(KeyboardInput {
            phase: KeyPhase::Down,
            key_code: 65,
            key_text: Some("a".into()),
            text: Some("a".into()),
            modifiers: div_platform::Modifiers::default(),
            repeat: false,
            physical: Default::default(),
        })
        .unwrap();
        assert_eq!(input.control_value().unwrap().as_deref(), Some("callback"));
    }

    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    #[test]
    fn native_named_keys_and_noneditable_controls_do_not_receive_text() {
        use div_platform::{KeyPhase, KeyboardInput, PlatformApplication};
        let mut app = App::builder().build().unwrap();
        let input = crate::Element::create(app.document(), "input").unwrap();
        app.document().body().append_child(&input).unwrap();
        input.focus().unwrap();
        for (key_code, key_text, text) in [
            (27, "Escape", None),
            (38, "ArrowUp", None),
            (0, ".", Some(".")),
            (0, "#", Some("#")),
            (0, "é", Some("é")),
        ] {
            app.key_input(KeyboardInput {
                phase: KeyPhase::Down,
                key_code,
                key_text: Some(key_text.into()),
                text: text.map(str::to_owned),
                modifiers: div_platform::Modifiers::default(),
                repeat: false,
                physical: Default::default(),
            })
            .unwrap();
        }
        assert_eq!(input.control_value().unwrap().as_deref(), Some(".#é"));
        let checkbox = crate::Element::create(app.document(), "input").unwrap();
        checkbox.set_attribute("type", "checkbox").unwrap();
        app.document().body().append_child(&checkbox).unwrap();
        checkbox.focus().unwrap();
        app.key_input(KeyboardInput {
            phase: KeyPhase::Down,
            key_code: 32,
            key_text: Some(" ".into()),
            text: Some(" ".into()),
            modifiers: div_platform::Modifiers::default(),
            repeat: false,
            physical: Default::default(),
        })
        .unwrap();
        assert!(
            !checkbox.is_checked().unwrap(),
            "Space down does not activate"
        );
        app.key_input(KeyboardInput {
            phase: KeyPhase::Up,
            key_code: 32,
            key_text: Some(" ".into()),
            text: None,
            modifiers: div_platform::Modifiers::default(),
            repeat: false,
            physical: Default::default(),
        })
        .unwrap();
        assert!(checkbox.is_checked().unwrap());
        app.event(div_platform::PlatformEvent::TextInput("ignored".into()))
            .unwrap();
        let button = crate::Element::create(app.document(), "button").unwrap();
        app.document().body().append_child(&button).unwrap();
        button.focus().unwrap();
        app.event(div_platform::PlatformEvent::TextInput("ignored".into()))
            .unwrap();
    }

    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    #[test]
    fn native_textarea_enter_inserts_one_cancelable_newline() {
        use div_platform::{KeyPhase, KeyboardInput, PlatformApplication};
        let mut app = App::builder().build().unwrap();
        let textarea = crate::Element::create(app.document(), "textarea").unwrap();
        app.document().body().append_child(&textarea).unwrap();
        textarea.set_control_value("start").unwrap();
        textarea.set_selection(5, 5).unwrap();
        textarea.focus().unwrap();
        let enter = || KeyboardInput {
            phase: KeyPhase::Down,
            key_code: 13,
            key_text: Some("Enter".into()),
            text: Some("\r".into()),
            modifiers: div_platform::Modifiers::default(),
            repeat: false,
            physical: Default::default(),
        };
        app.key_input(enter()).unwrap();
        assert_eq!(
            textarea.control_value().unwrap().as_deref(),
            Some("start\n")
        );
        textarea
            .on("beforeinput", |event| event.prevent_default())
            .unwrap();
        app.key_input(enter()).unwrap();
        assert_eq!(
            textarea.control_value().unwrap().as_deref(),
            Some("start\n")
        );
    }
}
