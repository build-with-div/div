//! The `video` elements of a document: what each one shows, the events that
//! wait, and the step of a frame that takes new pictures.

use super::source::End;
use super::{MediaError, MediaErrorCode, VideoFrame, VideoFrameMetadata, VideoSource};
use crate::image::Image;
use crate::style::Error;
use crate::{Document, Event, VisibilityState};
use div_engine::{NodeHandle, VideoPoster};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};

/// A callback for the next picture of one element.
pub(super) type FrameCallback = Box<dyn FnOnce(f64, &VideoFrameMetadata)>;

/// The state of a document's `video` elements and the work that waits.
#[derive(Default)]
pub(crate) struct VideoElements {
    states: RefCell<HashMap<NodeHandle, State>>,
    /// Posters that start to load at the next checkpoint.
    posters: RefCell<Vec<PosterStart>>,
    /// Events of the next turn: the element, its version and the name.
    events: RefCell<Vec<(NodeHandle, u64, &'static str)>>,
    /// The last number given out, for a version, a callback or a place in the
    /// order of the elements.
    last: Cell<u64>,
    /// How many states to keep before a load looks for dead ones.
    prune_at: Cell<usize>,
}

/// What the resource selection came to (HTML Standard, `networkState`).
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Network {
    #[default]
    Empty,
    /// It has a source.
    Selected,
    /// What it names is no source of frames.
    NoSource,
}

/// What one `video` element shows.
#[derive(Default)]
pub(super) struct State {
    /// The elements take their turns in the order they came to have a state.
    order: u64,
    /// Another for each load: events of an older one are void.
    version: u64,
    network: Network,
    pub(super) src_object: Option<VideoSource>,
    source: Option<VideoSource>,
    /// The number of the source's newest frame that this element knows.
    seen: u64,
    pub(super) current: Option<VideoFrame>,
    pub(super) presented: u64,
    pub(super) dropped: u64,
    pub(super) ended: bool,
    pub(super) error: Option<MediaError>,
    /// Another for each change of `poster`: a load for an older one is void.
    poster_version: u64,
    poster: Option<Image>,
    pub(super) callbacks: BTreeMap<u64, FrameCallback>,
}

struct PosterStart {
    target: NodeHandle,
    version: u64,
    source: String,
}

impl State {
    /// Take the newest frame of the source, if this element does not show it
    /// yet, and say which events follow from it.
    fn take_newest(&mut self) -> Option<(VideoFrame, &'static [&'static str])> {
        let (frame, number) = self.source.as_ref()?.newer_than(self.seen)?;
        let size = |frame: &VideoFrame| (frame.width(), frame.height());
        let events: &'static [&'static str] = match &self.current {
            None => &["resize", "loadedmetadata", "loadeddata"],
            Some(current) if size(current) != size(&frame) => &["resize"],
            Some(_) => &[],
        };
        self.dropped += number - self.seen - 1;
        self.presented += 1;
        self.seen = number;
        self.current = Some(frame.clone());
        self.ended = false;
        Some((frame, events))
    }

    /// How the source stopped, if this element has not been told yet.
    fn new_end(&self) -> Option<End> {
        if self.ended || self.error.is_some() {
            return None;
        }
        self.source.as_ref()?.end_after(self.seen)
    }

    /// Take the end of the source, and say which event it is.
    fn take_end(&mut self) -> Option<&'static str> {
        match self.new_end()? {
            End::Finished => {
                self.ended = true;
                Some("ended")
            }
            End::Failed(message) => {
                self.error = Some(MediaError {
                    code: MediaErrorCode::Decode,
                    message,
                });
                Some("error")
            }
        }
    }
}

impl VideoElements {
    /// How many elements have a state, for tests that look for leaks.
    #[cfg(feature = "testing")]
    pub(crate) fn state_count(&self) -> usize {
        self.states.borrow().len()
    }

    pub(super) fn next_number(&self) -> u64 {
        self.last.set(self.last.get() + 1);
        self.last.get()
    }

    fn targets(&self) -> Vec<NodeHandle> {
        let states = self.states.borrow();
        let mut targets: Vec<_> = states
            .iter()
            .map(|(target, state)| (state.order, *target))
            .collect();
        targets.sort_unstable_by_key(|(order, _)| *order);
        targets.into_iter().map(|(_, target)| target).collect()
    }

    /// Read the state of an element, if it has one.
    pub(super) fn read<R>(&self, target: NodeHandle, read: impl FnOnce(&State) -> R) -> Option<R> {
        self.states.borrow().get(&target).map(read)
    }

