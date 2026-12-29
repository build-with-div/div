//! The `img` element: how its image loads, and what it says about it (HTML
//! Standard, "The img element").
//!
//! A `src` that names an image already in memory, an [`Image`] or one that
//! another element shows, shows it at once. Any other starts to load after
//! the code that set it: a `data:` URL and what the document's resource
//! provider has are there for the next frame, a `file:` and an `http:` or
//! `https:` URL load in the background. `load` or `error` fires in a turn
//! after that, and neither bubbles. What the pinned Chromium does at each
//! step is in `tests/fidelity/fixtures/image-element-v1/events-linux.json`.
//!
//! `srcset` and `sizes`, or the `source` elements before the image in a
//! `picture`, give several files to choose from (`image_source_set.rs`). The
//! choice is made with the other loads, and again when the window's size, its
//! scale or another answer to a media query changes; the old picture stays
//! until the new one is there or has failed. An image with `loading="lazy"`
//! starts to load once its box is near what can be seen ([`LAZY_MARGIN`]).
//!
//! ```
//! # fn main() -> Result<(), div::Error> {
//! use div::prelude::*;
//!
//! # let mut app = HeadlessApp::new(ViewportMetrics::from_logical_size(80.0, 60.0, 1.0)?)?;
//! # app.mount(|| {
//! let failed = create_signal(false);
//! view! {
//!     <img
//!         src="photo.png"
//!         alt="A lake"
//!         on:load={|event: &Event| {
//!             let image = event.target().expect("the image");
//!             println!("{} pixels wide", image.natural_width().unwrap());
//!         }}
//!         on:error={move |_: &Event| failed.set(true)}
//!     />
//! }
//! # })
//! # }
//! ```

use crate::document::Document;
use crate::image::{Image, WeakImage};
use crate::image_source::Source;
use crate::image_source_set as source_set;
use crate::style::Error;
use crate::{DomException, Element, Event};
use div_engine::{ImageFile, MissingImage, NodeHandle};
use div_style::media_query::MediaValues;
use div_style::{AspectRatio, RendererStyleValue, StyleProperty, StyleValue};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

/// How far outside the visible part of the page, and of each scroller around
/// it, a lazy image starts to load, in CSS pixels: to the sides, and up and
/// down. The HTML Standard leaves the distance to the browser; these are
/// pinned Chromium's (`tests/fidelity/fixtures/details-and-sources-v1`).
const LAZY_MARGIN: (f32, f32) = (625.0, 1250.0);

/// The images of a document's `img` elements and the work that waits.
#[derive(Default)]
pub(crate) struct ImageElements {
    states: RefCell<HashMap<NodeHandle, State>>,
    /// Sources that start to load at the next checkpoint.
    starts: RefCell<Vec<Start>>,
    /// Lazy images that are not near enough yet.
    lazy: RefCell<Vec<Start>>,
    /// What the files of `srcset` and `picture` were chosen for.
    environment: Cell<Option<MediaValues>>,
    events: RefCell<Vec<Outcome>>,
    /// What loads in the background, by source.
    #[cfg(feature = "async")]
    loads: RefCell<HashMap<String, Load>>,
    /// The images some element or value holds, by the source that named them.
    available: RefCell<HashMap<String, WeakImage>>,
    versions: Cell<u64>,
    /// How many states and names to keep before looking for dead ones.
    prune_at: Cell<usize>,
    /// When a window last drew a frame, and the document time of it.
    #[cfg(any(
        all(feature = "linux", target_os = "linux"),
        all(feature = "macos", target_os = "macos"),
        all(feature = "windows", target_os = "windows")
    ))]
    pub(crate) drawn: Cell<Option<(std::time::Instant, f64)>>,
}

/// What one `img` element shows.
#[derive(Default)]
struct State {
    /// Another for each change of `src`: work for an older one is void.
    version: u64,
    complete: bool,
    current_source: String,
    image: Option<Image>,
    /// How many of the image's pixels fill a CSS pixel; 0 is 1.
    density: f64,
    /// The image that loads from a choice, and its density.
    next_source: String,
    next_density: f64,
    /// `srcset` or a `picture` gives the files to choose from.
    has_choice: bool,
    /// The `source` whose `width` and `height` are the image's.
    dimensions: Option<NodeHandle>,
    /// Another file loads for a new window size or scale. The image stays
    /// until then, and no `error` fires when there is no file.
    is_replacing: bool,
    decodes: Vec<ImageDecode>,
}

/// The size of a file with `density` pixels to a CSS pixel.
fn at_density(mut file: ImageFile, density: f64) -> ImageFile {
    if density > 0.0 && density != 1.0 {
        let shrink = |size: f32| (f64::from(size) / density) as f32;
        file.width = file.width.map(shrink);
        file.height = file.height.map(shrink);
    }
    file
}

/// One source that loads, for every element that has named it since.
#[cfg(feature = "async")]
#[derive(Default)]
struct Load {
    /// The elements in the order they came, with the version of their state.
    waiting: Vec<(NodeHandle, u64)>,
    /// Dropping it gives the loading up.
    task: Option<crate::task::Task<()>>,
}

struct Start {
    target: NodeHandle,
    version: u64,
    /// `None` is still to be chosen.
    source: Option<String>,
    /// A lazy image that has come near.
    is_near: bool,
    /// The choice is made again, for another window size or scale.
    is_again: bool,
}

