//! Images from bytes and files.
//!
//! ```
//! use div::prelude::*;
//! use div::Image;
//!
//! # fn main() -> Result<(), div::Error> {
//! // Part of the program, read from a file, or made at run time.
//! let logo = Image::from_bytes(include_bytes!("../../../brand/icon/favicon-32.png"))?;
//! assert_eq!(logo.size(), Some((32.0, 32.0)));
//!
//! # let mut app = HeadlessApp::new(ViewportMetrics::from_logical_size(80.0, 60.0, 1.0)?)?;
//! # app.mount(|| {
//! view! { <img src={logo} alt="Logo" /> }
//! # })
//! # }
//! ```
//!
//! An `img` also shows a `data:` URL, and any other `src` that the document's
//! [resource provider](crate::Document::set_resource_provider) has bytes for.
//! `url()` in CSS takes the same names: `background-image: url("logo.png")`.

use crate::style::Error;
use crate::AttributeValue;
use crate::{Document, Element};
use div_engine::{ImageFile, NodeHandle};
use div_style::Length;
use div_style::{StyleProperty, StyleValue};
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::{Rc, Weak};

/// What the platform takes as a window's icon.
#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "windows", target_os = "windows")
))]
pub(crate) type NativeIcon = div_platform::WindowIcon;
/// Without a platform there is no window: an icon is only checked.
#[cfg(not(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "windows", target_os = "windows")
)))]
pub(crate) type NativeIcon = ();

/// Before the digest in the `src` that names an [`Image`].
const SCHEME: &str = "blob:div/";

/// A PNG, JPEG or GIF image, or a simple SVG one, ready to show. A copy is
/// cheap and shares the bytes.
///
/// Write it as the `src` of an `<img>` in `view!`, also inside a signal or an
/// `Option`, or pass it to [`Element::set_image`].
#[derive(Clone)]
pub struct Image(Rc<ImageData>);

struct ImageData {
    url: String,
    file: ImageFile,
    bytes: Cow<'static, [u8]>,
}

thread_local! {
    /// The images alive on this thread, by the name `src` has for them.
    static IMAGES: RefCell<HashMap<String, Weak<ImageData>>> = RefCell::default();
}

impl Drop for ImageData {
    fn drop(&mut self) {
        let _ = IMAGES.try_with(|images| {
            if let Ok(mut images) = images.try_borrow_mut() {
                images.remove(&self.url);
            }
        });
    }
}

impl Image {
    /// An image from the bytes of an image file: `include_bytes!`, a
    /// `Vec<u8>` or a static slice. The type is read from the bytes. Fails
    /// when they are not an image Div can show.
    pub fn from_bytes(bytes: impl Into<Cow<'static, [u8]>>) -> Result<Self, Error> {
        let bytes = bytes.into();
        let url = format!("{SCHEME}{}", crate::sha256::sha256(&bytes));
        if let Some(image) = Self::from_url(&url) {
            return Ok(image);
        }
        let file = div_engine::probe_image(&bytes).map_err(Error::InvalidImage)?;
        let image = Rc::new(ImageData { url, file, bytes });
        IMAGES.with_borrow_mut(|images| {
            images.insert(image.url.clone(), Rc::downgrade(&image));
        });
        Ok(Self(image))
    }

    /// An image from a file, read now.
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self, Error> {
        let path = path.as_ref();
        let bytes = std::fs::read(path).map_err(|error| {
            std::io::Error::new(error.kind(), format!("{}: {error}", path.display()))
        })?;
        Self::from_bytes(bytes).map_err(|error| match error {
            Error::InvalidImage(reason) => {
                Error::InvalidImage(format!("{}: {reason}", path.display()))
            }
            error => error,
        })
    }

    /// The natural width and height in CSS pixels. `None` for an SVG image
    /// that does not say both.
    pub fn size(&self) -> Option<(f32, f32)> {
        self.0.file.width.zip(self.0.file.height)
    }