    /// Change the state of an element. `change` runs nothing of the
    /// application.
    pub(super) fn update<R>(&self, target: NodeHandle, change: impl FnOnce(&mut State) -> R) -> R {
        let mut states = self.states.borrow_mut();
        change(states.entry(target).or_insert_with(|| State {
            order: self.next_number(),
            ..State::default()
        }))
    }

    fn queue(&self, target: NodeHandle, names: &[&'static str]) {
        let version = self.read(target, |state| state.version).unwrap_or_default();
        let events = names.iter().map(|name| (target, version, *name));
        self.events.borrow_mut().extend(events);
    }

    /// Whether an event or a poster waits for the next turn. The end of a
    /// source whose last frame is still to be drawn does not, but in a
    /// minimized window, where nothing is drawn, a new frame does.
    pub(crate) fn is_pending(&self, visibility: VisibilityState) -> bool {
        !self.events.borrow().is_empty()
            || !self.posters.borrow().is_empty()
            || self.has_new_end()
            || (visibility == VisibilityState::Hidden && self.has_new_frame())
    }

    fn has_new_end(&self) -> bool {
        let states = self.states.borrow();
        states.values().any(|state| state.new_end().is_some())
    }

    fn has_new_frame(&self) -> bool {
        let states = self.states.borrow();
        states.values().any(|state| {
            let source = state.source.as_ref();
            source.is_some_and(|source| source.pushed_frames() > state.seen)
        })
    }
}

/// An event of a `video`. It does not bubble. Chromium lets a listener cancel
/// it, which has no effect; the HTML Standard does not.
fn media_event(name: &'static str) -> Event {
    Event::new(name, false, true)
}

impl Document {
    /// Whether a `<video>` of this document has a frame it has not shown, so
    /// that the next frame of the document would show something new. A window
    /// asks by itself; a host that drives
    /// [`begin_frame`](Self::begin_frame) has to.
    pub fn has_new_video_frame(&self) -> bool {
        self.inner.video_elements.has_new_frame()
    }

    /// Do what a change to an attribute means for a `video`. `name` is in
    /// lower case.
    pub(crate) fn follow_video_attribute(
        &self,
        target: NodeHandle,
        name: &str,
        value: Option<&str>,
    ) -> Result<(), Error> {
        match name {
            // Taking `src` away changes nothing until the next load.
            "src" if value.is_none() => Ok(()),
            "src" => self.load_video(target),
            "poster" => self.follow_video_poster(target, value),
            "width" | "height" => self.follow_dimension_attribute(target, name, value),
            _ => Ok(()),
        }
    }

    /// The HTML Standard's "media element load algorithm" and "resource
    /// selection algorithm" for a source of frames: the source of
    /// `srcObject`, or the one `src` names, starts from the beginning.
    pub(crate) fn load_video(&self, target: NodeHandle) -> Result<(), Error> {
        let count = self.inner.video_elements.states.borrow().len();
        if count >= self.inner.video_elements.prune_at.get().max(8) {
            self.forget_dead_videos()?;
        }
        let url = self.with_engine(|engine| {
            let url = engine.attribute(target, "src")?;
            Ok::<_, div_engine::EngineError>(url.map(str::to_owned))
        })??;
        let videos = &self.inner.video_elements;
        let version = videos.next_number();
        let mut events = Vec::new();
        videos.update(target, |state| {
            match state.network {
                Network::Empty => {}
                Network::Selected => events.extend(["abort", "emptied"]),
                Network::NoSource => events.push("emptied"),
            }
            let source = match (&state.src_object, &url) {
                (Some(source), _) => Ok(Some(source.clone())),
                (None, Some(url)) => VideoSource::from_url(url).map(Some).ok_or(url),
                (None, None) => Ok(None),
            };
            state.version = version;
            state.current = None;
            state.presented = 0;
            state.dropped = 0;
            state.ended = false;
            state.error = None;
            (state.network, state.source) = match source {
                Ok(None) => (Network::Empty, None),
                Ok(Some(source)) => {
                    events.push("loadstart");
                    source.watch();
                    // Frames from before this element did not get lost here.
                    state.seen = source.pushed_frames().saturating_sub(1);
                    (Network::Selected, Some(source))
                }
                Err(url) => {
                    events.extend(["loadstart", "error"]);
                    state.error = Some(MediaError {
                        code: MediaErrorCode::SrcNotSupported,
                        message: format!("`{url}` is not a source of frames"),
                    });
                    (Network::NoSource, None)
                }
            };
        });
        videos.queue(target, &events);
        self.show_video_state(target)
    }

