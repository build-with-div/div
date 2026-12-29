//! Framework rendering values and errors.

pub use div_compositor::SceneRect as Rect;

use crate::error_text;

/// Owned premultiplied RGBA8888 bitmap produced by the software compositor.
#[derive(Debug, Clone, PartialEq)]
pub struct Bitmap {
    pub(crate) pixels: div_compositor::PixelBuffer,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) stride: usize,
    pub(crate) viewport: div_engine::ViewportMetrics,
}

impl Bitmap {
    /// Top-to-bottom RGBA bytes. Color channels are premultiplied by alpha.
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Bitmap width in device pixels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Bitmap height in device pixels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Distance in bytes between the starts of adjacent bitmap rows.
    pub fn stride(&self) -> usize {
        self.stride
    }

    /// Viewport metrics used to produce the bitmap.
    pub fn viewport(&self) -> div_engine::ViewportMetrics {
        self.viewport
    }
}

/// An error from a Div UI operation.
pub enum Error {
    /// An error raised by the underlying document engine.
    Engine(div_engine::EngineError),
    /// An error creating or presenting the rendered frame.
    Compositor(div_compositor::CompositorError),
    /// An error in animation data or options.
    Animation(div_style::AnimationError),
    /// The authored tag name is not recognized.
    UnknownTag(String),
    /// The operation would re-enter a document operation that is already in progress.
    ReentrantMutation,
    /// The argument is not valid for this operation.
    InvalidArgument(&'static str),
    /// An input/output operation failed.
    Io(std::io::Error),
    /// The native platform facility is not available with this target or feature set.
    PlatformUnavailable,
    /// A native platform operation failed, with a diagnostic from the platform layer.
    Platform(String),
    /// UI tasks were still running when a headless wait gave up.
    TasksStillRunning(usize),
    /// A style sheet could not be adopted or removed.
    StyleSheet(div_engine::StyleSheetError),
    /// The call is not allowed in the element's current state, such as
    /// [`Element::show`](crate::Element::show) on a dialog that is open as
    /// a modal dialog. The text is divui's own.
    InvalidState(&'static str),
    /// The user must press a key or a button first, as for
    /// [`Element::show_picker`](crate::Element::show_picker).
    NotAllowed(&'static str),
    /// CSS text that is not a declaration Div can apply. The text names the
    /// declaration and what is wrong with it.
    InvalidStyle(String),
    /// Bytes or a file that are not an image Div can show, and why.
    InvalidImage(String),
}

/// The variant and the message. `fn main() -> Result<(), Error>` prints this
/// text, so it says what went wrong and not only the variant.
impl std::fmt::Debug for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let variant = match self {
            Self::Engine(_) => "Engine",
            Self::Compositor(_) => "Compositor",
            Self::Animation(_) => "Animation",
            Self::UnknownTag(_) => "UnknownTag",
            Self::ReentrantMutation => "ReentrantMutation",
            Self::InvalidArgument(_) => "InvalidArgument",
            Self::Io(_) => "Io",
            Self::PlatformUnavailable => "PlatformUnavailable",
            Self::Platform(_) => "Platform",
            Self::TasksStillRunning(_) => "TasksStillRunning",
            Self::StyleSheet(_) => "StyleSheet",
            Self::InvalidState(_) => "InvalidState",
            Self::NotAllowed(_) => "NotAllowed",
            Self::InvalidStyle(_) => "InvalidStyle",
            Self::InvalidImage(_) => "InvalidImage",
        };
        write!(f, "{variant}: {self}")
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Engine(error) => error.fmt(f),
            Self::Compositor(error) => error.fmt(f),
            Self::Animation(error) => error.fmt(f),
            Self::UnknownTag(tag) => f.write_str(&error_text::unknown_tag(tag)),
            Self::ReentrantMutation => f.write_str(error_text::REENTRANT_MUTATION),
            Self::InvalidArgument(message) => f.write_str(message),
            Self::Io(error) => error.fmt(f),
            Self::PlatformUnavailable => f.write_str(error_text::PLATFORM_UNAVAILABLE),
            Self::Platform(message) => f.write_str(message),
            Self::TasksStillRunning(count) => {
                write!(f, "{count} UI task(s) were still running")
            }
            Self::StyleSheet(error) => error.fmt(f),
            Self::InvalidState(message) | Self::NotAllowed(message) => f.write_str(message),
            Self::InvalidStyle(message) => f.write_str(message),
            Self::InvalidImage(message) => write!(f, "image: {message}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<div_engine::EngineError> for Error {
    fn from(value: div_engine::EngineError) -> Self {
        Self::Engine(value)
    }
}

impl From<div_engine::ViewportMetricsError> for Error {
    fn from(value: div_engine::ViewportMetricsError) -> Self {
        Self::Engine(value.into())
    }
}

impl From<div_compositor::CompositorError> for Error {
    fn from(value: div_compositor::CompositorError) -> Self {
        Self::Compositor(value)
    }
}

impl From<div_style::AnimationError> for Error {
    fn from(value: div_style::AnimationError) -> Self {
        Self::Animation(value)
    }
}

impl From<div_engine::StyleSheetError> for Error {
    fn from(value: div_engine::StyleSheetError) -> Self {
        Self::StyleSheet(value)
    }
}

impl From<std::io::Error> for Error {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}