struct Outcome {
    target: NodeHandle,
    version: u64,
    loaded: bool,
}

/// The promise of [`Element::decode`].
#[derive(Clone)]
#[must_use = "a future does nothing until it is awaited"]
pub struct ImageDecode(Rc<Decode>);

#[derive(Default)]
struct Decode {
    result: Cell<Option<Result<(), DomException>>>,
    waker: RefCell<Option<Waker>>,
}

impl ImageDecode {
    fn waiting() -> Self {
        Self(Rc::default())
    }

    fn settled(result: Result<(), DomException>) -> Self {
        let decode = Self::waiting();
        decode.settle(result);
        decode
    }

    fn settle(&self, result: Result<(), DomException>) {
        self.0.result.set(Some(result));
        if let Some(waker) = self.0.waker.take() {
            waker.wake();
        }
    }
}

impl Future for ImageDecode {
    type Output = Result<(), DomException>;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        match self.0.result.get() {
            Some(result) => Poll::Ready(result),
            None => {
                *self.0.waker.borrow_mut() = Some(context.waker().clone());
                Poll::Pending
            }
        }
    }
}

/// The natural size `naturalWidth` and `naturalHeight` report: a size that
/// an SVG file leaves out follows from its ratio, or is that of a 300 by 150
/// box around it.
fn natural_size(file: &ImageFile) -> (u32, u32) {
    let ratio = file
        .ratio
        .filter(|(width, height)| *width > 0.0 && *height > 0.0)
        .map(|(width, height)| width / height);
    let (width, height) = match (file.width, file.height, ratio) {
        (Some(width), Some(height), _) => (width, height),
        (Some(width), None, Some(ratio)) => (width, width / ratio),
        (None, Some(height), Some(ratio)) => (height * ratio, height),
        (Some(width), None, None) => (width, 150.0),
        (None, Some(height), None) => (300.0, height),
        (None, None, Some(ratio)) if ratio > 2.0 => (300.0, 300.0 / ratio),
        (None, None, Some(ratio)) => (150.0 * ratio, 150.0),
        (None, None, None) => (300.0, 150.0),
    };
    (width.round() as u32, height.round() as u32)
}

impl ImageElements {
    fn next_version(&self) -> u64 {
        self.versions.set(self.versions.get() + 1);
        self.versions.get()
    }

    fn available(&self, source: &str) -> Option<Image> {
        Image::from_url(source).or_else(|| self.available.borrow().get(source)?.upgrade())
    }

    fn is_current(&self, target: NodeHandle, version: u64) -> bool {
        let states = self.states.borrow();
        states
            .get(&target)
            .is_some_and(|state| state.version == version)
    }

    /// `target` waits for no load any more, and a load nobody waits for
    /// ends.
    #[cfg(feature = "async")]
    fn stop_waiting(&self, target: NodeHandle) {
        let mut ended = Vec::new();
        self.loads.borrow_mut().retain(|_, load| {
            load.waiting.retain(|(waiting, _)| *waiting != target);
            let keep = !load.waiting.is_empty();
            if !keep {
                ended.extend(load.task.take());
            }
            keep
        });
        drop(ended);
    }

    #[cfg(feature = "testing")]
    pub(crate) fn state_count(&self) -> usize {
        self.states.borrow().len()
    }

    /// How many sources wait for their load, those of lazy images too.
    #[cfg(feature = "testing")]
    pub(crate) fn waiting_count(&self) -> usize {
        self.starts.borrow().len() + self.lazy.borrow().len()
    }

    pub(crate) fn is_pending(&self) -> bool {
        !self.starts.borrow().is_empty() || !self.events.borrow().is_empty()
    }
}

impl Document {
    /// The `src` of an `img` element is now `source`.
    pub(crate) fn follow_image_source(
        &self,
        target: NodeHandle,
        source: Option<&str>,
    ) -> Result<(), Error> {
        self.forget_dead_images()?;
        let images = &self.inner.image_elements;
        let version = images.next_version();
        let has_choice = self.has_image_choice(target)?;
        let source = source.map(str::to_owned).filter(|_| !has_choice);
        let named = source.as_deref().filter(|source| !source.is_empty());
        let available = named.and_then(|source| images.available(source));
        let refused = {
            let mut states = images.states.borrow_mut();
            let state = states.entry(target).or_default();
            state.version = version;
            state.has_choice = has_choice;
            state.is_replacing = false;
            state.next_density = 1.0;
            // An image that is not there yet leaves the old one in place
            // until the checkpoint.
            state.complete = !has_choice && (named.is_none() || available.is_some());
            if state.complete {
                state.current_source = named.unwrap_or_default().to_owned();
                state.image = available.clone();
                state.density = 1.0;
            }
            std::mem::take(&mut state.decodes)
        };
        for decode in refused {
            decode.settle(Err(DomException::ENCODING));
        }
        #[cfg(feature = "async")]
        images.stop_waiting(target);
        if has_choice {
            images.starts.borrow_mut().push(Start {
                target,
                version,
                source: None,
                is_near: false,
                is_again: false,
            });
            return Ok(());
        }
        self.take_dimensions_from(target, None)?;
        match (source, available) {
            (_, Some(image)) => {
                self.show_loaded_image(target, &image)?;
                images.events.borrow_mut().push(Outcome {
                    target,
                    version,
                    loaded: true,
                });
                Ok(())
            }
            (None, None) => self.show_missing_image(target, MissingImage::NoSource),
            (Some(source), None) if source.is_empty() => {
                self.show_missing_image(target, MissingImage::EmptySource)?;
                images.events.borrow_mut().push(Outcome {
                    target,
                    version,
                    loaded: false,
                });
                Ok(())
            }
            (Some(source), None) => {
                images.starts.borrow_mut().push(Start {
                    target,
                    version,
                    source: Some(source),
                    is_near: false,
                    is_again: false,
                });
                Ok(())
            }
        }
    }

