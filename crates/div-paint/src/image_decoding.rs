//! The pixels of raster pictures: decoded with the paint that needs them, or
//! asked for and decoded on another thread, and the frames of animated GIFs.
//!
//! A document that [decodes images later](Document::decodes_images_later)
//! leaves a large picture out of a paint until its pixels are there. What it
//! left out is in the [`PaintedImages`] of that paint, as [`DecodeRequest`]s
//! for any thread; [`keep`] puts their result in the paint thread's cache.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;

use div_dom::{Document, EncodedImageResource};
use div_style::ImageResourceId;
use skia_safe::codec::codec_animation::DisposalMethod;
use skia_safe::codec::{Codec, Options, Result as CodecResult};
use skia_safe::image::CachingHint;
use skia_safe::{AlphaType, ColorType, Data, Image, ImageInfo};

use crate::image_memory::PixelMemory;
use crate::image_resource::{
    cache_image, cached_image, decode_image_resource, encoded_image, make_mip, mip_size,
    DecodedForm, DecodedImageKey,
};

/// The pixels one paint decodes itself. Small pictures are there with their
/// page; what comes past this many pixels is left for later.
const PIXELS_WITH_A_PAINT: usize = 512 * 512;

/// The bytes of frames of an animated image decoded in one go. At least one
/// frame is decoded, whatever its size.
const FRAMES_IN_ONE_GO: usize = 8 * 1024 * 1024;

/// The most pictures remembered that could not be decoded: more than one page
/// shows, or it would decode them in every frame.
const MOST_FAILED: usize = 16 * 1024;

thread_local! {
    static PAINTED: RefCell<PaintedImages> = RefCell::default();
    static PIXELS_DECODED: Cell<usize> = const { Cell::new(0) };
    static AT_ONCE: Cell<bool> = const { Cell::new(false) };
    /// An SVG file is painted, whose pictures the page does not know.
    static IN_A_FILE: Cell<bool> = const { Cell::new(false) };
    /// What could not be decoded, so that it is not asked for again.
    static FAILED: RefCell<HashSet<DecodedImageKey>> = RefCell::default();
}

/// What the paints since the last [`take_painted`] found out about pictures.
#[derive(Default)]
pub struct PaintedImages {
    /// The pictures left out.
    pub wanted: Vec<DecodeRequest>,
    /// The GIFs that were painted.
    pub gifs: Vec<ImageResourceId>,
}

/// What to make of a picture's bytes.
#[derive(Clone)]
pub(crate) enum Wanted {
    /// The picture, and its mip for this size in device pixels.
    Picture { draw: Option<(i32, i32)> },
    /// The mip of this size of the decoded picture.
    Mip(Image, (i32, i32)),
    /// A frame of an animation, with what follows it. The other image is an
    /// earlier frame to start from.
    Frames(usize, Option<(usize, Image)>),
}

/// A picture to decode, on any thread.
pub struct DecodeRequest {
    sha256: String,
    mime_type: String,
    source: String,
    bytes: Vec<u8>,
    wanted: Wanted,
}

/// What [`DecodeRequest::decode`] made, for [`keep`].
pub struct DecodedPicture {
    sha256: String,
    /// What was asked for.
    form: DecodedForm,
    images: Vec<(DecodedForm, Image)>,
}

impl DecodedPicture {
    /// Whether what was asked for is there.
    pub fn is_decoded(&self) -> bool {
        self.images.iter().any(|(form, _)| *form == self.form)
    }
}

fn form_of_frame(frame: usize) -> DecodedForm {
    match frame {
        0 => DecodedForm::Intrinsic,
        frame => DecodedForm::Frame(frame),
    }
}

impl DecodeRequest {
    fn new(resource: &EncodedImageResource, wanted: Wanted) -> Self {
        Self {
            sha256: resource.sha256.clone(),
            mime_type: resource.mime_type.clone(),
            source: resource.source.clone(),
            bytes: match wanted {
                Wanted::Mip(..) => Vec::new(),
                _ => resource.bytes.clone(),
            },
            wanted,
        }
    }

