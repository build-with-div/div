//! The images `url()` names in CSS: asked for when a style uses one, shown
//! once the application has given the bytes, and let go some time after the
//! last style that had it.

use std::cell::RefCell;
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
    /// [`div_style::image_releases`] when unused images were last looked for.
    releases: u64,
    /// Counts those looks.
    looks: u64,
}

struct NamedImage {
    url: Arc<ImageUrl>,
    /// How many bytes were loaded for it.
    bytes: usize,
    /// There were no bytes for it.
    missing: bool,
    /// The look that first found it unused.
    unused_since: Option<u64>,
}

impl CssImages {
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
            if std::mem::take(&mut named.missing) {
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
            let mut names = self.css_images.names.borrow_mut();
            let named = names.entry(image.id()).or_insert_with(|| NamedImage {
                url: url.clone(),
                bytes: 0,
                missing: false,
                unused_since: None,
            });
            if !named.missing && self.document.image_resource(image.id()).is_none() {
                self.css_images.wanted.borrow_mut().push(image.id());
            }
        }
    }

    /// Load the images the styles want, and let go of those above the limits
    /// that no style has any more.
    pub(crate) fn load_css_images(&mut self) {
        for id in std::mem::take(self.css_images.wanted.get_mut()) {
            if self.document.image_resource(id).is_some() {
                continue;
            }
            let images = &mut self.css_images;
            let Some(named) = images.names.get_mut().get_mut(&id) else {
                continue;
            };
            let loader = images.loader.as_ref();
            let Some(image) = loader.and_then(|load| load(named.url.as_str())) else {
                named.missing = true;
                continue;
            };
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
