#[path = "callback_frame.rs"]
mod callback_frame;
#[path = "window_name.rs"]
mod window_name;
#[cfg(target_os = "windows")]
mod windows_dib;

#[cfg(any(test, not(target_os = "macos")))]
use crate::damage::copy_frame_rects;
#[cfg(not(target_os = "macos"))]
use crate::damage::{DamageHistory, DamageRect};
use crate::frame_pacing::{frame_interval, FramePacer};
#[cfg(target_os = "macos")]
use crate::macos::layer::LayerPresenter;
use crate::mouse_buttons::{over_window, MouseButtons, SystemMouse};
use crate::window_recovery::{self, FrameFit, PresentationFailures};
use crate::{
    BackendPreference, BackendStatus, Clipboard, ClipboardBackend, ClipboardContent, CursorIcon,
    KeyPhase, LoopWaker, Modifiers, PlatformApplication, PlatformError, PlatformEvent,
    PointerButton, PointerPhase, SoftwareFrame, WheelDeltas, WheelSettings, WindowChange,
    WindowCommand, WindowController, WindowOptions, WindowStatus,
};
use accesskit_winit::{Adapter as AccessibilityAdapter, WindowEvent as AccessibilityEvent};
#[cfg(not(target_os = "macos"))]
use glutin::config::{Config, ConfigTemplateBuilder, GlConfig};
#[cfg(not(target_os = "macos"))]
use glutin::context::{ContextApi, ContextAttributesBuilder, GlContext, PossiblyCurrentContext};
#[cfg(not(target_os = "macos"))]
use glutin::display::{Display, DisplayApiPreference, GetGlDisplay, GlDisplay};
#[cfg(not(target_os = "macos"))]
use glutin::prelude::{GlSurface, NotCurrentGlContext, PossiblyCurrentGlContext};
#[cfg(not(target_os = "macos"))]
use glutin::surface::{Surface as GlutinSurface, SwapInterval, WindowSurface};
#[cfg(not(target_os = "macos"))]
use glutin_winit::GlWindow;
use raw_window_handle::HasWindowHandle;
#[cfg(target_os = "linux")]
use raw_window_handle::RawDisplayHandle;
#[cfg(not(target_os = "macos"))]
use raw_window_handle::{HasDisplayHandle, RawWindowHandle};
#[cfg(not(target_os = "macos"))]
use softbuffer::{Context as SoftContext, Surface as SoftSurface};
use std::cell::Cell;
#[cfg(not(target_os = "macos"))]
use std::ffi::CString;
#[cfg(not(target_os = "macos"))]
use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize, PhysicalSize};
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};
use winit::event_loop::{
    ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy, OwnedDisplayHandle,
};
use winit::window::{
    CursorIcon as WinitCursorIcon, Fullscreen, Window, WindowAttributes, WindowId,
};

#[derive(Debug)]
enum UserEvent {
    Callback(WindowId, u64),
    Accessibility(accesskit_winit::Event),
    #[cfg(all(feature = "startup-timing", windows))]
    ProbeRedraw(WindowId),
    #[cfg(any(
        all(feature = "metal", target_os = "macos"),
        all(feature = "vulkan", not(target_os = "macos"))
    ))]
    DriverReady,
    /// The `div dev` parent closed the app's stdin: exit as if the window
    /// were closed, so the app shuts down through its normal path.
    DevExit,
    /// A [`LoopWaker`] was woken: run the controller's queued UI tasks.
    Wake,
    /// A native menu item was chosen.
    #[cfg_attr(not(all(feature = "menu", target_os = "windows")), allow(dead_code))]
    Menu {
        window: crate::WindowId,
        item: u32,
    },
    /// Quit was chosen in the app's own menu or in the Dock's, or the user
    /// logs out.
    #[cfg(target_os = "macos")]
    Quit,
    /// The system inserted text without a key, into the window with this view.
    #[cfg(target_os = "macos")]
    Inserted {
        view: usize,
        text: String,
    },
    /// The user opens files or links with the app.
    #[cfg(target_os = "macos")]
    Open(Vec<crate::OpenRequest>),
    /// A window has got into or out of fullscreen.
    #[cfg(target_os = "macos")]
    FullscreenDone(crate::WindowId),
    /// The operating system's settings changed: re-read the
    /// [`crate::SystemPreferences`].
    #[cfg_attr(not(all(feature = "windows", target_os = "windows")), allow(dead_code))]
    SettingsChanged,
    /// The system's preferences, as a watcher thread read them.
    #[cfg_attr(not(all(feature = "linux", target_os = "linux")), allow(dead_code))]
    PreferencesRead(crate::SystemPreferences),
    /// Something happened to one of the app's tray icons.
    Tray(crate::tray::TrayId, crate::tray::TrayEvent),
}

/// Set by `div dev` for the apps it runs.
const DEV_ENV: &str = "DIV_DEV";

impl From<accesskit_winit::Event> for UserEvent {
    fn from(event: accesskit_winit::Event) -> Self {
        Self::Accessibility(event)
    }
}

enum NativeClipboard {
    #[cfg(target_os = "linux")]
    X11 {
        reader: Box<x11_clipboard::Clipboard>,
        owner: crate::x11_selection::SelectionOwner,
    },
    #[cfg(target_os = "windows")]
    Windows(crate::windows_clipboard::WindowsClipboard),
    #[cfg(target_os = "macos")]
    Mac(crate::macos::clipboard::MacClipboard),
}

enum Presenter {
    #[cfg(target_os = "macos")]
    Layer(LayerPresenter),
    #[cfg(not(target_os = "macos"))]
    Software {
        _context: SoftContext<OwnedDisplayHandle>,
        surface: SoftSurface<OwnedDisplayHandle, Arc<Window>>,
        history: DamageHistory,
        #[cfg(target_os = "windows")]
        bands: Option<windows_dib::Bands>,
        /// The window system keeps the window's pixels outside the damage.
        present_damage: bool,
    },
    #[cfg(not(target_os = "macos"))]
    OpenGl(OpenGlPresenter),
}

#[cfg(not(target_os = "macos"))]
struct OpenGlPresenter {
    surface: GlutinSurface<WindowSurface>,
    context: PossiblyCurrentContext,
    program: u32,
    texture: u32,
    texture_size: Option<(u32, u32)>,
    vertex_array: u32,
    vertex_buffer: u32,
    // Keep the native handle valid until the GL surface is dropped.
    _window: Arc<Window>,
}

#[cfg(not(target_os = "macos"))]
impl Drop for OpenGlPresenter {
    fn drop(&mut self) {
        // Another window's context may be current; these names belong to
        // this one. If it cannot be made current, leak the names rather than
        // delete another context's objects.
        if self.context.make_current(&self.surface).is_err() {
            return;
        }
        // SAFETY: this presenter owns these names and its context is current.
        unsafe {
            gl::DeleteBuffers(1, &self.vertex_buffer);
            gl::DeleteVertexArrays(1, &self.vertex_array);
            gl::DeleteTextures(1, &self.texture);
            gl::DeleteProgram(self.program);
        }
    }
}

/// The GL entry points the OpenGL presenter calls that failed to load.
#[cfg(not(target_os = "macos"))]
fn missing_gl_functions() -> Vec<&'static str> {
    macro_rules! missing {
        ($($name:ident),* $(,)?) => {{
            let mut missing = Vec::new();
            $(if !gl::$name::is_loaded() {
                missing.push(stringify!($name));
            })*
            missing
        }};
    }
    missing!(
        ActiveTexture,
        AttachShader,
        BindBuffer,
        BindTexture,
        BindVertexArray,
        BufferData,
        Clear,
        ClearColor,
        CompileShader,
        CreateProgram,
        CreateShader,
        DeleteBuffers,
        DeleteProgram,
        DeleteShader,
        DeleteTextures,
        DeleteVertexArrays,
        DrawArrays,
        EnableVertexAttribArray,
        GenBuffers,
        GenTextures,
        GenVertexArrays,
        GetProgramInfoLog,
        GetProgramiv,
        GetShaderInfoLog,
        GetShaderiv,
        GetUniformLocation,
        LinkProgram,
        PixelStorei,
        ShaderSource,
        TexImage2D,
        TexParameteri,
        TexSubImage2D,
        Uniform1i,
        UseProgram,
        VertexAttribPointer,
        Viewport,
    )
}

/// The configuration with the fewest samples, the first of equals. A driver
/// can answer the search without an error and still offer none. That fails
/// an explicit OpenGL request.
#[cfg(any(test, not(target_os = "macos")))]
fn pick_config<C>(
    configs: impl Iterator<Item = C>,
    samples: impl Fn(&C) -> u8,
) -> Result<C, PlatformError> {
    configs
        .reduce(|selected, candidate| {
            if samples(&candidate) < samples(&selected) {
                candidate
            } else {
                selected
            }
        })
        .ok_or_else(|| {
            PlatformError::Initialization("OpenGL offers no configuration for the window".into())
        })
}

/// Open a window that OpenGL can draw in, with its configuration.
///
/// `glutin_winit::DisplayBuilder` takes the same steps, but the function that
/// picks its configuration cannot answer that there is none.
#[cfg(not(target_os = "macos"))]
fn open_gl_window(
    event_loop: &ActiveEventLoop,
    attributes: WindowAttributes,
) -> Result<(Window, Config), PlatformError> {
    fn failed(error: impl std::fmt::Display) -> PlatformError {
        PlatformError::Initialization(error.to_string())
    }
    let template = ConfigTemplateBuilder::new().with_alpha_size(8);
    let raw_display = event_loop.display_handle().map_err(failed)?.as_raw();

    // WGL finds the full set of configurations only for an existing window.
    #[cfg(target_os = "windows")]
    let (window, template, api) = {
        let window = event_loop.create_window(attributes).map_err(failed)?;
        #[cfg(feature = "startup-timing")]
        crate::startup::mark("window");
        let raw_window = window.window_handle().map_err(failed)?.as_raw();
        (
            window,
            template.compatible_with_native_window(raw_window),
            DisplayApiPreference::Wgl(Some(raw_window)),
        )
    };
    #[cfg(target_os = "linux")]
    let api =
        DisplayApiPreference::GlxThenEgl(Box::new(winit::platform::x11::register_xlib_error_hook));

    // SAFETY: the display handle is the running event loop's, and the window
    // handle that `api` holds on Windows is the live `window`'s.
    let display = unsafe { Display::new(raw_display, api) }.map_err(failed)?;
    // SAFETY: the window handle in `template`, if any, is the live `window`'s.
    let configs = unsafe { display.find_configs(template.build()) }.map_err(failed)?;
    let config = pick_config(configs, GlConfig::num_samples)?;

    // On X11 the window is made for the configuration's visual.
    #[cfg(target_os = "linux")]
    let window = glutin_winit::finalize_window(event_loop, attributes, &config).map_err(failed)?;
    Ok((window, config))
}

#[cfg(not(target_os = "macos"))]
impl OpenGlPresenter {
    fn new(
        event_loop: &ActiveEventLoop,
        attributes: WindowAttributes,
    ) -> Result<(Arc<Window>, Self), PlatformError> {
        let (window, config) = open_gl_window(event_loop, attributes)?;
        let window = Arc::new(window);
        let raw_window = window
            .window_handle()
            .map_err(|error| PlatformError::Initialization(error.to_string()))?
            .as_raw();
        let attributes = ContextAttributesBuilder::new().build(Some(raw_window));
        let fallback_attributes = ContextAttributesBuilder::new()
            .with_context_api(ContextApi::Gles(None))
            .build(Some(raw_window));
        // SAFETY: `raw_window` comes from `window`, which is retained by this
        // presenter until every GL object has been destroyed.
        let not_current = unsafe {
            config
                .display()
                .create_context(&config, &attributes)
                .or_else(|_| {
                    config
                        .display()
                        .create_context(&config, &fallback_attributes)
                })
        }
        .map_err(|error| PlatformError::Initialization(error.to_string()))?;
        let surface_attributes = window
            .build_surface_attributes(Default::default())
            .map_err(|error| PlatformError::Initialization(error.to_string()))?;
        // SAFETY: the surface attributes were built from the retained winit
        // window and the surface is dropped before that window.
        let surface = unsafe {
            config
                .display()
                .create_window_surface(&config, &surface_attributes)
        }
        .map_err(|error| PlatformError::Initialization(error.to_string()))?;
        let context = not_current
            .make_current(&surface)
            .map_err(|error| PlatformError::Initialization(error.to_string()))?;
        let display = config.display();
        gl::load_with(|name| {
            CString::new(name)
                .ok()
                .map_or(std::ptr::null(), |name| display.get_proc_address(&name))
        });
        // A context can be created without the entry points this presenter
        // uses, for example Windows' GDI OpenGL 1.1 renderer. Report it as an
        // initialization failure before calling any missing function.
        let missing = missing_gl_functions();
        if !missing.is_empty() {
            return Err(PlatformError::Initialization(format!(
                "the OpenGL driver is too old, as it lacks {}",
                missing.join(", ")
            )));
        }
        let gles = matches!(context.context_api(), ContextApi::Gles(_));
        let (program, texture, vertex_array, vertex_buffer) = initialize_gl_objects(gles)?;
        let _ = surface.set_swap_interval(
            &context,
            SwapInterval::Wait(NonZeroU32::new(1).expect("one is nonzero")),
        );
        Ok((
            window.clone(),
            Self {
                surface,
                context,
                program,
                texture,
                texture_size: None,
                vertex_array,
                vertex_buffer,
                _window: window,
            },
        ))
    }

    fn present(
        &mut self,
        frame: &SoftwareFrame,
        physical: PhysicalSize<u32>,
    ) -> Result<(), PlatformError> {
        self.draw(frame, physical)?;
        self.surface
            .swap_buffers(&self.context)
            .map_err(|error| PlatformError::Presentation(error.to_string()))
    }