    fn form(&self) -> DecodedForm {
        match &self.wanted {
            Wanted::Picture { .. } => DecodedForm::Intrinsic,
            Wanted::Mip(_, (width, height)) => DecodedForm::Mip(*width, *height),
            Wanted::Frames(frame, _) => form_of_frame(*frame),
        }
    }

    /// The same for two requests for the same pixels.
    pub fn name(&self) -> String {
        format!("{} {:?}", self.sha256, self.form())
    }

    /// Decode the pixels.
    pub fn decode(self) -> DecodedPicture {
        crate::initialize_skia();
        let form = self.form();
        let mut images = Vec::new();
        match self.wanted {
            Wanted::Picture { draw } => {
                let image = encoded_image(&self.mime_type, &self.source, &self.bytes)
                    .ok()
                    .and_then(|image| image.make_raster_image(None, CachingHint::Disallow));
                if let Some(image) = image {
                    let mip = draw
                        .filter(|_| self.mime_type != "image/gif")
                        .and_then(|draw| mip_size((image.width(), image.height()), draw));
                    if let Some((width, height)) = mip {
                        if let Ok(mip) = make_mip(&image, (width, height)) {
                            images.push((DecodedForm::Mip(width, height), mip));
                        }
                    }
                    images.push((DecodedForm::Intrinsic, image));
                }
            }
            Wanted::Mip(image, (width, height)) => {
                if let Ok(mip) = make_mip(&image, (width, height)) {
                    images.push((form, mip));
                }
            }
            Wanted::Frames(first, base) => {
                let frames = decode_frames(&self.bytes, first, base);
                images.extend((first..).map(form_of_frame).zip(frames));
            }
        }
        DecodedPicture {
            sha256: self.sha256,
            form,
            images,
        }
    }
}

/// Start counting the pixels one paint decodes.
pub(crate) fn begin_paint() {
    PIXELS_DECODED.set(0);
}

/// What the paints since the last call found out.
pub fn take_painted() -> PaintedImages {
    PAINTED.take()
}

/// Keep decoded pixels for this thread's paints.
pub fn keep(decoded: DecodedPicture) {
    let key = |form| DecodedImageKey {
        sha256: decoded.sha256.clone(),
        form,
    };
    if !decoded.is_decoded() {
        FAILED.with_borrow_mut(|failed| {
            // Past the limit they are asked for once more.
            if failed.len() >= MOST_FAILED {
                failed.clear();
            }
            failed.insert(key(decoded.form));
        });
    }
    for (form, image) in &decoded.images {
        cache_image(key(*form), image);
    }
}

/// Whether a paint leaves pixels of `resource` out. They are asked for,
/// unless they are known not to decode.
pub(crate) fn leave_for_later(
    doc: &Document,
    resource: &EncodedImageResource,
    (width, height): (i32, i32),
    wanted: Wanted,
) -> bool {
    if !doc.decodes_images_later() || AT_ONCE.get() {
        return false;
    }
    let pixels = width.max(0) as usize * height.max(0) as usize;
    let decoded = PIXELS_DECODED.get().saturating_add(pixels);
    if decoded <= PIXELS_WITH_A_PAINT {
        PIXELS_DECODED.set(decoded);
        return false;
    }
    want(DecodeRequest::new(resource, wanted));
    true
}

fn want(request: DecodeRequest) {
    let key = DecodedImageKey {
        sha256: request.sha256.clone(),
        form: request.form(),
    };
    if FAILED.with_borrow(|failed| failed.contains(&key)) {
        return;
    }
    PAINTED.with_borrow_mut(|painted| {
        let known = painted
            .wanted
            .iter()
            .any(|other| other.sha256 == request.sha256 && other.form() == request.form());
        if !known {
            painted.wanted.push(request);
        }
    });
}

