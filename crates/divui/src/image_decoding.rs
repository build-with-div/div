//! Decoding large pictures on other threads, and the time of the frames of
//! animated images.

use crate::style::Error;
use crate::Document;

impl Document {
    /// Whether a large picture is left out of a frame until it is decoded on
    /// another thread, and then painted with the next one.
    ///
    /// A window's document does this, so that a photo does not stop the
    /// window. A headless document paints complete frames unless you turn it
    /// on. Small pictures are always painted with their frame, and so is an
    /// `img` with `decoding="sync"`. [`Element::decode`](crate::Element::decode)
    /// waits for the pixels of a picture before you show it.
    #[cfg(feature = "async")]
    pub fn set_background_image_decoding(&self, on: bool) -> Result<(), Error> {
        self.with_engine_mut(|engine| {
            engine.set_decodes_images_later(on);
            Ok(())
        })
    }

    /// Decode what the last frames left out, on other threads.
    #[cfg(feature = "async")]
    pub(crate) fn start_image_decodes(&self) -> Result<(), Error> {
        for request in self.with_engine_mut(|engine| Ok(engine.take_image_decodes()))? {
            self.decode_image_later(request, |_| ());
        }
        Ok(())
    }

    /// Decode a picture on another thread, show it, and tell `done` whether
    /// it has pixels.
    #[cfg(feature = "async")]
    pub(crate) fn decode_image_later(
        &self,
        request: div_engine::DecodeRequest,
        done: impl FnOnce(bool) + 'static,
    ) {
        let document = std::rc::Rc::downgrade(&self.inner);
        crate::task::spawn_local_unscoped(async move {
            let name = request.name();
            let decoded = crate::task::spawn_blocking(move || request.decode()).await;
            let is_decoded = decoded.is_decoded();
            if let Some(inner) = document.upgrade() {
                let document = Document { inner };
                let kept = document.with_engine_mut(|engine| {
                    engine.keep_decoded_image(&name, decoded);
                    Ok(())
                });
                if let Err(error) = kept {
                    document.report_error(&error.to_string());
                }
            }
            done(is_decoded);
        })
        .detach();
    }

    /// The document time in milliseconds at which an animated image on the
    /// page shows its next frame, or `None` when none moves. A host that
    /// drives [`Document::begin_frame`] itself needs a frame then.
    pub fn next_image_frame(&self) -> Result<Option<f64>, Error> {
        self.with_engine(|engine| engine.next_image_frame())
    }
}

/// When a window has to draw the next frame of an animated image.
#[cfg(any(
    all(feature = "linux", target_os = "linux"),
    all(feature = "windows", target_os = "windows")
))]
mod clock {
    use crate::Document;
    use std::time::{Duration, Instant};

    impl Document {
        /// A frame for the document time `time_ms` is drawn now.
        pub(crate) fn note_frame_time(&self, time_ms: f64) {
            let images = &self.inner.image_elements;
            images.drawn.set(Some((Instant::now(), time_ms)));
        }

        fn next_image_frame_at(&self) -> Option<Instant> {
            let (drawn, time_ms) = self.inner.image_elements.drawn.get()?;
            let next = self.next_image_frame().ok().flatten()?;
            Some(drawn + Duration::from_secs_f64(((next - time_ms) / 1000.0).max(0.0)))
        }

        pub(crate) fn image_frame_is_due(&self) -> bool {
            self.next_image_frame_at()
                .is_some_and(|next| next <= Instant::now())
        }

        /// When to look at [`Self::image_frame_is_due`] again. A window that
        /// is not drawn, a minimized one, does not look all the time.
        pub(crate) fn image_frame_wakeup(&self) -> Option<Instant> {
            let soon = Instant::now() + Duration::from_millis(16);
            self.next_image_frame_at().map(|next| {
                if next <= Instant::now() {
                    soon
                } else {
                    next
                }
            })
        }
    }
}
