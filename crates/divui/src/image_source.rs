//! Where the bytes of an image come from: the value of `src`, a file, a URL.

use crate::image::{Image, ReadImage, SCHEME};
use crate::style::Error;
use crate::AttributeValue;
use div_engine::{data_url_bytes, percent_decode, strip_scheme};
use std::path::{Path, PathBuf};
#[cfg(feature = "http")]
use std::time::Duration;

/// The longest a server may send nothing while an image comes from it. The
/// load then ends with `error` and gives its thread back.
#[cfg(feature = "http")]
const IMAGE_SILENCE: Duration = Duration::from_secs(60);

/// The longest an image may take, however slowly the server sends it.
#[cfg(feature = "http")]
const IMAGE_TIMEOUT: Duration = Duration::from_secs(10 * 60);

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
            #[cfg(feature = "http")]
            Self::Url(url) => read_url(&url, IMAGE_SILENCE, IMAGE_TIMEOUT),
            Self::Unknown => Err(Error::InvalidArgument("not an image source")),
        }
    }
}

#[cfg(feature = "http")]
fn read_url(url: &str, silence: Duration, timeout: Duration) -> Result<ReadImage, Error> {
    // The status does not matter: an error page can be an image too.
    let response = crate::http::get(url)
        .longest_silence(silence)
        .timeout(timeout)
        .send_blocking()
        .map_err(|error| std::io::Error::other(format!("{url}: {error}")))?;
    ReadImage::new(response.into_bytes().into()).map_err(|error| match error {
        Error::InvalidImage(reason) => Error::InvalidImage(format!("{url}: {reason}")),
        error => error,
    })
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
    let mut host = String::from_utf8(percent_decode(host)).ok()?;
    if host.eq_ignore_ascii_case("localhost") {
        host.clear();
    }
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

/// A Windows path without the prefix `\\?\` that `canonicalize` adds, and with
/// slashes. A share, `\\?\UNC\server\share`, is `//server/share` again.
fn without_verbatim_prefix(path: &str) -> String {
    const SHARE: &str = r"UNC\";
    let Some(path) = path.strip_prefix(r"\\?\") else {
        return path.replace('\\', "/");
    };
    match path.get(..SHARE.len()) {
        Some(start) if start.eq_ignore_ascii_case(SHARE) => {
            format!("//{}", path[SHARE.len()..].replace('\\', "/"))
        }
        _ => path.replace('\\', "/"),
    }
}

/// The `file:` URL of `path`, which is taken from the current folder when it
/// is relative.
fn file_url(path: &Path) -> Option<String> {
    let path = std::path::absolute(path).ok()?;
    let text = path.to_str()?;
    let text = if cfg!(windows) {
        without_verbatim_prefix(text)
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
///
/// A `file:` URL can name a server, and on Windows reading it connects to
/// that computer. An app that shows text from others should check the image
/// addresses in it, for example in its
/// [resource provider](crate::Document::set_resource_provider).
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
    /// It fails when the server sends nothing for a minute, and after ten
    /// minutes in any case.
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
    fn a_verbatim_windows_path_loses_its_prefix() {
        for (path, plain) in [
            (r"\\?\C:\photos\a.png", "C:/photos/a.png"),
            (r"C:\photos\a.png", "C:/photos/a.png"),
            (r"\\?\UNC\server\share\a.png", "//server/share/a.png"),
            (r"\\?\unc\server\share\a.png", "//server/share/a.png"),
            (r"\\server\share\a.png", "//server/share/a.png"),
            (r"\\?\C:\UNC\a.png", "C:/UNC/a.png"),
            (r"\\?\éé", "éé"),
        ] {
            assert_eq!(without_verbatim_prefix(path), plain);
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_path_on_a_share_survives_its_url() {
        for (path, url) in [
            (
                r"\\?\UNC\server\share\photos\a.png",
                "file://server/share/photos/a.png",
            ),
            (
                r"\\server\share\photos\a.png",
                "file://server/share/photos/a.png",
            ),
            (r"\\wsl$\Linux\a.png", "file://wsl%24/Linux/a.png"),
        ] {
            assert_eq!(file_url(Path::new(path)).as_deref(), Some(url), "{path}");
            let plain = path.replace(r"\\?\UNC\", r"\\");
            assert_eq!(file_path(url), Some(PathBuf::from(plain)), "{url}");
        }
    }

    /// A server that sends `parts` of an answer, each after its pause, and
    /// then keeps the connection open until the client leaves.
    #[cfg(feature = "http")]
    fn serve(parts: Vec<(Duration, Vec<u8>)>) -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/a.png", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0; 4096]);
            for (pause, part) in parts {
                std::thread::sleep(pause);
                if stream.write_all(&part).is_err() {
                    return;
                }
            }
            while stream.read(&mut [0; 4096]).is_ok_and(|read| read > 0) {}
        });
        address
    }

    #[cfg(feature = "http")]
    #[test]
    fn a_server_that_goes_silent_ends_the_load() {
        const PNG: &[u8] = include_bytes!("../../../brand/icon/favicon-32.png");
        let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", PNG.len());
        let long = Duration::from_secs(60);
        let soon = Duration::from_millis(400);
        let pause = Duration::from_millis(250);
        let started = std::time::Instant::now();
        let timed_out = |url: &str, silence, timeout| {
            let error = read_url(url, silence, timeout).err().unwrap().to_string();
            assert!(error.contains("timed out"), "{error}");
        };
        // It takes the request and never answers, or stops in the body.
        timed_out(&serve(Vec::new()), soon, long);
        let stops = vec![
            (Duration::ZERO, head.clone().into_bytes()),
            (Duration::ZERO, PNG[..100].to_vec()),
        ];
        timed_out(&serve(stops), soon, long);

        // One that is slow but goes on is waited for, up to the whole time.
        let slow = || {
            let (first, second) = PNG.split_at(100);
            serve(vec![
                (pause, head.clone().into_bytes()),
                (pause, first.to_vec()),
                (pause, second.to_vec()),
            ])
        };
        assert!(read_url(&slow(), long, long).is_ok());
        timed_out(&slow(), long, soon);
        assert!(started.elapsed() < long);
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