    /// Whether an `img` has a `srcset` or is in a `picture`.
    fn has_image_choice(&self, target: NodeHandle) -> Result<bool, Error> {
        Ok(self.with_engine(|engine| {
            if engine.element_tag(target)? != div_dom::ElementTag::Image {
                return Ok(false);
            }
            Ok::<_, div_engine::EngineError>(
                engine.attribute(target, "srcset")?.is_some()
                    || picture_of(engine, target)?.is_some(),
            )
        })??)
    }

    fn is_lazy_image(&self, target: NodeHandle) -> Result<bool, Error> {
        Ok(self.with_engine(|engine| {
            Ok::<_, div_engine::EngineError>(
                engine.element_tag(target)? == div_dom::ElementTag::Image
                    && engine
                        .attribute(target, "loading")?
                        .is_some_and(|loading| loading.eq_ignore_ascii_case("lazy")),
            )
        })??)
    }

    /// What `auto` in `sizes` stands for: the width of the content box of
    /// each lazy image that asks for it. All are read before the first of
    /// `starts` changes the page, so they need one layout.
    fn auto_sizes(&self, starts: &[Start]) -> Result<HashMap<NodeHandle, f64>, Error> {
        let mut targets = Vec::new();
        for start in starts {
            let target = start.target;
            if start.source.is_some()
                || !start.is_near
                || !self.target_is_live(target)?
                || !self.is_lazy_image(target)?
            {
                continue;
            }
            let asks = self.with_engine(|engine| {
                let mut elements = vec![target];
                if let Some(picture) = picture_of(engine, target)? {
                    elements.extend(engine.children(picture)?);
                }
                for element in elements {
                    let sizes = engine.attribute(element, "sizes")?.unwrap_or_default();
                    if sizes.to_ascii_lowercase().contains("auto") {
                        return Ok(true);
                    }
                }
                Ok::<_, div_engine::EngineError>(false)
            })??;
            if asks {
                targets.push(target);
            }
        }
        if targets.is_empty() {
            return Ok(HashMap::new());
        }
        let widths = self.with_engine_mut(|engine| engine.content_widths(&targets))?;
        Ok(targets
            .into_iter()
            .zip(widths)
            .filter_map(|(target, width)| Some((target, width?)))
            .collect())
    }

    /// The file an `img` with a choice shows here, and the `source` element
    /// that gives it (HTML Standard, "Updating the source set"). `auto` is
    /// from [`Self::auto_sizes`].
    fn choose_image_source(
        &self,
        target: NodeHandle,
        shown: Option<&str>,
        auto: Option<f64>,
    ) -> Result<Option<(source_set::ChosenSource, Option<NodeHandle>)>, Error> {
        Ok(self.with_engine(|engine| {
            let environment = engine.image_environment();
            let size = |element| {
                let sizes = engine.attribute(element, "sizes")?.unwrap_or_default();
                Ok::<_, div_engine::EngineError>(source_set::source_size(sizes, &environment, auto))
            };
            let ratio = environment.device_pixel_ratio;
            let before = match picture_of(engine, target)? {
                Some(picture) => engine.children(picture)?,
                None => Vec::new(),
            };
            for element in before.into_iter().take_while(|element| *element != target) {
                if engine.local_name(element)? != Some("source") {
                    continue;
                }
                let srcset = engine.attribute(element, "srcset")?.unwrap_or_default();
                let candidates = source_set::parse_srcset(srcset);
                let media = engine.attribute(element, "media")?;
                let kind = engine.attribute(element, "type")?;
                if candidates.is_empty()
                    || media.is_some_and(|media| !source_set::media_matches(media, &environment))
                    || kind.is_some_and(|kind| !source_set::is_supported_type(kind))
                {
                    continue;
                }
                let chosen = source_set::choose(candidates, size(element)?, ratio, shown);
                return Ok(chosen.map(|chosen| (chosen, Some(element))));
            }
            let srcset = engine.attribute(target, "srcset")?.unwrap_or_default();
            let mut candidates = source_set::parse_srcset(srcset);
            let src = engine.attribute(target, "src")?.unwrap_or_default();
            source_set::add_default(&mut candidates, src);
            let chosen = source_set::choose(candidates, size(target)?, ratio, shown);
            Ok::<_, div_engine::EngineError>(chosen.map(|chosen| (chosen, None)))
        })??)
    }

