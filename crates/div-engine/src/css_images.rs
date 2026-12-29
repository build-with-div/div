//! The images `url()` names in CSS: asked for when a style uses one, shown
//! once the application has given the bytes, and let go some time after the
//! last style that named it.

use std::cell::{Cell, RefCell};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use div_style::{ComputedStyle, ImageResourceId};

use crate::{Engine, InvalidationClass};

/// How many images a document keeps that no style names just now. One that is
/// shown again and again, as under the pointer, is then loaded once. It looks
/// for them each time as many may have been added, for that reads all styles.
const MOST_UNUSED: usize = 32;

/// How many bytes they may take, in the same way.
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

pub(crate) type Loader = Rc<dyn Fn(&str) -> Option<LoadedImage>>;

/// The images of a document's styles.
#[derive(Default)]
pub(crate) struct CssImages {
    pub(crate) loader: Option<Loader>,
    /// The images styles name, and the latest of those that none names any
    /// more. Filled while a style is resolved.
    named: RefCell<HashMap<ImageResourceId, NamedImage>>,
    /// Those the next update asks for, in the order they were named.
    wanted: RefCell<Vec<ImageResourceId>>,
    /// Counts the resolved styles that name an image.
    resolved: Cell<u64>,
}

struct NamedImage {
    url: Arc<str>,
    state: State,
    /// How many bytes were loaded for it.
    bytes: usize,
    /// [`CssImages::resolved`] when a style named it last.
    last: u64,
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
    /// How many images it knows, for tests that look for leaks.
    pub(crate) fn retained(&self) -> usize {
        self.named.borrow().len()
    }

    /// Forget the images outside `used` but for the latest, up to the limits.
    /// Returns the others.
    fn forget_unused(&mut self, used: &HashSet<ImageResourceId>) -> Vec<ImageResourceId> {
        let named = self.named.get_mut();
        let mut unused: Vec<_> = named
            .iter()
            .filter(|(id, _)| !used.contains(id))
            .map(|(id, image)| (*id, image.last, image.bytes))
            .collect();
        unused.sort_unstable_by_key(|(id, last, _)| Reverse((*last, id.0)));
        let (mut count, mut total) = (0, 0);
        unused.retain(|(_, _, bytes)| {
            count += 1;
            total += bytes;
            count > MOST_UNUSED || total > UNUSED_BYTES
        });
        for (id, ..) in &unused {
            named.remove(id);
        }
        unused.into_iter().map(|(id, ..)| id).collect()
    }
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
        let images = &mut self.css_images;
        let mut asked = false;
        for (id, image) in images.named.get_mut() {
            if image.state == State::Missing {
                image.state = State::Wanted;
                images.wanted.get_mut().push(*id);
                asked = true;
            }
        }
        if asked {
            self.mark_dirty(InvalidationClass::Paint);
        }
    }

    /// Note the images `style` names.
    pub(crate) fn want_css_images(&self, style: &ComputedStyle) {
        let images = &self.css_images;
        div_dom::visit_style_images(style, &mut |id| {
            let mut named = images.named.borrow_mut();
            let last = images.resolved.get() + 1;
            images.resolved.set(last);
            if let Some(image) = named.get_mut(&id) {
                image.last = last;
            } else if let Some(url) = div_style::url_of_image(id) {
                let image = NamedImage {
                    url,
                    state: State::Wanted,
                    bytes: 0,
                    last,
                };
                named.insert(id, image);
                images.wanted.borrow_mut().push(id);
            }
        });
    }

    /// Load the images the styles want, and let go of those that no style
    /// names any more.
    pub(crate) fn load_css_images(&mut self) {
        let (count, bytes) = self.document.let_go_style_images();
        if count >= MOST_UNUSED || bytes >= UNUSED_BYTES {
            // First, so that nothing is loaded that came and went without an
            // update, as in a minimized window.
            let used = self.used_css_images();
            for id in self.css_images.forget_unused(&used) {
                self.document.unname_image_resource(id);
            }
        }
        let wanted = std::mem::take(self.css_images.wanted.get_mut());
        if !wanted.is_empty() {
            ImageResourceId::forget_unused_urls();
        }
        for id in wanted {
            let images = &mut self.css_images;
            let Some(named) = images.named.get_mut().get_mut(&id) else {
                continue;
            };
            let loader = images.loader.as_ref();
            let Some(image) = loader.and_then(|load| load(&named.url)) else {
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
    }

    /// The images of every style an element has or gets back when its
    /// animation ends.
    fn used_css_images(&mut self) -> HashSet<ImageResourceId> {
        let mut used = self.document.style_images();
        for slot in &self.slots {
            if let Some(style) = &slot.animation_base_style {
                div_dom::visit_style_images(style, &mut |id| {
                    used.insert(id);
                });
            }
        }
        used
    }
}
