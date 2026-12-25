//! A canvas's bitmap as a PNG file: `toDataURL` and the bytes `toBlob`
//! hands over.

use super::HtmlCanvasElement;
use crate::Error;

impl HtmlCanvasElement {
    /// The bitmap as PNG bytes; `None` for a canvas with no pixels (a zero
    /// width or height, or a lost context). A canvas without a context
    /// encodes as transparent black.
    pub fn to_png(&self) -> Result<Option<Vec<u8>>, Error> {
        let image = self
            .element
            .document
            .with_engine_mut(|engine| engine.canvas_image_source(self.element.handle))?
            .image();
        Ok(image.and_then(|image| image.encode_png()))
    }

    /// `toDataURL(type, quality)`: `data:image/png;base64,...`, or `data:,` for a
    /// canvas with no pixels. Every type encodes PNG for now; Chromium also
    /// encodes `image/jpeg` and `image/webp` (named gap), the only types that
    /// use `quality`, a number from 0 to 1.
    pub fn to_data_url(&self, _mime_type: &str, _quality: Option<f64>) -> Result<String, Error> {
        Ok(match self.to_png()? {
            Some(png) => format!("data:image/png;base64,{}", base64(&png)),
            None => "data:,".to_owned(),
        })
    }
}

/// The file [`HtmlCanvasElement::to_blob`] makes (`Blob`).
#[cfg(feature = "async")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Blob {
    bytes: Vec<u8>,
    mime_type: &'static str,
}

#[cfg(feature = "async")]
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
}

#[cfg(feature = "async")]
impl HtmlCanvasElement {
    /// `toBlob(callback, type, quality)`: the bitmap is encoded now, as it is
    /// at this call, and `callback` gets the Blob in a later task; `None` for
    /// a canvas with no pixels. As on the web, a type that cannot be encoded
    /// gives a PNG, so read [`Blob::mime_type`]. Every type encodes PNG for
    /// now (named gap, as for [`Self::to_data_url`]).
    pub fn to_blob(
        &self,
        callback: impl FnOnce(Option<Blob>) + 'static,
        _mime_type: &str,
        _quality: Option<f64>,
    ) -> Result<(), Error> {
        let blob = self.to_png()?.map(|bytes| Blob {
            bytes,
            mime_type: "image/png",
        });
        crate::task::spawn_local(async move { callback(blob) }).detach();
        Ok(())
    }
}

/// Standard base64 with padding (RFC 4648 §4).
fn base64(bytes: &[u8]) -> String {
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
