//! WPT resource files for the canvas pages (images and the like).
//!
//! Files are never part of this repository. The runner that generates the
//! tests records each referenced file's WPT path, byte size and SHA-256 in
//! `expected/canvas-resources.tsv`. At run time the files are read from the
//! WPT folder named by `WPT_RESOURCE_ROOT` and checked against that manifest
//! before Div sees them:
//!
//! - with no root, or no file there, the subtest is not run
//!   (`not-run:resource:<path>`), never passed;
//! - a file whose size or hash differs stops the run with a panic;
//! - a path the manifest does not list is unsupported.
//!
//! Div loads them through its own paths: an `<img>` through the document's
//! resource provider, and an `ImageBitmap` through `CanvasImage::decode`.

use super::{Host, Res, Rt, Throw, Value};
use div::canvas::CanvasImage;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::LazyLock;

/// The environment variable naming the WPT folder (the one that holds
/// `images/` and `fonts/`).
pub const ROOT_VARIABLE: &str = "WPT_RESOURCE_ROOT";

/// `path -> Some((size, sha256))`, or `None` for a path the WPT server does
/// not have (a 404), from the runner's manifest.
static MANIFEST: LazyLock<HashMap<&'static str, Option<(u64, &'static str)>>> =
    LazyLock::new(|| {
        include_str!("../../expected/canvas-resources.tsv")
            .lines()
            .filter(|line| !line.is_empty())
            .map(|line| {
                let mut fields = line.split('\t');
                let path = fields.next().expect("manifest path");
                let size = fields.next().expect("manifest size");
                let hash = fields.next().expect("manifest sha256");
                if size == "absent" {
                    return (path, None);
                }
                (path, Some((size.parse().expect("manifest size"), hash)))
            })
            .collect()
    });

impl Rt {
    /// The page's path from the WPT root, such as
    /// `html/canvas/element/drawing-images-to-the-canvas/2d.drawImage.3arg.html`:
    /// relative URLs resolve against it. Also gives the document a resource
    /// provider that serves only files [`Rt::load_resource`] has checked.
    pub fn set_page_path(&self, path: &str) {
        *self.0.page_path.borrow_mut() = path.to_owned();
        let cache = self.0.resources.clone();
        self.document()
            .set_resource_provider(move |src| cache.borrow().get(src).cloned())
            .expect("the document takes a resource provider");
    }

    /// The WPT path `src` names from the page, or `None` for a URL that is
    /// not a path on the WPT server (`data:`, Div's own `blob:` images).
    fn resource_path(&self, src: &str) -> Option<String> {
        let src = src.split(['?', '#']).next().unwrap_or_default();
        if src.is_empty() || src.contains(':') {
            return None;
        }
        if let Some(absolute) = src.strip_prefix('/') {
            return Some(normalize(Vec::new(), absolute));
        }
        let mut directory: Vec<String> = self
            .0
            .page_path
            .borrow()
            .split('/')
            .map(str::to_owned)
            .collect();
        directory.pop();
        Some(normalize(directory, src))
    }

    /// Check and keep the file `src` names, so that Div's resource provider
    /// can serve it: its bytes.
    pub(super) fn load_resource(&self, src: &str) -> Result<Option<Rc<Vec<u8>>>, Throw> {
        let Some(path) = self.resource_path(src) else {
            return Err(Throw::unsupported(format!("resource-url:{src}")));
        };
        let Some(&entry) = MANIFEST.get(path.as_str()) else {
            return Err(Throw::unsupported(format!("resource-unlisted:{path}")));
        };
        // Not on the WPT server: the load fails, as a 404 does.
        let Some((size, hash)) = entry else {
            return Ok(None);
        };
        let Some(root) = std::env::var_os(ROOT_VARIABLE) else {
            return Err(Throw::unsupported(format!(
                "not-run:resource:{path} (no {ROOT_VARIABLE})"
            )));
        };
        let file = std::path::Path::new(&root).join(&path);
        let Ok(bytes) = std::fs::read(&file) else {
            return Err(Throw::unsupported(format!(
                "not-run:resource:{path} (not in {ROOT_VARIABLE})"
            )));
        };
        let actual = div::testing::sha256_hex(&bytes);
        assert!(
            bytes.len() as u64 == size && actual == hash,
            "{} is not the file the runner listed: {} bytes, sha256 {actual}; \
             expected {size} bytes, sha256 {hash}",
            file.display(),
            bytes.len(),
        );
        self.0
            .resources
            .borrow_mut()
            .insert(src.to_owned(), bytes.clone());
        Ok(Some(Rc::new(bytes)))
    }

