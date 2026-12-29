//! The images `url()` names in CSS: asked for when a style uses one, shown
//! once the application has given the bytes.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

use div_style::{BackgroundLayer, ComputedStyle, CssImage, ImageResourceId};

use crate::{Engine, InvalidationClass};

/// The bytes a URL stands for.
pub struct LoadedImage {
    /// The name to keep the image under.
    pub source: String,
    pub mime_type: String,
    /// The SHA-256 of the bytes, in hexadecimal.
    pub sha256: String,
    pub bytes: Vec<u8>,
}

pub(crate) type Loader = Rc<dyn Fn(&str) -> Option<LoadedImage>>;

#[derive(Default)]
pub(crate) struct CssImages {
    pub(crate) loader: Option<Loader>,
    /// Images some style uses and the document does not have yet.
    wanted: RefCell<Vec<ImageResourceId>>,
    /// Images there were no bytes for.
    missing: HashSet<ImageResourceId>,
}

impl Engine {
    /// Where the images `url()` names in CSS come from. `loader` runs during
    /// an update and may not use the engine.
    pub fn set_css_image_loader(&mut self, loader: impl Fn(&str) -> Option<LoadedImage> + 'static) {
        self.css_images.loader = Some(Rc::new(loader));
        self.retry_css_images();
    }

    /// Ask again for the images there were no bytes for.
    pub fn retry_css_images(&mut self) {
        let missing: Vec<_> = self.css_images.missing.drain().collect();
        if !missing.is_empty() {
            self.css_images.wanted.get_mut().extend(missing);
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
            let CssImage::Raster(id) = image else {
                continue;
            };
            if self.document.image_resource(*id).is_none() && !self.css_images.missing.contains(id)
            {
                self.css_images.wanted.borrow_mut().push(*id);
            }
        }
    }

    pub(crate) fn load_css_images(&mut self) {
        for id in std::mem::take(self.css_images.wanted.get_mut()) {
            if self.document.image_resource(id).is_some() {
                continue;
            }
            let Some(url) = div_style::url_of_image(id) else {
                continue;
            };
            let load = |url: Arc<str>| self.css_images.loader.as_ref()?(&url);
            let Some(image) = load(url) else {
                self.css_images.missing.insert(id);
                continue;
            };
            let resource = self.register_image_resource(
                image.source,
                image.mime_type,
                image.sha256,
                image.bytes,
            );
            self.document.name_image_resource(id, resource);
            self.mark_dirty(InvalidationClass::Paint);
        }
    }
}