    /// Choose again for every image with a choice when the window's size,
    /// its scale or another answer to a media query has changed.
    fn follow_image_environment(&self) -> Result<(), Error> {
        let images = &self.inner.image_elements;
        let with_choice: Vec<_> = {
            let states = images.states.borrow();
            let with_choice = states.iter().filter(|(_, state)| state.has_choice);
            with_choice
                .map(|(target, state)| (*target, state.version))
                .collect()
        };
        if with_choice.is_empty() {
            return Ok(());
        }
        let environment = self.with_engine(|engine| engine.image_environment())?;
        let previous = images.environment.replace(Some(environment));
        if previous.is_none_or(|previous| previous == environment) {
            return Ok(());
        }
        let mut starts = images.starts.borrow_mut();
        // What has not started chooses when it does.
        let waiting: HashSet<_> = (starts.iter())
            .chain(images.lazy.borrow().iter())
            .map(|start| (start.target, start.version))
            .collect();
        for (target, version) in with_choice {
            if !waiting.contains(&(target, version)) {
                starts.push(Start {
                    target,
                    version,
                    source: None,
                    is_near: true,
                    is_again: true,
                });
            }
        }
        Ok(())
    }

    /// Start the lazy images whose boxes have come near what can be seen.
    /// Returns whether there is one.
    pub(crate) fn start_near_images(&self) -> Result<bool, Error> {
        let images = &self.inner.image_elements;
        let mut waiting = Vec::new();
        for start in std::mem::take(&mut *images.lazy.borrow_mut()) {
            if images.is_current(start.target, start.version)
                && self.target_is_live(start.target)?
            {
                waiting.push(start);
            }
        }
        if waiting.is_empty() {
            return Ok(false);
        }
        let targets: Vec<_> = waiting.iter().map(|start| start.target).collect();
        let near = self.with_engine_mut(|engine| engine.near_view(&targets, LAZY_MARGIN))?;
        let mut any = false;
        for (mut start, is_near) in waiting.into_iter().zip(near) {
            start.is_near = is_near || !self.is_lazy_image(start.target)?;
            let list = if start.is_near {
                any = true;
                &images.starts
            } else {
                &images.lazy
            };
            list.borrow_mut().push(start);
        }
        Ok(any)
    }

    /// An `img` or a `source` came into, went out of or was in `parent`: in
    /// a `picture` that changes what there is to choose from.
    pub(crate) fn follow_picture_child(
        &self,
        parent: NodeHandle,
        child: NodeHandle,
    ) -> Result<(), Error> {
        let images = self.with_engine(|engine| {
            if engine.local_name(parent)? != Some("picture") {
                return Ok(Vec::new());
            }
            match engine.local_name(child)? {
                Some("img") => Ok(vec![child]),
                Some("source") => images_in(engine, parent),
                _ => Ok::<_, div_engine::EngineError>(Vec::new()),
            }
        })??;
        images
            .into_iter()
            .try_for_each(|image| self.choose_image_again(image))
    }

    /// The `picture` elements that lose a `source` with one of `nodes`.
    pub(crate) fn pictures_with_sources(
        &self,
        nodes: &[NodeHandle],
    ) -> Result<Vec<NodeHandle>, Error> {
        Ok(self.with_engine(|engine| {
            let mut pictures = Vec::new();
            for &node in nodes {
                if engine.local_name(node)? == Some("source") {
                    pictures.extend(picture_of(engine, node)?);
                }
            }
            pictures.dedup();
            Ok::<_, div_engine::EngineError>(pictures)
        })??)
    }

    /// Choose again for the images of these `picture` elements.
    pub(crate) fn choose_in_pictures(&self, pictures: &[NodeHandle]) -> Result<(), Error> {
        for picture in pictures {
            if !self.target_is_live(*picture)? {
                continue;
            }
            for image in self.with_engine(|engine| images_in(engine, *picture))?? {
                self.choose_image_again(image)?;
            }
        }
        Ok(())
    }

    fn choose_image_again(&self, target: NodeHandle) -> Result<(), Error> {
        let source = self.with_engine(|engine| {
            engine
                .attribute(target, "src")
                .map(|source| source.map(str::to_owned))
        })??;
        self.follow_image_source(target, source.as_deref())
    }

    fn show_loaded_image(&self, target: NodeHandle, image: &Image) -> Result<(), Error> {
        let density = {
            let states = self.inner.image_elements.states.borrow();
            states.get(&target).map_or(1.0, |state| state.density)
        };
        self.with_engine_mut(|engine| {
            engine.show_image_file(
                target,
                image.url(),
                image.digest(),
                at_density(image.file(), density),
                image.bytes(),
            )
        })
    }

    fn show_missing_image(&self, target: NodeHandle, reason: MissingImage) -> Result<(), Error> {
        self.with_engine_mut(|engine| engine.show_missing_image(target, reason))
    }

    /// The alternative text of an `img` element changed.
    fn follow_alternative_text(&self, target: NodeHandle) -> Result<(), Error> {
        match self.with_engine(|engine| engine.missing_image(target))? {
            Some(reason) => self.show_missing_image(target, reason),
            None => Ok(()),
        }
    }

    /// Start loading the sources set since the last checkpoint. The document
    /// does it before it updates style and layout and in each event turn.
    pub(crate) fn start_image_loads(&self) -> Result<(), Error> {
        self.follow_image_environment()?;
        let images = &self.inner.image_elements;
        let starts = std::mem::take(&mut *images.starts.borrow_mut());
        let auto = self.auto_sizes(&starts)?;
        for Start {
            target,
            mut version,
            source,
            is_near,
            is_again,
        } in starts
        {
            if !images.is_current(target, version) || !self.target_is_live(target)? {
                continue;
            }
            if !is_near && self.is_lazy_image(target)? {
                self.clear_image(target)?;
                images.lazy.borrow_mut().push(Start {
                    target,
                    version,
                    source,
                    is_near,
                    is_again,
                });
                continue;
            }
            let source = match source {
                Some(source) => source,
                None => {
                    let auto = auto.get(&target).copied();
                    match self.start_chosen_image(target, version, is_again, auto)? {
                        Some((source, chosen_version)) => {
                            version = chosen_version;
                            source
                        }
                        None => continue,
                    }
                }
            };
            if let Some(image) = images.available(&source) {
                self.finish_image_load(target, version, source, Some(image))?;
                continue;
            }
            let found = self.find_image(&source)?;
            let Some(found) = found.in_memory() else {
                self.load_image_later(target, version, source, found)?;
                continue;
            };
            // A provider can set the source of this element again.
            if images.is_current(target, version) {
                self.finish_image_load(target, version, source, found)?;
            }
        }
        Ok(())
    }