    /// Draws `frame` into the back buffer of this `physical`-sized surface.
    fn draw(
        &mut self,
        frame: &SoftwareFrame,
        physical: PhysicalSize<u32>,
    ) -> Result<(), PlatformError> {
        // Each window has its own context; make this one current before
        // touching GL state.
        self.context
            .make_current(&self.surface)
            .map_err(|error| PlatformError::Presentation(error.to_string()))?;
        self.surface.resize(
            &self.context,
            NonZeroU32::new(physical.width).expect("nonzero width checked"),
            NonZeroU32::new(physical.height).expect("nonzero height checked"),
        );
        validate_frame(frame)?;
        if (frame.width, frame.height) != (physical.width, physical.height) {
            return Err(PlatformError::Presentation(format!(
                "frame/surface size mismatch: frame={}x{}, surface={}x{}",
                frame.width, frame.height, physical.width, physical.height
            )));
        }
        let width = i32::try_from(frame.width)
            .map_err(|_| PlatformError::Presentation("frame width exceeds i32".into()))?;
        let height = i32::try_from(frame.height)
            .map_err(|_| PlatformError::Presentation("frame height exceeds i32".into()))?;
        let viewport_width = i32::try_from(physical.width)
            .map_err(|_| PlatformError::Presentation("surface width exceeds i32".into()))?;
        let viewport_height = i32::try_from(physical.height)
            .map_err(|_| PlatformError::Presentation("surface height exceeds i32".into()))?;
        // SAFETY: all names were created by this current context; the frame
        // slice was validated for a tightly packed RGBA upload below.
        unsafe {
            gl::Viewport(0, 0, viewport_width, viewport_height);
            gl::ClearColor(1.0, 1.0, 1.0, 1.0);
            gl::Clear(gl::COLOR_BUFFER_BIT);
            gl::UseProgram(self.program);
            gl::ActiveTexture(gl::TEXTURE0);
            gl::BindTexture(gl::TEXTURE_2D, self.texture);
            gl::PixelStorei(gl::UNPACK_ALIGNMENT, 1);
            gl::PixelStorei(gl::UNPACK_ROW_LENGTH, (frame.stride / 4) as i32);
            if self.texture_size != Some((frame.width, frame.height)) {
                gl::TexImage2D(
                    gl::TEXTURE_2D,
                    0,
                    gl::RGBA as i32,
                    width,
                    height,
                    0,
                    gl::RGBA,
                    gl::UNSIGNED_BYTE,
                    std::ptr::null(),
                );
                self.texture_size = Some((frame.width, frame.height));
            }
            gl::TexSubImage2D(
                gl::TEXTURE_2D,
                0,
                0,
                0,
                width,
                height,
                gl::RGBA,
                gl::UNSIGNED_BYTE,
                frame.pixels.as_ptr().cast(),
            );
            gl::BindVertexArray(self.vertex_array);
            gl::DrawArrays(gl::TRIANGLE_STRIP, 0, 4);
            gl::BindVertexArray(0);
            gl::PixelStorei(gl::UNPACK_ROW_LENGTH, 0);
        }
        Ok(())
    }
}

#[cfg(not(target_os = "macos"))]
fn initialize_gl_objects(gles: bool) -> Result<(u32, u32, u32, u32), PlatformError> {
    let vertex_source = if gles {
        "#version 300 es\nlayout(location=0) in vec2 position; layout(location=1) in vec2 uv; out vec2 texture_uv; void main(){ texture_uv=uv; gl_Position=vec4(position,0.0,1.0); }"
    } else {
        "#version 330 core\nlayout(location=0) in vec2 position; layout(location=1) in vec2 uv; out vec2 texture_uv; void main(){ texture_uv=uv; gl_Position=vec4(position,0.0,1.0); }"
    };
    let fragment_source = if gles {
        "#version 300 es\nprecision mediump float; in vec2 texture_uv; uniform sampler2D frame_texture; out vec4 color; void main(){ color=texture(frame_texture,texture_uv); }"
    } else {
        "#version 330 core\nin vec2 texture_uv; uniform sampler2D frame_texture; out vec4 color; void main(){ color=texture(frame_texture,texture_uv); }"
    };
    let vertex_shader = compile_shader(gl::VERTEX_SHADER, vertex_source)?;
    let fragment_shader = match compile_shader(gl::FRAGMENT_SHADER, fragment_source) {
        Ok(shader) => shader,
        Err(error) => {
            // SAFETY: the vertex shader belongs to the current context and is
            // no longer needed after the paired shader failed.
            unsafe { gl::DeleteShader(vertex_shader) };
            return Err(error);
        }
    };
    // SAFETY: the GL context is current, shader identifiers are valid, and all
    // buffer source pointers remain valid for the duration of their calls.
    unsafe {
        let program = gl::CreateProgram();
        gl::AttachShader(program, vertex_shader);
        gl::AttachShader(program, fragment_shader);
        gl::LinkProgram(program);
        gl::DeleteShader(vertex_shader);
        gl::DeleteShader(fragment_shader);
        check_program(program)?;

        let vertices: [f32; 16] = [
            -1.0, -1.0, 0.0, 1.0, 1.0, -1.0, 1.0, 1.0, -1.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0, 0.0,
        ];
        let mut vertex_array = 0;
        let mut vertex_buffer = 0;
        gl::GenVertexArrays(1, &mut vertex_array);
        gl::GenBuffers(1, &mut vertex_buffer);
        gl::BindVertexArray(vertex_array);
        gl::BindBuffer(gl::ARRAY_BUFFER, vertex_buffer);
        gl::BufferData(
            gl::ARRAY_BUFFER,
            isize::try_from(std::mem::size_of_val(&vertices)).expect("vertex data fits isize"),
            vertices.as_ptr().cast(),
            gl::STATIC_DRAW,
        );
        let stride = i32::try_from(4 * std::mem::size_of::<f32>()).expect("vertex stride fits i32");
        gl::EnableVertexAttribArray(0);
        gl::VertexAttribPointer(0, 2, gl::FLOAT, gl::FALSE, stride, std::ptr::null());
        gl::EnableVertexAttribArray(1);
        gl::VertexAttribPointer(
            1,
            2,
            gl::FLOAT,
            gl::FALSE,
            stride,
            (2 * std::mem::size_of::<f32>()) as *const _,
        );
        gl::BindVertexArray(0);

        let mut texture = 0;
        gl::GenTextures(1, &mut texture);
        gl::BindTexture(gl::TEXTURE_2D, texture);
        // Presentation is an exact 1:1 transfer of an already rasterized
        // physical frame. Nearest sampling prevents a driver from blending
        // adjacent pixels even if its fullscreen-quad convention differs.
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::NEAREST as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::NEAREST as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE as i32);
        gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE as i32);
        gl::UseProgram(program);
        let sampler = CString::new("frame_texture").expect("static string has no nul");
        gl::Uniform1i(gl::GetUniformLocation(program, sampler.as_ptr()), 0);
        Ok((program, texture, vertex_array, vertex_buffer))
    }
}

#[cfg(not(target_os = "macos"))]
fn compile_shader(kind: u32, source: &str) -> Result<u32, PlatformError> {
    let source = CString::new(source).expect("shader source has no nul");
    // SAFETY: the context is current, `source` is NUL terminated, and GL owns
    // the returned shader until it is explicitly deleted.
    unsafe {
        let shader = gl::CreateShader(kind);
        gl::ShaderSource(shader, 1, &source.as_ptr(), std::ptr::null());
        gl::CompileShader(shader);
        let mut success = 0;
        gl::GetShaderiv(shader, gl::COMPILE_STATUS, &mut success);
        if success == 0 {
            let message = shader_log(shader);
            gl::DeleteShader(shader);
            return Err(PlatformError::Initialization(format!(
                "OpenGL shader compilation failed: {message}"
            )));
        }
        Ok(shader)
    }
}

#[cfg(not(target_os = "macos"))]
unsafe fn shader_log(shader: u32) -> String {
    let mut length = 0;
    // SAFETY: `shader` is a live shader owned by the caller.
    unsafe { gl::GetShaderiv(shader, gl::INFO_LOG_LENGTH, &mut length) };
    let mut bytes = vec![0_u8; length.max(1) as usize];
    // SAFETY: `bytes` is writable for the reported log length.
    unsafe {
        gl::GetShaderInfoLog(
            shader,
            length,
            std::ptr::null_mut(),
            bytes.as_mut_ptr().cast(),
        )
    };
    String::from_utf8_lossy(&bytes)
        .trim_end_matches(char::from(0))
        .to_owned()
}

#[cfg(not(target_os = "macos"))]
unsafe fn program_log(program: u32) -> String {
    let mut length = 0;
    // SAFETY: `program` is a live program owned by the caller.
    unsafe { gl::GetProgramiv(program, gl::INFO_LOG_LENGTH, &mut length) };
    let mut bytes = vec![0_u8; length.max(1) as usize];
    // SAFETY: `bytes` is writable for the reported log length.
    unsafe {
        gl::GetProgramInfoLog(
            program,
            length,
            std::ptr::null_mut(),
            bytes.as_mut_ptr().cast(),
        )
    };
    String::from_utf8_lossy(&bytes)
        .trim_end_matches(char::from(0))
        .to_owned()
}

#[cfg(not(target_os = "macos"))]
fn check_program(program: u32) -> Result<(), PlatformError> {
    let mut success = 0;
    // SAFETY: `program` was returned by the current GL context.
    unsafe { gl::GetProgramiv(program, gl::LINK_STATUS, &mut success) };
    if success == 0 {
        // SAFETY: the program is still live and can be queried before deletion.
        let message = unsafe { program_log(program) };
        // SAFETY: the program belongs to the current context.
        unsafe { gl::DeleteProgram(program) };
        Err(PlatformError::Initialization(format!(
            "OpenGL program link failed: {message}"
        )))
    } else {
        Ok(())
    }
}

fn validate_frame(frame: &SoftwareFrame) -> Result<(), PlatformError> {
    if frame.viewport.physical_size() != (frame.width, frame.height)
        || frame.width == 0
        || frame.height == 0
        || frame.stride < frame.width as usize * 4
        || frame.stride % 4 != 0
        || frame.pixels.len() < frame.stride * frame.height as usize
        || frame.stride / 4 > i32::MAX as usize
    {
        Err(PlatformError::Presentation(
            "application returned an invalid software frame".into(),
        ))
    } else {
        Ok(())
    }
}

/// macOS shows software frames through Core Animation.
#[cfg(target_os = "macos")]
fn software_presenter(
    _display: &OwnedDisplayHandle,
    window: Arc<Window>,
) -> Result<Presenter, PlatformError> {
    LayerPresenter::new(window).map(Presenter::Layer)
}

#[cfg(not(target_os = "macos"))]
fn software_presenter(
    display: &OwnedDisplayHandle,
    window: Arc<Window>,
) -> Result<Presenter, PlatformError> {
    let context = SoftContext::new(display.clone())
        .map_err(|error| PlatformError::Initialization(error.to_string()))?;
    // Win32 (composited by DWM) keeps a window's pixels outside the damage.
    // An X11 window without a compositing manager loses the pixels of a
    // region another window uncovers, and its redraw cannot be told from
    // Div's own, so X11 presents the whole buffer each time.
    let present_damage = matches!(
        window.window_handle().map(|handle| handle.as_raw()),
        Ok(RawWindowHandle::Win32(_))
    );
    let surface = SoftSurface::new(&context, window)
        .map_err(|error| PlatformError::Presentation(error.to_string()))?;
    Ok(Presenter::Software {
        _context: context,
        surface,
        history: DamageHistory::default(),
        #[cfg(target_os = "windows")]
        bands: present_damage.then(windows_dib::Bands::default),
        present_damage,
    })
}

/// `error`, of starting OpenGL, with what the user of the computer can do.
#[cfg(not(target_os = "macos"))]
fn with_driver_advice(error: PlatformError) -> PlatformError {
    let advice = if cfg!(target_os = "windows") {
        "install the graphics driver from the maker of the graphics card"
    } else {
        "install an OpenGL driver, such as Mesa's: the package libgl1-mesa-dri on Debian and \
         Ubuntu, mesa-dri-drivers on Fedora"
    };
    match error {
        PlatformError::Initialization(message) => PlatformError::Initialization(format!(
            "OpenGL cannot be used: {message}. To use it, {advice}. The backends `Auto` and \
             `Software` draw without it"
        )),
        other => other,
    }
}

fn initialize_presenter(
    event_loop: &ActiveEventLoop,
    display: &OwnedDisplayHandle,
    options: &WindowOptions,
) -> Result<(Arc<Window>, Presenter, BackendStatus), PlatformError> {
    let attributes = WindowAttributes::default()
        .with_title(options.title.clone())
        .with_inner_size(LogicalSize::new(options.width, options.height))
        .with_resizable(options.resizable)
        .with_decorations(options.decorations)
        .with_maximized(options.maximized)
        .with_fullscreen(options.fullscreen.then_some(Fullscreen::Borderless(None)))
        .with_visible(false);
    let attributes = match options.min_size {
        Some((width, height)) => attributes.with_min_inner_size(LogicalSize::new(width, height)),
        None => attributes,
    };
    let attributes = match options.max_size {
        Some((width, height)) => attributes.with_max_inner_size(LogicalSize::new(width, height)),
        None => attributes,
    };
    let attributes = crate::native_window_icon::attributes(event_loop, options, attributes);
    #[cfg(target_os = "macos")]
    if options.backend == BackendPreference::OpenGl {
        return Err(PlatformError::Initialization(
            "Div has no OpenGL windows on macOS".into(),
        ));
    }
    #[cfg(not(target_os = "macos"))]
    if options.backend == BackendPreference::OpenGl {
        let (window, presenter) =
            OpenGlPresenter::new(event_loop, attributes.clone()).map_err(with_driver_advice)?;
        return Ok((
            window,
            Presenter::OpenGl(presenter),
            BackendStatus {
                active: BackendPreference::OpenGl,
                fallback_reason: None,
            },
        ));
    }
    let window = Arc::new(
        event_loop
            .create_window(attributes)
            .map_err(|error| PlatformError::Window(error.to_string()))?,
    );
    #[cfg(all(feature = "startup-timing", target_os = "windows"))]
    crate::startup::mark("window");
    let presenter = software_presenter(display, window.clone())?;
    Ok((
        window,
        presenter,
        BackendStatus {
            active: BackendPreference::Software,
            fallback_reason: None,
        },
    ))
}

impl ClipboardBackend for NativeClipboard {
    fn load(&self) -> Result<String, PlatformError> {
        NativeClipboard::load(self)
    }

    fn store(&self, text: String) -> Result<(), PlatformError> {
        NativeClipboard::store_content(self, ClipboardContent::from_text(text))
    }

    fn load_content(&self) -> Result<ClipboardContent, PlatformError> {
        NativeClipboard::load_content(self)
    }

    fn store_content(&self, content: ClipboardContent) -> Result<(), PlatformError> {
        NativeClipboard::store_content(self, content)
    }
}

