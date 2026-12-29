//! Frames of video on their way from the application's decoder, on any
//! thread, to the elements that show them.

use crate::style::Error;
use crate::AttributeValue;
use div_engine::VideoPicture;
use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::Duration;

/// One picture of a video: pixels, and its time in the video.
///
/// It can be made on any thread. Making it copies the pixels once and checks
/// whether they are all opaque, so do it where the video is decoded; a clone
/// and [`VideoSource::push`] copy nothing.
#[derive(Clone)]
pub struct VideoFrame {
    picture: VideoPicture,
    timestamp: Duration,
}

impl VideoFrame {
    /// A frame of `height` rows of `width` pixels without gaps. Each pixel is
    /// four bytes: red, green, blue and alpha in sRGB, not multiplied by
    /// alpha.
    ///
    /// ```
    /// use div::video::VideoFrame;
    ///
    /// # fn main() -> Result<(), div::Error> {
    /// // Two pixels, a red one and a blue one.
    /// let frame = VideoFrame::rgba(2, 1, &[255, 0, 0, 255, 0, 0, 255, 255])?;
    /// assert_eq!((frame.width(), frame.height()), (2, 1));
    /// // Too few bytes.
    /// assert!(VideoFrame::rgba(2, 1, &[255, 0, 0, 255]).is_err());
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// Fails for a size of zero, one that is too large, and another number of
    /// bytes than `4 * width * height`.
    pub fn rgba(width: u32, height: u32, pixels: &[u8]) -> Result<Self, Error> {
        let row = width as usize * 4;
        if row.checked_mul(height as usize) != Some(pixels.len()) {
            return Err(Error::InvalidArgument(
                "a frame needs four bytes for each pixel, and no more",
            ));
        }
        Self::rgba_with_stride(width, height, row, pixels)
    }

    /// A frame whose rows start `stride` bytes apart, as decoders often leave
    /// them. The bytes between two rows are ignored.
    ///
    /// Fails for a size of zero, one that is too large, a `stride` under
    /// `4 * width`, and too few bytes.
    pub fn rgba_with_stride(
        width: u32,
        height: u32,
        stride: usize,
        pixels: &[u8],
    ) -> Result<Self, Error> {
        VideoPicture::from_rgba(width, height, stride, pixels)
            .map(|picture| Self {
                picture,
                timestamp: Duration::ZERO,
            })
            .ok_or(Error::InvalidArgument(
                "a frame needs a size, rows as long as its stride says and a byte for each \
                 color and alpha",
            ))
    }

    /// The same frame with its time in the video, which
    /// [`HtmlVideoElement::current_time`](super::HtmlVideoElement::current_time)
    /// and [`VideoFrameMetadata::media_time`](super::VideoFrameMetadata::media_time)
    /// report. It does not delay the frame. 0 without it.
    #[must_use]
    pub fn with_timestamp(mut self, timestamp: Duration) -> Self {
        self.timestamp = timestamp;
        self
    }

    /// The width in pixels.
    pub fn width(&self) -> u32 {
        self.picture.size().0
    }

    /// The height in pixels.
    pub fn height(&self) -> u32 {
        self.picture.size().1
    }

    /// The time in the video.
    pub fn timestamp(&self) -> Duration {
        self.timestamp
    }

    pub(super) fn picture(&self) -> &VideoPicture {
        &self.picture
    }
}

impl fmt::Debug for VideoFrame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VideoFrame")
            .field("width", &self.width())
            .field("height", &self.height())
            .field("timestamp", &self.timestamp)
            .finish_non_exhaustive()
    }
}

/// How the frames of a source stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum End {
    Finished,
    Failed(String),
}

#[derive(Default)]
struct Frames {
    newest: Option<VideoFrame>,
    /// How many were pushed: the number of the newest one, counted from 1.
    pushed: u64,
    end: Option<End>,
    /// The threads whose documents show this source.
    watchers: Vec<Weak<Wake>>,
}

struct Shared {
    url: String,
    frames: Mutex<Frames>,
}