/// The picture for a paint, decoded with it even if it is large when
/// `at_once` is set.
pub(crate) fn decode_for_element(
    doc: &Document,
    id: ImageResourceId,
    at_once: bool,
) -> Result<Image, String> {
    AT_ONCE.set(at_once);
    let image = decode_image_resource(doc, id);
    AT_ONCE.set(false);
    image
}

/// The picture this paint left out will be drawn at `size` device pixels.
pub(crate) fn expect_draw_size(doc: &Document, id: ImageResourceId, size: (i32, i32)) {
    let Some(resource) = doc.image_resource(id) else {
        return;
    };
    PAINTED.with_borrow_mut(|painted| {
        for request in &mut painted.wanted {
            if let Wanted::Picture { draw } = &mut request.wanted {
                if request.sha256 == resource.sha256 {
                    // The largest of several places decides.
                    let area = |(width, height): (i32, i32)| i64::from(width) * i64::from(height);
                    *draw = Some(draw.map_or(size, |other| {
                        std::cmp::max_by_key(other, size, |size| area(*size))
                    }));
                }
            }
        }
    });
}

/// The pixels of a registered picture as a request, or none when they are
/// there, when a paint can decode them itself, and for a vector image.
pub fn request_picture(doc: &Document, id: ImageResourceId) -> Option<DecodeRequest> {
    let resource = doc.image_resource(id)?;
    let raster = matches!(
        resource.mime_type.as_str(),
        "image/png" | "image/jpeg" | "image/gif"
    );
    let key = DecodedImageKey::new(resource, DecodedForm::Intrinsic);
    if !raster || !doc.decodes_images_later() || cached_image(&key).is_some() {
        return None;
    }
    Some(DecodeRequest::new(resource, Wanted::Picture { draw: None }))
}

/// Paint the content of an SVG file.
pub(crate) fn in_a_file(paint: impl FnOnce()) {
    let outer = IN_A_FILE.replace(true);
    paint();
    IN_A_FILE.set(outer);
}

/// A GIF was painted.
pub(crate) fn note_painted(doc: &Document, id: ImageResourceId) {
    if IN_A_FILE.get() {
        return;
    }
    let id = doc.registered_image(id);
    PAINTED.with_borrow_mut(|painted| {
        if !painted.gifs.contains(&id) {
            painted.gifs.push(id);
        }
    });
}

/// Frame `frame` of an animated image for a paint. While it is decoded in the
/// background, it is the nearest earlier one that is there.
pub(crate) fn frame_for_paint(
    doc: &Document,
    resource: &EncodedImageResource,
    frame: usize,
) -> Result<Image, String> {
    let cached = |frame| cached_image(&DecodedImageKey::new(resource, form_of_frame(frame)));
    if let Some(image) = cached(frame) {
        return Ok(image);
    }
    let earlier = (0..frame)
        .rev()
        .find_map(|frame| cached(frame).map(|image| (frame, image)));
    let size = encoded_image(&resource.mime_type, &resource.source, &resource.bytes)?.dimensions();
    let wanted = Wanted::Frames(frame, earlier.clone());
    if leave_for_later(doc, resource, (size.width, size.height), wanted.clone()) {
        return earlier
            .map(|(_, image)| image)
            .ok_or_else(|| format!("{} is being decoded", resource.source));
    }
    keep(DecodeRequest::new(resource, wanted).decode());
    cached(frame)
        .or(earlier.map(|(_, image)| image))
        .ok_or_else(|| format!("failed to decode frame {frame} of {}", resource.source))
}

/// Frame `frame` of an animated image as a request, when a document that
/// decodes images later does not have it: it will be shown soon.
pub fn request_frame(doc: &Document, id: ImageResourceId, frame: usize) -> Option<DecodeRequest> {
    let resource = doc.image_resource(id)?;
    let key = |frame| DecodedImageKey::new(resource, form_of_frame(frame));
    if !doc.decodes_images_later()
        || cached_image(&key(frame)).is_some()
        || FAILED.with_borrow(|failed| failed.contains(&key(frame)))
    {
        return None;
    }
    let before = frame.checked_sub(1);
    let base = before.and_then(|before| Some((before, cached_image(&key(before))?)));
    Some(DecodeRequest::new(resource, Wanted::Frames(frame, base)))
}