impl NativeClipboard {
    #[cfg(target_os = "windows")]
    fn new(_display: &OwnedDisplayHandle) -> Result<Self, PlatformError> {
        Ok(Self::Windows(crate::windows_clipboard::WindowsClipboard))
    }

    #[cfg(target_os = "macos")]
    fn new(_display: &OwnedDisplayHandle) -> Result<Self, PlatformError> {
        Ok(Self::Mac(crate::macos::clipboard::MacClipboard::general()))
    }

    #[cfg(target_os = "linux")]
    fn new(display: &OwnedDisplayHandle) -> Result<Self, PlatformError> {
        let handle = display
            .display_handle()
            .map_err(|error| PlatformError::Initialization(error.to_string()))?;
        match handle.as_raw() {
            RawDisplayHandle::Xlib(_) | RawDisplayHandle::Xcb(_) => {
                let reader = x11_clipboard::Clipboard::new()
                    .map(Box::new)
                    .map_err(|error| PlatformError::Initialization(error.to_string()))?;
                let owner = crate::x11_selection::SelectionOwner::new()
                    .map_err(|error| PlatformError::Initialization(error.to_string()))?;
                Ok(Self::X11 { reader, owner })
            }
            other => Err(PlatformError::Initialization(format!(
                "unsupported Linux clipboard display {other:?}"
            ))),
        }
    }

    fn load(&self) -> Result<String, PlatformError> {
        match self {
            #[cfg(target_os = "windows")]
            Self::Windows(clipboard) => clipboard.load().map_err(PlatformError::Application),
            #[cfg(target_os = "macos")]
            Self::Mac(clipboard) => clipboard.load().map_err(PlatformError::Application),
            #[cfg(target_os = "linux")]
            Self::X11 {
                reader: clipboard, ..
            } => {
                let atoms = &clipboard.getter.atoms;
                clipboard
                    .load(
                        atoms.clipboard,
                        atoms.utf8_string,
                        atoms.property,
                        crate::x11::PASTE_LIMIT,
                    )
                    .map_err(|error| PlatformError::Application(error.to_string()))
                    .and_then(crate::x11::clipboard_text)
            }
        }
    }

    /// The text and the HTML. A clipboard with neither is no error.
    fn load_content(&self) -> Result<ClipboardContent, PlatformError> {
        match self {
            #[cfg(target_os = "windows")]
            Self::Windows(clipboard) => {
                clipboard.load_content().map_err(PlatformError::Application)
            }
            #[cfg(target_os = "macos")]
            Self::Mac(clipboard) => Ok(clipboard.load_content()),
            #[cfg(target_os = "linux")]
            Self::X11 { reader, .. } => crate::x11::load_content(reader)
                .map_err(|error| PlatformError::Application(error.to_string())),
        }
    }

    fn store_content(&self, content: ClipboardContent) -> Result<(), PlatformError> {
        match self {
            #[cfg(target_os = "windows")]
            Self::Windows(clipboard) => clipboard
                .store_content(&content)
                .map_err(PlatformError::Application),
            #[cfg(target_os = "macos")]
            Self::Mac(clipboard) => clipboard
                .store_content(&content)
                .map_err(PlatformError::Application),
            #[cfg(target_os = "linux")]
            Self::X11 { owner, .. } => owner
                .store(content)
                .map_err(|error| PlatformError::Application(error.to_string())),
        }
    }

    /// Leave what this app copied with the desktop before the app ends.
    /// Windows and macOS hold it themselves.
    fn hand_over(&self) {
        match self {
            #[cfg(target_os = "windows")]
            Self::Windows(_) => {}
            #[cfg(target_os = "macos")]
            Self::Mac(_) => {}
            #[cfg(target_os = "linux")]
            Self::X11 { reader, owner } => {
                if let Err(error) = crate::x11::hand_over(reader, owner) {
                    window_recovery::stderr("handing over the clipboard", &error.to_string());
                }
            }
        }
    }
}

#[derive(Default)]
struct ImeState {
    #[cfg(any(test, target_os = "linux", target_os = "windows"))]
    pending_clear: bool,
    enabled: bool,
    focused: bool,
    composing: bool,
}

#[cfg(target_os = "linux")]
#[path = "ibus.rs"]
mod ibus;
#[path = "ibus_events.rs"]
mod ibus_events;
#[cfg(any(test, target_os = "linux"))]
#[path = "ibus_focus.rs"]
mod ibus_focus;
#[path = "preedit.rs"]
mod preedit;
#[cfg(any(test, target_os = "linux", target_os = "windows"))]
#[path = "xim_clear.rs"]
mod xim_clear;
#[cfg(test)]
#[path = "xim_tests.rs"]
mod xim_tests;

impl ImeState {
    /// The application ends a composition itself when its window loses the
    /// focus; what the input method still sends for it is dropped here.
    fn focus_changed(&mut self, focused: bool) {
        self.focused = focused;
        if !focused {
            self.composing = false;
        }
    }

    fn events(&mut self, ime: Ime) -> Vec<PlatformEvent> {
        match ime {
            Ime::Enabled => {
                self.enabled = true;
                Vec::new()
            }
            Ime::Disabled => {
                self.enabled = false;
                if std::mem::take(&mut self.composing) {
                    vec![PlatformEvent::CompositionEnd(String::new())]
                } else {
                    Vec::new()
                }
            }
            Ime::Preedit(text, _) if self.enabled && self.focused => {
                let mut events = Vec::new();
                if !self.composing && !text.is_empty() {
                    self.composing = true;
                    events.push(PlatformEvent::CompositionStart);
                }
                if self.composing {
                    events.push(PlatformEvent::CompositionUpdate(text));
                }
                events
            }
            Ime::Commit(text) if self.enabled && self.focused => {
                if ibus_events::shortcut(&text) {
                    return self.cancel_preview();
                }
                vec![if std::mem::take(&mut self.composing) {
                    PlatformEvent::CompositionEnd(text)
                } else {
                    PlatformEvent::TextInput(text)
                }]
            }
            Ime::Preedit(_, _) | Ime::Commit(_) => Vec::new(),
        }
    }
}

mod visibility;
mod window_drawing;

/// One native window and the application object that draws it.
/// The application and the GPU renderer drop before the native window.
struct WindowState {
    id: crate::WindowId,
    application: Box<dyn PlatformApplication>,
    options: WindowOptions,
    #[cfg(any(
        all(feature = "metal", target_os = "macos"),
        all(feature = "vulkan", not(target_os = "macos"))
    ))]
    gpu: window_drawing::Drawing,
    window: Arc<Window>,
    presenter: Option<Presenter>,
    accessibility: AccessibilityAdapter,
    window_name: window_name::WindowName,
    accessibility_active: bool,
    cursor: LogicalPosition<f64>,
    /// The mouse buttons held since a press in this window.
    mouse: MouseButtons,
    /// Files dragged in from outside hover over the window.
    file_hover: bool,
    /// The popups shown in windows of their own.
    popups: Vec<crate::popup_windows::PopupWindow>,
    /// The work area last sent as [`PlatformEvent::ScreenArea`].
    screen_area: Option<(f32, f32, f32, f32)>,
    scale_factor: f64,
    modifiers: Modifiers,
    held_modifiers: crate::key_names::HeldModifiers,
    /// The state last sent as [`PlatformEvent::StatusChanged`].
    status: Option<WindowStatus>,
    ime: ImeState,
    #[cfg(target_os = "linux")]
    ibus: ibus::Input,
    /// Where the focused text field's caret was at the last frame.
    text_input: Option<crate::TextInputArea>,
    presented_frames: u64,
    occluded: bool,
    presentation_failures: PresentationFailures,
    /// Damage after a discarded frame is not relative to the visible frame.
    discarded_frame: bool,
    /// A retry was already requested for a stale frame at this size/scale.
    retry_viewport: Option<div_geometry::ViewportMetrics>,
    /// The last frame round this window drew in.
    drawn_round: u64,
    pacer: FramePacer,
    /// A frame was asked for before the next one was due.
    redraw_wanted: Cell<bool>,
    pending_frame: Cell<callback_frame::Pending>,
    /// The native menu bar, kept alive while it is attached.
    #[cfg(all(feature = "menu", target_os = "windows"))]
    menu: Option<muda::Menu>,
    /// What the menu bar shows behind the app's own menu while this window
    /// has the focus.
    #[cfg(target_os = "macos")]
    menu: Vec<crate::MenuEntry>,
    #[cfg(target_os = "macos")]
    fullscreen: Option<crate::macos::fullscreen::Transition>,
    /// What the app asked for while the window was on its way into or out of
    /// fullscreen.
    #[cfg(target_os = "macos")]
    held_changes: Vec<WindowChange>,
}

#[cfg(all(feature = "windows", target_os = "windows"))]
impl Drop for WindowState {
    fn drop(&mut self) {
        self.popups.clear();
        crate::popup_windows::hide(&self.window);
    }
}