    /// Choose the source of `target`. Returns it with the version of its
    /// load, or `None` when there is nothing to load: no source, or the one
    /// that is shown or loading.
    fn start_chosen_image(
        &self,
        target: NodeHandle,
        version: u64,
        is_again: bool,
        auto: Option<f64>,
    ) -> Result<Option<(String, u64)>, Error> {
        let images = &self.inner.image_elements;
        // What is shown, or loading, stays if it can.
        let (shown, is_complete) = {
            let states = images.states.borrow();
            match states.get(&target).filter(|_| is_again) {
                Some(state) if state.complete => (
                    state.image.is_some().then(|| state.current_source.clone()),
                    true,
                ),
                Some(state) => (Some(state.next_source.clone()), false),
                None => (None, false),
            }
        };
        let chosen = self.choose_image_source(target, shown.as_deref(), auto)?;
        let dimensions = chosen.as_ref().and_then(|(_, source)| *source);
        self.take_dimensions_from(target, dimensions)?;
        let Some((chosen, _)) = chosen else {
            {
                let mut states = images.states.borrow_mut();
                let state = states.entry(target).or_default();
                state.complete = true;
                state.is_replacing = false;
                state.image = None;
                state.current_source.clear();
            }
            let names_none = self.with_engine(|engine| {
                Ok::<_, div_engine::EngineError>(
                    engine.attribute(target, "src")?.is_none()
                        && engine.attribute(target, "srcset")?.is_none(),
                )
            })??;
            let missing = if names_none {
                MissingImage::NoSource
            } else {
                MissingImage::EmptySource
            };
            self.show_missing_image(target, missing)?;
            if !is_again {
                images.events.borrow_mut().push(Outcome {
                    target,
                    version,
                    loaded: false,
                });
            }
            return Ok(None);
        };
        let mut states = images.states.borrow_mut();
        let state = states.entry(target).or_default();
        if is_again {
            if shown.as_deref() == Some(chosen.url.as_str()) {
                // The same file can have another size now. No `load` follows.
                if !is_complete {
                    state.next_density = chosen.density;
                } else if state.density != chosen.density {
                    state.density = chosen.density;
                    let image = state.image.clone();
                    drop(states);
                    if let Some(image) = image {
                        self.show_loaded_image(target, &image)?;
                    }
                }
                return Ok(None);
            }
            // The image stays until the new one is there.
            state.version = images.next_version();
            state.is_replacing = is_complete;
            state.complete = false;
        }
        state.next_source.clone_from(&chosen.url);
        state.next_density = chosen.density;
        let version = if is_again { state.version } else { version };
        drop(states);
        #[cfg(feature = "async")]
        images.stop_waiting(target);
        Ok(Some((chosen.url, version)))
    }

    /// Show no image while one loads.
    fn clear_image(&self, target: NodeHandle) -> Result<(), Error> {
        if let Some(state) = self
            .inner
            .image_elements
            .states
            .borrow_mut()
            .get_mut(&target)
        {
            state.image = None;
            state.current_source.clear();
        }
        self.show_missing_image(target, MissingImage::Loading)
    }

    /// The image `source` names, if no file or server has to be read for it.
    pub(crate) fn image_in_memory(&self, source: &str) -> Option<Image> {
        let available = self.inner.image_elements.available(source);
        available.or_else(|| self.find_image(source).ok()?.in_memory().flatten())
    }

    /// Where the bytes that `source` names are.
    pub(crate) fn find_image(&self, source: &str) -> Result<Source, Error> {
        use crate::resource_provider::ResourceLookup;
        if Source::is_for_provider(source) {
            match self.lookup_resource(source)? {
                ResourceLookup::Provided(bytes) => return Ok(Source::Bytes(bytes)),
                ResourceLookup::Failed => return Ok(Source::Unknown),
                ResourceLookup::NotProvided => {}
            }
        }
        Ok(Source::of(source))
    }

