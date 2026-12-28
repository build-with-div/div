//! The images `url()` names in CSS: asked for when a style uses one, shown
//! once the application has given the bytes, and let go some time after the
//! last style that named it.

use std::cell::{Cell, RefCell};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use div_style::{ComputedStyle, ImageResourceId};

use crate::{Engine, InvalidationClass};

/// How many images a document keeps that no style names just now. One that is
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

/// The images of a document's styles.
#[derive(Default)]
pub(crate) struct CssImages {
    loader: Option<Box<Loader>>,
    /// The images styles name, and the latest of those that none names any
    /// more. Filled while a style is resolved.
    named: RefCell<HashMap<ImageResourceId, NamedImage>>,
    /// Those the next update asks for, in the order they were named.
    wanted: RefCell<Vec<ImageResourceId>>,
    /// Counts the resolved styles that name an image.
    resolved: Cell<u64>,
}

struct NamedImage {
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

    /// Whether the images no style names can be more than a document keeps.
    fn above_limits(&mut self) -> bool {
        let named = self.named.get_mut();
        named.len() > MOST_UNUSED
            || named.values().map(|image| image.bytes).sum::<usize>() > UNUSED_BYTES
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
        self.css_images.loader = Some(Box::new(loader));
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
            } else if self.document.image_resource(id).is_none() {
                let (state, bytes) = (State::Wanted, 0);
                named.insert(id, NamedImage { state, bytes, last });
                images.wanted.borrow_mut().push(id);
            }
        });
    }

    /// Load the images the styles want, and let go of those that no style
    /// names any more.
    pub(crate) fn load_css_images(&mut self) {
        let look = self.document.styles_let_go_of_images() && self.css_images.above_limits();
        if look {
            // First, so that nothing is loaded that came and went without an
            // update, as in a minimized window.
            self.document.looked_for_style_images();
            let used = self.used_css_images();
            for id in self.css_images.forget_unused(&used) {
                self.document.unname_image_resource(id);
            }
        }
        for id in std::mem::take(self.css_images.wanted.get_mut()) {
            let images = &mut self.css_images;
            let Some(named) = images.named.get_mut().get_mut(&id) else {
                continue;
            };
            let Some(url) = div_style::url_of_image(id) else {
                images.named.get_mut().remove(&id);
                continue;
            };
            let Some(image) = images.loader.as_ref().and_then(|load| load(&url)) else {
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
    fn used_css_images(&self) -> HashSet<ImageResourceId> {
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