impl WindowState {
    fn open(
        event_loop: &ActiveEventLoop,
        display: &OwnedDisplayHandle,
        proxy: &EventLoopProxy<UserEvent>,
        id: crate::WindowId,
        options: WindowOptions,
        application: Box<dyn PlatformApplication>,
    ) -> Result<(Self, BackendStatus), PlatformError> {
        #[cfg(all(feature = "startup-timing", target_os = "windows"))]
        crate::startup::mark("opening");
        let (window, presenter, status) = initialize_presenter(event_loop, display, &options)?;
        #[cfg(all(feature = "startup-timing", target_os = "windows"))]
        crate::startup::mark("presenter");
        #[cfg(all(feature = "windows", target_os = "windows"))]
        if let Ok(raw_window_handle::RawWindowHandle::Win32(handle)) =
            window.window_handle().map(|handle| handle.as_raw())
        {
            let proxy = proxy.clone();
            crate::preferences::windows::watch_settings(
                handle.hwnd.get() as _,
                Box::new(move || {
                    let _ = proxy.send_event(UserEvent::SettingsChanged);
                }),
            );
        }
        #[cfg(target_os = "macos")]
        if let Some(view) = crate::macos::view_of(&window) {
            let proxy = proxy.clone();
            crate::macos::inserted_text::watch(&view, move |view, text| {
                let view = view as usize;
                let _ = proxy.send_event(UserEvent::Inserted { view, text });
            });
        }
        #[cfg(target_os = "macos")]
        let fullscreen = crate::macos::view_of(&window)
            .and_then(|view| view.window())
            .map(|native| {
                let proxy = proxy.clone();
                crate::macos::fullscreen::Transition::watch(&native, move || {
                    let _ = proxy.send_event(UserEvent::FullscreenDone(id));
                })
            });
        // AccessKit requires its adapter before the window is first shown.
        let accessibility =
            AccessibilityAdapter::with_event_loop_proxy(event_loop, &window, proxy.clone());
        #[cfg(all(feature = "startup-timing", target_os = "windows"))]
        crate::startup::mark("adapter");
        #[cfg(all(feature = "startup-timing", target_os = "windows"))]
        crate::startup::show_unless_hidden(&window);
        #[cfg(not(all(feature = "startup-timing", target_os = "windows")))]
        window.set_visible(true);
        Ok((
            Self {
                id,
                application,
                #[cfg(any(
                    all(feature = "metal", target_os = "macos"),
                    all(feature = "vulkan", not(target_os = "macos"))
                ))]
                gpu: window_drawing::Drawing::new(options.backend),
                options,
                scale_factor: window.scale_factor(),
                window,
                presenter: Some(presenter),
                accessibility,
                accessibility_active: false,
                window_name: Default::default(),
                cursor: LogicalPosition::new(0.0, 0.0),
                mouse: MouseButtons::default(),
                file_hover: false,
                popups: Vec::new(),
                screen_area: None,
                modifiers: Modifiers::default(),
                held_modifiers: Default::default(),
                status: None,
                ime: ImeState::default(),
                #[cfg(target_os = "linux")]
                ibus: Default::default(),
                text_input: None,
                presented_frames: 0,
                occluded: false,
                presentation_failures: PresentationFailures::default(),
                discarded_frame: false,
                retry_viewport: None,
                drawn_round: 0,
                pacer: FramePacer::default(),
                redraw_wanted: Cell::new(false),
                pending_frame: Cell::default(),
                #[cfg(all(feature = "menu", target_os = "windows"))]
                menu: None,
                #[cfg(target_os = "macos")]
                menu: Vec::new(),
                #[cfg(target_os = "macos")]
                fullscreen,
                #[cfg(target_os = "macos")]
                held_changes: Vec::new(),
            },
            status,
        ))
    }

    /// Tell a newly opened window's application its backend and size.
    fn start(&mut self, status: BackendStatus) -> Result<(), PlatformError> {
        self.send(PlatformEvent::BackendChanged(status))?;
        let physical = self.window.inner_size();
        self.resize(physical);
        self.send_screen_area();
        self.send_status();
        Ok(())
    }

    /// Tell the application how the system shows the window, when that
    /// changed.
    fn send_status(&mut self) {
        let status = WindowStatus {
            maximized: self.is_maximized(),
            minimized: self.window.is_minimized() == Some(true),
            fullscreen: self.window.fullscreen().is_some(),
            focused: self.window.has_focus(),
        };
        if self.status != Some(status) {
            self.status = Some(status);
            window_recovery::send(
                self.application.as_mut(),
                PlatformEvent::StatusChanged(status),
            );
            self.request_redraw();
        }
    }

    fn is_maximized(&self) -> bool {
        #[cfg(all(feature = "macos", target_os = "macos"))]
        if !crate::macos::fills_its_screen(&self.window) {
            return false;
        }
        self.window.is_maximized()
    }

    fn request_size(&mut self, (width, height): (f64, f64)) {
        let size = LogicalSize::<f64>::new(width, height);
        // Some systems apply the size at once and send no event.
        if let Some(size) = self.window.request_inner_size(size) {
            self.resize(size);
        }
    }

    /// Bring the window within new limits. Windows applies them only while
    /// the user drags an edge.
    fn keep_limits(&mut self) {
        if self.is_maximized() || self.window.fullscreen().is_some() {
            return;
        }
        let size = self
            .window
            .inner_size()
            .to_logical::<f64>(self.scale_factor);
        let size = (size.width, size.height);
        let limited = self.options.within_limits(size);
        if size.0 > 0.0 && limited != size {
            self.request_size(limited);
        }
    }

    fn change(&mut self, change: WindowChange) {
        #[cfg(target_os = "macos")]
        {
            self.held_changes.push(change);
            self.apply_held_changes();
        }
        #[cfg(not(target_os = "macos"))]
        self.apply_change(change);
        self.send_status();
    }

    /// Apply the changes in their order, up to one that sends the window into
    /// or out of fullscreen: the rest waits until it is there.
    #[cfg(target_os = "macos")]
    fn apply_held_changes(&mut self) {
        let fullscreen = self.fullscreen.take();
        let under_way = || fullscreen.as_ref().is_some_and(|way| way.is_under_way());
        while !self.held_changes.is_empty() && !under_way() {
            let change = self.held_changes.remove(0);
            let before = self.window.fullscreen().is_some();
            self.apply_change(change);
            if let Some(way) = &fullscreen {
                if self.window.fullscreen().is_some() != before {
                    way.begin();
                }
            }
        }
        self.fullscreen = fullscreen;
    }

    fn apply_change(&mut self, change: WindowChange) {
        let logical = |(width, height)| LogicalSize::<f64>::new(width, height);
        let window = self.window.clone();
        match change {
            WindowChange::Size(width, height) => {
                self.request_size(self.options.within_limits((width, height)));
            }
            WindowChange::MinSize(size) => {
                self.options.min_size = size;
                window.set_min_inner_size(size.map(logical));
                self.keep_limits();
            }
            WindowChange::MaxSize(size) => {
                self.options.max_size = size;
                window.set_max_inner_size(size.map(logical));
                self.keep_limits();
            }
            WindowChange::Resizable(resizable) => window.set_resizable(resizable),
            WindowChange::Decorations(decorations) => window.set_decorations(decorations),
            WindowChange::Maximize => window.set_maximized(true),
            WindowChange::Minimize => window.set_minimized(true),
            WindowChange::Restore => {
                if window.is_minimized() == Some(true) {
                    window.set_minimized(false);
                } else if window.fullscreen().is_some() {
                    window.set_fullscreen(None);
                } else {
                    window.set_maximized(false);
                }
            }
            WindowChange::Fullscreen(fullscreen) => {
                window.set_fullscreen(fullscreen.then_some(Fullscreen::Borderless(None)));
            }
        }
    }

    /// Tell the application where popups may go, when that changed.
    fn send_screen_area(&mut self) {
        let area = crate::popup_windows::screen_area(&self.window, self.scale_factor);
        if area.is_none() || area == self.screen_area {
            return;
        }
        self.screen_area = area;
        if let Some((x, y, width, height)) = area {
            let _ = self.send(PlatformEvent::ScreenArea {
                x,
                y,
                width,
                height,
            });
        }
    }

    /// Show the popups the application has after a frame.
    fn sync_popups(&mut self, event_loop: &ActiveEventLoop, display: &OwnedDisplayHandle) {
        let Some(Some(frames)) =
            window_recovery::call(self.application.as_mut(), "popup frames", |app| {
                app.popup_frames()
            })
        else {
            return;
        };
        let result = crate::popup_windows::sync(
            &mut self.popups,
            frames,
            &self.window,
            self.scale_factor,
            event_loop,
            display,
        );
        if let Err(error) = result {
            self.popups.clear();
            self.application
                .report_application_error("showing a popup", &error.to_string());
        }
    }

    /// Do `action` with the pointer at `cursor`, then put back where it was
    /// over this window. The system doesn't tell of a pointer that comes back
    /// from a popup to the very pixel it left, so a press there needs the
    /// window's own position.
    fn with_cursor<T>(
        &mut self,
        cursor: LogicalPosition<f64>,
        action: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let own = std::mem::replace(&mut self.cursor, cursor);
        let result = action(self);
        self.cursor = own;
        result
    }

    /// An event of the popup window `index`. The pointer over it reaches the
    /// application in the owner's coordinates; the keyboard stays with the
    /// owner, which keeps the focus.
    fn popup_event(
        &mut self,
        index: usize,
        event: WindowEvent,
        display: &OwnedDisplayHandle,
        started: Instant,
    ) -> Result<(), PlatformError> {
        match event {
            WindowEvent::RedrawRequested if !self.drawable() => return Ok(()),
            WindowEvent::RedrawRequested => self.popups[index].present(),
            WindowEvent::CursorMoved { position, .. } => {
                let popup = &mut self.popups[index];
                popup.cursor = popup
                    .from_owner(position, self.scale_factor)
                    .to_logical(self.scale_factor);
                let cursor = popup.cursor;
                self.with_cursor(cursor, |owner| {
                    owner.end_missed_press(false)?;
                    owner.pointer(PointerPhase::Move, PointerButton::Other(0))
                })?;
                if let Some(icon) =
                    window_recovery::call(self.application.as_mut(), "cursor lookup", |app| {
                        app.cursor_icon(cursor.x as f32, cursor.y as f32)
                    })
                {
                    if let Some(popup) = self.popups.get(index) {
                        popup.show_cursor(icon);
                    }
                }
                self.request_redraw();
                Ok(())
            }
            event @ (WindowEvent::MouseInput { .. } | WindowEvent::MouseWheel { .. }) => {
                let cursor = self.popups[index].cursor;
                self.with_cursor(cursor, |owner| owner.handle_event(event, display, started))
            }
            WindowEvent::Touch(mut touch) => {
                touch.location = self.popups[index].from_owner(touch.location, self.scale_factor);
                self.handle_event(WindowEvent::Touch(touch), display, started)
            }
            // The pointer goes back to the owner or elsewhere: the owner's
            // own events and a press outside, which closes the popup, tell.
            _ => Ok(()),
        }
    }

    fn send(&mut self, event: PlatformEvent) -> Result<(), PlatformError> {
        window_recovery::send(self.application.as_mut(), event);
        Ok(())
    }

    /// Where the system's cursor is over this window, in logical pixels.
    /// While files are dragged over the window it gets no mouse moves: on
    /// Windows from the system's drag loop, on X11 because the program they
    /// come from has grabbed the pointer. So the cursor is asked for.
    fn system_cursor(&self) -> Option<LogicalPosition<f64>> {
        #[cfg(all(feature = "windows", target_os = "windows"))]
        {
            use windows_sys::Win32::Foundation::POINT;
            use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
            use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
            let Ok(raw_window_handle::RawWindowHandle::Win32(handle)) =
                self.window.window_handle().map(|handle| handle.as_raw())
            else {
                return None;
            };
            let mut point = POINT { x: 0, y: 0 };
            // SAFETY: both calls write only the `POINT` passed, and the
            // window handle is this live window's.
            let found = unsafe {
                GetCursorPos(&mut point) != 0
                    && ScreenToClient(handle.hwnd.get() as _, &mut point) != 0
            };
            found.then(|| {
                winit::dpi::PhysicalPosition::new(f64::from(point.x), f64::from(point.y))
                    .to_logical(self.scale_factor)
            })
        }
        #[cfg(target_os = "macos")]
        {
            crate::macos::cursor_position(&self.window)
        }
        #[cfg(target_os = "linux")]
        {
            let handle = self.window.window_handle().ok()?;
            let window = crate::NativeWindow::from_raw(handle.as_raw()).x11()?;
            let (x, y) = crate::x11::pointer(u32::try_from(window).ok()?, self.scale_factor)?;
            Some(LogicalPosition::new(x, y))
        }
    }

    /// Tell the application where dragged files are: the system's cursor
    /// where it can be read, else the last pointer position.
    fn send_file_drag_point(&mut self) {
        if let Some(cursor) = self.system_cursor() {
            self.cursor = cursor;
        }
        let _ = self.send(PlatformEvent::FileDragMoved {
            x: self.cursor.x as f32,
            y: self.cursor.y as f32,
        });
    }

    /// While files hover, follow the cursor. Returns whether to look again.
    fn poll_file_drag(&mut self) -> bool {
        if !self.file_hover {
            return false;
        }
        if let Some(cursor) = self.system_cursor() {
            if cursor != self.cursor {
                self.cursor = cursor;
                let _ = self.send(PlatformEvent::FileDragMoved {
                    x: cursor.x as f32,
                    y: cursor.y as f32,
                });
                self.request_redraw();
            }
        }
        true
    }

    /// Replace the window's native menu bar with `entries`.
    #[cfg(all(feature = "menu", target_os = "windows"))]
    fn set_menu(&mut self, entries: &[crate::MenuEntry]) -> Result<(), PlatformError> {
        let hwnd = match self.window.window_handle().map(|handle| handle.as_raw()) {
            Ok(raw_window_handle::RawWindowHandle::Win32(handle)) => handle.hwnd.get(),
            _ => {
                return Err(PlatformError::Window(
                    "the window has no Win32 handle".into(),
                ))
            }
        };
        if let Some(previous) = self.menu.take() {
            // SAFETY: `hwnd` is this window's live handle, which `previous`
            // was attached to.
            let _ = unsafe { previous.remove_for_hwnd(hwnd as _) };
        }
        if entries.is_empty() {
            return Ok(());
        }
        let menu = muda::Menu::new();
        for entry in entries {
            native_menu::append_to_menu(&menu, self.id, entry)?;
        }
        // SAFETY: `hwnd` is this window's live handle; the menu is removed
        // or dropped with this state before the window is destroyed.
        unsafe { menu.init_for_hwnd(hwnd as _) }
            .map_err(|error| PlatformError::Window(error.to_string()))?;
        self.menu = Some(menu);
        Ok(())
    }

    fn resize(&mut self, physical: PhysicalSize<u32>) {
        self.retry_viewport = None;
        #[cfg(not(target_os = "macos"))]
        if let Some(Presenter::Software { history, .. }) = &mut self.presenter {
            history.window_sized(physical.width, physical.height);
        }
        if let Some(viewport) = window_recovery::viewport(physical, self.scale_factor) {
            window_recovery::send(self.application.as_mut(), PlatformEvent::Resized(viewport));
            self.request_redraw();
        }
    }

    /// Ask for a frame. One that is not due yet waits for
    /// [`Runtime::request_frames`], which runs before the loop sleeps.
    fn request_redraw(&self) {
        self.pending_frame.set(callback_frame::Pending::Repaint);
        #[cfg(all(feature = "startup-timing", windows))]
        if crate::startup::hidden() {
            self.redraw_wanted.set(true);
            return;
        }
        if self.frame_wait(Instant::now()).is_some() {
            self.redraw_wanted.set(true);
        } else {
            self.window.request_redraw();
        }
    }

    /// Wait for the next frame in the event loop so input can wake us.
    fn is_paced(&self) -> bool {
        // A successful direct presentation releases the software presenter.
        // Submitting another Vulkan frame immediately can block the window
        // thread until the FIFO swapchain has a free image.
        #[cfg(all(windows, feature = "vulkan"))]
        if self.presenter.is_none() {
            return true;
        }
        #[cfg(target_os = "macos")]
        {
            matches!(self.presenter, Some(Presenter::Layer(_)))
        }
        #[cfg(not(target_os = "macos"))]
        {
            matches!(self.presenter, Some(Presenter::Software { .. }))
        }
    }

    /// When this window's next frame is due, or none if it may draw now.
    fn frame_wait(&self, now: Instant) -> Option<Instant> {
        self.is_paced().then(|| self.pacer.wait(now)).flatten()
    }

    /// A frame starts: count the time to the next one from here.
    fn start_frame(&mut self) {
        self.redraw_wanted.set(false);
        if self.is_paced() {
            let refresh = self
                .window
                .current_monitor()
                .and_then(|monitor| monitor.refresh_rate_millihertz());
            self.pacer.start(Instant::now(), frame_interval(refresh));
        }
    }

    fn wants_frame(&self) -> bool {
        self.application.is_animating() || self.application.needs_redraw()
    }

    /// Whether this window takes part in frame rounds. A minimized window
    /// may never be asked to paint, so it would stall the others.
    fn in_frame_round(&self) -> bool {
        self.wants_frame() && self.drawable()
    }

    fn update_accessibility(&mut self) -> Result<(), PlatformError> {
        if self.accessibility_active {
            if let Some(update) = window_recovery::call(
                self.application.as_mut(),
                "accessibility tree update",
                |app| app.accessibility_update(),
            ) {
                let update = self.window_name.apply(&self.options.title, update);
                self.accessibility.update_if_active(|| update);
            }
        }
        Ok(())
    }

    /// Tell a screen reader what no frame is going to tell it, such as a
    /// message that shows nothing on the page.
    fn update_accessibility_without_frame(&mut self) -> Result<(), PlatformError> {
        if self.accessibility_active
            && !self.redraw_wanted.get()
            && !self.in_frame_round()
            && self.application.accessibility_changed()
        {
            self.update_accessibility()?;
        }
        Ok(())
    }

    fn draw_frame(
        &mut self,
        display: &OwnedDisplayHandle,
        started: Instant,
        allow_skip: bool,
    ) -> Result<(), PlatformError> {
        self.start_frame();
        if window_recovery::viewport(self.window.inner_size(), self.scale_factor).is_none() {
            return Ok(());
        }
        let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
        let Some(mut frame) = self.draw_application(elapsed_ms, allow_skip)? else {
            return Ok(());
        };
        #[cfg(any(
            all(feature = "metal", target_os = "macos"),
            all(feature = "vulkan", not(target_os = "macos"))
        ))]
        if self.presenter.is_none() {
            self.presenter = Some(software_presenter(display, self.window.clone())?);
            frame.damage = None;
        }
        let physical = self.window.inner_size();
        match window_recovery::frame_fit(&frame, physical, self.scale_factor) {
            FrameFit::Hidden => {
                self.discarded_frame = true;
                return Ok(());
            }
            FrameFit::Stale(viewport) => {
                self.discarded_frame = true;
                if self.retry_viewport != Some(viewport) {
                    self.retry_viewport = Some(viewport);
                    self.send(PlatformEvent::Resized(viewport))?;
                    self.request_redraw();
                }
                return Ok(());
            }
            FrameFit::Fits => self.retry_viewport = None,
        }
        if self.discarded_frame {
            frame.damage = None;
        }
        let result = match self.presenter.as_mut() {
            #[cfg(target_os = "macos")]
            Some(Presenter::Layer(presenter)) => {
                validate_frame(&frame).and_then(|()| presenter.present(frame, self.scale_factor))
            }
            #[cfg(not(target_os = "macos"))]
            Some(Presenter::OpenGl(presenter)) => presenter.present(&frame, physical),
            #[cfg(not(target_os = "macos"))]
            Some(Presenter::Software {
                surface,
                history,
                present_damage,
                #[cfg(target_os = "windows")]
                bands,
                ..
            }) => {
                history.start();
                (|| {
                    #[cfg(target_os = "windows")]
                    if let Some(transfer) = bands.as_mut().filter(|_| {
                        u64::from(physical.width) * u64::from(physical.height) >= 256 * 1024
                    }) {
                        crate::damage::validate_pixels(&frame, physical.width, physical.height)?;
                        if transfer.present(&self.window, &frame, history) {
                            history.presented(frame);
                            return Ok(());
                        }
                        // Repaint the whole window if a transfer failed
                        // partway through, then keep using the surface.
                        *bands = None;
                        history.clear();
                    }
                    surface
                        .resize(
                            NonZeroU32::new(physical.width).expect("nonzero width checked"),
                            NonZeroU32::new(physical.height).expect("nonzero height checked"),
                        )
                        .map_err(|error| PlatformError::Presentation(error.to_string()))?;
                    let buffer = surface
                        .buffer_mut()
                        .map_err(|error| PlatformError::Presentation(error.to_string()))?;
                    present_software(buffer, physical, frame, history, *present_damage)
                })()
            }
            None => Err(PlatformError::Presentation(
                "presentation backend is unavailable".into(),
            )),
        };
        if let Err(error) = result {
            self.discarded_frame = true;
            // macOS has no other backend to fall back to.
            #[cfg(target_os = "macos")]
            let _ = display;
            #[cfg(not(target_os = "macos"))]
            if self.options.backend == BackendPreference::Auto
                && matches!(self.presenter, Some(Presenter::OpenGl(_)))
            {
                self.presenter.take();
                self.presenter = Some(software_presenter(display, self.window.clone())?);
                self.presentation_failures.reset();
                let status = BackendStatus {
                    active: BackendPreference::Software,
                    fallback_reason: Some(error.to_string()),
                };
                self.send(PlatformEvent::BackendChanged(status))?;
                self.request_redraw();
                return Ok(());
            }
            if self.presentation_failures.fatal() {
                return Err(error);
            }
            self.request_redraw();
            return Ok(());
        }
        self.presented(elapsed_ms)
    }

    /// Turn input methods on for the focused text field, and put their window
    /// at its caret.
    fn update_text_input(&mut self) -> Result<(), PlatformError> {
        let Some(area) = window_recovery::call(self.application.as_mut(), "IME geometry", |app| {
            app.text_input_area()
        }) else {
            return Ok(());
        };
        #[cfg(target_os = "linux")]
        if self.update_ibus(area) {
            self.text_input = area;
            return Ok(());
        }
        if area == self.text_input {
            return Ok(());
        }
        let allowed = |area: Option<crate::TextInputArea>| area.is_some_and(|area| !area.password);
        if allowed(area) != allowed(self.text_input) {
            self.window.set_ime_allowed(allowed(area));
        }
        if let Some(area) = area {
            self.window.set_ime_cursor_area(
                LogicalPosition::new(area.x, area.y),
                winit::dpi::LogicalSize::new(area.width, area.height),
            );
        }
        self.text_input = area;
        Ok(())
    }

    fn handle_key(&mut self, event: winit::event::KeyEvent) -> Result<(), PlatformError> {
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        if event.state == ElementState::Pressed {
            self.finish_xim_clear();
        }
        #[cfg(target_os = "linux")]
        let Some(event) = ibus_focus::unconsumed(event, |key| self.ibus_key(key)) else {
            return Ok(());
        };
        let pressed = event.state == ElementState::Pressed;
        let key_text = crate::key_names::event_key_text(&event, self.modifiers.shift);
        let physical = crate::key_names::physical(&event.physical_key, event.location);
        let modifiers =
            self.held_modifiers
                .apply(key_text.as_deref(), &physical, pressed, self.modifiers);
        window_recovery::call(self.application.as_mut(), "a keyboard event", |app| {
            app.key_input(crate::KeyboardInput {
                phase: if pressed {
                    KeyPhase::Down
                } else {
                    KeyPhase::Up
                },
                key_code: crate::key_names::key_code(&event),
                key_text,
                text: event.text.as_ref().map(ToString::to_string),
                modifiers,
                repeat: event.repeat,
                physical,
            })
        });
        self.request_redraw();
        Ok(())
    }

    fn handle_accessibility_event(
        &mut self,
        event: AccessibilityEvent,
    ) -> Result<(), PlatformError> {
        match event {
            AccessibilityEvent::InitialTreeRequested => {
                self.accessibility_active = true;
                window_recovery::call(
                    self.application.as_mut(),
                    "the start of a screen reader",
                    |app| app.accessibility_requested(),
                );
                self.update_accessibility()
            }
            AccessibilityEvent::ActionRequested(request) => {
                window_recovery::call(
                    self.application.as_mut(),
                    "an accessibility action",
                    |app| app.accessibility_action(request),
                );
                self.request_redraw();
                Ok(())
            }
            AccessibilityEvent::AccessibilityDeactivated => {
                self.accessibility_active = false;
                Ok(())
            }
        }
    }

    fn pointer(&mut self, phase: PointerPhase, button: PointerButton) -> Result<(), PlatformError> {
        self.send(PlatformEvent::Pointer {
            pointer_id: 0,
            phase,
            x: self.cursor.x as f32,
            y: self.cursor.y as f32,
            button,
            modifiers: self.modifiers,
        })
    }

    /// What the system knows about the mouse at this event.
    fn system_mouse(&self) -> SystemMouse {
        #[cfg(all(feature = "windows", target_os = "windows"))]
        {
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
                GetCapture, GetKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON, VK_XBUTTON1,
                VK_XBUTTON2,
            };
            let buttons = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2];
            // SAFETY: both functions only read this thread's input state.
            // `GetKeyState` gives it as of the message being handled, so a
            // release that still waits in the queue doesn't count yet.
            unsafe {
                SystemMouse {
                    down: Some(buttons.iter().any(|key| GetKeyState(i32::from(*key)) < 0)),
                    // winit captures the mouse from the first press to the
                    // last release.
                    keeps_drags: !GetCapture().is_null(),
                }
            }
        }
        #[cfg(target_os = "linux")]
        {
            // X11 grabs the pointer for the pressed window until the release.
            // On Wayland a surface keeps it as well, so a leave with a button
            // held says that the compositor took it, as to move the window.
            let wayland = matches!(
                self.window.window_handle().map(|handle| handle.as_raw()),
                Ok(raw_window_handle::RawWindowHandle::Wayland(_))
            );
            SystemMouse {
                down: None,
                keeps_drags: !wayland,
            }
        }
        #[cfg(target_os = "macos")]
        {
            // AppKit sends a drag and its release to the view that got the
            // press. `NSEvent.pressedMouseButtons` is no answer for `down`: it
            // tells the state of now, not that at this event.
            SystemMouse {
                down: None,
                keeps_drags: true,
            }
        }
    }

    /// Before a move, or a leave (`leaving`): end the press when its release
    /// went elsewhere.
    fn end_missed_press(&mut self, leaving: bool) -> Result<(), PlatformError> {
        let system = self.system_mouse();
        if !self.mouse.release_missed(system, leaving) {
            return Ok(());
        }
        self.send(PlatformEvent::MouseReleaseMissed {
            x: self.cursor.x as f32,
            y: self.cursor.y as f32,
            modifiers: self.modifiers,
        })
    }

    /// Whether the mouse is over this window or one of its popups.
    fn mouse_is_over(&self) -> bool {
        let size = self
            .window
            .inner_size()
            .to_logical::<f64>(self.scale_factor);
        let popups = self.popups.iter().map(|popup| {
            let size = popup.window.inner_size();
            let size = size.to_logical::<f64>(self.scale_factor);
            (popup.x.into(), popup.y.into(), size.width, size.height)
        });
        over_window(
            (self.cursor.x, self.cursor.y),
            (size.width, size.height),
            popups,
        )
    }

    /// Every window event except closing, which the runtime handles.
    fn handle_event(
        &mut self,
        event: WindowEvent,
        display: &OwnedDisplayHandle,
        started: Instant,
    ) -> Result<(), PlatformError> {
        match event {
            WindowEvent::Resized(physical) => {
                self.resize(physical);
                if !self.drawable() {
                    self.pause_drawing();
                }
                // The Win32 modal sizing loop can prevent a timer wake.
                // Let the system request paint at the new extent directly.
                #[cfg(windows)]
                if self.is_paced() && self.drawable() {
                    self.window.request_redraw();
                }
                self.send_screen_area();
                self.send_status();
            }
            WindowEvent::Moved(_) => {
                #[cfg(target_os = "linux")]
                self.update_ibus(self.text_input);
                #[cfg(all(windows, feature = "vulkan"))]
                if self.gpu.monitor_changed() {
                    self.request_redraw();
                }
                self.send_screen_area();
                self.send_status();
            }
            // On X11 a minimized window keeps its size, but stops showing.
            WindowEvent::Occluded(hidden) => self.occlusion_changed(hidden),
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.scale_factor = scale_factor;
                self.resize(self.window.inner_size());
                self.send_screen_area();
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = position.to_logical(self.scale_factor);
                self.end_missed_press(false)?;
                self.pointer(PointerPhase::Move, PointerButton::Other(0))?;
                let cursor = self.cursor;
                if let Some(icon) =
                    window_recovery::call(self.application.as_mut(), "cursor lookup", |app| {
                        app.cursor_icon(cursor.x as f32, cursor.y as f32)
                    })
                {
                    show_cursor(&self.window, icon);
                }
                // A pointer crossing the window moves many times a second,
                // mostly over what looks the same as before. A frame the
                // window did not get to show is still missing there.
                if self.discarded_frame || !self.application.is_settled() {
                    self.request_redraw();
                }
            }
            WindowEvent::CursorLeft { .. } => {
                // During a drag the document ignores the leave, unless it
                // drags an element (drag and drop).
                self.end_missed_press(true)?;
                self.pointer(PointerPhase::Leave, PointerButton::Other(0))?;
                self.request_redraw();
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let button = pointer_button(button);
                if state == ElementState::Pressed {
                    let system = self.system_mouse();
                    self.mouse.press(button, system);
                    self.pointer(PointerPhase::Down, button)?;
                } else {
                    let last = self.mouse.release(button);
                    self.pointer(PointerPhase::Up, button)?;
                    // The leave that came during the drag did nothing.
                    if last && !self.mouse_is_over() {
                        self.pointer(PointerPhase::Leave, PointerButton::Other(0))?;
                    }
                }
                self.request_redraw();
            }
            WindowEvent::MouseWheel { delta, .. } => {
                // winit's deltas are positive when the content moves right
                // or down; the web's when the view does (crate::wheel).
                let wheel = match delta {
                    MouseScrollDelta::LineDelta(x, y) => WheelSettings::system().deltas(x, y),
                    MouseScrollDelta::PixelDelta(position) => WheelDeltas::from_content_pixels(
                        (position.x / self.scale_factor) as f32,
                        (position.y / self.scale_factor) as f32,
                    ),
                };
                self.send(PlatformEvent::Wheel {
                    x: self.cursor.x as f32,
                    y: self.cursor.y as f32,
                    delta_x: wheel.delta_x,
                    delta_y: wheel.delta_y,
                    delta_mode: wheel.mode,
                    modifiers: self.modifiers,
                })?;
                self.request_redraw();
            }
            // Two fingers on a trackpad. The web has no event of its own for
            // that: a page gets a wheel event with Control, which it can use
            // to zoom.
            #[cfg(target_os = "macos")]
            WindowEvent::PinchGesture { delta, .. } => {
                let delta_y = crate::wheel::pinch_delta(delta);
                if delta_y != 0.0 {
                    self.send(PlatformEvent::Wheel {
                        x: self.cursor.x as f32,
                        y: self.cursor.y as f32,
                        delta_x: 0.0,
                        delta_y,
                        delta_mode: crate::WheelDeltaMode::Pixel,
                        modifiers: Modifiers {
                            control: true,
                            ..self.modifiers
                        },
                    })?;
                    self.request_redraw();
                }
            }
            WindowEvent::Touch(touch) => {
                let logical = touch.location.to_logical::<f64>(self.scale_factor);
                let phase = match touch.phase {
                    TouchPhase::Started => PointerPhase::Down,
                    TouchPhase::Moved => PointerPhase::Move,
                    TouchPhase::Ended => PointerPhase::Up,
                    TouchPhase::Cancelled => PointerPhase::Cancel,
                };
                self.send(PlatformEvent::Pointer {
                    pointer_id: touch.id.saturating_add(1),
                    phase,
                    x: logical.x as f32,
                    y: logical.y as f32,
                    button: PointerButton::Left,
                    modifiers: self.modifiers,
                })?;
                self.request_redraw();
            }
            WindowEvent::KeyboardInput { event, .. } => self.handle_key(event)?,
            WindowEvent::ModifiersChanged(modifiers) => {
                let state = modifiers.state();
                self.modifiers = Modifiers {
                    shift: state.shift_key(),
                    control: state.control_key(),
                    alt: state.alt_key(),
                    meta: state.super_key(),
                };
            }
            WindowEvent::Ime(ime) => {
                #[cfg(target_os = "linux")]
                if self.ibus.active() {
                    return Ok(());
                }
                if self.ime.deliver(ime, self.application.as_mut()) {
                    self.request_redraw();
                }
            }
            WindowEvent::Focused(focused) => {
                self.ime.focus_changed(focused);
                #[cfg(target_os = "linux")]
                self.update_ibus(self.text_input);
                self.held_modifiers.clear();
                self.send(PlatformEvent::Focused(focused))?;
                self.send_status();
                self.request_redraw();
            }
            WindowEvent::DroppedFile(path) => {
                // Like the other file notifications, a failing handler does
                // not end the app.
                self.file_hover = false;
                self.send_file_drag_point();
                let _ = self.send(PlatformEvent::DroppedFile(path));
                self.request_redraw();
            }
            WindowEvent::HoveredFile(path) => {
                self.file_hover = true;
                self.send_file_drag_point();
                let _ = self.send(PlatformEvent::HoveredFile(path));
                self.request_redraw();
            }
            WindowEvent::HoveredFileCancelled => {
                self.file_hover = false;
                let _ = self.send(PlatformEvent::HoveredFileCancelled);
                self.request_redraw();
            }
            WindowEvent::RedrawRequested => self.redraw(display, started)?,
            _ => {}
        }
        Ok(())
    }
}

