//! The images `url()` names in CSS: asked for when a style uses one, shown
//! once the application has given the bytes, and let go when no style has it
//! any more.

use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::Arc;

use div_style::{BackgroundLayer, ComputedStyle, CssImage, ImageResourceId, StyleProperty};

use crate::{Engine, InvalidationClass};

/// How many URLs a document keeps before it looks for unused ones.
const FEWEST_NAMES: usize = 32;

/// How many bytes of images it loads before it looks for unused ones.
const LOADED_BYTES: usize = 8 * 1024 * 1024;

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
    /// Images some style uses and the document does not have yet.
    wanted: RefCell<Vec<ImageResourceId>>,
    /// Images there were no bytes for.
    missing: HashSet<ImageResourceId>,
    /// The URLs some style had since the last [`Engine::drop_unused_css_images`].
    names: RefCell<HashSet<ImageResourceId>>,
    /// How many names there were after it.
    names_kept: usize,
    /// The bytes loaded since then.
    loaded: usize,
}

impl CssImages {
    /// Keep the URL of `id` while a style can have it.
    fn hold(&self, id: ImageResourceId) {
        if div_style::is_image_url(id) && self.names.borrow_mut().insert(id) {
            div_style::hold_image_url(id);
        }
    }

    /// How many URLs the document keeps.
    pub(crate) fn name_count(&self) -> usize {
        self.names.borrow().len()
    }
}

impl Drop for CssImages {
    fn drop(&mut self) {
        for id in self.names.get_mut().drain() {
            div_style::release_image_url(id);
        }
    }
}

/// The images `style` names itself, without its pseudo-elements.
fn images(style: &ComputedStyle) -> impl Iterator<Item = ImageResourceId> + '_ {
    let layers = style.background_layers.iter().chain(&style.mask_layers);
    let listed = style.background_images.iter().chain(&style.mask_images);
    let border = style.border_image.as_ref().map(|image| &image.source);
    layers
        .map(|layer: &BackgroundLayer| &layer.image)
        .chain(listed.flatten())
        .chain(border)
        .filter_map(|image| match image {
            CssImage::Raster(id) => Some(*id),
            _ => None,
        })
}

/// Add every image `style` and its pseudo-elements name to `used`.
fn note_images(style: &ComputedStyle, used: &mut HashSet<ImageResourceId>) {
    used.extend(images(style));
    let pseudo_elements = [
        &style.first_line_style,
        &style.first_letter_style,
        &style.marker_style,
        &style.placeholder_style,
    ];
    for style in pseudo_elements.into_iter().flatten() {
        note_images(style, used);
    }
}

/// Whether a value of `property` can hold an image.
fn takes_image(property: StyleProperty) -> bool {
    matches!(
        property,
        StyleProperty::BackgroundImages
            | StyleProperty::BackgroundLayers
            | StyleProperty::MaskImage
            | StyleProperty::MaskImages
            | StyleProperty::MaskLayers
            | StyleProperty::BorderImage
    )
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
        let missing: Vec<_> = self.css_images.missing.drain().collect();
        if !missing.is_empty() {
            self.css_images.wanted.get_mut().extend(missing);
            self.mark_dirty(InvalidationClass::Paint);
        }
    }

    /// Note the images `style` uses.
    pub(crate) fn want_css_images(&self, style: &ComputedStyle) {
        for id in images(style) {
            self.css_images.hold(id);
            if self.document.image_resource(id).is_none() && !self.css_images.missing.contains(&id)
            {
                self.css_images.wanted.borrow_mut().push(id);
            }
        }
    }

    /// Let go of the images and the URLs no style has any more, once their
    /// number has doubled or many bytes were loaded.
    ///
    /// Everything that can give an element its style again counts as one: a
    /// style that comes back afterwards would find its URL gone.
    fn drop_unused_css_images(&mut self) {
        let images = &self.css_images;
        let many = images.name_count() >= FEWEST_NAMES.max(2 * images.names_kept);
        // An effect can hold a value no element shows yet.
        if (!many && images.loaded < LOADED_BYTES)
            || self
                .animations
                .values()
                .any(|effect| takes_image(effect.keyframes.property()))
        {
            return;
        }
        let mut used = HashSet::new();
        for style in self.document.node_styles() {
            note_images(style, &mut used);
        }
        for entry in self.document.top_layer() {
            note_images(&entry.backdrop, &mut used);
        }
        for slot in &self.slots {
            note_images(slot.native_source.style(), &mut used);
            if let Some(style) = &slot.animation_base_style {
                note_images(style, &mut used);
            }
        }
        for style in self.css_animations.styles_before_change() {
            note_images(style, &mut used);
        }
        let images = &mut self.css_images;
        images.missing.retain(|id| used.contains(id));
        images.wanted.get_mut().retain(|id| used.contains(id));
        let names = images.names.get_mut();
        let document = &mut self.document;
        names.retain(|id| {
            let keep = used.contains(id);
            if !keep {
                document.unname_image_resource(*id);
                div_style::release_image_url(*id);
            }
            keep
        });
        images.names_kept = names.len();
        images.loaded = 0;
    }

    pub(crate) fn load_css_images(&mut self) {
        if self.css_images.wanted.get_mut().is_empty() {
            return;
        }
        self.drop_unused_css_images();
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
            self.css_images.loaded += image.bytes.len();
            let resource = self.document.register_shown_image(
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
