//! Animated images: which frame each shows, and when the next one is due
//! (HTML Standard, "Images": an animated image plays from when it is first
//! shown, and every place that shows it is in step).
//!
//! What the pinned Chromium does with the time of an image that is hidden,
//! shown again or named again is in the `timelines` of
//! `tests/fidelity/fixtures/animated-image-v1/chromium-linux.json`.

use std::collections::{HashMap, HashSet};

use div_dom::ReplacedResourceKind;
use div_paint::image_decoding::{self, DecodeRequest, DecodedPicture, ImageAnimation};
use div_style::ImageResourceId;

use crate::{Engine, EngineError, InvalidationClass, NodeHandle};

mod preview;

#[derive(Default)]
pub(crate) struct ImagePlayback {
    /// The GIFs that were painted, by the number of their resource. A still
    /// one has no animation.
    known: HashMap<u32, Option<Playing>>,
    /// Those in the last paint.
    shown: Vec<u32>,
    wanted: Vec<DecodeRequest>,
    /// The names of the requests that were handed out.
    decoding: HashSet<String>,
}

struct Playing {
    animation: ImageAnimation,
    /// The document time of its first frame.
    began: f64,
}

impl Playing {
    /// The frame at `time`, and when the one after it is due.
    fn at(&self, time: f64) -> (usize, Option<f64>) {
        let durations = &self.animation.durations;
        let last = durations.len() - 1;
        let length: f64 = durations.iter().copied().map(f64::from).sum();
        let elapsed = (time - self.began).max(0.0);
        let plays = (elapsed / length).floor();
        if self
            .animation
            .plays
            .is_some_and(|count| plays >= f64::from(count))
        {
            return (last, None);
        }
        let into = elapsed - plays * length;
        let mut end = 0.0;
        for (frame, duration) in durations.iter().enumerate() {
            end += f64::from(*duration);
            if into < end || frame == last {
                let last_play = self
                    .animation
                    .plays
                    .is_some_and(|count| plays + 1.0 >= f64::from(count));
                let next = self.began + plays * length + end;
                return (frame, (frame < last || !last_play).then_some(next));
            }
        }
        (last, None)
    }
}

impl ImagePlayback {
    /// How many entries it holds, for tests that look for leaks.
    pub(crate) fn retained(&self) -> usize {
        self.known.len() + self.shown.len() + self.wanted.len() + self.decoding.len()
    }
}

impl Engine {
    /// Leave large pictures out of a frame until their pixels are decoded:
    /// [`Engine::take_image_decodes`] says which, and a host decodes them on
    /// another thread and gives them to [`Engine::keep_decoded_image`]. Off
    /// at first: every frame is complete.
    pub fn set_decodes_images_later(&mut self, later: bool) {
        if self.document.decodes_images_later() != later {
            self.document.set_decodes_images_later(later);
            self.mark_dirty(InvalidationClass::Paint);
        }
    }

    /// The pictures the frames since the last call left out, and the frames
    /// of animations that come next.
    pub fn take_image_decodes(&mut self) -> Vec<DecodeRequest> {
        std::mem::take(&mut self.image_playback.wanted)
    }

    /// Show a picture that was decoded.
    pub fn keep_decoded_image(&mut self, name: &str, decoded: DecodedPicture) {
        image_decoding::keep(decoded);
        self.image_playback.decoding.remove(name);
        self.mark_dirty(InvalidationClass::Paint);
    }

    /// The pixels of the picture `handle` shows, if a frame would leave them
    /// out now.
    pub fn request_image_decode(
        &self,
        handle: NodeHandle,
    ) -> Result<Option<DecodeRequest>, EngineError> {
        let node = self.resolve(handle)?;
        Ok(match self.document.node(node).replaced {
            Some(content) => match content.resource {
                ReplacedResourceKind::Image(id) => {
                    image_decoding::request_picture(&self.document, id)
                }
                _ => None,
            },
            None => None,
        })
    }

    /// The document time in milliseconds when an animated image on the page
    /// shows its next frame.
    pub fn next_image_frame(&self) -> Option<f64> {
        let playback = &self.image_playback;
        let next = playback.shown.iter().filter_map(|id| {
            let playing = playback.known.get(id)?.as_ref()?;
            playing.at(self.animation_time_ms).1
        });
        next.min_by(f64::total_cmp)
    }