/// The event loop and every open window. Windows drop before the clipboard,
/// and the clipboard before the display handle it was created from.
struct Runtime<C: WindowController> {
    windows: Vec<WindowState>,
    controller: C,
    /// Only owned here: controllers hold weak handles to it.
    clipboard: Rc<NativeClipboard>,
    display: OwnedDisplayHandle,
    proxy: EventLoopProxy<UserEvent>,
    started: Instant,
    resumed: bool,
    error: Option<PlatformError>,
    /// Windows that want frames draw once per round. Windows delivers paint
    /// requests to one window first, so re-requesting a frame as soon as a
    /// window draws would starve the others.
    frame_round: u64,
    frame_round_started: Instant,
    /// Set by [`LoopWaker::wake`] until the loop handles the wake event.
    wake_pending: Arc<AtomicBool>,
    /// The operating system's preferences, as last reported to the windows.
    preferences: crate::SystemPreferences,
    /// The app's tray icons, from the first one on.
    #[cfg(feature = "tray")]
    trays: Option<crate::tray::Trays>,
    #[cfg(target_os = "macos")]
    menu_bar: crate::macos::menu::MenuBar,
    #[cfg(target_os = "macos")]
    quit_requests: Option<crate::macos::quit::QuitRequests>,
}

/// A round ends early if a window has not drawn by then, so one window that
/// is never asked to paint cannot stop the others.
const FRAME_ROUND_LIMIT: std::time::Duration = std::time::Duration::from_millis(250);