    fn load_image_later(
        &self,
        target: NodeHandle,
        version: u64,
        name: String,
        source: Source,
    ) -> Result<(), Error> {
        let images = &self.inner.image_elements;
        let is_replacing = images
            .states
            .borrow()
            .get(&target)
            .is_some_and(|state| state.is_replacing);
        if !is_replacing {
            self.clear_image(target)?;
        }
        #[cfg(feature = "async")]
        {
            let mut loads = images.loads.borrow_mut();
            let load = loads.entry(name.clone()).or_default();
            load.waiting.push((target, version));
            if load.task.is_some() {
                return Ok(());
            }
            let document = Rc::downgrade(&self.inner);
            load.task = Some(crate::task::spawn_local_unscoped(async move {
                let read = crate::task::spawn_blocking(move || source.read()).await;
                let Some(inner) = document.upgrade() else {
                    return;
                };
                let document = Document { inner };
                let image = read.ok().map(Image::from_read);
                let load = document
                    .inner
                    .image_elements
                    .loads
                    .borrow_mut()
                    .remove(&name);
                let Some(Load { waiting, task }) = load else {
                    return;
                };
                for (target, version) in waiting {
                    let (name, image) = (name.clone(), image.clone());
                    if let Err(error) = document.finish_image_load(target, version, name, image) {
                        document.report_error(&error.to_string());
                    }
                }
                // This task's own handle: dropping it would cancel the task.
                if let Some(task) = task {
                    task.detach();
                }
            }));
            Ok(())
        }
        #[cfg(not(feature = "async"))]
        {
            let image = source.read().ok().map(Image::from_read);
            self.finish_image_load(target, version, name, image)
        }
    }

    fn finish_image_load(
        &self,
        target: NodeHandle,
        version: u64,
        source: String,
        image: Option<Image>,
    ) -> Result<(), Error> {
        let images = &self.inner.image_elements;
        if !images.is_current(target, version) || !self.target_is_live(target)? {
            return Ok(());
        }
        let (settled, replaced) = {
            let mut states = images.states.borrow_mut();
            let state = states.entry(target).or_default();
            state.complete = true;
            let replaced = std::mem::take(&mut state.is_replacing);
            state.density = state.next_density;
            state.current_source.clone_from(&source);
            state.image.clone_from(&image);
            // `decode()` resolves after `load` for a file that has pixels to
            // decode, and before it for an SVG one.
            let settled = match &image {
                Some(image) if image.mime_type() != "image/svg+xml" => Vec::new(),
                _ => std::mem::take(&mut state.decodes),
            };
            (settled, replaced)
        };
        let result = image.as_ref().map(|_| ()).ok_or(DomException::ENCODING);
        for decode in settled {
            decode.settle(result);
        }
        match &image {
            Some(image) => {
                self.show_loaded_image(target, image)?;
                let mut available = images.available.borrow_mut();
                available.insert(source, image.downgrade());
            }
            None => self.show_missing_image(target, MissingImage::Broken)?,
        }
        if image.is_some() || !replaced {
            images.events.borrow_mut().push(Outcome {
                target,
                version,
                loaded: image.is_some(),
            });
        }
        Ok(())
    }

    /// Fire the `load` and `error` events queued before this turn.
    pub(crate) fn dispatch_image_events(&self) -> Result<(), Error> {
        let images = &self.inner.image_elements;
        let events = std::mem::take(&mut *images.events.borrow_mut());
        for Outcome {
            target,
            version,
            loaded,
        } in events
        {
            if !images.is_current(target, version) || !self.target_is_live(target)? {
                continue;
            }
            let name = if loaded { "load" } else { "error" };
            self.dispatch_to(target, &Event::new(name, false, false))?;
            let decodes = images
                .states
                .borrow_mut()
                .get_mut(&target)
                .filter(|state| loaded && state.version == version)
                .map(|state| std::mem::take(&mut state.decodes));
            self.settle_decodes(target, decodes.unwrap_or_default())?;
        }
        Ok(())
    }

    /// Settle the promises for the image `target` shows, once its pixels are
    /// there in a document that decodes them in the background.
    fn settle_decodes(&self, target: NodeHandle, decodes: Vec<ImageDecode>) -> Result<(), Error> {
        if decodes.is_empty() {
            return Ok(());
        }
        #[cfg(feature = "async")]
        if let Some(request) = self.with_engine(|engine| engine.request_image_decode(target))?? {
            self.decode_image_later(request, move |is_decoded| {
                for decode in decodes {
                    decode.settle(is_decoded.then_some(()).ok_or(DomException::ENCODING));
                }
            });
            return Ok(());
        }
        #[cfg(not(feature = "async"))]
        let _ = target;
        for decode in decodes {
            decode.settle(Ok(()));
        }
        Ok(())
    }

    /// Release image and video state as soon as the native handles are
    /// invalidated.
    pub(crate) fn forget_removed_image_elements(&self, handles: &[NodeHandle]) {
        self.forget_removed_videos(handles);
        let images = &self.inner.image_elements;
        for handle in handles {
            let state = images.states.borrow_mut().remove(handle);
            if let Some(state) = state {
                #[cfg(feature = "async")]
                images.stop_waiting(*handle);
                for decode in state.decodes {
                    decode.settle(Err(DomException::ENCODING));
                }
            }
        }
    }

    /// Let go of the state of removed elements and the names of dropped
    /// images, each time their number has doubled.
    fn forget_dead_images(&self) -> Result<(), Error> {
        let images = &self.inner.image_elements;
        let count = images.states.borrow().len()
            + images.available.borrow().len()
            + images.lazy.borrow().len();
        if count < images.prune_at.get().max(64) {
            return Ok(());
        }
        let handles: Vec<_> = images.states.borrow().keys().copied().collect();
        for handle in handles {
            if !self.target_is_live(handle)? {
                images.states.borrow_mut().remove(&handle);
            }
        }
        let mut available = images.available.borrow_mut();
        available.retain(|_, image| image.upgrade().is_some());
        // A frame looks at the lazy images, and a minimized window has none.
        let mut lazy = images.lazy.borrow_mut();
        lazy.retain(|start| images.is_current(start.target, start.version));
        images
            .prune_at
            .set(2 * (images.states.borrow().len() + available.len() + lazy.len()));
        Ok(())
    }