    /// Show the current picture of a `video`, or without one its poster.
    fn show_video_state(&self, target: NodeHandle) -> Result<(), Error> {
        let videos = &self.inner.video_elements;
        let Some((frame, poster)) = videos.read(target, |state| {
            (state.current.clone(), state.poster.clone())
        }) else {
            return Ok(());
        };
        self.with_engine_mut(|engine| match &frame {
            Some(frame) => engine.show_video_picture(target, frame.picture()),
            None => engine.show_video_poster(
                target,
                poster.as_ref().map(|poster| VideoPoster {
                    source: poster.url(),
                    sha256: poster.digest(),
                    file: poster.file(),
                    bytes: poster.bytes(),
                }),
            ),
        })
    }

    /// The step of a frame that takes the newest picture of every source, and
    /// then runs the callbacks for it, before the animation frame callbacks.
    pub(crate) fn present_video_frames(&self, time_ms: f64) -> Result<(), Error> {
        for target in self.take_video_frames()? {
            self.run_video_frame_callbacks(target, time_ms);
        }
        Ok(())
    }

    /// Show the newest picture of every source that has a new one, and queue
    /// the events for it. Returns the elements that changed.
    fn take_video_frames(&self) -> Result<Vec<NodeHandle>, Error> {
        let videos = &self.inner.video_elements;
        if !videos.has_new_frame() {
            return Ok(Vec::new());
        }
        self.forget_dead_videos()?;
        let mut presented = Vec::new();
        for target in videos.targets() {
            let Some((frame, events)) = videos.update(target, State::take_newest) else {
                continue;
            };
            self.with_engine_mut(|engine| engine.show_video_picture(target, frame.picture()))?;
            videos.queue(target, events);
            presented.push(target);
        }
        Ok(presented)
    }

    /// Run the callbacks one element had before this call, in the order they
    /// were requested. No borrow is held while one runs, so it can request
    /// and cancel others.
    fn run_video_frame_callbacks(&self, target: NodeHandle, time_ms: f64) {
        let videos = &self.inner.video_elements;
        let last = videos.last.get();
        let metadata = videos.read(target, |state| {
            let frame = state.current.as_ref()?;
            Some(VideoFrameMetadata {
                presentation_time: time_ms,
                expected_display_time: time_ms,
                width: frame.width(),
                height: frame.height(),
                media_time: frame.timestamp().as_secs_f64(),
                presented_frames: state.presented,
            })
        });
        let Some(metadata) = metadata.flatten() else {
            return;
        };
        loop {
            let next = videos.update(target, |state| match state.callbacks.first_entry() {
                Some(entry) if *entry.key() <= last => Some(entry.remove()),
                _ => None,
            });
            let Some(callback) = next else {
                break;
            };
            crate::panics::guard(
                Some(self),
                || "a video frame callback".into(),
                || {
                    crate::context::with_document(self, || {
                        crate::runtime::untracked(|| callback(time_ms, &metadata));
                    });
                },
            );
        }
    }

    /// Fire the events queued before this turn, then those for the sources
    /// that have stopped.
    ///
    /// A minimized window draws no frames, and a video goes on in it all the
    /// same (the HTML Standard ends playback by the position in the media and
    /// not by what is on the screen). So the pictures are taken here then,
    /// and the callbacks for them wait for a frame that shows one.
    pub(crate) fn dispatch_video_events(&self) -> Result<(), Error> {
        let videos = &self.inner.video_elements;
        if self.visibility_state() == VisibilityState::Hidden {
            self.take_video_frames()?;
        }
        let events = std::mem::take(&mut *videos.events.borrow_mut());
        for (target, version, name) in events {
            if videos.read(target, |state| state.version) == Some(version)
                && self.target_is_live(target)?
            {
                self.dispatch_to(target, &media_event(name))?;
            }
        }
        if videos.has_new_end() {
            self.forget_dead_videos()?;
        }
        for target in videos.targets() {
            // A listener can have removed the element or its state.
            if videos.read(target, |state| state.new_end().is_some()) != Some(true)
                || !self.target_is_live(target)?
            {
                continue;
            }
            if let Some(name) = videos.update(target, State::take_end) {
                self.dispatch_to(target, &media_event(name))?;
            }
        }
        Ok(())
    }