impl<C: WindowController> Runtime<C> {
    /// End the loop. Post a wake as well: with no windows open, Windows
    /// otherwise waits for a message before it sees the request.
    fn exit(&self, event_loop: &ActiveEventLoop) {
        if !event_loop.exiting() {
            event_loop.exit();
            self.close_tray_menu();
            let _ = self.proxy.send_event(UserEvent::Wake);
        }
    }

    /// Close the open menu of a tray icon. It runs a message loop of its own,
    /// and this one cannot end before.
    fn close_tray_menu(&self) {
        #[cfg(all(feature = "tray", target_os = "windows"))]
        if let Some(trays) = &self.trays {
            trays.close_menu();
        }
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, error: PlatformError) {
        if self.error.is_none() {
            self.error = Some(error);
        }
        self.exit(event_loop);
    }

    fn check(&mut self, event_loop: &ActiveEventLoop, result: Result<(), PlatformError>) -> bool {
        match result {
            Ok(()) => true,
            Err(error) => {
                self.fail(event_loop, error);
                false
            }
        }
    }

    fn index_of(&self, window: WindowId) -> Option<usize> {
        self.windows
            .iter()
            .position(|state| state.window.id() == window)
    }

    fn index_of_id(&self, id: crate::WindowId) -> Option<usize> {
        self.windows.iter().position(|state| state.id == id)
    }

    /// Apply the controller's queued window commands until it has none. A
    /// new window's first events may queue more.
    fn apply_commands(&mut self, event_loop: &ActiveEventLoop) {
        while self.resumed && !event_loop.exiting() {
            let commands = match self.controller.take_commands() {
                Ok(commands) => commands,
                Err(error) => return self.fail(event_loop, PlatformError::Application(error)),
            };
            if commands.is_empty() {
                return;
            }
            for command in commands {
                self.apply(event_loop, command);
                if event_loop.exiting() {
                    return;
                }
            }
        }
    }

    fn apply(&mut self, event_loop: &ActiveEventLoop, command: WindowCommand) {
        match command {
            WindowCommand::Open {
                id,
                options,
                application,
            } => {
                if let Some(index) = self.index_of_id(id) {
                    self.windows[index].window.focus_window();
                    return;
                }
                match WindowState::open(
                    event_loop,
                    &self.display,
                    &self.proxy,
                    id,
                    options,
                    application,
                ) {
                    Ok((state, status)) => {
                        if let Ok(handle) = state.window.window_handle() {
                            self.controller
                                .window_opened(id, crate::NativeWindow::from_raw(handle.as_raw()));
                        }
                        self.windows.push(state);
                        let result = self.windows.last_mut().expect("just pushed").start(status);
                        self.check(event_loop, result);
                    }
                    Err(error) => self.fail(event_loop, error),
                }
            }
            WindowCommand::Close(id) => {
                if let Some(index) = self.index_of_id(id) {
                    self.close(event_loop, index);
                }
            }
            WindowCommand::Focus(id) => {
                if let Some(index) = self.index_of_id(id) {
                    let window = &self.windows[index].window;
                    // winit focuses no minimized window.
                    if window.is_minimized() == Some(true) {
                        window.set_minimized(false);
                    }
                    window.focus_window();
                }
            }
            WindowCommand::SetTitle(id, title) => {
                if let Some(index) = self.index_of_id(id) {
                    self.windows[index].window.set_title(&title);
                    self.windows[index].options.title = title;
                    self.windows[index].request_redraw();
                }
            }
            WindowCommand::SetIcon(id, icon) => {
                if let Some(index) = self.index_of_id(id) {
                    crate::native_window_icon::set(&self.windows[index].window, icon.as_ref());
                    self.windows[index].options.icon = icon;
                }
            }
            WindowCommand::Change(id, change) => {
                if let Some(index) = self.index_of_id(id) {
                    self.windows[index].change(change);
                }
            }
            #[cfg(all(feature = "menu", target_os = "windows"))]
            WindowCommand::SetMenu(id, entries) => {
                if let Some(index) = self.index_of_id(id) {
                    let result = self.windows[index].set_menu(&entries);
                    self.check(event_loop, result);
                }
            }
            #[cfg(all(feature = "menu", target_os = "macos"))]
            WindowCommand::SetMenu(id, entries) => {
                if let Some(index) = self.index_of_id(id) {
                    self.windows[index].menu = entries;
                    if self.windows[index].window.has_focus() {
                        self.show_menu_bar(event_loop, Some(index));
                    }
                }
            }
            #[cfg(not(all(feature = "menu", any(target_os = "macos", target_os = "windows"))))]
            WindowCommand::SetMenu(..) => {}
            WindowCommand::Tray(id, command) => self.apply_to_tray(id, command),
        }
    }

    /// Hand a command to the app's tray icons. A desktop without a tray does
    /// not end the app: the controller is told that the icon is not there.
    fn apply_to_tray(&mut self, id: crate::tray::TrayId, command: crate::tray::TrayCommand) {
        #[cfg(feature = "tray")]
        {
            if self.trays.is_none() {
                let proxy = std::sync::Mutex::new(self.proxy.clone());
                let notify = Arc::new(move |id, event| {
                    if let Ok(proxy) = proxy.lock() {
                        // Fails only once the loop has exited.
                        let _ = proxy.send_event(UserEvent::Tray(id, event));
                    }
                });
                match crate::tray::Trays::new(notify) {
                    Ok(trays) => self.trays = Some(trays),
                    Err(error) => {
                        window_recovery::stderr("showing a tray icon", &error.to_string());
                    }
                }
            }
            if let Some(trays) = &mut self.trays {
                return trays.apply(id, command);
            }
        }
        if matches!(command, crate::tray::TrayCommand::Show(_)) {
            let event = crate::tray::TrayEvent::Available(false);
            let _ = self.proxy.send_event(UserEvent::Tray(id, event));
        }
    }

    /// Show the menus of the window `index` behind the app's own menu, or
    /// the app's alone.
    #[cfg(target_os = "macos")]
    fn show_menu_bar(&mut self, event_loop: &ActiveEventLoop, index: Option<usize>) {
        let (window, entries) = match index {
            Some(index) => (self.windows[index].id, self.windows[index].menu.as_slice()),
            None => (crate::WindowId(0), Default::default()),
        };
        let result = self.menu_bar.show(window, entries);
        self.check(event_loop, result);
    }

    /// Ask every window to close, as its close button does, and end the app
    /// unless one of them stays.
    #[cfg(target_os = "macos")]
    fn quit(&mut self, event_loop: &ActiveEventLoop) {
        let ids: Vec<_> = self.windows.iter().map(|state| state.id).collect();
        for id in ids {
            let Some(index) = self.index_of_id(id) else {
                continue;
            };
            let _ = self.windows[index].send(PlatformEvent::CloseRequested);
            match self.controller.close_requested(id) {
                Ok(true) => self.close(event_loop, index),
                Ok(false) => return,
                Err(error) => {
                    self.windows[index]
                        .application
                        .report_application_error("a window close request", &error);
                    return;
                }
            }
        }
        self.exit(event_loop);
    }

    /// Destroy a window, then tell the controller.
    fn close(&mut self, event_loop: &ActiveEventLoop, index: usize) {
        let id = self.windows[index].id;
        drop(self.windows.remove(index));
        // The menus of the window that keeps the focus stay. If it was this
        // one, the next to get it brings its own.
        #[cfg(target_os = "macos")]
        {
            let focused = self
                .windows
                .iter()
                .position(|state| state.window.has_focus());
            self.show_menu_bar(event_loop, focused);
        }
        let result = self
            .controller
            .window_closed(id)
            .map_err(PlatformError::Application);
        self.check(event_loop, result);
    }

    /// Request a frame from each window that wants one and has not drawn in
    /// this round, starting a new round once all have. Returns when to ask
    /// again for the windows whose next frame is not due yet.
    fn request_frames(&mut self) -> Option<Instant> {
        let now = Instant::now();
        let round = self.frame_round;
        let waiting = self.windows.iter().any(|state| {
            state.in_frame_round() && state.drawn_round < round && state.frame_wait(now).is_none()
        });
        if !waiting || now.duration_since(self.frame_round_started) > FRAME_ROUND_LIMIT {
            self.frame_round += 1;
            self.frame_round_started = now;
        }
        let mut next: Option<Instant> = None;
        for state in &self.windows {
            let wanted = state.redraw_wanted.get()
                || state.in_frame_round() && state.drawn_round < self.frame_round;
            if !wanted || (state.redraw_wanted.get() && !state.drawable()) {
                continue;
            }
            match state.frame_wait(now) {
                Some(due) => next = Some(next.map_or(due, |next| next.min(due))),
                #[cfg(all(feature = "startup-timing", windows))]
                None if crate::startup::hidden() => crate::startup::request_redraw(|| {
                    let _ = self
                        .proxy
                        .send_event(UserEvent::ProbeRedraw(state.window.id()));
                }),
                None => state.request_frame(&self.proxy, self.frame_round),
            }
        }
        next
    }

    /// Run one turn of queued UI tasks; true if more are queued.
    fn run_tasks(&mut self) -> bool {
        match self.controller.run_tasks() {
            Ok(more) => more,
            Err(error) => {
                window_recovery::stderr("running UI tasks", &error);
                false
            }
        }
    }

    fn exit_if_requested(&mut self, event_loop: &ActiveEventLoop) -> bool {
        let requested = self.resumed
            && (self.controller.exit_requested(self.windows.len())
                || self
                    .windows
                    .iter()
                    .any(|state| state.application.exit_requested()));
        if requested {
            self.exit(event_loop);
        }
        requested || event_loop.exiting()
    }
}

