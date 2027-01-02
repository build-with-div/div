//! Declaring an app with several windows, and the controller that opens them.

use crate::app::{App, BackendPreference, RENDER_PNG_ENV};
use crate::style::Error;
use crate::view_node::IntoView;
use crate::window::{self, ViewFn, WindowKey, WindowSpec};
use div_engine::EngineOptions;

/// An app declaration, made by [`App::new`]: its id, name and first windows.
///
/// ```no_run
/// use div::prelude::*;
/// use div::window::WindowSpec;
///
/// fn main() -> Result<(), div::Error> {
///     App::new("dev.example.notes")
///         .name("Notes")
///         .window(WindowSpec::new("main").size(960.0, 640.0), || "Notes")
///         .run()
/// }
/// ```
pub struct AppSpec {
    id: String,
    name: Option<String>,
    icon: Option<crate::Image>,
    #[cfg(feature = "menu")]
    menu: Option<std::rc::Rc<dyn Fn() -> crate::menu::Menu>>,
    on_open: Option<OpenHandler>,
    windows: Vec<(WindowSpec, ViewFn)>,
    exit_on_last_window_closed: bool,
    backend: BackendPreference,
    engine_options: Option<EngineOptions>,
    style_preset: crate::StylePreset,
}

/// Something that the user opens with the app from outside it, as
/// [`AppSpec::on_open`] gets it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Opened {
    /// A file or a folder.
    File(std::path::PathBuf),
    /// A link whose scheme is the app's, such as `notes:today`.
    Link(String),
}

type OpenHandler = Box<dyn Fn(Vec<Opened>)>;

impl App {
    /// Declare an app. `id` is a reverse-DNS name such as
    /// `dev.example.notes`. It names the app's folders
    /// ([`paths`](crate::paths)) and, on Linux, ties its windows to its
    /// `.desktop` file.
    #[allow(clippy::new_ret_no_self)] // `App::new(id)...run()` reads as one declaration.
    pub fn new(id: impl Into<String>) -> AppSpec {
        AppSpec {
            id: id.into(),
            name: None,
            icon: None,
            #[cfg(feature = "menu")]
            menu: None,
            on_open: None,
            windows: Vec::new(),
            exit_on_last_window_closed: true,
            backend: BackendPreference::Auto,
            engine_options: None,
            style_preset: crate::StylePreset::NONE,
        }
    }
}

impl AppSpec {
    /// Return the ID used to identify this app to platform services.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The app's display name, and the title of windows that set none.
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// The icon of windows that set none, in the title bar, the task bar and
    /// the window switcher: a PNG, JPEG or GIF image, best square and 128
    /// pixels or more.
    ///
    /// ```no_run
    /// use div::prelude::*;
    /// use div::Image;
    ///
    /// # fn main() -> Result<(), div::Error> {
    /// App::new("dev.example.notes")
    ///     .icon(Image::from_bytes(include_bytes!("../../../brand/icon/icon-192.png"))?)
    ///     .window(div::window::WindowSpec::new("main"), || "Notes")
    ///     .run()
    /// # }
    /// ```
    pub fn icon(mut self, icon: crate::Image) -> Self {
        self.icon = Some(icon);
        self
    }

    /// A window to open when the app starts.
    pub fn window<V: IntoView>(
        mut self,
        spec: WindowSpec,
        view: impl FnOnce() -> V + 'static,
    ) -> Self {
        self.windows
            .push((spec, Box::new(move || view().into_view())));
        self
    }

    /// Give every window the menu bar `menu` builds. It is built once per
    /// window and rebuilt when the signals it reads change; items' enabled
    /// and checked closures are read reactively too.
    #[cfg(feature = "menu")]
    pub fn menu(mut self, menu: impl Fn() -> crate::menu::Menu + 'static) -> Self {
        self.menu = Some(std::rc::Rc::new(menu));
        self
    }

    /// Call `handler` with the files and links that the user opens with the
    /// app on macOS: in the Finder, on the Dock's icon, or as a link with a
    /// scheme of the app's. Things opened together come in one call. A file
    /// that starts the app comes after the declared windows are there.
    ///
    /// The Finder offers the app for the file types and schemes that
    /// `[package.metadata.div]` names in `Cargo.toml`, once `div build` has
    /// made the app:
    ///
    /// ```toml
    /// [package.metadata.div]
    /// files = [{ name = "Note", extensions = ["note", "md"] }]
    /// link-schemes = ["notes"]
    /// ```
    ///
    /// Windows and Linux start the program again for each of them, with the
    /// path or the link as an argument ([`std::env::args_os`]), and never
    /// call `handler`.
    ///
    /// ```no_run
    /// use div::prelude::*;
    /// use div::{app::Opened, window::WindowSpec};
    ///
    /// let note = create_signal(String::new());
    /// App::new("dev.example.notes")
    ///     .on_open(move |opened| {
    ///         for item in opened {
    ///             if let Opened::File(path) = item {
    ///                 note.set(path.display().to_string());
    ///             }
    ///         }
    ///     })
    ///     .window(WindowSpec::new("main"), move || view! { <p>{note.get()}</p> })
    ///     .run()
    /// # .unwrap();
    /// ```
    pub fn on_open(mut self, handler: impl Fn(Vec<Opened>) + 'static) -> Self {
        self.on_open = Some(Box::new(handler));
        self
    }

