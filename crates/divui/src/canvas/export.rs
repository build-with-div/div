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
            .with_engine_mut(|engine| engine.canvas_image_source(self.element.handle))?;
        Ok(image.and_then(|image| image.encode_png()))
    }

    /// `toDataURL(type)`: `data:image/png;base64,...`, or `data:,` for a
    /// canvas with no pixels. Every type encodes PNG for now; Chromium also
    /// encodes `image/jpeg` and `image/webp` (named gap).
    pub fn to_data_url(&self, _mime_type: &str) -> Result<String, Error> {
        Ok(match self.to_png()? {
            Some(png) => format!("data:image/png;base64,{}", base64(&png)),
            None => "data:,".to_owned(),
        })
    }
}

#[cfg(feature = "async")]
impl HtmlCanvasElement {
    /// `toBlob(callback, type)`: the bitmap is encoded now, as it is at this
    /// call, and `callback` gets the Blob's bytes (`image/png`) in a later
    /// task; `None` for a canvas with no pixels. Every type encodes PNG for
    /// now (named gap, as for [`Self::to_data_url`]).
    pub fn to_blob(
        &self,
        callback: impl FnOnce(Option<Vec<u8>>) + 'static,
        _mime_type: &str,
    ) -> Result<(), Error> {
        let png = self.to_png()?;
        crate::task::spawn_local(async move { callback(png) }).detach();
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
