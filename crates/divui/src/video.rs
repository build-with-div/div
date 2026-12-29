//! `<video>`: a box that shows frames your application makes.
//!
//! Div has no video decoder. Your application, or a crate it uses, reads and
//! decodes the video, plays the sound and decides when each picture is due.
//! It hands every picture to a [`VideoSource`], from any thread, and the
//! element that has the source as its `src` shows it in the window's next
//! frame.
//!
//! ```
//! use div::prelude::*;
//! use div::video::{VideoFrame, VideoSource};
//!
//! # fn main() -> Result<(), div::Error> {
//! # let mut app = HeadlessApp::new(ViewportMetrics::from_logical_size(400.0, 300.0, 1.0)?)?;
//! let source = VideoSource::new();
//! // On the thread of the decoder, for each picture when it is due:
//! let (width, height) = (320, 180);
//! let pixels = vec![255; width as usize * height as usize * 4];
//! source.push(VideoFrame::rgba(width, height, &pixels)?);
//!
//! # app.mount(|| {
//! view! {
//!     <video src={&source} poster="cover.png" style:border-radius="12px"></video>
//! }
//! # })?;
//! # app.render(RenderOptions::default())?;
//! # Ok(())
//! # }
//! ```
//!
//! The box is the web's: its natural size is that of the current picture, or
//! before the first one that of the `poster`, or 300 by 150 without either.
//! `object-fit` is `contain` unless a style says otherwise, `object-position`
//! and `border-radius` work as on an image, and `width` and `height`
//! attributes set the size and the ratio.
//!
//! These events of the web's `HTMLMediaElement` fire, and do not bubble:
//!
//! | Event | When |
//! |---|---|
//! | `loadstart` | The element got a source |
//! | `resize` | The first picture is there, or one of another size |
//! | `loadedmetadata`, `loadeddata` | The first picture is there |
//! | `ended` | The last picture was shown after [`VideoSource::end`] |
//! | `error` | [`VideoSource::fail`], or a `src` that is no [`VideoSource`] |
//! | `abort`, `emptied` | Another source replaces the one before |
//!
//! A minimized window draws nothing, but its videos go on and their events
//! come. Only the callbacks of
//! [`request_video_frame_callback`](HtmlVideoElement::request_video_frame_callback)
//! wait until a frame shows a new picture again.
//!
//! There is no `play()`, `pause()`, seeking, volume or duration, no event for
//! them, and `controls` draws no working buttons: the application has the
//! player, so it has its buttons too. A canvas can draw the current picture:
//! pass the element to
//! [`draw_image`](crate::CanvasRenderingContext2d::draw_image).

use crate::document::Document;
use crate::image::Image;
use crate::style::Error;
use crate::{Element, IntoView, ViewNode};
use std::fmt;
use std::num::NonZeroU64;

mod elements;
mod source;

pub(crate) use elements::VideoElements;
#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
pub(crate) use source::set_loop_waker;
pub use source::{VideoFrame, VideoSource};

/// A `<video>` element (`HTMLVideoElement`).
#[derive(Clone)]
pub struct HtmlVideoElement {
    element: Element,
}

impl fmt::Debug for HtmlVideoElement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("HtmlVideoElement")
            .field(&self.element)
            .finish()
    }
}

/// How much of the video is there (`HTMLMediaElement.readyState`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[non_exhaustive]
pub enum VideoReadyState {
    /// `HAVE_NOTHING`: no picture yet.
    HaveNothing = 0,
    /// `HAVE_CURRENT_DATA`: there is a picture. Whether another follows is
    /// something only the application knows.
    HaveCurrentData = 2,
}

/// Why a video stopped (`MediaError.code`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MediaErrorCode {
    /// `MEDIA_ERR_DECODE`: the application called [`VideoSource::fail`].
    Decode = 3,
    /// `MEDIA_ERR_SRC_NOT_SUPPORTED`: `src` names no [`VideoSource`]. A file
    /// or a web address cannot be one.
    SrcNotSupported = 4,
}

/// What went wrong with a video (`MediaError`).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct MediaError {
    /// What kind of error it is.
    pub code: MediaErrorCode,
    /// A text for the developer.
    pub message: String,
}

/// How many pictures an element has shown (`VideoPlaybackQuality`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct VideoPlaybackQuality {
    /// The pictures pushed since the element got its source, up to the
    /// current one.
    pub total_video_frames: u64,
    /// Those of them that were never shown, because a newer one came first.
    pub dropped_video_frames: u64,
}

/// What a callback of
/// [`HtmlVideoElement::request_video_frame_callback`] is told
/// (`VideoFrameCallbackMetadata`). Times are document times in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct VideoFrameMetadata {
    /// When the picture was handed to the frame that shows it.
    pub presentation_time: f64,
    /// When it is expected on the screen: the time of that frame.
    pub expected_display_time: f64,
    /// The picture's width in pixels.
    pub width: u32,
    /// The picture's height in pixels.
    pub height: u32,
    /// The picture's time in the video in seconds,
    /// [`VideoFrame::with_timestamp`].
    pub media_time: f64,
    /// How many pictures this element has shown, with this one. A jump of
    /// more than one means that a callback was not requested in time.
    pub presented_frames: u64,
}

/// A request of [`HtmlVideoElement::request_video_frame_callback`], for
/// [`HtmlVideoElement::cancel_video_frame_callback`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct VideoFrameCallbackHandle(NonZeroU64);

impl HtmlVideoElement {
    /// Creates a `<video>` element in `document`.
    pub fn create(document: &Document) -> Result<Self, Error> {
        let element = Element::create(document, "video")?;
        Ok(Self { element })
    }