    /// Whether closing the last window exits the app (the default). Turn it
    /// off for an app that stays in the tray (`div::tray`, with the `tray`
    /// feature).
    pub fn exit_on_last_window_closed(mut self, exit: bool) -> Self {
        self.exit_on_last_window_closed = exit;
        self
    }

    /// Set the default presentation backend preference for the app's windows.
    pub fn backend(mut self, backend: BackendPreference) -> Self {
        self.backend = backend;
        self
    }

    /// Engine options for every window's document. Without this call, a
    /// Windows app's windows use the system's text raster configuration
    /// (RFC 0012); with it, `options` always win.
    pub fn engine_options(mut self, options: EngineOptions) -> Self {
        self.engine_options = Some(options);
        self
    }

    /// The starting style of every window that does not set its own with
    /// [`WindowSpec::style_preset`]. Without this call a window starts
    /// unstyled ([`StylePreset::NONE`](crate::StylePreset::NONE)).
    ///
    /// ```no_run
    /// use div::prelude::*;
    /// use div::{App, StylePreset, window::WindowSpec};
    ///
    /// App::new("dev.example.notes")
    ///     .style_preset(StylePreset::BROWSER)
    ///     .window(WindowSpec::new("main"), || view! { <h1>"Notes"</h1> })
    ///     .run()
    /// # .unwrap();
    /// ```
    pub fn style_preset(mut self, preset: crate::StylePreset) -> Self {
        self.style_preset = preset;
        self
    }

    /// Open the declared windows and block until the app exits.
    ///
    /// When `DIV_RENDER_PNG` names a file, render the first declared
    /// window there after up to three seconds of simulated startup
    /// animation, as [`App::run`] does.
    ///
    /// A panic in a view, a listener or an effect does not end the app: see
    /// [`PanicPolicy::Report`](crate::PanicPolicy::Report).
    pub fn run(self) -> Result<(), Error> {
        crate::run_main(|| self.run_app())
    }

    fn run_app(self) -> Result<(), Error> {
        let _report = report_panics();
        crate::paths::set_current(&self.id);
        let defaults = Defaults {
            title: self.name.clone().unwrap_or_else(|| self.id.clone()),
            id: Some(self.id),
            icon: self.icon,
            backend: self.backend,
            engine_options: self.engine_options,
            style_preset: self.style_preset,
            #[cfg(feature = "menu")]
            menu: self.menu,
            on_open: self.on_open,
        };
        if let Some(path) = std::env::var_os(RENDER_PNG_ENV) {
            let (spec, view) = self
                .windows
                .into_iter()
                .next()
                .ok_or(Error::InvalidArgument(
                    "the app declares no window to render",
                ))?;
            let key = spec.key.clone();
            let app = defaults.build(&key, &spec, view)?;
            app.document().update_all()?;
            return app.render_first_frame_to(path);
        }
        for (spec, view) in self.windows {
            window::open(spec, view);
        }
        run_windows(defaults, self.exit_on_last_window_closed)
    }
}

/// Keep the app going when its code panics, until the result is dropped. An
/// image of the app is requested to find out whether the app works,
/// so there a panic ends the program.
pub(crate) fn report_panics() -> Option<crate::panics::ReportByDefault> {
    std::env::var_os(RENDER_PNG_ENV)
        .is_none()
        .then(crate::panics::ReportByDefault::new)
}

/// What a window takes from its app when its spec does not say.
pub(crate) struct Defaults {
    pub(crate) title: String,
    /// Read when a window opens.
    #[cfg_attr(
        not(any(
            all(feature = "linux", target_os = "linux"),
            all(feature = "macos", target_os = "macos"),
            all(feature = "windows", target_os = "windows")
        )),
        allow(dead_code)
    )]
    pub(crate) id: Option<String>,
    pub(crate) icon: Option<crate::Image>,
    pub(crate) backend: BackendPreference,
    /// The app's explicit choice, if any (RFC 0012).
    pub(crate) engine_options: Option<EngineOptions>,
    pub(crate) style_preset: crate::StylePreset,
    #[cfg(feature = "menu")]
    pub(crate) menu: Option<std::rc::Rc<dyn Fn() -> crate::menu::Menu>>,
    /// Only macOS calls it.
    #[cfg_attr(not(all(feature = "macos", target_os = "macos")), allow(dead_code))]
    pub(crate) on_open: Option<OpenHandler>,
}

impl Defaults {
    /// A window's document with its view mounted.
    fn build(&self, key: &WindowKey, spec: &WindowSpec, view: ViewFn) -> Result<App, Error> {
        let mut builder = App::builder()
            .title(spec.title.clone().unwrap_or_else(|| self.title.clone()))
            .size(spec.size)
            .style_preset(spec.style_preset.unwrap_or(self.style_preset))
            .backend(self.backend);
        if let Some(options) = self.engine_options {
            builder = builder.engine_options(options);
        }
        if let Some(icon) = spec.icon.clone().or_else(|| self.icon.clone()) {
            builder = builder.icon(icon);
        }
        let mut app = builder.build()?;
        window::with_current(key, || app.mount_in_window(view))?;
        Ok(app)
    }
}