/// Where a `<video>` gets its frames.
///
/// The application decodes the video, on a thread of its own, and pushes each
/// frame when it is time to show it. The element shows the newest one in the
/// next frame of its window. One that was replaced before that is never
/// drawn, so a slow window drops frames and does not fall behind.
///
/// A copy is another handle to the same source, for the decoder's thread. Any
/// number of elements can show one source, in any window. A source keeps its
/// newest frame, so an element that comes later shows it at once.
///
/// ```
/// use div::prelude::*;
/// use div::video::{VideoFrame, VideoSource};
///
/// # fn main() -> Result<(), div::Error> {
/// # let mut app = HeadlessApp::new(ViewportMetrics::from_logical_size(80.0, 60.0, 1.0)?)?;
/// let source = VideoSource::new();
/// let decoder = source.clone();
/// let thread = std::thread::spawn(move || {
///     let frame = VideoFrame::rgba(16, 9, &[255; 16 * 9 * 4])?;
///     decoder.push(frame);
///     decoder.end();
///     Ok::<_, div::Error>(())
/// });
///
/// # app.mount(|| {
/// view! { <video src={&source} on:ended={|_: &Event| println!("The end")}></video> }
/// # })?;
/// # thread.join().unwrap()?;
/// # app.render(RenderOptions::default())?;
/// # Ok(())
/// # }
/// ```
#[derive(Clone)]
pub struct VideoSource(Arc<Shared>);

/// The sources there are, by the URL that names them in a `src`.
fn sources() -> MutexGuard<'static, HashMap<String, Weak<Shared>>> {
    static SOURCES: OnceLock<Mutex<HashMap<String, Weak<Shared>>>> = OnceLock::new();
    SOURCES
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

impl Drop for Shared {
    fn drop(&mut self) {
        sources().remove(&self.url);
    }
}

impl VideoSource {
    /// A source without a frame.
    pub fn new() -> Self {
        static LAST: AtomicU64 = AtomicU64::new(0);
        let number = LAST.fetch_add(1, Ordering::Relaxed) + 1;
        let shared = Arc::new(Shared {
            url: format!("blob:div-video/{number}"),
            frames: Mutex::default(),
        });
        sources().insert(shared.url.clone(), Arc::downgrade(&shared));
        Self(shared)
    }

    /// Show `frame` from the next frame of the window on, in place of the one
    /// before it. It can be called on any thread, and wakes the window.
    ///
    /// A frame after [`end`](Self::end) starts the video again, so a loop can
    /// simply go on. One after [`fail`](Self::fail) is ignored.
    pub fn push(&self, frame: VideoFrame) {
        let mut frames = self.frames();
        if matches!(frames.end, Some(End::Failed(_))) {
            return;
        }
        frames.end = None;
        frames.newest = Some(frame);
        frames.pushed += 1;
        Self::wake(frames);
    }

    /// No frame follows. The elements keep the last one and fire `ended`
    /// after they have shown it.
    pub fn end(&self) {
        self.stop(End::Finished);
    }

    /// The video cannot go on: its data is broken, or the connection is
    /// gone. The elements fire `error`, and
    /// [`HtmlVideoElement::error`](super::HtmlVideoElement::error) has
    /// `message`. They keep the last frame. This is final: to try again,
    /// give the element a new source. After [`end`](Self::end) it does
    /// nothing until another frame comes.
    pub fn fail(&self, message: impl Into<String>) {
        self.stop(End::Failed(message.into()));
    }

    fn stop(&self, end: End) {
        let mut frames = self.frames();
        // The first end stays.
        if frames.end.is_none() {
            frames.end = Some(end);
            Self::wake(frames);
        }
    }

    /// How many frames were pushed until now.
    pub fn pushed_frames(&self) -> u64 {
        self.frames().pushed
    }

    /// The `src` that names this source while a handle to it exists. In
    /// `view!`, `src={source}` writes it.
    pub fn url(&self) -> &str {
        &self.0.url
    }

    fn frames(&self) -> MutexGuard<'_, Frames> {
        // A push cannot panic half way, so what is there is whole.
        self.0.frames.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Wake the event loops of the threads that show this source, without
    /// holding the frames.
    fn wake(mut frames: MutexGuard<'_, Frames>) {
        frames.watchers.retain(|watcher| watcher.strong_count() > 0);
        let watchers: Vec<_> = frames.watchers.iter().filter_map(Weak::upgrade).collect();
        drop(frames);
        for watcher in watchers {
            watcher.wake();
        }
    }

    pub(super) fn from_url(url: &str) -> Option<Self> {
        // The map's lock ends before the source can, which takes it too.
        let shared = sources().get(url).and_then(Weak::upgrade);
        shared.map(Self)
    }