    /// The type of the file, such as `image/png`.
    pub fn mime_type(&self) -> &'static str {
        self.0.file.mime_type
    }

    /// The text that names this image in an `src` attribute, as a browser's
    /// object URL does. It works while a copy of the image is alive, and an
    /// element that shows the image keeps showing it afterwards.
    pub fn url(&self) -> &str {
        &self.0.url
    }

    /// The SHA-256 of the bytes, in hexadecimal.
    fn digest(&self) -> &str {
        &self.0.url[SCHEME.len()..]
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        &self.0.bytes
    }

    /// The image as a window icon.
    pub(crate) fn window_icon(&self) -> Result<NativeIcon, Error> {
        let square = |size: u32| div_engine::image_as_icon(self.bytes(), size as i32);
        #[cfg(any(
            all(feature = "linux", target_os = "linux"),
            all(feature = "windows", target_os = "windows")
        ))]
        let icon = NativeIcon::SIZES
            .iter()
            .map(|&size| Some((size, square(size)?)))
            .collect::<Option<Vec<_>>>()
            .and_then(NativeIcon::new);
        #[cfg(not(any(
            all(feature = "linux", target_os = "linux"),
            all(feature = "windows", target_os = "windows")
        )))]
        let icon = square(16).map(drop);
        icon.ok_or_else(|| {
            Error::InvalidImage(format!(
                "a window icon is a PNG, JPEG or GIF image, not {}",
                self.mime_type()
            ))
        })
    }

    fn from_url(url: &str) -> Option<Self> {
        IMAGES
            .with_borrow(|images| images.get(url).and_then(Weak::upgrade))
            .map(Self)
    }

    /// The image `src` names in `document`.
    fn load(document: &Document, src: &str) -> Option<Self> {
        if src.starts_with(SCHEME) {
            return Self::from_url(src);
        }
        let bytes = match strip_scheme(src, "data:") {
            Some(data) => data_url_bytes(data)?,
            None => {
                let provider = document.inner.resource_provider.try_borrow().ok()?;
                provider.as_ref()?(src)?
            }
        };
        Self::from_bytes(bytes).ok()
    }
}

/// Images are equal when their bytes are.
impl PartialEq for Image {
    fn eq(&self, other: &Self) -> bool {
        self.0.url == other.0.url
    }
}

impl Eq for Image {}

impl std::fmt::Debug for Image {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Image")
            .field("mime_type", &self.mime_type())
            .field("size", &self.size())
            .finish_non_exhaustive()
    }
}

impl AttributeValue for Image {
    fn attribute_value(&self, _name: &str) -> Option<String> {
        Some(self.0.url.clone())
    }
}

impl Element {
    /// Show `image` in this `img` element. It sets `src`.
    pub fn set_image(&self, image: &Image) -> Result<(), Error> {
        let is_image = self
            .document
            .with_engine(|engine| engine.element_tag(self.handle))??
            == div_dom::ElementTag::Image;
        if !is_image {
            return Err(Error::InvalidArgument("only an `img` element has an image"));
        }
        self.set_attribute("src", image.url())
    }
}

impl Document {
    /// Let `url()` in CSS name what `src` can: an [`Image`], a `data:` URL or
    /// a name the resource provider knows.
    pub(crate) fn install_css_image_loader(&self) -> Result<(), Error> {
        let inner = Rc::downgrade(&self.inner);
        self.with_engine_mut(|engine| {
            engine.set_css_image_loader(move |url| {
                let document = Self {
                    inner: inner.upgrade()?,
                };
                let image = Image::load(&document, url)?;
                Some(div_engine::LoadedImage {
                    source: image.url().to_owned(),
                    mime_type: image.mime_type().to_owned(),
                    sha256: image.digest().to_owned(),
                    bytes: image.bytes().to_vec(),
                })
            });
            Ok(())
        })
    }

    /// Add an image to the document's resources, for a component or a style
    /// that takes an [`ImageResourceId`](div_style::ImageResourceId). It stays
    /// for the life of the document; an `img` that names an image in `src`
    /// keeps it only while it shows it.
    pub fn add_image(&self, image: &Image) -> Result<div_style::ImageResourceId, Error> {
        self.with_engine_mut(|engine| {
            Ok(engine.register_image_resource(
                image.url(),
                image.mime_type(),
                image.digest(),
                image.bytes(),
            ))
        })
    }

    /// Do what a change to an attribute means when `target` is an `img`:
    /// `src` names its picture, and `width` and `height` its size.
    pub(crate) fn follow_image_attribute(
        &self,
        target: NodeHandle,
        name: &str,
        value: Option<&str>,
    ) -> Result<(), Error> {
        let property = match name.to_ascii_lowercase().as_str() {
            "src" => None,
            "width" => Some(StyleProperty::Width),
            "height" => Some(StyleProperty::Height),
            _ => return Ok(()),
        };
        if self.with_engine(|engine| engine.element_tag(target))?? != div_dom::ElementTag::Image {
            return Ok(());
        }
        let Some(property) = property else {
            return self.follow_src(target, value);
        };
        let size = value.and_then(dimension);
        self.with_engine_mut(|engine| match size {
            Some(size) => {
                engine.set_presentational_hint(target, property, StyleValue::Length(size.into()))
            }
            None => engine
                .remove_presentational_hint(target, property)
                .map(drop),
        })?;
        self.follow_image_ratio(target)
    }