/// Run the event loop over the window registry, then clear the registry.
pub(crate) fn run_windows(
    defaults: Defaults,
    exit_on_last_window_closed: bool,
) -> Result<(), Error> {
    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    let result = {
        // Follow the operating system's form-control accent, as Chromium's
        // native theme does.
        let accent = div_platform::system_accent_color()
            .map(|[r, g, b]| div_style::Color::from_rgba8(r, g, b, 255));
        #[cfg(feature = "menu")]
        desktop::set_app_name(defaults.title.clone());
        #[cfg(all(
            feature = "notification",
            any(target_os = "linux", target_os = "macos", target_os = "windows")
        ))]
        crate::notification::app_started(
            defaults.id.as_deref(),
            &defaults.title,
            defaults.icon.as_ref(),
        );
        #[cfg(feature = "live-css")]
        crate::live_css::start();
        div_platform::run_windows(desktop::Controller {
            defaults,
            exit_on_last_window_closed,
            accent,
            running: false,
        })
        .map_err(|error| Error::Platform(error.to_string()))
    };
    #[cfg(not(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    )))]
    let result = {
        let _ = (defaults, exit_on_last_window_closed);
        Err(Error::PlatformUnavailable)
    };
    #[cfg(feature = "async")]
    crate::task::set_loop_waker(None);
    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    {
        crate::clipboard::set_native(None);
        crate::video::set_loop_waker(None);
    }
    #[cfg(feature = "dialog")]
    crate::dialog::reset();
    #[cfg(all(
        feature = "notification",
        any(target_os = "linux", target_os = "macos", target_os = "windows")
    ))]
    crate::notification::app_ended();
    #[cfg(feature = "tray")]
    crate::tray::reset();
    window::reset();
    result
}

#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
mod desktop {
    use super::Defaults;
    use crate::app::App;
    use crate::window::{self, Request, WindowKey, WindowSpec};
    use div_platform::{
        ActionRequest, CursorIcon, KeyboardInput, PlatformApplication, PlatformEvent,
        SoftwareFrame, TreeUpdate, WindowCommand, WindowController, WindowId,
    };
    #[cfg(feature = "menu")]
    use std::rc::Rc;

    pub(crate) struct Controller {
        pub(crate) defaults: Defaults,
        pub(crate) exit_on_last_window_closed: bool,
        pub(crate) accent: Option<div_style::Color>,
        /// Whether the windows opened before `run` are there.
        pub(crate) running: bool,
    }

    impl Controller {
        /// Wrap `view` so the window's root scope keeps its menu resolved,
        /// and, without a native menu bar, draws the bar above the view.
        #[cfg(feature = "menu")]
        fn with_menu(&self, id: u64, view: window::ViewFn) -> (window::ViewFn, Option<SharedMenu>) {
            let Some(build) = self.defaults.menu.clone() else {
                return (view, None);
            };
            let shared: SharedMenu = Rc::default();
            let name = self.defaults.title.clone();
            let menu = shared.clone();
            let view: window::ViewFn = Box::new(move || {
                let resolved = menu.clone();
                crate::create_effect(move || {
                    let entries = crate::menu::Resolved::of(&build(), &name);
                    if div_platform::NATIVE_MENU_BAR {
                        window::request_menu(id, entries.entries.clone());
                    }
                    resolved.set_resolved(entries);
                });
                if div_platform::NATIVE_MENU_BAR {
                    view()
                } else {
                    crate::ViewNode::Fragment(vec![menu.view(), view()])
                }
            });
            (view, Some(shared))
        }

        /// The command that opens window `id` with a new document showing
        /// `view`.
        fn build(
            &self,
            id: u64,
            key: WindowKey,
            spec: &WindowSpec,
            view: window::ViewFn,
        ) -> Result<WindowCommand, String> {
            #[cfg(feature = "menu")]
            let (view, menu) = self.with_menu(id, view);
            let app = self
                .defaults
                .build(&key, spec, view)
                .map_err(|error| error.to_string())?;
            #[cfg(feature = "menu")]
            let app = WindowApp { key, app, menu };
            #[cfg(not(feature = "menu"))]
            let app = WindowApp { key, app };
            self.open(id, Some(spec), app)
        }

        /// `command`, unless window `id` could not be opened. `run` returns
        /// what is wrong with a first window. Later that would end the app,
        /// so it is reported, the window counts as closed, and the others
        /// stay.
        fn opened(
            &self,
            id: u64,
            command: Result<WindowCommand, String>,
        ) -> Result<Option<WindowCommand>, String> {
            match command {
                Ok(command) => Ok(Some(command)),
                Err(error) if !self.running => Err(error),
                Err(error) => {
                    window::forget(id);
                    let message = format!("a window could not be opened: {error}");
                    let error = crate::ReportedError::new(message);
                    crate::panics::report(window::first_document().as_ref(), &error);
                    Ok(None)
                }
            }
        }