    /// The `poster` of a `video` is now `value`.
    fn follow_video_poster(&self, target: NodeHandle, value: Option<&str>) -> Result<(), Error> {
        let videos = &self.inner.video_elements;
        let version = videos.next_number();
        videos.update(target, |state| state.poster_version = version);
        let Some(source) = value.filter(|source| !source.is_empty()) else {
            return self.finish_video_poster(target, version, None);
        };
        // The application can drop an `Image` as soon as this returns.
        if let Some(image) = Image::from_url(source) {
            return self.finish_video_poster(target, version, Some(image));
        }
        videos.posters.borrow_mut().push(PosterStart {
            target,
            version,
            source: source.to_owned(),
        });
        Ok(())
    }

    /// Start loading the posters set since the last checkpoint, where the
    /// images of `img` elements start too.
    pub(crate) fn start_video_posters(&self) -> Result<(), Error> {
        let videos = &self.inner.video_elements;
        let starts = std::mem::take(&mut *videos.posters.borrow_mut());
        for PosterStart {
            target,
            version,
            source,
        } in starts
        {
            let current = videos.read(target, |state| state.poster_version);
            if current != Some(version) || !self.target_is_live(target)? {
                continue;
            }
            let found = self.find_image(&source)?;
            match found.in_memory() {
                Some(image) => self.finish_video_poster(target, version, image)?,
                None => self.load_video_poster(target, version, found)?,
            }
        }
        Ok(())
    }

    #[cfg(feature = "async")]
    fn load_video_poster(
        &self,
        target: NodeHandle,
        version: u64,
        source: crate::image_source::Source,
    ) -> Result<(), Error> {
        let document = std::rc::Rc::downgrade(&self.inner);
        crate::task::spawn_local_unscoped(async move {
            let read = crate::task::spawn_blocking(move || source.read()).await;
            let Some(inner) = document.upgrade() else {
                return;
            };
            let document = Document { inner };
            let image = read.ok().map(Image::from_read);
            if let Err(error) = document.finish_video_poster(target, version, image) {
                document.report_error(&error.to_string());
            }
        })
        .detach();
        Ok(())
    }

    #[cfg(not(feature = "async"))]
    fn load_video_poster(
        &self,
        target: NodeHandle,
        version: u64,
        source: crate::image_source::Source,
    ) -> Result<(), Error> {
        let image = source.read().ok().map(Image::from_read);
        self.finish_video_poster(target, version, image)
    }

    /// The poster is there, or there is none. Like the web, a poster that
    /// does not load fires no event.
    fn finish_video_poster(
        &self,
        target: NodeHandle,
        version: u64,
        image: Option<Image>,
    ) -> Result<(), Error> {
        let videos = &self.inner.video_elements;
        if videos.read(target, |state| state.poster_version) != Some(version)
            || !self.target_is_live(target)?
        {
            return Ok(());
        }
        let shows_poster = videos.update(target, |state| {
            state.poster = image;
            state.current.is_none()
        });
        if shows_poster {
            self.show_video_state(target)?;
        }
        Ok(())
    }

    /// A copy of a `video` loads its own source and poster.
    pub(crate) fn load_cloned_video(&self, target: NodeHandle) -> Result<(), Error> {
        let (named, poster) = self.with_engine(|engine| {
            let named = engine.attribute(target, "src")?.is_some();
            let poster = engine.attribute(target, "poster")?.map(str::to_owned);
            Ok::<_, div_engine::EngineError>((named, poster))
        })??;
        if poster.is_some() {
            self.follow_video_poster(target, poster.as_deref())?;
        }
        if named {
            self.load_video(target)?;
        }
        Ok(())
    }

    /// Let go of the state of removed elements.
    pub(crate) fn forget_removed_videos(&self, handles: &[NodeHandle]) {
        let videos = &self.inner.video_elements;
        if videos.states.borrow().is_empty() {
            return;
        }
        // What a callback captured can use the document while it is dropped.
        let removed: Vec<_> = {
            let mut states = videos.states.borrow_mut();
            let removed = handles.iter().filter_map(|target| states.remove(target));
            removed.collect()
        };
        drop(removed);
    }

    /// Let go of the state of elements that went away on their own.
    fn forget_dead_videos(&self) -> Result<(), Error> {
        let mut dead = Vec::new();
        for target in self.inner.video_elements.targets() {
            if !self.target_is_live(target)? {
                dead.push(target);
            }
        }
        if !dead.is_empty() {
            self.forget_removed_videos(&dead);
        }
        let videos = &self.inner.video_elements;
        videos.prune_at.set(2 * videos.states.borrow().len());
        Ok(())
    }
}
