//! A canvas's bitmap as a file: `toDataURL`, `toBlob` and, for an
//! [`OffscreenCanvas`](super::OffscreenCanvas), `convertToBlob`.
//!
//! HTML's "serialization of a bitmap as a file": `image/png` and
//! `image/jpeg` are encoded, matched ASCII case-insensitively; any other type
//! gives a PNG. Chromium also encodes `image/webp`, which Div's Skia build
//! cannot (named gap), so it gives a PNG here.

use div_canvas::CanvasImage;

use super::HtmlCanvasElement;
use crate::Error;

/// `toDataURL` and `toBlob`'s JPEG quality when `quality` is missing, not a
/// number or outside 0 to 1. The canvas-export-v1 capture shows Chromium's
/// default file equal, byte for byte, to the one it writes for 0.92.
const DEFAULT_JPEG_QUALITY: f64 = 0.92;

/// The file type a canvas is encoded as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FileType {
    Png,
    /// JPEG at a quality from 0 to 100.
    Jpeg(u32),
}

impl FileType {
    /// The type `toBlob(callback, type, quality)` and the others encode.
    /// `default_quality` is the JPEG quality for a missing or invalid one.
    pub(super) fn new(mime_type: &str, quality: Option<f64>, default_quality: f64) -> Self {
        if mime_type.eq_ignore_ascii_case("image/jpeg") {
            let quality = quality
                .filter(|quality| (0.0..=1.0).contains(quality))
                .unwrap_or(default_quality);
            // The capture shows 0.995 encoding as 1, so the scale rounds.
            Self::Jpeg((quality * 100.0).round() as u32)
        } else {
            Self::Png
        }
    }

    /// The image as a file of this type; `None` if encoding fails.
    pub(super) fn encode(self, image: &CanvasImage) -> Option<Blob> {
        Some(match self {
            Self::Png => Blob {
                bytes: image.encode_png()?,
                mime_type: "image/png",
            },
            Self::Jpeg(quality) => Blob {
                bytes: image.encode_jpeg(quality)?,
                mime_type: "image/jpeg",
            },
        })
    }
}

impl HtmlCanvasElement {
    /// The bitmap as PNG bytes; `None` for a canvas with no pixels (a zero
    /// width or height, or a lost context). A canvas without a context
    /// encodes as transparent black.
    pub fn to_png(&self) -> Result<Option<Vec<u8>>, Error> {
        Ok(self.encode("image/png", None)?.map(Blob::into_bytes))
    }

    /// The bitmap as a file, as [`Self::to_blob`] makes it but now: `None`
    /// for a canvas with no pixels. `mime_type` and `quality` are as for
    /// [`Self::to_data_url`].
    pub fn encode(&self, mime_type: &str, quality: Option<f64>) -> Result<Option<Blob>, Error> {
        let image = self
            .element
            .document
            .with_engine_mut(|engine| engine.canvas_image_source(self.element.handle))?
            .image();
        Ok(image.and_then(|image| {
            FileType::new(mime_type, quality, DEFAULT_JPEG_QUALITY).encode(&image)
        }))
    }

    /// `toDataURL(type, quality)`: `data:image/png;base64,...`, or `data:,`
    /// for a canvas with no pixels. `image/jpeg` (in any case) is a JPEG
    /// file, translucent pixels composited onto black, at `quality` from 0
    /// to 1 (0.92 when it is missing or out of range); any other type is a
    /// PNG. Chromium also encodes `image/webp`; Div gives a PNG for it (named
    /// gap).
    pub fn to_data_url(&self, mime_type: &str, quality: Option<f64>) -> Result<String, Error> {
        Ok(match self.encode(mime_type, quality)? {
            Some(blob) => blob.to_data_url(),
            None => "data:,".to_owned(),
        })
    }
}

/// A file a canvas was encoded as (`Blob`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Blob {
    bytes: Vec<u8>,
    mime_type: &'static str,
}

impl Blob {
    /// The file's type (`type`), such as `image/png`.
    pub fn mime_type(&self) -> &str {
        self.mime_type
    }

    /// The file's bytes.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The file's bytes, without a copy.
    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    /// The file as a `data:` URL with base64 bytes.
    pub fn to_data_url(&self) -> String {
        format!("data:{};base64,{}", self.mime_type, base64(&self.bytes))
    }
}

#[cfg(feature = "async")]
impl HtmlCanvasElement {
    /// `toBlob(callback, type, quality)`: the bitmap is encoded now, as it is
    /// at this call, and `callback` gets the Blob in a later task; `None` for
    /// a canvas with no pixels. Types and quality are as for
    /// [`Self::to_data_url`]; a type that cannot be encoded gives a PNG, so
    /// read [`Blob::mime_type`].
    pub fn to_blob(
        &self,
        callback: impl FnOnce(Option<Blob>) + 'static,
        mime_type: &str,
        quality: Option<f64>,
    ) -> Result<(), Error> {
        let blob = self.encode(mime_type, quality)?;
        crate::task::spawn_local(async move { callback(blob) }).detach();
        Ok(())
    }
}

/// Standard base64 with padding (RFC 4648 §4).
pub(crate) fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_pads_like_rfc_4648() {
        assert_eq!(super::base64(b""), "");
        assert_eq!(super::base64(b"f"), "Zg==");
        assert_eq!(super::base64(b"fo"), "Zm8=");
        assert_eq!(super::base64(b"foo"), "Zm9v");
        assert_eq!(super::base64(b"foobar"), "Zm9vYmFy");
    }
}
