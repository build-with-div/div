//! The images `url()` names in CSS: asked for when a style uses one, shown
//! once the application has given the bytes, and let go some time after the
//! last style that had it.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;

use div_style::{BackgroundLayer, ComputedStyle, CssImage, ImageResourceId, ImageUrl};

use crate::{Engine, InvalidationClass};

/// How many images a document keeps that no style has just now. One that is
/// shown again and again, as under the pointer, is then loaded once.
const MOST_UNUSED: usize = 32;

/// How many bytes they may take.
const UNUSED_BYTES: usize = 8 * 1024 * 1024;

/// The bytes a URL stands for.
pub struct LoadedImage {
    /// The name to keep the image under.
    pub source: String,
    pub mime_type: String,
    /// The SHA-256 of the bytes, in hexadecimal.
    pub sha256: String,
    pub bytes: Vec<u8>,
}

type Loader = dyn Fn(&str) -> Option<LoadedImage>;

#[derive(Default)]
pub(crate) struct CssImages {
    loader: Option<Box<Loader>>,
    /// Images the styles since the last update use and the document lacks.
    /// Filled while a style is resolved.
    wanted: RefCell<Vec<ImageResourceId>>,
    /// The images of this document's styles, and the latest of those that no
    /// style has any more.
    names: RefCell<HashMap<ImageResourceId, NamedImage>>,
    /// The number of names at which those that came and went without an
    /// update are looked for.
    prune_at: Cell<usize>,
    /// [`div_style::image_releases`] when unused images were last looked for.
    releases: u64,
    /// Counts those looks.
    looks: u64,
}

struct NamedImage {
    url: Arc<ImageUrl>,
    /// How many bytes were loaded for it.
    bytes: usize,
    state: State,
    /// The look that first found it unused.
    unused_since: Option<u64>,
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    /// The next update asks for its bytes.
    Wanted,
    Loaded,
    /// There were no bytes for it.
    Missing,
}

impl CssImages {
    /// Note that a style has the image `url` names.
    fn want(&self, url: &Arc<ImageUrl>, loaded: bool) {
        let mut names = self.names.borrow_mut();
        // A window that draws no frames has no updates, and its page still
        // changes.
        if names.len() >= self.prune_at.get().max(2 * MOST_UNUSED) {
            names.retain(|_, named| named.state == State::Loaded || named.url.is_used());
            let left = |id: &ImageResourceId| names.contains_key(id);
            self.wanted.borrow_mut().retain(left);
            self.prune_at.set(2 * names.len());
        }
        let state = if loaded { State::Loaded } else { State::Wanted };
        let mut new = false;
        let named = names.entry(url.id()).or_insert_with(|| {
            new = true;
            NamedImage {
                url: url.clone(),
                bytes: 0,
                state,
                unused_since: None,
            }
        });
        if !loaded && (new || named.state == State::Loaded) {
            named.state = State::Wanted;
            self.wanted.borrow_mut().push(url.id());
        }
    }

    /// How many URLs the document keeps.
    pub(crate) fn name_count(&self) -> usize {
        self.names.borrow().len()
    }

    /// The images to let go: the longest unused ones above the limits.
    fn take_unneeded(&mut self) -> Vec<ImageResourceId> {
        self.looks += 1;
        let names = self.names.get_mut();
        let mut unused = Vec::new();
        let mut total = 0;
        for (id, named) in names.iter_mut() {
            if named.url.is_used() {
                named.unused_since = None;
                continue;
            }
            let since = *named.unused_since.get_or_insert(self.looks);
            unused.push((since, id.0, named.bytes));
            total += named.bytes;
        }
        if unused.len() <= MOST_UNUSED && total <= UNUSED_BYTES {
            return Vec::new();
        }
        unused.sort_unstable();
        let mut left = unused.len();
        let mut gone = Vec::new();
        for (_, id, bytes) in unused {
            if left <= MOST_UNUSED && total <= UNUSED_BYTES {
                break;
            }
            let id = ImageResourceId::new(id);
            names.remove(&id);
            gone.push(id);
            left -= 1;
            total -= bytes;
        }
        gone
    }
}

impl Engine {
    /// Where the images `url()` names in CSS come from. `loader` runs during
    /// an update and may not use the engine.
    pub fn set_css_image_loader(&mut self, loader: impl Fn(&str) -> Option<LoadedImage> + 'static) {
        self.css_images.loader = Some(Box::new(loader));
        self.retry_css_images();
    }

    /// Ask again for the images there were no bytes for.
    pub fn retry_css_images(&mut self) {
        let images = &mut self.css_images;
        let mut asked = false;
        for (id, named) in images.names.get_mut() {
            if named.state == State::Missing {
                named.state = State::Wanted;
                images.wanted.get_mut().push(*id);
                asked = true;
            }
        }
        if asked {
            self.mark_dirty(InvalidationClass::Paint);
        }
    }

    /// Note the images `style` uses.
    pub(crate) fn want_css_images(&self, style: &ComputedStyle) {
        let layers = style.background_layers.iter().chain(&style.mask_layers);
        let border = style.border_image.as_ref().map(|image| &image.source);
        for image in layers
            .map(|layer: &BackgroundLayer| &layer.image)
            .chain(border)
        {
            let CssImage::Raster(image) = image else {
                continue;
            };
            let Some(url) = image.named() else {
                continue;
            };
            let loaded = self.document.image_resource(image.id()).is_some();
            self.css_images.want(url, loaded);
        }
    }

    /// Load the images the styles want, and let go of those above the limits
    /// that no style has any more.
    pub(crate) fn load_css_images(&mut self) {
        for id in std::mem::take(self.css_images.wanted.get_mut()) {
            let images = &mut self.css_images;
            let Some(named) = images.names.get_mut().get_mut(&id) else {
                continue;
            };
            let loader = images.loader.as_ref();
            let Some(image) = loader.and_then(|load| load(named.url.as_str())) else {
                named.state = State::Missing;
                continue;
            };
            named.state = State::Loaded;
            named.bytes = image.bytes.len();
            let resource = self.document.register_shown_image(
                image.source,
                image.mime_type,
                image.sha256,
                image.bytes,
            );
            self.document.name_image_resource(id, resource);
            self.mark_dirty(InvalidationClass::Paint);
        }
        let releases = div_style::image_releases();
        if releases != self.css_images.releases {
            self.css_images.releases = releases;
            for id in self.css_images.take_unneeded() {
                self.document.unname_image_resource(id);
            }
        }
    }
}