    /// `fetch(url)`, only as far as the canvas pages use it: to get a file's
    /// bytes for `createImageBitmap` or a `Blob`. The response offers
    /// `blob()` and nothing else; reading the file is the harness's.
    pub(super) fn fetch(&self, args: Vec<Value>) -> Res {
        let url = self.to_string(&args.into_iter().next().unwrap_or_default())?;
        let Some(bytes) = self.load_resource(&url)? else {
            return Err(Throw::unsupported(format!(
                "surface:fetch of a 404 ({url})"
            )));
        };
        let blob = Value::Host(Host::Blob(bytes));
        let response = Value::record(
            "Response",
            vec![(
                "blob",
                Value::function("blob", move |rt, _, _| {
                    Ok(Value::Host(Host::Promise(rt.promise_resolve(blob.clone()))))
                }),
            )],
        );
        Ok(Value::Host(Host::Promise(self.promise_resolve(response))))
    }

    /// `createImageBitmap(blob)` with no options: the image Div decodes from
    /// the bytes (`CanvasImage::decode`). Other sources and options are
    /// unsupported.
    pub(super) fn create_image_bitmap(&self, args: Vec<Value>) -> Res {
        if args.len() > 1 {
            return Err(Throw::unsupported(
                "surface:createImageBitmap(options or crop)",
            ));
        }
        let bytes = match args.into_iter().next() {
            Some(Value::Host(Host::Blob(bytes))) => bytes,
            Some(other) => {
                return Err(Throw::unsupported(format!(
                    "surface:createImageBitmap({})",
                    other.kind()
                )))
            }
            None => return Err(Throw::unsupported("surface:createImageBitmap()")),
        };
        let promise = match CanvasImage::decode(&bytes) {
            Some(image) => self.promise_resolve(Value::Host(Host::Bitmap(image))),
            None => {
                return Err(Throw::unsupported(
                    "createImageBitmap of bytes Div does not decode",
                ))
            }
        };
        Ok(Value::Host(Host::Promise(promise)))
    }

    /// `img.src = url`: the file is checked first, then the attribute set,
    /// which has Div load it. An empty `src` loads nothing.
    pub(super) fn set_src(&self, element: &div::Element, value: &Value) -> Result<(), Throw> {
        let local = element
            .local_name()
            .map_err(|error| Throw::unsupported(format!("element.src= ({error:?})")))?
            .unwrap_or_default();
        if local != "img" {
            return Err(Throw::unsupported(format!("surface:<{local}>.src=")));
        }
        let src = self.to_string(value)?;
        if !src.is_empty() {
            self.load_resource(&src)?;
        }
        element
            .set_attribute("src", &src)
            .map_err(|error| Throw::unsupported(format!("element.src= ({error:?})")))
    }

    /// `new Image(width, height)`: a detached `<img>`.
    pub(super) fn construct_image(&self, args: Vec<Value>) -> Res {
        let element = div::Element::create(self.document(), "img")
            .map_err(|error| Throw::unsupported(format!("new Image ({error:?})")))?;
        for (name, value) in ["width", "height"].into_iter().zip(args) {
            if matches!(value, Value::Undefined) {
                continue;
            }
            let number = self.to_number(&value)?;
            let text = super::number_to_string(number);
            element
                .set_attribute(name, &text)
                .map_err(|error| Throw::unsupported(format!("new Image ({error:?})")))?;
        }
        Ok(Value::Host(Host::Element(element)))
    }

    /// Why the `<img>` `element` has no picture because of its resource
    /// file, if that is the case: drawing it is then not run (or
    /// unsupported), as its result would say nothing about Div.
    pub(super) fn image_resource_problem(&self, element: &div::Element) -> Option<Throw> {
        let src = element.get_attribute("src").ok().flatten()?;
        self.0
            .missing_resources
            .borrow()
            .get(&src)
            .map(|reason| Throw::unsupported(reason.clone()))
    }

    /// An `ImageBitmap`'s members.
    pub(super) fn bitmap_member(&self, image: &CanvasImage, key: &str) -> Res {
        Ok(match key {
            "width" => Value::Number(f64::from(image.width())),
            "height" => Value::Number(f64::from(image.height())),
            other => return Err(Throw::unsupported(format!("surface:ImageBitmap.{other}"))),
        })
    }
}

/// `parts` followed by the segments of `relative`, with `.` and `..`
/// applied, joined with `/`.
fn normalize(mut parts: Vec<String>, relative: &str) -> String {
    for segment in relative.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other.to_owned()),
        }
    }
    parts.join("/")
}