    /// Do what a change to an attribute means when `target` is an `img`:
    /// `src` names its image, `alt` is its text, and `width` and `height`
    /// are its size, and its ratio before the image is there.
    pub(crate) fn follow_image_attribute(
        &self,
        target: NodeHandle,
        name: &str,
        value: Option<&str>,
    ) -> Result<(), Error> {
        let name = name.to_ascii_lowercase();
        if matches!(name.as_str(), "href" | "xlink:href") {
            return self.follow_svg_image_link(target);
        }
        if !matches!(
            name.as_str(),
            "src"
                | "srcset"
                | "sizes"
                | "loading"
                | "media"
                | "type"
                | "alt"
                | "width"
                | "height"
                | "poster"
        ) {
            return Ok(());
        }
        match self.with_engine(|engine| engine.element_tag(target))?? {
            div_dom::ElementTag::Image => {}
            div_dom::ElementTag::Video => return self.follow_video_attribute(target, &name, value),
            _ if matches!(name.as_str(), "src" | "loading" | "alt" | "poster") => return Ok(()),
            _ => {
                // A `source` in a `picture` offers its files anew.
                let pictures = self.pictures_with_sources(&[target])?;
                return self.choose_in_pictures(&pictures);
            }
        }
        match name.as_str() {
            "src" => self.follow_image_source(target, value),
            "srcset" => self.choose_image_again(target),
            "sizes" if self.has_image_choice(target)? => self.choose_image_again(target),
            "alt" => self.follow_alternative_text(target),
            "width" | "height" => self.sync_image_dimensions(target),
            // `start_near_images` looks at `loading`.
            _ => Ok(()),
        }
    }

    /// The `width` and `height` of `source` count for the image, or its own
    /// when `source` has neither.
    fn take_dimensions_from(
        &self,
        target: NodeHandle,
        source: Option<NodeHandle>,
    ) -> Result<(), Error> {
        let source = match source {
            Some(source) => self.with_engine(|engine| {
                let has_one = engine.attribute(source, "width")?.is_some()
                    || engine.attribute(source, "height")?.is_some();
                Ok::<_, div_engine::EngineError>(has_one.then_some(source))
            })??,
            None => None,
        };
        let previous = {
            let mut states = self.inner.image_elements.states.borrow_mut();
            let Some(state) = states.get_mut(&target) else {
                return Ok(());
            };
            std::mem::replace(&mut state.dimensions, source)
        };
        if previous.is_none() && source.is_none() {
            return Ok(());
        }
        self.sync_image_dimensions(target)
    }

    /// Make the `width` and `height` attributes that count for an `img` or a
    /// `video` its size and its ratio (HTML Standard, "Attributes for embedded
    /// content and images").
    pub(crate) fn sync_image_dimensions(&self, target: NodeHandle) -> Result<(), Error> {
        let source = {
            let states = self.inner.image_elements.states.borrow();
            states.get(&target).and_then(|state| state.dimensions)
        };
        let from = match source {
            Some(source) if self.target_is_live(source)? => source,
            _ => target,
        };
        let (width, height) = self.with_engine(|engine| {
            let length = |name| {
                let value = engine.attribute(from, name).ok().flatten()?;
                crate::image::dimension(value)
            };
            (length("width"), length("height"))
        })?;
        for (property, length) in [
            (StyleProperty::Width, width),
            (StyleProperty::Height, height),
        ] {
            let length = length.map(|length| StyleValue::Length(length.into()));
            self.set_image_hint(target, property, length)?;
        }
        let pixels = |length: Option<div_style::Length>| {
            length
                .filter(|length| length.is_fixed())
                .map(|length| length.value())
        };
        let ratio = pixels(width).zip(pixels(height)).map(|ratio| {
            StyleValue::Renderer(RendererStyleValue::AspectRatio(Some(AspectRatio {
                ratio,
                auto_flag: true,
            })))
        });
        self.set_image_hint(target, StyleProperty::AspectRatio, ratio)
    }

    /// `href`, or without it `xlink:href`, names the picture of an SVG
    /// `image` element (SVG 2, section 16.1.6).
    pub(crate) fn follow_svg_image_link(&self, target: NodeHandle) -> Result<(), Error> {
        let source = self.with_engine(|engine| {
            if !engine.is_svg_image(target) {
                return Ok(None);
            }
            let link = match engine.attribute(target, "href")? {
                None => engine.attribute_ns(target, div_dom::AttributeNamespace::XLink, "href")?,
                link => link,
            };
            Ok::<_, div_engine::EngineError>(Some(link.map(str::to_owned)))
        })??;
        match source {
            Some(source) => self.follow_image_source(target, source.as_deref()),
            None => Ok(()),
        }
    }

    fn set_image_hint(
        &self,
        target: NodeHandle,
        property: StyleProperty,
        value: Option<StyleValue>,
    ) -> Result<(), Error> {
        self.with_engine_mut(|engine| match value {
            Some(value) => engine.set_presentational_hint(target, property, value),
            None => engine
                .remove_presentational_hint(target, property)
                .map(drop),
        })
    }