impl<C: WindowController> ApplicationHandler<UserEvent> for Runtime<C> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.resumed {
            return;
        }
        self.resumed = true;
        #[cfg(target_os = "macos")]
        {
            self.show_menu_bar(event_loop, None);
            // The app has started, and AppKit's own answer is in place.
            let proxy = self.proxy.clone();
            self.quit_requests = objc2::MainThreadMarker::new().map(|mtm| {
                crate::macos::quit::QuitRequests::take(
                    move || {
                        let _ = proxy.send_event(UserEvent::Quit);
                    },
                    mtm,
                )
            });
        }
        self.apply_commands(event_loop);
        self.exit_if_requested(event_loop);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Callback(window, round) => self.callback_frame(event_loop, window, round),
            #[cfg(all(feature = "startup-timing", windows))]
            UserEvent::ProbeRedraw(id) => {
                crate::startup::begin_redraw();
                self.window_event(event_loop, id, WindowEvent::RedrawRequested);
            }
            #[cfg(any(
                all(feature = "metal", target_os = "macos"),
                all(feature = "vulkan", not(target_os = "macos"))
            ))]
            UserEvent::DriverReady => {
                let result = self.prepare_windows();
                self.check(event_loop, result);
            }
            UserEvent::Accessibility(event) => {
                let Some(index) = self.index_of(event.window_id) else {
                    return;
                };
                let result = self.windows[index].handle_accessibility_event(event.window_event);
                if self.check(event_loop, result) {
                    self.apply_commands(event_loop);
                    self.exit_if_requested(event_loop);
                }
            }
            // A tray menu takes the focus before it opens. An app that ends
            // when it loses the focus had no menu to close yet.
            UserEvent::Wake if event_loop.exiting() => self.close_tray_menu(),
            UserEvent::Wake => {
                // Clear first, so a wake from a task that runs now posts
                // another event.
                self.wake_pending.store(false, Ordering::Release);
                if self.run_tasks() {
                    event_loop.set_control_flow(ControlFlow::Poll);
                }
                self.apply_commands(event_loop);
                self.exit_if_requested(event_loop);
            }
            UserEvent::Menu { window, item } => {
                let Some(index) = self.index_of_id(window) else {
                    return;
                };
                let state = &mut self.windows[index];
                window_recovery::call(state.application.as_mut(), "a menu action", |app| {
                    app.menu_selected(item)
                });
                state.request_redraw();
                self.apply_commands(event_loop);
                self.exit_if_requested(event_loop);
            }
            UserEvent::Tray(id, event) => {
                if event_loop.exiting() {
                    return;
                }
                if let Err(error) = self.controller.tray_event(id, event) {
                    window_recovery::stderr("a tray event", &error);
                }
                self.apply_commands(event_loop);
                self.exit_if_requested(event_loop);
            }
            #[cfg(target_os = "macos")]
            UserEvent::Inserted { view, text } => {
                let shows = |state: &&mut WindowState| {
                    crate::macos::view_of(&state.window)
                        .is_some_and(|own| objc2::rc::Retained::as_ptr(&own) as usize == view)
                };
                // Without a text field to go to, the text is lost, as a key's.
                let Some(state) = self.windows.iter_mut().find(shows) else {
                    return;
                };
                if state.text_input.is_some() {
                    let text = PlatformEvent::TextInput(text);
                    window_recovery::send(state.application.as_mut(), text);
                    state.request_redraw();
                }
                self.apply_commands(event_loop);
                self.exit_if_requested(event_loop);
            }
            #[cfg(target_os = "macos")]
            UserEvent::FullscreenDone(id) => {
                let Some(index) = self.index_of_id(id) else {
                    return;
                };
                let state = &mut self.windows[index];
                state.apply_held_changes();
                state.send_status();
                self.apply_commands(event_loop);
                self.exit_if_requested(event_loop);
            }
            #[cfg(target_os = "macos")]
            UserEvent::Open(requests) => {
                if let Err(error) = self.controller.open_requested(requests) {
                    window_recovery::stderr("opening files or links", &error);
                }
                self.apply_commands(event_loop);
                self.exit_if_requested(event_loop);
            }
            #[cfg(target_os = "macos")]
            UserEvent::Quit => {
                self.quit(event_loop);
                // A window that stays keeps the app, and with it the user's
                // session: macOS waits for this answer.
                if let Some(requests) = self
                    .quit_requests
                    .as_ref()
                    .filter(|_| !event_loop.exiting())
                {
                    requests.refuse();
                }
                self.apply_commands(event_loop);
                self.exit_if_requested(event_loop);
            }
            event @ (UserEvent::SettingsChanged | UserEvent::PreferencesRead(_)) => {
                // Windows broadcasts one message per top-level window and
                // for every setting, and the Linux watcher reports the
                // settings it starts with; report only an actual change, once.
                let preferences = match event {
                    UserEvent::PreferencesRead(preferences) => preferences,
                    _ => crate::SystemPreferences::system(),
                };
                if preferences == self.preferences {
                    return;
                }
                self.preferences = preferences;
                let mut result = Ok(());
                for state in &mut self.windows {
                    let sent = state.send(PlatformEvent::SystemPreferencesChanged(preferences));
                    state.request_redraw();
                    result = result.and(sent);
                }
                if self.check(event_loop, result) {
                    self.apply_commands(event_loop);
                    self.exit_if_requested(event_loop);
                }
            }
            UserEvent::DevExit => {
                for state in &mut self.windows {
                    let _ = state.send(PlatformEvent::CloseRequested);
                }
                self.exit(event_loop);
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(index) = self.index_of(window_id) else {
            let owner = self.windows.iter().enumerate().find_map(|(index, state)| {
                let popup = state
                    .popups
                    .iter()
                    .position(|popup| popup.owns(window_id))?;
                Some((index, popup))
            });
            if let Some((index, popup)) = owner {
                let result =
                    self.windows[index].popup_event(popup, event, &self.display, self.started);
                if self.check(event_loop, result) {
                    self.apply_commands(event_loop);
                    self.exit_if_requested(event_loop);
                }
            }
            return;
        };
        {
            let state = &mut self.windows[index];
            state.accessibility.process_event(&state.window, &event);
        }
        #[cfg(target_os = "macos")]
        match event {
            // The menu bar is the focused window's.
            WindowEvent::Focused(true) => self.show_menu_bar(event_loop, Some(index)),
            // Sent when the user, or the time of day, changes the appearance.
            WindowEvent::ThemeChanged(theme) => {
                let preferences = crate::SystemPreferences {
                    dark: theme == winit::window::Theme::Dark,
                    ..crate::SystemPreferences::system()
                };
                self.user_event(event_loop, UserEvent::PreferencesRead(preferences));
                return;
            }
            _ => {}
        }
        match event {
            WindowEvent::CloseRequested => {
                let id = self.windows[index].id;
                // As before, a failing close handler does not keep the window.
                let _ = self.windows[index].send(PlatformEvent::CloseRequested);
                match self.controller.close_requested(id) {
                    Ok(true) => self.close(event_loop, index),
                    Ok(false) => {}
                    Err(error) => self.windows[index]
                        .application
                        .report_application_error("a window close request", &error),
                }
            }
            WindowEvent::Destroyed => {
                let _ = self.windows[index].send(PlatformEvent::CloseRequested);
                self.close(event_loop, index);
            }
            event => {
                let redraw = matches!(event, WindowEvent::RedrawRequested);
                let state = &mut self.windows[index];
                if redraw && !state.drawable() {
                    state.pause_drawing();
                    return;
                }
                let result = state.handle_event(event, &self.display, self.started);
                if redraw {
                    state.drawn_round = self.frame_round;
                    state.sync_popups(event_loop, &self.display);
                }
                if !self.check(event_loop, result) {
                    return;
                }
                if redraw {
                    // A busy redraw loop can go straight to the next frame
                    // without ever reaching about_to_wait.
                    #[cfg(any(
                        all(feature = "metal", target_os = "macos"),
                        all(feature = "vulkan", not(target_os = "macos"))
                    ))]
                    if self.windows[index].gpu.pending() {
                        let result = self.prepare_windows();
                        if !self.check(event_loop, result) {
                            return;
                        }
                    }
                    // Request the next frame now, as the single-window
                    // runtime did, so animation continues where the loop
                    // does not reach `about_to_wait`, such as a modal resize.
                    self.request_frames();
                }
            }
        }
        self.apply_commands(event_loop);
        self.exit_if_requested(event_loop);
    }

    /// The windows close before the loop ends: winit sends the X server what is
    /// still queued only then, and no window may stay on the screen while a
    /// clipboard manager takes the text. Nor may a tray icon.
    #[cfg(any(target_os = "linux", feature = "tray"))]
    fn exiting(&mut self, _: &ActiveEventLoop) {
        #[cfg(target_os = "linux")]
        self.windows.clear();
        #[cfg(feature = "tray")]
        {
            self.trays = None;
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.apply_commands(event_loop);
        if self.exit_if_requested(event_loop) {
            return;
        }
        // The preceding platform/default-action borrows have ended. Rust and
        // C applications use this same adapter and retained Document queue.
        let mut pending = self.run_tasks();
        if event_loop.exiting() {
            return;
        }
        for window in &mut self.windows {
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            window.finish_xim_clear();
            #[cfg(target_os = "linux")]
            window.ibus_pending();
            pending |= window_recovery::call(
                window.application.as_mut(),
                "pending document events",
                |app| app.dispatch_pending_events(),
            )
            .unwrap_or(false);
        }
        self.apply_commands(event_loop);
        if self.exit_if_requested(event_loop) {
            return;
        }
        let mut file_drag = false;
        for window in &mut self.windows {
            file_drag |= window.poll_file_drag();
        }
        #[cfg(any(
            all(feature = "metal", target_os = "macos"),
            all(feature = "vulkan", not(target_os = "macos"))
        ))]
        if let Err(error) = self.prepare_windows() {
            self.fail(event_loop, error);
            return;
        }
        let next_frame = self.request_frames();
        for index in 0..self.windows.len() {
            let result = self.windows[index].update_accessibility_without_frame();
            if !self.check(event_loop, result) {
                return;
            }
        }
        let wakeup = self
            .windows
            .iter_mut()
            .filter_map(|window| window.application.next_wakeup())
            .chain(
                file_drag.then(|| std::time::Instant::now() + std::time::Duration::from_millis(16)),
            )
            .chain(next_frame)
            .min();
        event_loop.set_control_flow(match wakeup {
            _ if pending => ControlFlow::Poll,
            Some(at) => ControlFlow::WaitUntil(at),
            None => ControlFlow::Wait,
        });
    }
}

/// Opens one window for `application` and runs until it closes.
struct SingleWindow(Option<WindowCommand>);

impl WindowController for SingleWindow {
    fn take_commands(&mut self) -> Result<Vec<WindowCommand>, String> {
        Ok(self.0.take().into_iter().collect())
    }
}

/// Div's Linux windows need an X11 display and the keyboard library for it.
/// Without a display winit would advise to turn on a feature of its own, which
/// an app's user cannot do; without the library it would panic.
#[cfg(target_os = "linux")]
fn require_x11_display() -> Result<(), PlatformError> {
    let set = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    let missing = if set("DISPLAY") {
        if xkbcommon_dl::x11::xkbcommon_x11_option().is_some() {
            return Ok(());
        }
        "the library libxkbcommon-x11.so.0 is not installed; on Debian and Ubuntu it is in \
         the package libxkbcommon-x11-0, on Fedora in libxkbcommon-x11"
    } else if set("WAYLAND_DISPLAY") || set("WAYLAND_SOCKET") {
        "Div's windows need X11, and this Wayland session offers no X11 display \
         (DISPLAY is not set): install or turn on XWayland"
    } else {
        "no display: DISPLAY is not set. Start the app in a graphical session, or under a \
         virtual one with `xvfb-run`. To see the app's first frame without a display, set \
         DIV_RENDER_PNG to the name of a PNG file"
    };
    Err(PlatformError::Initialization(missing.into()))
}

/// Run one window until it closes or the application requests exit.
pub fn run<A: PlatformApplication>(
    application: A,
    options: WindowOptions,
) -> Result<(), PlatformError> {
    run_windows(SingleWindow(Some(WindowCommand::Open {
        id: crate::WindowId(0),
        options,
        application: Box::new(application),
    })))
}

/// Run the native event loop with the windows `controller` opens, until it
/// asks to exit, by default after its last window closes.
pub fn run_windows<C: WindowController>(mut controller: C) -> Result<(), PlatformError> {
    #[cfg(target_os = "linux")]
    require_x11_display()?;
    let mut builder = EventLoop::<UserEvent>::with_user_event();
    // A unit test runs on a thread of its own.
    #[cfg(all(test, target_os = "windows"))]
    winit::platform::windows::EventLoopBuilderExtWindows::with_any_thread(&mut builder, true);
    // Its Quit would end the process without asking the windows.
    #[cfg(target_os = "macos")]
    winit::platform::macos::EventLoopBuilderExtMacOS::with_default_menu(&mut builder, false);
    let event_loop = builder
        .build()
        .map_err(|error| PlatformError::Initialization(error.to_string()))?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let display = event_loop.owned_display_handle();
    let clipboard = Rc::new(NativeClipboard::new(&display)?);
    let proxy = event_loop.create_proxy();
    if std::env::var_os(DEV_ENV).is_some() {
        watch_dev_stdin(proxy.clone())?;
    }
    let wake_pending = Arc::new(AtomicBool::new(false));
    controller.started({
        let proxy = proxy.clone();
        let pending = wake_pending.clone();
        LoopWaker::new(move || {
            if !pending.swap(true, Ordering::AcqRel) {
                // Fails only once the loop has exited, when there is
                // nothing left to wake.
                let _ = proxy.send_event(UserEvent::Wake);
            }
        })
    });
    // Controllers get a weak handle: the clipboard must drop with the runtime,
    // before the display connection it was created from closes.
    let weak: std::rc::Weak<NativeClipboard> = Rc::downgrade(&clipboard);
    controller.clipboard(Clipboard::new(weak));
    #[cfg(all(feature = "menu", target_os = "windows"))]
    native_menu::route_events_to(proxy.clone());
    #[cfg(target_os = "macos")]
    crate::macos::menu::route_choices_to({
        let proxy = std::sync::Mutex::new(proxy.clone());
        move |choice| {
            use crate::macos::menu::{Choice, Owner};
            let event = match choice {
                Choice::Item { owner, item } => match owner {
                    Owner::Window(window) => UserEvent::Menu { window, item },
                    Owner::Tray(tray) => {
                        UserEvent::Tray(tray, crate::tray::TrayEvent::MenuItem(item))
                    }
                },
                Choice::Quit => UserEvent::Quit,
            };
            if let Ok(proxy) = proxy.lock() {
                let _ = proxy.send_event(event);
            }
        }
    });
    #[cfg(target_os = "macos")]
    let _open_requests = objc2::MainThreadMarker::new().map(|mtm| {
        let proxy = proxy.clone();
        crate::macos::open_requests::OpenRequests::take(
            move |requests| {
                let _ = proxy.send_event(UserEvent::Open(requests));
            },
            mtm,
        )
    });
    #[cfg(target_os = "macos")]
    let _accessibility_settings = crate::macos::preferences::Watch::start({
        let proxy = proxy.clone();
        move || {
            let _ = proxy.send_event(UserEvent::SettingsChanged);
        }
    });
    // The XDG desktop portal's changes, read on a thread of their own. Its
    // first report covers any change since the app read the preferences.
    #[cfg(all(feature = "linux", target_os = "linux"))]
    crate::preferences::linux::watch({
        let proxy = proxy.clone();
        move |preferences| {
            proxy
                .send_event(UserEvent::PreferencesRead(preferences))
                .is_ok()
        }
    });
    let mut runtime = Runtime {
        windows: Vec::new(),
        controller,
        clipboard,
        display,
        proxy,
        started: Instant::now(),
        resumed: false,
        error: None,
        frame_round: 1,
        frame_round_started: Instant::now(),
        wake_pending,
        preferences: crate::SystemPreferences::system(),
        #[cfg(feature = "tray")]
        trays: None,
        #[cfg(target_os = "macos")]
        menu_bar: Default::default(),
        #[cfg(target_os = "macos")]
        quit_requests: None,
    };
    event_loop
        .run_app(&mut runtime)
        .map_err(|error| PlatformError::Initialization(error.to_string()))?;
    runtime.clipboard.hand_over();
    runtime.error.map_or(Ok(()), Err)
}

/// Native menus built with muda. Item ids carry the window or tray icon, so a
/// choice reaches the one whose menu it came from.
#[cfg(all(feature = "menu", target_os = "windows"))]
pub(crate) mod native_menu {
    use super::UserEvent;
    use crate::tray::{TrayEvent, TrayId};
    use crate::{MenuEntry, PlatformError, WindowId};
    use muda::{CheckMenuItem, IsMenuItem, MenuId, MenuItem, PredefinedMenuItem, Submenu};
    use std::sync::Mutex;
    use winit::event_loop::EventLoopProxy;

    fn failed(error: muda::Error) -> PlatformError {
        PlatformError::Window(format!("native menu: {error}"))
    }

