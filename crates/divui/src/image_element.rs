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
use crate::style::Error;
use crate::{DomException, Element, Event};
use div_engine::{ImageFile, MissingImage, NodeHandle};
use div_style::{AspectRatio, RendererStyleValue, StyleProperty, StyleValue};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

/// The images of a document's `img` elements and the work that waits.
#[derive(Default)]
pub(crate) struct ImageElements {
    states: RefCell<HashMap<NodeHandle, State>>,
    /// Sources that start to load at the next checkpoint.
    starts: RefCell<Vec<Start>>,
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
    decodes: Vec<ImageDecode>,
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
    source: String,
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
        let source = source.map(str::to_owned);
        let named = source.as_deref().filter(|source| !source.is_empty());
        let available = named.and_then(|source| images.available(source));
        let refused = {
            let mut states = images.states.borrow_mut();
            let state = states.entry(target).or_default();
            state.version = version;
            // An image that is not there yet leaves the old one in place
            // until the checkpoint.
            state.complete = named.is_none() || available.is_some();
            if state.complete {
                state.current_source = named.unwrap_or_default().to_owned();
                state.image = available.clone();
            }
            std::mem::take(&mut state.decodes)
        };
        for decode in refused {
            decode.settle(Err(DomException::ENCODING));
        }
        #[cfg(feature = "async")]
        images.stop_waiting(target);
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
                    source,
                });
                Ok(())
            }
        }
    }

    fn show_loaded_image(&self, target: NodeHandle, image: &Image) -> Result<(), Error> {
        self.with_engine_mut(|engine| {
            engine.show_image_file(
                target,
                image.url(),
                image.digest(),
                image.file(),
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
        let images = &self.inner.image_elements;
        let starts = std::mem::take(&mut *images.starts.borrow_mut());
        for Start {
            target,
            version,
            source,
        } in starts
        {
            if !images.is_current(target, version) || !self.target_is_live(target)? {
                continue;
            }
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
        if let Some(state) = images.states.borrow_mut().get_mut(&target) {
            state.image = None;
            state.current_source.clear();
        }
        self.show_missing_image(target, MissingImage::Loading)?;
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
        let settled = {
            let mut states = images.states.borrow_mut();
            let state = states.entry(target).or_default();
            state.complete = true;
            state.current_source.clone_from(&source);
            state.image.clone_from(&image);
            // `decode()` resolves after `load` for a file that has pixels to
            // decode, and before it for an SVG one.
            match &image {
                Some(image) if image.mime_type() != "image/svg+xml" => Vec::new(),
                _ => std::mem::take(&mut state.decodes),
            }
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
        images.events.borrow_mut().push(Outcome {
            target,
            version,
            loaded: image.is_some(),
        });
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
        let count = images.states.borrow().len() + images.available.borrow().len();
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
        images
            .prune_at
            .set(2 * (images.states.borrow().len() + available.len()));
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
        if !matches!(name.as_str(), "src" | "alt" | "width" | "height" | "poster") {
            return Ok(());
        }
        match self.with_engine(|engine| engine.element_tag(target))?? {
            div_dom::ElementTag::Image => {}
            div_dom::ElementTag::Video => return self.follow_video_attribute(target, &name, value),
            _ => return Ok(()),
        }
        match name.as_str() {
            "src" => self.follow_image_source(target, value),
            "alt" => self.follow_alternative_text(target),
            "poster" => Ok(()),
            _ => self.follow_dimension_attribute(target, &name, value),
        }
    }

    /// `width` or `height`, by its `name`, changed on an element whose size
    /// they set, and with both its ratio before the picture is there (HTML
    /// Standard, "Attributes for embedded content and images").
    pub(crate) fn follow_dimension_attribute(
        &self,
        target: NodeHandle,
        name: &str,
        value: Option<&str>,
    ) -> Result<(), Error> {
        let property = if name == "width" {
            StyleProperty::Width
        } else {
            StyleProperty::Height
        };
        let length = value
            .and_then(crate::image::dimension)
            .map(|length| StyleValue::Length(length.into()));
        self.set_image_hint(target, property, length)?;
        let (width, height) = self.with_engine(|engine| {
            let pixels = |name| {
                let value = engine.attribute(target, name).ok().flatten()?;
                let length = crate::image::dimension(value)?;
                length.is_fixed().then(|| length.value())
            };
            (pixels("width"), pixels("height"))
        })?;
        let ratio = width.zip(height).map(|ratio| {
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
            if tag == div_dom::ElementTag::Video {
                self.load_cloned_video(node)?;
            } else if let Some(source) = source.filter(|_| tag == div_dom::ElementTag::Image) {
                self.follow_image_source(node, Some(&source))?;
            } else if self.with_engine(|engine| engine.is_svg_image(node))? {
                self.follow_svg_image_link(node)?;
            }
        }
        Ok(())
    }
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
    /// `naturalWidth`. 0 while there is none.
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
            image.map_or((0, 0), |image| natural_size(&image.file()))
        })
    }

    /// The source of the image this element shows or failed to, as the DOM's
    /// `currentSrc`. Empty while one loads. It is the text of `src`, not an
    /// absolute URL.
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