        fn open(
            &self,
            id: u64,
            spec: Option<&WindowSpec>,
            app: WindowApp,
        ) -> Result<WindowCommand, String> {
            window::set_document(id, app.app.document());
            let accent = self.accent;
            let options = app.app.options().clone();
            app.app
                .document()
                .with_engine_mut(|engine| {
                    engine.set_platform_accent_color(accent);
                    Ok(())
                })
                .map_err(|error| error.to_string())?;
            // A built app already has them; an app made with
            // `App::from_document` gets them here, before its first frame.
            crate::app::apply_system_preferences(
                app.app.document(),
                div_platform::SystemPreferences::system(),
            )
            .map_err(|error| error.to_string())?;
            let icon = options.icon.map(|icon| icon.window_icon()).transpose();
            let icon = match icon {
                Ok(icon) => icon,
                // `run` returns what is wrong with a first window. Later that
                // would end the app.
                Err(error) if !self.running => return Err(error.to_string()),
                Err(error) => {
                    app.app.document().report_error(&error.to_string());
                    None
                }
            };
            let mut native = div_platform::WindowOptions {
                title: options.title.clone(),
                width: options.size.width,
                height: options.size.height,
                backend: crate::app::platform_backend(options.backend),
                icon,
                app_id: self.defaults.id.clone(),
                ..div_platform::WindowOptions::default()
            };
            if let Some(spec) = spec {
                native.min_size = spec.min_size.map(|size| (size.width, size.height));
                native.max_size = spec.max_size.map(|size| (size.width, size.height));
                native.resizable = spec.resizable;
                native.decorations = spec.decorations;
                native.maximized = spec.maximized;
                native.fullscreen = spec.fullscreen;
            }
            #[cfg(target_os = "macos")]
            app.app
                .document()
                .use_mac_keys()
                .map_err(|error| error.to_string())?;
            Ok(WindowCommand::Open {
                id: WindowId(id),
                options: native,
                application: Box::new(app),
            })
        }
    }

    fn platform_change(change: window::Change) -> div_platform::WindowChange {
        use div_platform::WindowChange as Platform;
        use window::Change;
        let pair = |size: crate::LogicalSize| (size.width, size.height);
        match change {
            Change::Size(width, height) => Platform::Size(width, height),
            Change::MinSize(size) => Platform::MinSize(size.map(pair)),
            Change::MaxSize(size) => Platform::MaxSize(size.map(pair)),
            Change::Resizable(resizable) => Platform::Resizable(resizable),
            Change::Decorations(decorations) => Platform::Decorations(decorations),
            Change::Maximize => Platform::Maximize,
            Change::Minimize => Platform::Minimize,
            Change::Restore => Platform::Restore,
            Change::Fullscreen(fullscreen) => Platform::Fullscreen(fullscreen),
        }
    }

    impl WindowController for Controller {
        fn clipboard(&mut self, clipboard: div_platform::Clipboard) {
            crate::clipboard::set_native(Some(clipboard));
        }

        fn started(&mut self, waker: div_platform::LoopWaker) {
            let wake: std::sync::Arc<dyn Fn() + Send + Sync> =
                std::sync::Arc::new(move || waker.wake());
            crate::video::set_loop_waker(Some(wake.clone()));
            #[cfg(feature = "async")]
            crate::task::set_loop_waker(Some(wake));
        }

        #[cfg(feature = "async")]
        fn run_tasks(&mut self) -> Result<bool, String> {
            Ok(crate::task::run_turn())
        }

        fn take_commands(&mut self) -> Result<Vec<WindowCommand>, String> {
            let mut commands = Vec::new();
            for request in window::take_requests() {
                commands.push(match request {
                    Request::Open { id, spec, view } => {
                        // Closed again before the loop got to it.
                        let Some(key) = window::key_of(id) else {
                            continue;
                        };
                        let command = self.build(id, key, &spec, view);
                        match self.opened(id, command)? {
                            Some(command) => command,
                            None => continue,
                        }
                    }
                    Request::Adopt { id, app } => {
                        let Some(key) = window::key_of(id) else {
                            continue;
                        };
                        let app = WindowApp {
                            key,
                            app: *app,
                            #[cfg(feature = "menu")]
                            menu: None,
                        };
                        let command = self.open(id, None, app);
                        match self.opened(id, command)? {
                            Some(command) => command,
                            None => continue,
                        }
                    }
                    Request::Close(id) => WindowCommand::Close(WindowId(id)),
                    Request::Focus(id) => WindowCommand::Focus(WindowId(id)),
                    Request::SetIcon(id, icon) => WindowCommand::SetIcon(WindowId(id), icon),
                    Request::SetTitle(id, title) => WindowCommand::SetTitle(WindowId(id), title),
                    Request::Change(id, change) => {
                        WindowCommand::Change(WindowId(id), platform_change(change))
                    }
                    #[cfg(feature = "menu")]
                    Request::SetMenu(id, entries) => WindowCommand::SetMenu(WindowId(id), entries),
                });
            }
            // Read after the windows' requests, so an icon whose app fails to
            // start is never shown.
            #[cfg(feature = "tray")]
            commands.extend(
                crate::tray::take_commands(&self.defaults.title)
                    .into_iter()
                    .map(|(id, command)| WindowCommand::Tray(id, command)),
            );
            self.running = true;
            Ok(commands)
        }

        #[cfg(feature = "tray")]
        fn tray_event(
            &mut self,
            id: div_platform::tray::TrayId,
            event: div_platform::tray::TrayEvent,
        ) -> Result<(), String> {
            use crate::menu::Role;
            match crate::tray::dispatch(id, event) {
                Some(Role::Quit) => crate::app::exit(),
                Some(Role::About) => about_window(),
                // The menu has every other role disabled.
                _ => {}
            }
            Ok(())
        }

        #[cfg(target_os = "macos")]
        fn open_requested(
            &mut self,
            requests: Vec<div_platform::OpenRequest>,
        ) -> Result<(), String> {
            use super::Opened;
            use div_platform::OpenRequest;
            let Some(handler) = &self.defaults.on_open else {
                return Err("`on_open` of the app is not set".into());
            };
            let opened = requests
                .into_iter()
                .map(|request| match request {
                    OpenRequest::File(path) => Opened::File(path),
                    OpenRequest::Link(link) => Opened::Link(link),
                })
                .collect();
            crate::panics::guard(None, || "opening a file".into(), || handler(opened));
            Ok(())
        }