    pub(super) fn is(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// Wake this thread's event loop from now on when something changes.
    pub(super) fn watch(&self) {
        WAKE.with(|wake| {
            let wake = Arc::downgrade(wake);
            let mut frames = self.frames();
            if !frames.watchers.iter().any(|known| known.ptr_eq(&wake)) {
                frames.watchers.push(wake);
            }
        });
    }

    /// The newest frame and its number, if that is after `seen`.
    pub(super) fn newer_than(&self, seen: u64) -> Option<(VideoFrame, u64)> {
        let frames = self.frames();
        let newest = frames.newest.as_ref().filter(|_| frames.pushed > seen)?;
        Some((newest.clone(), frames.pushed))
    }

    /// How the frames stopped, once the element that has `seen` that many
    /// has seen the last.
    pub(super) fn end_after(&self, seen: u64) -> Option<End> {
        let frames = self.frames();
        frames.end.clone().filter(|_| frames.pushed <= seen)
    }
}

impl Default for VideoSource {
    fn default() -> Self {
        Self::new()
    }
}

/// Two handles to one source are equal.
impl PartialEq for VideoSource {
    fn eq(&self, other: &Self) -> bool {
        self.is(other)
    }
}

impl Eq for VideoSource {}

impl fmt::Debug for VideoSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let frames = self.frames();
        f.debug_struct("VideoSource")
            .field("url", &self.0.url)
            .field("pushed", &frames.pushed)
            .field("end", &frames.end)
            .finish_non_exhaustive()
    }
}

impl AttributeValue for VideoSource {
    fn attribute_value(&self, _name: &str) -> Option<String> {
        Some(self.0.url.clone())
    }
}

type Waker = Arc<dyn Fn() + Send + Sync>;

/// Wakes the event loop of one thread, while it runs one.
#[derive(Default)]
struct Wake(Mutex<Option<Waker>>);

impl Wake {
    fn wake(&self) {
        let waker = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(waker) = waker {
            waker();
        }
    }
}

thread_local! {
    static WAKE: Arc<Wake> = Arc::default();
}

/// New frames wake this thread's event loop through `waker`, or nothing does.
#[cfg(any(
    test,
    all(feature = "linux", target_os = "linux"),
    all(feature = "macos", target_os = "macos"),
    all(feature = "windows", target_os = "windows")
))]
pub(crate) fn set_loop_waker(waker: Option<Waker>) {
    WAKE.with(|wake| {
        *wake.0.lock().unwrap_or_else(PoisonError::into_inner) = waker;
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn frame(shade: u8) -> VideoFrame {
        VideoFrame::rgba(1, 1, &[shade, 0, 0, 255]).unwrap()
    }

    #[test]
    fn a_source_is_found_by_its_url_while_a_handle_exists() {
        let source = VideoSource::new();
        let url = source.url().to_owned();
        assert_eq!(VideoSource::from_url(&url), Some(source.clone()));
        assert_ne!(VideoSource::new(), source);
        drop(source);
        assert_eq!(VideoSource::from_url(&url), None);
    }

    #[test]
    fn only_the_newest_frame_is_kept() {
        let source = VideoSource::new();
        assert!(source.newer_than(0).is_none());
        for shade in 1..=3 {
            let time = Duration::from_millis(u64::from(shade));
            source.push(frame(shade).with_timestamp(time));
        }
        let (newest, number) = source.newer_than(0).unwrap();
        assert_eq!((newest.timestamp().as_millis(), number), (3, 3));
        assert!(source.newer_than(3).is_none());
    }

    #[test]
    fn the_end_waits_for_the_last_frame_and_a_new_frame_undoes_it() {
        let source = VideoSource::new();
        source.push(frame(1));
        source.end();
        assert_eq!(source.end_after(0), None);
        assert_eq!(source.end_after(1), Some(End::Finished));
        source.push(frame(2));
        assert_eq!(source.end_after(2), None);
        source.fail("cut off");
        source.end();
        source.push(frame(3));
        assert_eq!(source.pushed_frames(), 2);
        assert_eq!(source.end_after(2), Some(End::Failed("cut off".into())));
    }

    #[test]
    fn a_push_on_another_thread_wakes_the_loop_that_shows_the_source() {
        let count = Arc::new(AtomicUsize::new(0));
        let counter = count.clone();
        set_loop_waker(Some(Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        })));
        let source = VideoSource::new();
        let pusher = source.clone();
        let push = move |shade| {
            let pusher = pusher.clone();
            std::thread::spawn(move || pusher.push(frame(shade)))
                .join()
                .unwrap();
        };
        push(1);
        assert_eq!(count.load(Ordering::SeqCst), 0, "nobody watches yet");
        source.watch();
        source.watch();
        push(2);
        assert_eq!(count.load(Ordering::SeqCst), 1);
        set_loop_waker(None);
        push(3);
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }
}