    /// The element as a video, or `None` if it is not a `<video>`.
    pub fn from_element(element: &Element) -> Option<Self> {
        let tag = element
            .document
            .with_engine(|engine| engine.element_tag(element.handle));
        matches!(tag, Ok(Ok(div_dom::ElementTag::Video))).then(|| Self {
            element: element.clone(),
        })
    }

    /// The video as an untyped element.
    pub fn element(&self) -> &Element {
        &self.element
    }

    /// `srcObject`: the source set with [`Self::set_src_object`]. The one a
    /// `src` attribute names is not here, as on the web.
    pub fn src_object(&self) -> Option<VideoSource> {
        self.read(|state| state.src_object.clone()).flatten()
    }

    /// Sets `srcObject`, which wins over the `src` attribute, and starts it.
    /// `None` goes back to what `src` names, or to nothing.
    pub fn set_src_object(&self, source: Option<&VideoSource>) -> Result<(), Error> {
        let document = &self.element.document;
        document
            .inner
            .video_elements
            .update(self.element.handle, |state| {
                state.src_object = source.cloned();
            });
        document.load_video(self.element.handle)
    }

    /// `load()`: starts the source again. After the `src` attribute was
    /// removed, which alone changes nothing, the element is empty and shows
    /// its poster.
    pub fn load(&self) -> Result<(), Error> {
        self.element.document.load_video(self.element.handle)
    }

    /// Shows `poster` until the first picture is there. It sets the `poster`
    /// attribute, which also takes what the `src` of an `<img>` can name.
    pub fn set_poster(&self, poster: &Image) -> Result<(), Error> {
        self.element.set_attribute("poster", poster.url())
    }

    /// `videoWidth`: the width of the current picture in pixels, 0 without
    /// one.
    pub fn video_width(&self) -> u32 {
        self.frame().map_or(0, |frame| frame.width())
    }

    /// `videoHeight`: the height of the current picture in pixels, 0 without
    /// one.
    pub fn video_height(&self) -> u32 {
        self.frame().map_or(0, |frame| frame.height())
    }

    /// `currentTime`: the time of the current picture in seconds, as
    /// [`VideoFrame::with_timestamp`] gave it, 0 without one.
    pub fn current_time(&self) -> f64 {
        self.frame()
            .map_or(0.0, |frame| frame.timestamp().as_secs_f64())
    }

    /// The picture the element shows.
    pub fn frame(&self) -> Option<VideoFrame> {
        self.read(|state| state.current.clone()).flatten()
    }

    /// `readyState`: whether there is a picture.
    pub fn ready_state(&self) -> VideoReadyState {
        match self.frame() {
            Some(_) => VideoReadyState::HaveCurrentData,
            None => VideoReadyState::HaveNothing,
        }
    }

    /// `ended`: whether the last picture was shown.
    pub fn ended(&self) -> bool {
        self.read(|state| state.ended).unwrap_or(false)
    }

    /// `error`: why the video stopped, or `None` if it did not fail.
    pub fn error(&self) -> Option<MediaError> {
        self.read(|state| state.error.clone()).flatten()
    }

    /// `getVideoPlaybackQuality()`: the pictures shown and dropped.
    pub fn video_playback_quality(&self) -> VideoPlaybackQuality {
        self.read(|state| VideoPlaybackQuality {
            total_video_frames: state.presented + state.dropped,
            dropped_video_frames: state.dropped,
        })
        .unwrap_or_default()
    }

    /// `requestVideoFrameCallback()`: calls `callback` once, in the frame of
    /// the window that shows the next new picture, before the callbacks of
    /// [`Document::request_animation_frame`]. It gets that frame's time in
    /// milliseconds and what is known about the picture. Request it again in
    /// the callback to follow every picture.
    ///
    /// ```
    /// # use div::prelude::*;
    /// # use div::video::{HtmlVideoElement, VideoFrame, VideoSource};
    /// # fn main() -> Result<(), div::Error> {
    /// # let app = HeadlessApp::new(ViewportMetrics::from_logical_size(80.0, 60.0, 1.0)?)?;
    /// # let source = VideoSource::new();
    /// let video = HtmlVideoElement::create(app.document())?;
    /// video.set_src_object(Some(&source))?;
    /// video.request_video_frame_callback(|_now, frame| {
    ///     println!("{} seconds in", frame.media_time);
    /// });
    /// # source.push(VideoFrame::rgba(1, 1, &[255; 4])?);
    /// # app.render(RenderOptions::default())?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn request_video_frame_callback(
        &self,
        callback: impl FnOnce(f64, &VideoFrameMetadata) + 'static,
    ) -> VideoFrameCallbackHandle {
        let videos = &self.element.document.inner.video_elements;
        let number = videos.next_number();
        videos.update(self.element.handle, |state| {
            state.callbacks.insert(number, Box::new(callback));
        });
        VideoFrameCallbackHandle(NonZeroU64::new(number).expect("numbers start at 1"))
    }

    /// `cancelVideoFrameCallback()`: takes a request back. One that already
    /// ran, or that belongs to another element, is ignored.
    pub fn cancel_video_frame_callback(&self, handle: VideoFrameCallbackHandle) {
        let videos = &self.element.document.inner.video_elements;
        // What the callback captured is dropped after the borrow ends.
        let cancelled = videos.update(self.element.handle, |state| {
            state.callbacks.remove(&handle.0.get())
        });
        drop(cancelled);
    }

    fn read<R>(&self, read: impl FnOnce(&elements::State) -> R) -> Option<R> {
        let videos = &self.element.document.inner.video_elements;
        videos.read(self.element.handle, read)
    }
}

impl IntoView for HtmlVideoElement {
    fn into_view(self) -> ViewNode {
        ViewNode::Element(self.element)
    }
}
