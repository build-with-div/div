//! Where the bytes of an image come from: the value of `src`, a file, a URL.

use crate::image::{Image, ReadImage, SCHEME};
use crate::style::Error;
use crate::AttributeValue;
use div_engine::{data_url_bytes, percent_decode, strip_scheme};
use std::path::{Path, PathBuf};

/// What the `src` of an `img` element names.
pub(crate) enum Source {
    Bytes(Vec<u8>),
    File(PathBuf),
    #[cfg(feature = "http")]
    Url(String),
    /// Nothing this document can load.
    Unknown,
}

impl Source {
    /// Whether the document's resource provider is asked first.
    pub(crate) fn is_for_provider(source: &str) -> bool {
        strip_scheme(source, "data:").is_none() && !source.starts_with(SCHEME)
    }

    pub(crate) fn of(source: &str) -> Self {
        if let Some(data) = strip_scheme(source, "data:") {
            return data_url_bytes(data).map_or(Self::Unknown, Self::Bytes);
        }
        if let Some(path) = file_path(source) {
            return Self::File(path);
        }
        #[cfg(feature = "http")]
        if ["http://", "https://"]
            .iter()
            .any(|scheme| strip_scheme(source, scheme).is_some())
        {
            return Self::Url(source.to_owned());
        }
        Self::Unknown
    }

    /// The bytes that are at hand: in the URL itself, from the provider or in
    /// a file on the disk. A server is not asked.
    pub(crate) fn local_bytes(self) -> Option<Vec<u8>> {
        match self {
            Self::Bytes(bytes) => Some(bytes),
            Self::File(path) => std::fs::read(path).ok(),
            _ => None,
        }
    }

    /// The image, or none, if no file or server has to be read for it.
    pub(crate) fn in_memory(&self) -> Option<Option<Image>> {
        match self {
            Self::Bytes(bytes) => Some(Image::from_bytes(bytes.clone()).ok()),
            Self::Unknown => Some(None),
            _ => None,
        }
    }

    /// Read the image on this thread, which may be a background one.
    pub(crate) fn read(self) -> Result<ReadImage, Error> {
        match self {
            Self::Bytes(bytes) => ReadImage::new(bytes.into()),
            Self::File(path) => ReadImage::from_file(&path),
            // The status does not matter: an error page can be an image too.
            #[cfg(feature = "http")]
            Self::Url(url) => {
                let response = crate::http::get(&url)
                    .send_blocking()
                    .map_err(|error| std::io::Error::other(format!("{url}: {error}")))?;
                ReadImage::new(response.into_bytes().into()).map_err(|error| match error {
                    Error::InvalidImage(reason) => Error::InvalidImage(format!("{url}: {reason}")),
                    error => error,
                })
            }
            Self::Unknown => Err(Error::InvalidArgument("not an image source")),
        }
    }
}

/// The path that a `file:` URL names on this system (RFC 8089).
fn file_path(url: &str) -> Option<PathBuf> {
    let rest = strip_scheme(url, "file:")?;
    let rest = rest.split(['?', '#']).next()?;
    let (host, path) = match rest.strip_prefix("//") {
        Some(rest) => rest.split_at(rest.find('/')?),
        None => ("", rest),
    };
    let path = String::from_utf8(percent_decode(path)).ok()?;
    let host = if host.eq_ignore_ascii_case("localhost") {
        ""
    } else {
        host
    };
    if cfg!(windows) {
        let bytes = path.as_bytes();
        let drive = bytes.len() >= 3 && bytes[1].is_ascii_alphabetic() && bytes[2] == b':';
        return Some(if !host.is_empty() {
            PathBuf::from(format!("//{host}{path}"))
        } else if drive {
            PathBuf::from(&path[1..])
        } else {
            PathBuf::from(path)
        });
    }
    (host.is_empty() && path.starts_with('/')).then(|| PathBuf::from(path))
}

/// The `file:` URL of `path`, which is taken from the current folder when it
/// is relative.
fn file_url(path: &Path) -> Option<String> {
    let path = std::path::absolute(path).ok()?;
    let text = path.to_str()?;
    let text = if cfg!(windows) {
        text.trim_start_matches(r"\\?\").replace('\\', "/")
    } else {
        text.to_owned()
    };
    let mut url = String::from(match (text.starts_with("//"), text.starts_with('/')) {
        (true, _) => "file:",
        (false, true) => "file://",
        (false, false) => "file:///",
    });
    for byte in text.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => url.push(byte as char),
            b'/' | b':' | b'-' | b'_' | b'.' | b'~' | b'!' | b'(' | b')' | b'@' => {
                url.push(byte as char)
            }
            _ => url.push_str(&format!("%{byte:02X}")),
        }
    }
    Some(url)
}

/// A path is written as its `file:` URL, so `<img src={path}>` loads the file
/// in the background.
impl AttributeValue for PathBuf {
    fn attribute_value(&self, name: &str) -> Option<String> {
        self.as_path().attribute_value(name)
    }
}

impl AttributeValue for Path {
    fn attribute_value(&self, _name: &str) -> Option<String> {
        file_url(self)
    }
}

#[cfg(feature = "async")]
impl Image {
    /// [`Image::from_file`] on a background thread, for an app that must not
    /// wait for the disk.
    ///
    /// ```no_run
    /// # async fn open() -> Result<(), div::Error> {
    /// let photo = div::Image::open("photo.jpg").await?;
    /// # Ok(())
    /// # }
    /// ```
    pub async fn open(path: impl AsRef<Path>) -> Result<Self, Error> {
        let source = Source::File(path.as_ref().to_owned());
        let read = crate::task::spawn_blocking(move || source.read()).await?;
        Ok(Self::from_read(read))
    }

    /// The image at an `http:` or `https:` URL, fetched in the background.
    #[cfg(feature = "http")]
    pub async fn fetch(url: impl Into<String>) -> Result<Self, Error> {
        let source = Source::Url(url.into());
        let read = crate::task::spawn_blocking(move || source.read()).await?;
        Ok(Self::from_read(read))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_survives_its_url() {
        let path = std::env::current_dir().unwrap().join("a photo #1 (é).png");
        let url = file_url(&path).unwrap();
        assert!(url.starts_with("file:///"), "{url}");
        assert!(url.ends_with("/a%20photo%20%231%20(%C3%A9).png"), "{url}");
        assert_eq!(file_path(&url), Some(path));
        assert_eq!(
            file_url(Path::new("x.png")),
            file_url(&std::env::current_dir().unwrap().join("x.png"))
        );
    }

    #[test]
    fn file_urls_name_local_paths() {
        assert_eq!(file_path("https://example.com/a.png"), None);
        let local = if cfg!(windows) {
            [
                ("FILE:///C:/a%20b.png?x#y", "C:/a b.png"),
                ("file://localhost/C:/a.png", "C:/a.png"),
            ]
        } else {
            [
                ("FILE:///a%20b.png?x#y", "/a b.png"),
                ("file://localhost/a.png", "/a.png"),
            ]
        };
        for (url, path) in local {
            assert_eq!(file_path(url), Some(PathBuf::from(path)), "{url}");
        }
    }
}