    /// Let every animated image show the frame of the document's time.
    pub(crate) fn advance_image_playback(&mut self) {
        let mut changed = false;
        for (id, playing) in &self.image_playback.known {
            let Some(playing) = playing else {
                continue;
            };
            let resource = ImageResourceId::new(*id);
            let frame = playing.at(self.animation_time_ms).0;
            if self.document.image_frame(resource) != frame {
                self.document.set_image_frame(resource, frame);
                changed |= self.image_playback.shown.contains(id);
            }
        }
        if changed {
            self.mark_dirty(InvalidationClass::Paint);
        }
    }

    /// Take what a recording found out: start the animations it showed first
    /// and ask for the pixels it left out.
    pub(crate) fn note_painted_images(&mut self) {
        let painted = image_decoding::take_painted();
        let playback = &mut self.image_playback;
        let mut shown: Vec<u32> = painted.gifs.iter().map(|id| id.0).collect();
        if self.recording_reuse.mode() != div_paint::RecordingReuseMode::Off {
            // A reused part of the last recording was not painted again.
            shown.extend(
                playback
                    .shown
                    .iter()
                    .filter(|id| !painted.gifs.iter().any(|new| new.0 == **id)),
            );
        }
        playback.known.retain(|id, _| {
            self.document
                .image_resource(ImageResourceId::new(*id))
                .is_some()
        });
        shown.retain(|id| {
            let resource = self.document.image_resource(ImageResourceId::new(*id));
            let Some(resource) = resource else {
                return false;
            };
            playback
                .known
                .entry(*id)
                .or_insert_with(|| {
                    let animation = image_decoding::read_animation(&resource.bytes)?;
                    Some(Playing {
                        animation,
                        began: self.animation_time_ms,
                    })
                })
                .is_some()
        });
        let mut wanted = painted.wanted;
        for id in &shown {
            let Some(Some(playing)) = playback.known.get(id) else {
                continue;
            };
            let (frame, next) = playing.at(self.animation_time_ms);
            if next.is_some() {
                let next = (frame + 1) % playing.animation.durations.len();
                wanted.extend(image_decoding::request_frame(
                    &self.document,
                    ImageResourceId::new(*id),
                    next,
                ));
            }
        }
        playback.shown = shown;
        for request in wanted {
            if playback.decoding.insert(request.name()) {
                playback.wanted.push(request);
            }
        }
    }

    /// The image `id` is named again by `handle`: it plays from its start,
    /// unless another place shows it too.
    pub(crate) fn restart_image(&mut self, handle: NodeHandle, id: ImageResourceId) {
        let alone = self
            .resolve(handle)
            .is_ok_and(|node| self.document.alone_shows_image(node, id));
        if alone && self.image_playback.known.remove(&id.0).is_some() {
            self.document.set_image_frame(id, 0);
            self.mark_dirty(InvalidationClass::Paint);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playing(durations: &[u32], plays: Option<u32>) -> Playing {
        Playing {
            animation: ImageAnimation {
                durations: durations.to_vec(),
                plays,
            },
            began: 50.0,
        }
    }

    #[test]
    fn a_frame_lasts_until_the_next_is_due() {
        let forever = playing(&[100, 200], None);
        assert_eq!(forever.at(0.0), (0, Some(150.0)));
        assert_eq!(forever.at(149.9), (0, Some(150.0)));
        assert_eq!(forever.at(150.0), (1, Some(350.0)));
        assert_eq!(forever.at(350.0), (0, Some(450.0)));
        assert_eq!(forever.at(3350.0 + 120.0), (1, Some(3650.0)));
    }

    #[test]
    fn the_last_frame_of_the_last_play_stays() {
        let twice = playing(&[100, 200], Some(2));
        assert_eq!(twice.at(150.0), (1, Some(350.0)));
        assert_eq!(twice.at(350.0), (0, Some(450.0)));
        assert_eq!(twice.at(450.0), (1, None));
        assert_eq!(twice.at(9000.0), (1, None));
    }
}