        fn close_requested(&mut self, id: WindowId) -> Result<bool, String> {
            Ok(window::close_requested(id.0))
        }

        #[cfg(feature = "dialog")]
        fn window_opened(&mut self, id: WindowId, native: div_platform::NativeWindow) {
            crate::dialog::window_opened(id.0, native);
        }

        fn window_closed(&mut self, id: WindowId) -> Result<(), String> {
            #[cfg(feature = "dialog")]
            crate::dialog::window_closed(id.0);
            window::forget(id.0);
            Ok(())
        }

        fn exit_requested(&self, open_windows: usize) -> bool {
            window::exit_requested()
                || (self.exit_on_last_window_closed && open_windows == 0 && !window::has_windows())
        }
    }

    /// A window's [`App`], with [`window::current`] naming it while its
    /// callbacks run.
    #[cfg(feature = "menu")]
    type SharedMenu = Rc<crate::menu_bar::WindowMenu>;

    struct WindowApp {
        key: WindowKey,
        app: App,
        #[cfg(feature = "menu")]
        menu: Option<SharedMenu>,
    }

    impl WindowApp {
        fn with<R>(&mut self, operation: impl FnOnce(&mut App) -> R) -> R {
            let app = &mut self.app;
            window::with_current(&self.key, || operation(app))
        }

        /// Run a menu item's action as if this window's event caused it.
        #[cfg(feature = "menu")]
        fn run_menu_action(&mut self, action: crate::menu::Action) -> Result<(), String> {
            use crate::menu::{Action, Role};
            use crate::EditCommand;
            let key = self.key.clone();
            self.with(|app| {
                let document = app.document();
                let result = match action {
                    Action::Nothing => Ok(()),
                    Action::Run(run) => {
                        crate::context::run_callback(document, || "a menu action".into(), || run());
                        Ok(())
                    }
                    Action::Role(Role::Quit) => {
                        crate::app::exit();
                        Ok(())
                    }
                    Action::Role(Role::CloseWindow) => {
                        window::request_close(&key);
                        Ok(())
                    }
                    Action::Role(Role::About) => {
                        about_window();
                        Ok(())
                    }
                    Action::Role(Role::Undo) => document.edit_focused(EditCommand::Undo),
                    Action::Role(Role::Redo) => document.edit_focused(EditCommand::Redo),
                    Action::Role(Role::SelectAll) => document.edit_focused(EditCommand::SelectAll),
                    Action::Role(Role::Cut) => document.copy_selection(true),
                    Action::Role(Role::Copy) => document.copy_selection(false),
                    Action::Role(Role::Paste) => document.paste_clipboard(),
                };
                result.map_err(|error| error.to_string())
            })
        }

        /// Run the item the drawn menu bar chose during the last event.
        #[cfg(feature = "menu")]
        fn run_chosen(&mut self) -> Result<(), String> {
            match self.menu.as_ref().and_then(|menu| menu.take_chosen()) {
                Some(action) => self.run_menu_action(action),
                None => Ok(()),
            }
        }
    }

    /// The window [`Role::About`](crate::menu::Role::About) opens: the app's
    /// name, once.
    #[cfg(feature = "menu")]
    fn about_window() {
        let name = ABOUT_NAME
            .with(|name| name.borrow().clone())
            .unwrap_or_default();
        window::open(
            WindowSpec::new("div.about")
                .title(format!("About {name}"))
                .size(320.0, 120.0)
                .resizable(false),
            move || name,
        );
    }

    #[cfg(feature = "menu")]
    pub(super) fn set_app_name(name: String) {
        ABOUT_NAME.with(|about| *about.borrow_mut() = Some(name));
    }

    #[cfg(feature = "menu")]
    thread_local! {
        /// The running app's name, for its About window.
        static ABOUT_NAME: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    }

    impl PlatformApplication for WindowApp {
        fn report_application_error(&mut self, operation: &str, message: &str) {
            self.with(|app| app.report_application_error(operation, message));
        }

        fn event(&mut self, event: PlatformEvent) -> Result<(), String> {
            match &event {
                PlatformEvent::StatusChanged(status) => window::note_state(
                    &self.key,
                    window::WindowState {
                        maximized: status.maximized,
                        minimized: status.minimized,
                        fullscreen: status.fullscreen,
                        focused: status.focused,
                    },
                ),
                PlatformEvent::Resized(viewport) => window::note_size(&self.key, *viewport),
                _ => {}
            }
            self.with(|app| app.event(event))?;
            #[cfg(feature = "menu")]
            self.run_chosen()?;
            Ok(())
        }

        #[cfg(any(target_os = "macos", windows))]
        fn window_recording(&self) -> Option<div_compositor::SceneSnapshot> {
            self.app.window_recording()
        }

        fn window_workload(&self) -> Option<div_platform::WindowWorkload> {
            self.app.window_workload()
        }

        fn render(&mut self, time_ms: f64) -> Result<SoftwareFrame, String> {
            self.with(|app| app.render(time_ms))
        }