    /// Whose menu it is.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Owner {
        Window(WindowId),
        Tray(TrayId),
    }

    fn item_id(owner: Owner, item: u32) -> MenuId {
        MenuId::new(match owner {
            Owner::Window(window) => format!("{}:{item}", window.0),
            Owner::Tray(tray) => format!("tray{}:{item}", tray.0),
        })
    }

    fn parse_id(id: &MenuId) -> Option<(Owner, u32)> {
        let (owner, item) = id.as_ref().split_once(':')?;
        let owner = match owner.strip_prefix("tray") {
            Some(tray) => Owner::Tray(TrayId(tray.parse().ok()?)),
            None => Owner::Window(WindowId(owner.parse().ok()?)),
        };
        Some((owner, item.parse().ok()?))
    }

    /// A label with its accelerator text, which Windows right-aligns after
    /// a tab.
    fn label_with_accelerator(label: &str, accelerator: Option<&str>) -> String {
        match accelerator {
            Some(accelerator) => format!("{label}\t{accelerator}"),
            None => label.to_owned(),
        }
    }

    fn build(owner: Owner, entry: &MenuEntry) -> Result<Box<dyn IsMenuItem>, PlatformError> {
        Ok(match entry {
            MenuEntry::Submenu {
                label,
                enabled,
                entries,
            } => {
                let submenu = Submenu::new(label, *enabled);
                for entry in entries {
                    submenu
                        .append(build(owner, entry)?.as_ref())
                        .map_err(failed)?;
                }
                Box::new(submenu)
            }
            MenuEntry::Item {
                id,
                label,
                accelerator,
                enabled,
                checked: None,
            } => Box::new(MenuItem::with_id(
                item_id(owner, *id),
                label_with_accelerator(label, accelerator.as_deref()),
                *enabled,
                None,
            )),
            MenuEntry::Item {
                id,
                label,
                accelerator,
                enabled,
                checked: Some(checked),
            } => Box::new(CheckMenuItem::with_id(
                item_id(owner, *id),
                label_with_accelerator(label, accelerator.as_deref()),
                *enabled,
                *checked,
                None,
            )),
            MenuEntry::Separator => Box::new(PredefinedMenuItem::separator()),
        })
    }

    pub(super) fn append_to_menu(
        menu: &muda::Menu,
        window: WindowId,
        entry: &MenuEntry,
    ) -> Result<(), PlatformError> {
        menu.append(build(Owner::Window(window), entry)?.as_ref())
            .map_err(failed)
    }

    /// The menu of a tray icon.
    #[cfg(feature = "tray")]
    pub(crate) fn for_tray(
        tray: TrayId,
        entries: &[MenuEntry],
    ) -> Result<muda::Menu, PlatformError> {
        let menu = muda::Menu::new();
        for entry in entries {
            menu.append(build(Owner::Tray(tray), entry)?.as_ref())
                .map_err(failed)?;
        }
        Ok(menu)
    }

    /// Deliver menu choices to this loop. muda calls the handler from the
    /// window procedure, on the event-loop thread.
    pub(super) fn route_events_to(proxy: EventLoopProxy<UserEvent>) {
        let proxy = Mutex::new(proxy);
        muda::MenuEvent::set_event_handler(Some(move |event: muda::MenuEvent| {
            let event = match parse_id(&event.id) {
                Some((Owner::Window(window), item)) => UserEvent::Menu { window, item },
                Some((Owner::Tray(tray), item)) => UserEvent::Tray(tray, TrayEvent::MenuItem(item)),
                None => return,
            };
            if let Ok(proxy) = proxy.lock() {
                let _ = proxy.send_event(event);
            }
        }));
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn item_ids_round_trip_with_their_owner() {
            for owner in [Owner::Window(WindowId(7)), Owner::Tray(TrayId(7))] {
                assert_eq!(parse_id(&item_id(owner, 42)), Some((owner, 42)));
            }
            assert_eq!(parse_id(&MenuId::new("other")), None);
            assert_eq!(label_with_accelerator("New", Some("Ctrl+N")), "New\tCtrl+N");
        }
    }
}

/// Under `div dev`, exit when the parent closes stdin. Reading blocks a
/// helper thread only; it ends with the process.
fn watch_dev_stdin(proxy: EventLoopProxy<UserEvent>) -> Result<(), PlatformError> {
    std::thread::Builder::new()
        .name("div-dev-stdin".into())
        .spawn(move || {
            let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
            let _ = proxy.send_event(UserEvent::DevExit);
        })
        .map(drop)
        .map_err(|error| PlatformError::Initialization(error.to_string()))
}

fn pointer_button(button: MouseButton) -> PointerButton {
    match button {
        MouseButton::Left => PointerButton::Left,
        MouseButton::Middle => PointerButton::Middle,
        MouseButton::Right => PointerButton::Right,
        MouseButton::Back => PointerButton::Other(4),
        MouseButton::Forward => PointerButton::Other(5),
        MouseButton::Other(value) => PointerButton::Other(value),
    }
}

/// Show `icon` while the pointer is over `window`, or no cursor at all.
pub(crate) fn show_cursor(window: &Window, icon: CursorIcon) {
    apply_cursor(
        icon,
        |visible| window.set_cursor_visible(visible),
        |shape| window.set_cursor(shape),
    );
}

/// The steps of [`show_cursor`]: a window keeps both its cursor's shape and
/// whether it shows, so every icon sets the second.
fn apply_cursor(
    icon: CursorIcon,
    set_visible: impl FnOnce(bool),
    set_shape: impl FnOnce(WinitCursorIcon),
) {
    let shape = winit_cursor(icon);
    set_visible(shape.is_some());
    if let Some(shape) = shape {
        set_shape(shape);
    }
}

/// The system's cursor for `cursor`; none for [`CursorIcon::None`].
fn winit_cursor(cursor: CursorIcon) -> Option<WinitCursorIcon> {
    Some(match cursor {
        CursorIcon::None => return None,
        CursorIcon::Default => WinitCursorIcon::Default,
        CursorIcon::Pointer => WinitCursorIcon::Pointer,
        CursorIcon::Text => WinitCursorIcon::Text,
        CursorIcon::Move => WinitCursorIcon::Move,
        CursorIcon::NotAllowed => WinitCursorIcon::NotAllowed,
        CursorIcon::ContextMenu => WinitCursorIcon::ContextMenu,
        CursorIcon::Help => WinitCursorIcon::Help,
        CursorIcon::Progress => WinitCursorIcon::Progress,
        CursorIcon::Wait => WinitCursorIcon::Wait,
        CursorIcon::Cell => WinitCursorIcon::Cell,
        CursorIcon::Crosshair => WinitCursorIcon::Crosshair,
        CursorIcon::VerticalText => WinitCursorIcon::VerticalText,
        CursorIcon::Alias => WinitCursorIcon::Alias,
        CursorIcon::Copy => WinitCursorIcon::Copy,
        CursorIcon::NoDrop => WinitCursorIcon::NoDrop,
        CursorIcon::Grab => WinitCursorIcon::Grab,
        CursorIcon::Grabbing => WinitCursorIcon::Grabbing,
        CursorIcon::EResize => WinitCursorIcon::EResize,
        CursorIcon::NResize => WinitCursorIcon::NResize,
        CursorIcon::NeResize => WinitCursorIcon::NeResize,
        CursorIcon::NwResize => WinitCursorIcon::NwResize,
        CursorIcon::SResize => WinitCursorIcon::SResize,
        CursorIcon::SeResize => WinitCursorIcon::SeResize,
        CursorIcon::SwResize => WinitCursorIcon::SwResize,
        CursorIcon::WResize => WinitCursorIcon::WResize,
        CursorIcon::EwResize => WinitCursorIcon::EwResize,
        CursorIcon::NsResize => WinitCursorIcon::NsResize,
        CursorIcon::NeswResize => WinitCursorIcon::NeswResize,
        CursorIcon::NwseResize => WinitCursorIcon::NwseResize,
        CursorIcon::ColResize => WinitCursorIcon::ColResize,
        CursorIcon::RowResize => WinitCursorIcon::RowResize,
        CursorIcon::AllScroll => WinitCursorIcon::AllScroll,
        CursorIcon::ZoomIn => WinitCursorIcon::ZoomIn,
        CursorIcon::ZoomOut => WinitCursorIcon::ZoomOut,
    })
}

/// Copies `frame` into `buffer`, the software presenter's buffer for a
/// `physical`-sized window, and presents it, whole or only its damage.
#[cfg(not(target_os = "macos"))]
fn present_software(
    mut buffer: softbuffer::Buffer<'_, OwnedDisplayHandle, Arc<Window>>,
    physical: PhysicalSize<u32>,
    frame: SoftwareFrame,
    history: &mut DamageHistory,
    present_damage: bool,
) -> Result<(), PlatformError> {
    // The buffer gets the whole frame, so its age does
    // not matter. The window system is told only the
    // damage when the frame on screen is the one this
    // presenter presented last (RFC 0006 A3).
    copy_frame_rects(&frame, physical.width, physical.height, &mut buffer, None)?;
    let region = if present_damage {
        history.region(&frame, 1)
    } else {
        None
    };
    let presented = match region {
        Some(rects) => buffer.present_with_damage(&softbuffer_rects(rects)),
        None => buffer.present(),
    };
    presented.map_err(|error| PlatformError::Presentation(error.to_string()))?;
    history.presented(frame);
    Ok(())
}

/// The history has already clipped the region to the frame.
#[cfg(not(target_os = "macos"))]
fn softbuffer_rects(clipped: Vec<DamageRect>) -> Vec<softbuffer::Rect> {
    clipped
        .into_iter()
        .map(|rect| softbuffer::Rect {
            x: rect.x,
            y: rect.y,
            width: NonZeroU32::new(rect.width).expect("clipped rects are not empty"),
            height: NonZeroU32::new(rect.height).expect("clipped rects are not empty"),
        })
        .collect()
}

#[cfg(all(test, not(target_os = "macos")))]
fn empty_tree_update() -> accesskit::TreeUpdate {
    accesskit::TreeUpdate {
        nodes: Vec::new(),
        tree: None,
        tree_id: accesskit::TreeId::ROOT,
        focus: accesskit::NodeId(0),
    }
}

// These run a real event loop on the test's own thread, which AppKit forbids.
#[cfg(all(test, not(target_os = "macos")))]
#[path = "present_tests.rs"]
mod present_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// Glutin hands over an empty list when the driver's search succeeds
    /// without a match; `Auto` falls back on this error.
    #[test]
    fn no_opengl_configuration_is_an_initialization_error() {
        let none = pick_config(std::iter::empty::<u8>(), |samples| *samples);
        assert!(matches!(none, Err(PlatformError::Initialization(_))));
    }

    #[test]
    fn the_first_configuration_with_the_fewest_samples_is_picked() {
        let offered = [("a", 4), ("b", 0), ("c", 0), ("d", 8)];
        let picked = pick_config(offered.into_iter(), |config| config.1);
        assert_eq!(picked.unwrap().0, "b");
    }

    #[test]
    fn cursor_none_hides_the_cursor_and_the_next_icon_shows_it_again() {
        let steps = |icon| {
            let steps = std::cell::RefCell::new(Vec::new());
            apply_cursor(
                icon,
                |visible| steps.borrow_mut().push(format!("visible {visible}")),
                |shape| steps.borrow_mut().push(format!("{shape:?}")),
            );
            steps.into_inner()
        };
        assert_eq!(steps(CursorIcon::None), ["visible false"]);
        assert_eq!(steps(CursorIcon::Default), ["visible true", "Default"]);
        assert_eq!(steps(CursorIcon::Text), ["visible true", "Text"]);
    }

    #[test]
    fn ime_normalization_preserves_commit_after_the_synthetic_empty_preview() {
        let mut state = ImeState::default();
        state.focus_changed(true);
        assert!(state.events(Ime::Enabled).is_empty());
        assert!(matches!(
            state.events(Ime::Preedit("e".into(), Some((1, 1)))).as_slice(),
            [PlatformEvent::CompositionStart, PlatformEvent::CompositionUpdate(text)] if text == "e"
        ));
        assert!(matches!(
            state.events(Ime::Preedit(String::new(), None)).as_slice(),
            [PlatformEvent::CompositionUpdate(text)] if text.is_empty()
        ));
        assert!(matches!(
            state.events(Ime::Commit("é".into())).as_slice(),
            [PlatformEvent::CompositionEnd(text)] if text == "é"
        ));
        assert!(matches!(
            state.events(Ime::Commit("direct".into())).as_slice(),
            [PlatformEvent::TextInput(text)] if text == "direct"
        ));
    }

    #[test]
    fn ime_focus_loss_and_disable_end_the_edit_without_a_late_commit() {
        let mut state = ImeState::default();
        state.focus_changed(true);
        state.events(Ime::Enabled);
        state.events(Ime::Preedit("preview".into(), Some((0, 0))));
        state.focus_changed(false);
        assert!(state.events(Ime::Commit("late".into())).is_empty());
        state.focus_changed(true);
        assert!(matches!(
            state.events(Ime::Preedit("new".into(), Some((0, 0)))).as_slice(),
            [PlatformEvent::CompositionStart, PlatformEvent::CompositionUpdate(text)] if text == "new"
        ));
        assert!(matches!(
            state.events(Ime::Disabled).as_slice(),
            [PlatformEvent::CompositionEnd(text)] if text.is_empty()
        ));
        assert!(state.events(Ime::Commit("late".into())).is_empty());
        assert!(state
            .events(Ime::Preedit("late".into(), Some((0, 0))))
            .is_empty());
    }

    #[test]
    fn software_frame_is_copied_without_resampling() {
        let viewport = div_geometry::ViewportMetrics::from_physical_size(2, 1, 1.0).unwrap();
        let frame = SoftwareFrame {
            width: 2,
            height: 1,
            viewport,
            stride: 8,
            pixels: vec![255, 0, 0, 255, 0, 0, 255, 255].into(),
            damage: None,
        };
        let mut output = [0; 2];
        copy_frame_rects(&frame, 2, 1, &mut output, None).unwrap();
        assert_eq!(output, [0xff0000, 0x0000ff]);
        assert!(copy_frame_rects(&frame, 4, 2, &mut [0; 8], None).is_err());
    }

    #[test]
    fn invalid_frame_layout_is_rejected_before_native_upload() {
        let viewport = div_geometry::ViewportMetrics::from_physical_size(2, 2, 1.0).unwrap();
        let short = SoftwareFrame {
            width: 2,
            height: 2,
            viewport,
            stride: 8,
            pixels: vec![0; 15].into(),
            damage: None,
        };
        assert!(matches!(
            validate_frame(&short),
            Err(PlatformError::Presentation(_))
        ));

        let padded = SoftwareFrame {
            width: 2,
            height: 2,
            viewport,
            stride: 12,
            pixels: vec![0; 24].into(),
            damage: None,
        };
        validate_frame(&padded).unwrap();
    }
}