    /// HTML Standard, 15.4.3: `width` and `height` together also say the
    /// ratio of an image that has none of its own yet (`aspect-ratio: auto
    /// w / h`), so `height: auto` keeps its place while it loads.
    fn follow_image_ratio(&self, target: NodeHandle) -> Result<(), Error> {
        self.with_engine_mut(|engine| {
            let mut side = |name| -> Result<_, div_engine::EngineError> {
                Ok(match engine.attribute(target, name)?.and_then(dimension) {
                    Some(size) if size.is_fixed() => Some(size.value()),
                    _ => None,
                })
            };
            let ratio = side("width")?.zip(side("height")?).and_then(|(w, h)| {
                div_style::parse_literal(StyleProperty::AspectRatio, &format!("auto {w} / {h}"))
                    .ok()
            });
            match ratio {
                Some(ratio) => {
                    engine.set_presentational_hint(target, StyleProperty::AspectRatio, ratio)
                }
                None => engine
                    .remove_presentational_hint(target, StyleProperty::AspectRatio)
                    .map(drop),
            }
        })
    }

    /// Show what the `src` attribute of an `img` now names. A picture set by
    /// other means stays when `src` names nothing.
    fn follow_src(&self, target: NodeHandle, src: Option<&str>) -> Result<(), Error> {
        if let Some(image) = src.and_then(|src| Image::load(self, src)) {
            return self.with_engine_mut(|engine| {
                engine.show_image_file(
                    target,
                    image.url(),
                    image.digest(),
                    image.0.file,
                    image.bytes(),
                )
            });
        }
        let from_src = self.with_engine(|engine| {
            engine
                .image_source(target)
                .is_some_and(|source| source.starts_with(SCHEME))
        })?;
        if !from_src {
            return Ok(());
        }
        self.with_engine_mut(|engine| engine.show_image(target, None))
    }
}

/// HTML Standard, "rules for parsing dimension values".
fn dimension(text: &str) -> Option<Length> {
    let text = text.trim_start_matches([' ', '\t', '\n', '\x0c', '\r']);
    let digits = |text: &str| {
        let end = text.find(|c: char| !c.is_ascii_digit());
        end.unwrap_or(text.len())
    };
    let mut end = digits(text);
    if end == 0 {
        return None;
    }
    if let Some(fraction) = text[end..].strip_prefix('.') {
        end += 1 + digits(fraction);
    }
    let value = text[..end].parse().ok()?;
    Some(if text[end..].starts_with('%') {
        Length::percent(value)
    } else {
        Length::px(value)
    })
}

/// `text` after `scheme`, whose case does not count.
fn strip_scheme<'a>(text: &'a str, scheme: &str) -> Option<&'a str> {
    let start = text.get(..scheme.len())?;
    start
        .eq_ignore_ascii_case(scheme)
        .then(|| &text[scheme.len()..])
}

/// The body of a `data:` URL, after its scheme (Fetch Standard, "data: URL
/// processor").
fn data_url_bytes(data: &str) -> Option<Vec<u8>> {
    let (mime_type, body) = data.split_once(',')?;
    let body = percent_decode(body.split('#').next()?);
    let mime_type = mime_type.trim_matches([' ', '\t', '\n', '\x0c', '\r']);
    let base64 = mime_type
        .rsplit_once(';')
        .is_some_and(|(_, last)| last.trim_start_matches(' ').eq_ignore_ascii_case("base64"));
    if base64 {
        forgiving_base64(&body)
    } else {
        Some(body)
    }
}

/// URL Standard, "percent-decode".
fn percent_decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let digits = bytes.get(index + 1..index + 3).and_then(|digits| {
            let digits = std::str::from_utf8(digits).ok()?;
            // `from_str_radix` also takes a sign, which is no hex digit.
            digits
                .bytes()
                .all(|digit| digit.is_ascii_hexdigit())
                .then_some(digits)
        });
        match digits.and_then(|digits| u8::from_str_radix(digits, 16).ok()) {
            Some(byte) if bytes[index] == b'%' => {
                decoded.push(byte);
                index += 3;
            }
            _ => {
                decoded.push(bytes[index]);
                index += 1;
            }
        }
    }
    decoded
}