        fn render_window(
            &mut self,
            time_ms: f64,
            allow_skip: bool,
            draw: &mut div_platform::DrawScene<'_>,
        ) -> Result<div_platform::WindowDrawing, String> {
            self.with(|app| app.render_window(time_ms, allow_skip, draw))
        }

        fn has_frame_callbacks(&self) -> bool {
            self.app.has_frame_callbacks()
        }

        fn render_frame(
            &mut self,
            time_ms: f64,
            allow_skip: bool,
        ) -> Result<Option<SoftwareFrame>, String> {
            self.with(|app| app.render_frame(time_ms, allow_skip))
        }

        fn exit_requested(&self) -> bool {
            PlatformApplication::exit_requested(&self.app)
        }

        #[cfg(feature = "menu")]
        fn menu_selected(&mut self, id: u32) -> Result<(), String> {
            let action = self
                .menu
                .as_ref()
                .and_then(|menu| menu.resolved().action(id));
            match action {
                Some(action) => self.run_menu_action(action),
                None => Ok(()),
            }
        }

        fn preedit(&mut self, text: String, cursor: Option<(usize, usize)>) -> Result<(), String> {
            self.with(|app| app.preedit(text, cursor))?;
            #[cfg(feature = "menu")]
            self.run_chosen()?;
            Ok(())
        }

        fn key_input(&mut self, input: KeyboardInput) -> Result<(), String> {
            #[cfg(feature = "menu")]
            if let Some(menu) = self.menu.clone() {
                if menu.key_input(&input) {
                    return self.run_chosen();
                }
            }
            #[cfg(feature = "menu")]
            if input.phase == div_platform::KeyPhase::Down {
                let action = self.menu.as_ref().and_then(|menu| {
                    menu.resolved().accelerator_action(
                        input.modifiers,
                        input.key_code,
                        input.key_text.as_deref(),
                    )
                });
                if let Some(action) = action {
                    return self.run_menu_action(action);
                }
            }
            self.with(|app| app.key_input(input))
        }

        fn next_wakeup(&mut self) -> Option<std::time::Instant> {
            self.app.next_wakeup()
        }

        fn text_input_area(&mut self) -> Result<Option<div_platform::TextInputArea>, String> {
            self.app.text_input_area()
        }

        fn text_input_id(&self) -> Option<u128> {
            self.app.text_input_id()
        }

        fn dispatch_pending_events(&mut self) -> Result<bool, String> {
            let dispatched = self.with(|app| app.dispatch_pending_events())?;
            #[cfg(feature = "menu")]
            self.run_chosen()?;
            Ok(dispatched)
        }

        fn is_animating(&self) -> bool {
            self.app.is_animating()
        }

        fn popup_frames(&mut self) -> Result<Option<Vec<div_platform::PopupFrame>>, String> {
            self.with(|app| app.popup_frames())
        }

        fn needs_redraw(&self) -> bool {
            self.app.needs_redraw()
        }

        fn is_settled(&self) -> bool {
            self.app.is_settled()
        }

        fn cursor_icon(&mut self, x: f32, y: f32) -> Result<CursorIcon, String> {
            self.with(|app| app.cursor_icon(x, y))
        }

        fn accessibility_requested(&mut self) -> Result<(), String> {
            self.app.accessibility_requested()
        }

        fn accessibility_changed(&self) -> bool {
            self.app.accessibility_changed()
        }

        fn accessibility_update(&mut self) -> Result<TreeUpdate, String> {
            self.with(|app| app.accessibility_update())
        }