    /// The `img` and `video` elements of a cloned tree load their own
    /// images and sources.
    pub(crate) fn load_cloned_images(&self, root: NodeHandle) -> Result<(), Error> {
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            let source = self.with_engine(|engine| {
                pending.extend(engine.children(node)?.into_iter().rev());
                let tag = engine.element_tag(node)?;
                let source = engine.attribute(node, "src")?.map(str::to_owned);
                Ok::<_, div_engine::EngineError>((tag, source))
            })??;
            let (tag, source) = source;
            let source = source.filter(|_| tag == div_dom::ElementTag::Image);
            if tag == div_dom::ElementTag::Video {
                self.load_cloned_video(node)?;
            } else if source.is_some() || self.has_image_choice(node)? {
                self.follow_image_source(node, source.as_deref())?;
            } else if self.with_engine(|engine| engine.is_svg_image(node))? {
                self.follow_svg_image_link(node)?;
            }
        }
        Ok(())
    }
}

/// The `picture` element that `node` is a child of.
fn picture_of(
    engine: &div_engine::Engine,
    node: NodeHandle,
) -> Result<Option<NodeHandle>, div_engine::EngineError> {
    let Some(parent) = engine.parent(node)? else {
        return Ok(None);
    };
    Ok((engine.local_name(parent)? == Some("picture")).then_some(parent))
}

/// The `img` children of a `picture`.
fn images_in(
    engine: &div_engine::Engine,
    picture: NodeHandle,
) -> Result<Vec<NodeHandle>, div_engine::EngineError> {
    let mut images = engine.children(picture)?;
    images.retain(|child| engine.element_tag(*child) == Ok(div_dom::ElementTag::Image));
    Ok(images)
}

/// What the DOM's `HTMLImageElement` says about its image. Each of these is
/// an error on any other element.
impl Element {
    fn image_state<R>(&self, read: impl FnOnce(Option<&State>) -> R) -> Result<R, Error> {
        self.require_image()?;
        let states = self.document.inner.image_elements.states.borrow();
        Ok(read(states.get(&self.handle)))
    }

    /// Fail unless this is an `img` element.
    pub(crate) fn require_image(&self) -> Result<(), Error> {
        let tag = self
            .document
            .with_engine(|engine| engine.element_tag(self.handle))??;
        if tag == div_dom::ElementTag::Image {
            Ok(())
        } else {
            Err(Error::InvalidArgument("only an `img` element has an image"))
        }
    }

    /// Whether nothing is left to load, as the DOM's `complete`: the image
    /// has loaded or failed, or there is no `src`.
    pub fn complete(&self) -> Result<bool, Error> {
        self.image_state(|state| state.is_none_or(|state| state.complete))
    }

    /// The width of the image itself in CSS pixels, as the DOM's
    /// `naturalWidth`. 0 while there is none. A file that `srcset` lists with
    /// `2x` has half its pixels here.
    pub fn natural_width(&self) -> Result<u32, Error> {
        Ok(self.natural_size()?.0)
    }

    /// The height of the image itself in CSS pixels, as the DOM's
    /// `naturalHeight`. 0 while there is none.
    pub fn natural_height(&self) -> Result<u32, Error> {
        Ok(self.natural_size()?.1)
    }

    fn natural_size(&self) -> Result<(u32, u32), Error> {
        self.image_state(|state| {
            let image = state.and_then(|state| state.image.as_ref());
            let density = state.map_or(1.0, |state| state.density);
            image.map_or((0, 0), |image| {
                let (width, height) = natural_size(&image.file());
                if density > 0.0 && density != 1.0 {
                    // No length of layout is longer.
                    let largest = i32::MAX as u32 / 64;
                    let shrink = |size: u32| ((size as f32 / density as f32) as u32).min(largest);
                    (shrink(width), shrink(height))
                } else {
                    (width, height)
                }
            })
        })
    }

    /// The source of the image this element shows or failed to, as the DOM's
    /// `currentSrc`. Empty while one loads. It is the text of `src`, or the
    /// address chosen from `srcset`, not an absolute URL.
    pub fn current_src(&self) -> Result<String, Error> {
        self.image_state(|state| {
            state.map_or_else(String::new, |state| state.current_source.clone())
        })
    }

    /// Wait until the image is there and its pixels are decoded, so that a
    /// large picture is in the first frame that shows it, as the DOM's
    /// `decode()`. It fails with
    /// [`DomException::ENCODING`] when there is no image, when it does not
    /// load, and when `src` changes first.
    ///
    /// ```no_run
    /// # async fn show(document: &div::Document) -> Result<(), Box<dyn std::error::Error>> {
    /// let image = div::Element::create(document, "img")?;
    /// image.set_attribute("src", "https://example.com/large.jpg")?;
    /// image.decode()?.await?;
    /// document.body().append_child(&image)?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn decode(&self) -> Result<ImageDecode, Error> {
        self.require_image()?;
        let mut states = self.document.inner.image_elements.states.borrow_mut();
        let waiting = states.get_mut(&self.handle).filter(|state| !state.complete);
        if let Some(state) = waiting {
            let decode = ImageDecode::waiting();
            state.decodes.push(decode.clone());
            return Ok(decode);
        }
        let has_image = states
            .get(&self.handle)
            .is_some_and(|state| state.image.is_some());
        drop(states);
        if !has_image {
            return Ok(ImageDecode::settled(Err(DomException::ENCODING)));
        }
        let decode = ImageDecode::waiting();
        self.document
            .settle_decodes(self.handle, vec![decode.clone()])?;
        Ok(decode)
    }
}