/// Infra Standard, "forgiving-base64 decode".
fn forgiving_base64(data: &[u8]) -> Option<Vec<u8>> {
    let mut data: Vec<u8> = data
        .iter()
        .copied()
        .filter(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\x0c' | b'\r'))
        .collect();
    if data.len() % 4 == 0 {
        let padding = data.iter().rev().take(2).take_while(|&&byte| byte == b'=');
        data.truncate(data.len() - padding.count());
    }
    if data.len() % 4 == 1 {
        return None;
    }
    let mut decoded = Vec::with_capacity(data.len() * 3 / 4);
    let (mut buffer, mut bits) = (0_u32, 0);
    for byte in data {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            decoded.push((buffer >> bits) as u8);
        }
    }
    Some(decoded)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Worked out from the steps of the rules.
    #[test]
    fn dimensions_parse_as_the_html_standard_says() {
        for (text, size) in [
            ("200", Some(Length::px(200.0))),
            (" \n200.25abc", Some(Length::px(200.25))),
            ("200.", Some(Length::px(200.0))),
            ("20.5%", Some(Length::percent(20.5))),
            ("0", Some(Length::px(0.0))),
            ("", None),
            ("+200", None),
            ("-200", None),
            (".5", None),
        ] {
            assert_eq!(dimension(text), size, "{text:?}");
        }
    }

    /// RFC 4648's test vectors, then white space, missing padding and wrong
    /// lengths, as the Infra Standard's algorithm treats them.
    #[test]
    fn data_urls_decode_as_the_fetch_standard_says() {
        for (input, output) in [
            ("", Some("")),
            ("Zg==", Some("f")),
            ("Zm8=", Some("fo")),
            ("Zm9v", Some("foo")),
            ("Zm9vYg==", Some("foob")),
            ("Zm9vYmE=", Some("fooba")),
            ("Zm9vYmFy", Some("foobar")),
            (" Zm\t9v\n", Some("foo")),
            ("Zg", Some("f")),
            ("Zg=", None),
            ("Zm9vY", None),
            ("Zm9_", None),
        ] {
            let output = output.map(|text| text.as_bytes().to_vec());
            assert_eq!(forgiving_base64(input.as_bytes()), output, "{input:?}");
        }
        for (input, output) in [
            ("test,X", Some(b"X".to_vec())),
            ("X", None),
            (",X#X", Some(b"X".to_vec())),
            (",%FF", Some(vec![255])),
            (",%%%", Some(b"%%%".to_vec())),
            ("; charset=x   ;  base64,WA", Some(b"X".to_vec())),
            (";base64;,WA", Some(b"WA".to_vec())),
        ] {
            assert_eq!(data_url_bytes(input), output, "{input:?}");
        }
    }

    /// A picture of one colour, different for each `shade`.
    fn picture(shade: u8) -> Image {
        let text = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="rgb({shade},0,0)"/></svg>"#
        );
        Image::from_bytes(text.into_bytes()).unwrap()
    }

    fn images(document: &Document) -> usize {
        document
            .with_engine(|engine| engine.object_counts().image_resources)
            .unwrap()
    }

    #[test]
    fn a_document_keeps_only_the_pictures_it_shows() {
        let viewport = crate::ViewportMetrics::from_logical_size(40.0, 40.0, 1.0).unwrap();
        let mut app = crate::HeadlessApp::new(viewport).unwrap();
        let document = app.document().clone();
        let image = Element::create(&document, "img").unwrap();
        document.body().append_child(&image).unwrap();
        let painted = image.clone();
        let middle = |app: &mut crate::HeadlessApp| {
            let frame = app.render(crate::RenderOptions::default()).unwrap();
            let place = painted.bounding_rect().unwrap().unwrap();
            let (x, y) = (place.x as usize + 4, place.y as usize + 4);
            let at = (y * frame.width() as usize + x) * 4;
            frame.pixels()[at..at + 3].to_vec()
        };
        for shade in 0..20 {
            image.set_image(&picture(shade * 10)).unwrap();
            assert_eq!(images(&document), 1);
            assert_eq!(middle(&mut app), [shade * 10, 0, 0]);
        }
        // A clone shows it too, after the first has another.
        let copy = image.clone_subtree().unwrap();
        image.set_image(&picture(1)).unwrap();
        assert_eq!(images(&document), 2);
        copy.set_attribute("src", "").unwrap();
        assert_eq!(images(&document), 1);
        // One a style may name stays.
        let kept = picture(2);
        document.add_image(&kept).unwrap();
        image.set_image(&kept).unwrap();
        image.remove_attribute("src").unwrap();
        assert_eq!(images(&document), 1);
        // An element that goes away takes its picture along.
        image.set_image(&picture(3)).unwrap();
        assert_eq!(middle(&mut app), [3, 0, 0]);
        assert_eq!(images(&document), 2);
        image.remove().unwrap();
        drop((image, painted));
        app.render(crate::RenderOptions::default()).unwrap();
        assert_eq!(images(&document), 1);
    }
}