        fn accessibility_action(&mut self, request: ActionRequest) -> Result<(), String> {
            self.with(|app| app.accessibility_action(request))
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::Element;
        use div_platform::{Modifiers, PointerButton, PointerPhase, PopupFrame};
        use std::cell::RefCell;
        #[cfg(not(feature = "menu"))]
        use std::rc::Rc;

        fn controller() -> Controller {
            Controller {
                defaults: Defaults {
                    title: "test".to_owned(),
                    id: None,
                    icon: None,
                    backend: Default::default(),
                    engine_options: None,
                    style_preset: crate::StylePreset::NONE,
                    #[cfg(feature = "menu")]
                    menu: None,
                    on_open: None,
                },
                exit_on_last_window_closed: true,
                accent: None,
                running: false,
            }
        }

        /// A tray icon keeps the app going without a window, and the loop
        /// hears of it and answers.
        #[cfg(feature = "tray")]
        #[test]
        fn an_app_without_a_window_lives_on_its_tray_icon_until_quit() {
            use div_platform::tray::{TrayCommand, TrayEvent};
            use div_platform::MenuEntry;
            let icon = include_bytes!("../../../brand/icon/favicon-32.png");
            let tray = crate::tray::Tray::new(crate::Image::from_bytes(icon).unwrap())
                .on_click(|| {
                    window::open(WindowSpec::new("from the tray"), || "Notes");
                })
                .menu(|| crate::menu::Menu::new().role(crate::menu::Role::Quit))
                .show()
                .unwrap();
            let mut controller = controller();
            controller.exit_on_last_window_closed = false;
            let commands = controller.take_commands().unwrap();
            let [WindowCommand::Tray(id, TrayCommand::Show(options))] = &commands[..] else {
                panic!("the icon alone, not {commands:?}");
            };
            assert_eq!(options.title, "test", "the app's name");
            let [MenuEntry::Item { id: quit, .. }] = options.menu[..] else {
                panic!("one item, not {:?}", options.menu);
            };
            assert!(!controller.exit_requested(0));

            controller
                .tray_event(*id, TrayEvent::Available(true))
                .unwrap();
            assert!(tray.is_available());
            controller.tray_event(*id, TrayEvent::Click).unwrap();
            let commands = controller.take_commands().unwrap();
            assert!(matches!(commands[..], [WindowCommand::Open { .. }]));
            controller
                .tray_event(*id, TrayEvent::MenuItem(quit))
                .unwrap();
            assert!(controller.exit_requested(1));
            drop(commands);
            crate::tray::reset();
            window::reset();
        }

        /// The commands for one window whose icon is an SVG image, which
        /// cannot be one.
        fn open_with_svg_icon(controller: &mut Controller) -> Result<Vec<WindowCommand>, String> {
            let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8"/></svg>"#;
            let icon = crate::Image::from_bytes(svg.as_bytes()).unwrap();
            let spec = WindowSpec::new(WindowKey::unique()).icon(icon);
            window::open(spec, || {
                crate::current_document().on_error(|error| {
                    REPORTED.with_borrow_mut(|reported| reported.push(error.message.clone()));
                });
                "a"
            });
            controller.take_commands()
        }

        thread_local! {
            static REPORTED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        }

        #[test]
        fn a_window_that_cannot_be_built_fails_the_start_but_does_not_end_a_running_app() {
            thread_local! {
                static ERRORS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
            }
            window::reset();
            let mut controller = controller();
            window::open(WindowSpec::new("bad").size(0.0, 200.0), || "x");
            assert!(controller.take_commands().is_err());
            window::reset();

            window::open(WindowSpec::new("main"), || {
                crate::current_document().on_error(|error| {
                    ERRORS.with_borrow_mut(|errors| errors.push(error.message.clone()));
                });
                "main"
            });
            // The commands own the windows' documents.
            let first = controller.take_commands().unwrap();
            assert_eq!(first.len(), 1);
            let broken = [(0.0, 200.0), (200.0, f64::NAN), (-1.0, 200.0)].map(|(width, height)| {
                window::open(
                    WindowSpec::new(WindowKey::unique()).size(width, height),
                    || "x",
                )
            });
            let good = window::open(WindowSpec::new("tool").size(200.0, 200.0), || "tool");
            let second = controller.take_commands().unwrap();
            assert!(matches!(&second[..], [WindowCommand::Open { .. }]));
            assert!(good.is_open());
            assert!(broken.iter().all(|window| !window.is_open()));
            ERRORS.with_borrow(|errors| {
                assert_eq!(errors.len(), broken.len(), "{errors:?}");
                assert!(errors[0].starts_with("a window could not be opened: "));
            });
            window::reset();
        }

        #[test]
        fn a_bad_icon_fails_the_start_but_does_not_end_a_running_app() {
            window::reset();
            let mut controller = controller();
            let error = open_with_svg_icon(&mut controller).err().unwrap();
            assert!(error.contains("not image/svg+xml"), "{error}");
            window::reset();
            assert!(controller.take_commands().unwrap().is_empty());
            let commands = open_with_svg_icon(&mut controller).unwrap();
            let [WindowCommand::Open { options, .. }] = &commands[..] else {
                panic!("one window opens");
            };
            assert!(options.icon.is_none());
            REPORTED.with_borrow(|reported| {
                assert_eq!(reported.len(), 1);
                assert!(reported[0].contains("not image/svg+xml"), "{reported:?}");
            });
            window::reset();
        }

        /// The application of the one window that opens, as the window loop
        /// gets and keeps it.
        fn opened(controller: &mut Controller) -> Box<dyn PlatformApplication> {
            let mut commands = controller.take_commands().unwrap();
            let Some(WindowCommand::Open { application, .. }) = commands.pop() else {
                panic!("a window opens");
            };
            assert!(commands.is_empty());
            application
        }

        /// A control 120px wide and 20px tall at (10, 170) of the page.
        fn control(document: &crate::Document, tag: &str, kind: Option<&str>) -> Element {
            document.body().set_attribute("style", "margin: 0").unwrap();
            let control = Element::create(document, tag).unwrap();
            if let Some(kind) = kind {
                control.set_attribute("type", kind).unwrap();
            }
            let style = "position: absolute; left: 10px; top: 170px; width: 120px; \
                         height: 20px; box-sizing: border-box; margin: 0";
            control.set_attribute("style", style).unwrap();
            if tag == "select" {
                for name in ["A", "B", "C"] {
                    let option = Element::create(document, "option").unwrap();
                    option.set_text(name).unwrap();
                    control.append_child(&option).unwrap();
                }
            }
            document.body().append_child(&control).unwrap();
            control
        }

        /// What the window loop does when a window opens where popups can be
        /// windows of their own (Windows, X11).
        fn start(application: &mut dyn PlatformApplication) {
            application
                .event(PlatformEvent::ScreenArea {
                    x: -100.0,
                    y: -50.0,
                    width: 1000.0,
                    height: 800.0,
                })
                .unwrap();
            assert_eq!(frame(application, 0.0).map(|popups| popups.len()), None);
        }

        /// What the window loop does for a frame: draw the window, then ask
        /// for the popups.
        fn frame(application: &mut dyn PlatformApplication, time: f64) -> Option<Vec<PopupFrame>> {
            application.render(time).unwrap();
            application.popup_frames().unwrap()
        }

        fn press(application: &mut dyn PlatformApplication, button: PointerButton, x: f32, y: f32) {
            for phase in [PointerPhase::Down, PointerPhase::Up] {
                application
                    .event(PlatformEvent::Pointer {
                        pointer_id: 0,
                        phase,
                        x,
                        y,
                        button,
                        modifiers: Modifiers::default(),
                    })
                    .unwrap();
            }
            application.dispatch_pending_events().unwrap();
        }

        /// Open the select's list and choose its last option.
        fn choose_the_last_option(application: &mut dyn PlatformApplication, select: &Element) {
            start(application);
            press(application, PointerButton::Left, 50.0, 180.0);
            assert!(select.is_picker_open().unwrap());
            assert!(application.needs_redraw());
            let popups = frame(application, 16.0).expect("the window loop gets the open list");
            let [list] = &popups[..] else {
                panic!("one list opens, not {}", popups.len());
            };
            assert_eq!((list.x, list.y), (10.0, 190.0), "below the select");
            // Nothing changes, so the window loop rests.
            assert!(!application.needs_redraw());
            assert!(frame(application, 24.0).is_none());
            let height = list.frame.viewport.logical_height() as f32;
            press(
                application,
                PointerButton::Left,
                40.0,
                190.0 + height * 5.0 / 6.0,
            );
            assert!(!select.is_picker_open().unwrap());
            assert_eq!(select.control_value().unwrap().as_deref(), Some("C"));
            let popups = frame(application, 32.0).map(|popups| popups.len());
            assert_eq!(popups, Some(0), "the list's window closes");
        }

        #[test]
        fn the_window_loop_gets_the_list_of_a_select_in_a_declared_window() {
            window::reset();
            let made: Rc<RefCell<Option<Element>>> = Rc::default();
            let keep = made.clone();
            window::open(WindowSpec::new("main").size(300.0, 200.0), move || {
                *keep.borrow_mut() = Some(control(&crate::current_document(), "select", None));
                ""
            });
            let mut application = opened(&mut controller());
            let select = made.borrow().clone().unwrap();
            choose_the_last_option(application.as_mut(), &select);
            window::reset();
        }

        fn single_window(tag: &str, kind: Option<&str>) -> (Box<dyn PlatformApplication>, Element) {
            window::reset();
            let app = App::builder()
                .size(crate::LogicalSize::new(300.0, 200.0))
                .style_preset(crate::StylePreset::BROWSER)
                .build()
                .unwrap();
            let control = control(app.document(), tag, kind);
            window::adopt(app);
            (opened(&mut controller()), control)
        }

        #[test]
        fn the_window_loop_gets_the_list_of_a_select_in_a_single_window() {
            let (mut application, select) = single_window("select", None);
            choose_the_last_option(application.as_mut(), &select);
            window::reset();
        }

        #[test]
        fn the_window_loop_gets_the_pickers() {
            for kind in ["date", "time", "color"] {
                let (mut application, input) = single_window("input", Some(kind));
                let application = application.as_mut();
                start(application);
                // At the picker's icon; a colour field opens anywhere.
                press(application, PointerButton::Left, 118.0, 180.0);
                assert!(input.is_picker_open().unwrap(), "{kind}");
                let popups = frame(application, 16.0).map(|popups| popups.len());
                assert_eq!(popups, Some(1), "{kind}");
                window::reset();
            }
        }

        #[cfg(feature = "menu")]
        #[test]
        fn the_window_loop_gets_an_elements_context_menu() {
            use crate::menu::{Menu, MenuItem};
            let (mut application, field) = single_window("input", None);
            field
                .set_context_menu(|| Menu::new().item(MenuItem::new("Paste")))
                .unwrap();
            let application = application.as_mut();
            start(application);
            press(application, PointerButton::Right, 50.0, 180.0);
            let popups = frame(application, 16.0).expect("the window loop gets the menu");
            let [menu] = &popups[..] else {
                panic!("one menu opens, not {}", popups.len());
            };
            assert_eq!((menu.x, menu.y), (50.0, 180.0), "at the pointer");
            window::reset();
        }

        /// The names of the methods in the block of `source` that starts with
        /// the line `head`, which has `indent` before it.
        fn methods<'a>(source: &'a str, indent: &str, head: &str) -> Vec<&'a str> {
            let start = format!("{indent}{head}");
            let method = format!("{indent}    fn ");
            let end = format!("{indent}}}");
            source
                .lines()
                .skip_while(|line| *line != start)
                .take_while(|line| *line != end)
                .filter_map(|line| line.strip_prefix(&method)?.split('(').next())
                .collect()
        }

        /// Most methods of the trait have a default, so the compiler accepts
        /// a wrapper without them, and what the app says there is lost.
        #[test]
        fn the_window_loops_application_passes_on_every_method() {
            let asked = methods(
                include_str!("../../div-platform/src/lib.rs"),
                "",
                "pub trait PlatformApplication: 'static {",
            );
            let passed_on = methods(
                include_str!("app_spec.rs"),
                "    ",
                "impl PlatformApplication for WindowApp {",
            );
            assert!(asked.contains(&"event") && asked.contains(&"accessibility_action"));
            let missing: Vec<_> = asked
                .into_iter()
                .filter(|name| !passed_on.contains(name))
                .collect();
            assert!(missing.is_empty(), "WindowApp doesn't pass on {missing:?}");
        }
    }
}