/// How an animated image plays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageAnimation {
    /// How long each frame is shown, in milliseconds.
    pub durations: Vec<u32>,
    /// How often it plays. `None` is for ever.
    pub plays: Option<u32>,
}

/// How a GIF plays, or none for a still one.
///
/// A frame with a delay of 10 ms or less is shown for 100 ms, and a file
/// that asks for `n` repetitions plays `n + 1` times: the `delays` and
/// `plays` of `animated-image-v1/chromium-linux.json`.
pub fn read_animation(bytes: &[u8]) -> Option<ImageAnimation> {
    let mut codec = Codec::from_data(Data::new_copy(bytes))?;
    let count = codec.get_frame_count();
    if count < 2 {
        return None;
    }
    let durations = (0..count)
        .map(|frame| {
            let info = codec.get_frame_info(frame)?;
            let duration = u32::try_from(info.duration).unwrap_or(0);
            Some(if duration <= 10 { 100 } else { duration })
        })
        .collect::<Option<_>>()?;
    let repeats = codec.get_repetition_count();
    Some(ImageAnimation {
        durations,
        plays: repeats.map(|repeats| u32::try_from(repeats).unwrap_or(u32::MAX).saturating_add(1)),
    })
}

/// Frame `first` of an animated image and those after it, each as the whole
/// picture it leaves on the screen. `base` is an earlier frame.
fn decode_frames(bytes: &[u8], first: usize, base: Option<(usize, Image)>) -> Vec<Image> {
    let Some(mut codec) = Codec::from_data(Data::new_copy(bytes)) else {
        return Vec::new();
    };
    let info = codec.info();
    let info = ImageInfo::new(
        info.dimensions(),
        ColorType::N32,
        AlphaType::Premul,
        info.color_space(),
    );
    let (row_bytes, size) = (info.min_row_bytes(), info.compute_min_byte_size());
    let count = codec.get_frame_count();
    let copy = |image: &Image| PixelMemory::read(image, &info, CachingHint::Disallow).ok();
    // The latest frame that others can be drawn over.
    let mut below: Option<(usize, Image)> = base.and_then(|(frame, image)| {
        let kept = codec.get_frame_info(frame)?.disposal_method != DisposalMethod::RestorePrevious;
        kept.then_some((frame, copy(&image)?.into_image()?))
    });
    let (mut images, mut bytes) = (Vec::new(), 0);
    for frame in first..count {
        if !images.is_empty() && bytes + size > FRAMES_IN_ONE_GO {
            break;
        }
        let Some(about) = codec.get_frame_info(frame) else {
            break;
        };
        let usable = below.as_ref().filter(|(below, _)| {
            *below < frame && i32::try_from(*below).is_ok_and(|below| below >= about.required_frame)
        });
        // Without a prior frame Skia decodes those this one is drawn over.
        let prior = usable
            .filter(|_| about.required_frame >= 0)
            .and_then(|(below, image)| Some((*below, copy(image)?)));
        let (prior, mut pixels) = match prior {
            Some((frame, pixels)) => (Some(frame), pixels),
            None => match PixelMemory::new(&info) {
                Ok(pixels) => (None, pixels),
                Err(_) => break,
            },
        };
        let options = Options {
            frame_index: frame,
            prior_frame: prior,
            ..Options::default()
        };
        let result =
            codec.get_pixels_with_options(&info, pixels.bytes(), row_bytes, Some(&options));
        if !matches!(
            result,
            CodecResult::Success | CodecResult::IncompleteInput | CodecResult::ErrorInInput
        ) {
            break;
        }
        let Some(image) = pixels.into_image() else {
            break;
        };
        images.push(image.clone());
        bytes += size;
        if about.disposal_method != DisposalMethod::RestorePrevious {
            below = Some((frame, image));
        }
    }
    images
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// An animated GIF of this size whose two frames are one pixel each, the
    /// second one below and to the right of the first.
    pub(crate) fn gif_with_two_frames(width: u16, height: u16) -> Vec<u8> {
        let mut file = b"GIF89a".to_vec();
        file.extend(width.to_le_bytes());
        file.extend(height.to_le_bytes());
        // A table of two colours, red and blue.
        file.extend([0x80, 0, 0, 255, 0, 0, 0, 0, 255]);
        for (at, colour) in [(0, 0x44), (1, 0x4c)] {
            // Shown for 50 ms and left there.
            file.extend([0x21, 0xf9, 4, 4, 5, 0, 0, 0]);
            file.extend([0x2c, at, 0, at, 0, 1, 0, 1, 0, 0]);
            // Clear, the colour, end: codes of three bits.
            file.extend([2, 2, colour, 1, 0]);
        }
        file.push(0x3b);
        file
    }

    #[test]
    fn a_frame_is_drawn_over_the_one_before_it() {
        let file = gif_with_two_frames(2, 2);
        let pixels = |image: &Image| {
            let info = ImageInfo::new((2, 2), ColorType::RGBA8888, AlphaType::Unpremul, None);
            let mut pixels = [0_u8; 16];
            assert!(image.read_pixels(&info, &mut pixels, 8, (0, 0), CachingHint::Disallow));
            pixels
        };
        let (red, blue, none) = ([255, 0, 0, 255], [0, 0, 255, 255], [0; 4]);
        let frames = decode_frames(&file, 0, None);
        assert_eq!(frames.len(), 2);
        assert_eq!(pixels(&frames[0]), *[red, none, none, none].as_flattened());
        assert_eq!(pixels(&frames[1]), *[red, none, none, blue].as_flattened());
        let base = Some((0, frames[0].clone()));
        for base in [None, base] {
            let second = decode_frames(&file, 1, base);
            assert_eq!(second.len(), 1);
            assert_eq!(pixels(&second[0]), pixels(&frames[1]));
        }
    }

    #[test]
    fn pictures_that_do_not_decode_are_remembered_up_to_a_limit() {
        for number in 0..MOST_FAILED + 10 {
            keep(DecodedPicture {
                sha256: number.to_string(),
                form: DecodedForm::Intrinsic,
                images: Vec::new(),
            });
            let last = DecodedImageKey {
                sha256: number.to_string(),
                form: DecodedForm::Intrinsic,
            };
            assert!(FAILED.with_borrow(|failed| failed.contains(&last)));
        }
        assert!(FAILED.with_borrow(|failed| failed.len() <= MOST_FAILED));
    }

    #[test]
    fn tiny_pictures_do_not_fill_the_cache_with_entries() {
        let file = gif_with_two_frames(1, 1);
        let image = decode_frames(&file, 0, None).swap_remove(0);
        for number in 0..140_000 {
            let key = DecodedImageKey {
                sha256: number.to_string(),
                form: DecodedForm::Intrinsic,
            };
            // What the last paints used stays, whatever it takes.
            if number % 1_000 == 0 {
                crate::image_resource::begin_paint();
            }
            cache_image(key, &image);
        }
        // Of 128 MB, each takes a kilobyte and its pixels.
        let (pictures, _) = crate::image_resource::decoded_image_cache_entries();
        assert!((100_000..128 * 1024).contains(&pictures), "{pictures}");
    }

    #[test]
    fn a_file_that_claims_a_huge_size_has_no_frames() {
        let file = gif_with_two_frames(65535, 65535);
        assert!(read_animation(&file).is_some());
        for frame in [0, 1] {
            assert_eq!(decode_frames(&file, frame, None).len(), 0);
        }
        assert!(encoded_image("image/gif", "large.gif", &file)
            .unwrap_err()
            .contains("too large"));
    }
}
