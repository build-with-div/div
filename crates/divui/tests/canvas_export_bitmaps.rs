//! Canvas export (`toDataURL`, `toBlob`, `convertToBlob`), `ImageBitmap` and
//! `OffscreenCanvas`, against pinned Chromium 147 on Linux
//! (`tests/fidelity/fixtures/canvas-export-v1`, written by
//! `tools/canvas/capture_canvas_export.py`). Every comparison is exact.

use div::canvas::{
    CanvasImage, CanvasStyleValue, ImageBitmap, ImageBitmapOptions, ImageBitmapSource, ImageData,
    ImageOrientation, OffscreenCanvas, PremultiplyAlpha, ResizeQuality,
};
use div::prelude::*;
use div::{CanvasRenderingContext2dSettings, DomException, HtmlCanvasElement};
use serde_json::Value;

const ORACLE: &str =
    include_str!("../../../tests/fidelity/fixtures/canvas-export-v1/chromium-linux.json");

const W: u32 = 40;
const H: u32 = 30;

fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn base64_decode(text: &str) -> Vec<u8> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => panic!("not base64: {c}"),
    };
    let bytes: Vec<u8> = text.bytes().filter(|&c| c != b'=').collect();
    let mut out = Vec::new();
    for chunk in bytes.chunks(4) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, &c)| n | u32::from(value(c)) << (18 - 6 * i));
        out.extend_from_slice(&n.to_be_bytes()[1..chunk.len()]);
    }
    out
}

/// The capture's pixels: `alpha` "opaque" or "alpha".
fn pixels(opaque: bool) -> ImageData {
    let mut data = Vec::with_capacity((W * H * 4) as usize);
    for y in 0..H {
        for x in 0..W {
            data.extend_from_slice(&[
                (x * 6) as u8,
                (y * 8) as u8,
                (x * y) as u8,
                if opaque { 255 } else { (x * 9).min(255) as u8 },
            ]);
        }
    }
    ImageData::from_data(data, W, Some(H)).unwrap()
}

fn settings(alpha: bool) -> CanvasRenderingContext2dSettings {
    CanvasRenderingContext2dSettings {
        alpha,
        ..Default::default()
    }
}

/// The capture's `scene(kind)`: "opaque", "alpha" or "alpha-false".
fn scene(document: &Document, kind: &str) -> HtmlCanvasElement {
    let canvas = HtmlCanvasElement::create(document).unwrap();
    canvas.set_width(W).unwrap();
    canvas.set_height(H).unwrap();
    let context = canvas
        .get_context_2d(settings(kind != "alpha-false"))
        .unwrap()
        .unwrap();
    context.put_image_data(&pixels(kind == "opaque"), 0, 0);
    canvas
}

/// The capture's `read(source)`: the source drawn at its size on a new
/// canvas, read back.
fn read<'a>(
    document: &Document,
    source: impl Into<div::canvas::CanvasImageSource<'a>>,
    width: u32,
    height: u32,
) -> Value {
    let canvas = HtmlCanvasElement::create(document).unwrap();
    canvas.set_width(width).unwrap();
    canvas.set_height(height).unwrap();
    let context = canvas.get_context_2d(settings(true)).unwrap().unwrap();
    context.draw_image(source, 0.0, 0.0).unwrap();
    let data = context
        .get_image_data(0, 0, width as i32, height as i32)
        .unwrap();
    serde_json::json!({"width": width, "height": height, "rgba": hex(data.data())})
}

fn read_bitmap(document: &Document, bitmap: &ImageBitmap) -> Value {
    read(document, bitmap, bitmap.width(), bitmap.height())
}

fn thrown(error: DomException) -> Value {
    serde_json::json!({"throws": error.name()})
}

/// The capture's `quality` as Rust passes it: a missing one or a string
/// (not a number) is `None`.
fn quality(entry: &Value) -> Option<f64> {
    match entry.get("quality") {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) if s == "NaN" => Some(f64::NAN),
        _ => None,
    }
}

/// What a JPEG data URL holds.
fn data_url_bytes(url: &str) -> Vec<u8> {
    base64_decode(&url[url.find(',').unwrap() + 1..])
}

#[test]
fn to_data_url_and_to_blob_match_chromium_files() {
    let oracle = oracle();
    let document = Document::new(100, 100).unwrap();
    let mut compared = 0;
    let mut webp = 0;
    let mut url_gap = 0;
    for entry in oracle["urls"].as_array().unwrap() {
        let kind = entry["scene"].as_str().unwrap();
        let mime = entry["type"].as_str().unwrap();
        let quality = quality(entry);
        let canvas = scene(&document, kind);
        let url = canvas.to_data_url(mime, quality).unwrap();
        let blob = canvas.encode(mime, quality).unwrap().unwrap();
        let chrome_url = entry["url"].as_str().unwrap();
        let what = format!("{kind} {mime:?} {quality:?}");
        assert_eq!(url, blob.to_data_url(), "{what}: toBlob is toDataURL");
        if entry["blobType"] == "image/webp" {
            // Named gap: Chromium encodes WebP; Div's Skia has no WebP
            // encoder, so it gives a PNG.
            assert!(chrome_url.starts_with("data:image/webp;base64,"), "{what}");
            assert_eq!(blob.mime_type(), "image/png", "{what}");
            webp += 1;
            continue;
        }
        assert_eq!(blob.mime_type(), entry["blobType"], "{what}");
        if entry["blobIsUrl"] == false {
            // Chromium's toBlob file differs from its toDataURL file here;
            // Div's (one file for both) is compared with toBlob's. The
            // toDataURL side is the named gap pinned below.
            match entry["blob"].as_str() {
                Some(bytes) => {
                    assert_eq!(hex(blob.bytes()), bytes, "{what}: JPEG bytes");
                    compared += 1;
                }
                None => {
                    let decoded = CanvasImage::decode(blob.bytes()).unwrap();
                    assert_eq!(
                        read(&document, &decoded, W, H)["rgba"],
                        entry["blobPixels"],
                        "{what}: PNG pixels"
                    );
                }
            }
            url_gap += 1;
            continue;
        }
        if chrome_url.starts_with("data:image/png") {
            // The capture keeps a PNG's type only: PNG bytes are a named gap
            // (compression and chunks differ, pixels are covered elsewhere).
            assert!(url.starts_with("data:image/png;base64,"), "{what}");
            continue;
        }
        assert_eq!(url, chrome_url, "{what}: JPEG bytes");
        compared += 1;
    }
    assert_eq!(compared, 3 * 17, "every JPEG case was compared");
    assert_eq!(webp, 3 * 7);
    assert_eq!(url_gap, 16 + 11);
}

/// Named gap, measured: for an `alpha: false` canvas given translucent
/// pixels by `putImageData`, Chromium's `toDataURL` file keeps their alpha
/// (870 of 1200 pixels of the PNG are translucent) and differs from its
/// `toBlob` file. Div writes Chromium's `toBlob` file for both.
#[test]
fn an_opaque_canvas_with_translucent_put_pixels_is_a_named_gap() {
    let oracle = oracle();
    let document = Document::new(100, 100).unwrap();
    let canvas = scene(&document, "alpha-false");
    let entry = oracle["urls"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| {
            e["scene"] == "alpha-false" && e["type"] == "image/jpeg" && e.get("quality").is_none()
        })
        .unwrap();
    assert_eq!(entry["blobIsUrl"], false);
    let ours = canvas.encode("image/jpeg", None).unwrap().unwrap();
    let url = data_url_bytes(entry["url"].as_str().unwrap());
    let blob = unhex(entry["blob"].as_str().unwrap());
    assert_eq!(
        ours.bytes(),
        &blob[..],
        "Div's file is Chromium's toBlob file"
    );
    assert_ne!(ours.bytes(), &url[..]);
    assert_eq!(
        canvas.to_data_url("image/jpeg", None).unwrap(),
        ours.to_data_url()
    );
}

#[test]
fn edge_cases_of_export_match_chromium() {
    let oracle = oracle();
    let document = Document::new(100, 100).unwrap();
    let empty = HtmlCanvasElement::create(&document).unwrap();
    empty.set_width(0).unwrap();
    assert_eq!(
        empty.to_data_url("image/jpeg", None).unwrap(),
        oracle["edges"]["zero"]
    );
    assert!(oracle["edges"]["zeroBlob"].is_null());
    assert!(empty.encode("image/png", None).unwrap().is_none());
    let blank = HtmlCanvasElement::create(&document).unwrap();
    blank.set_width(5).unwrap();
    blank.set_height(4).unwrap();
    assert_eq!(
        blank.to_data_url("image/jpeg", None).unwrap(),
        oracle["edges"]["noContextJpeg"]
    );
}

fn options(json: &Value) -> Result<ImageBitmapOptions, DomException> {
    let mut options = ImageBitmapOptions::default();
    let keyword = |name: &str| json.get(name).map(|v| v.as_str().unwrap());
    if let Some(value) = keyword("imageOrientation") {
        options.image_orientation = ImageOrientation::parse(value).ok_or(DomException::TYPE)?;
    }
    if let Some(value) = keyword("premultiplyAlpha") {
        options.premultiply_alpha = PremultiplyAlpha::parse(value).ok_or(DomException::TYPE)?;
    }
    if let Some(value) = keyword("resizeQuality") {
        options.resize_quality = ResizeQuality::parse(value).ok_or(DomException::TYPE)?;
    }
    options.resize_width = json.get("resizeWidth").map(|v| v.as_u64().unwrap() as u32);
    options.resize_height = json.get("resizeHeight").map(|v| v.as_u64().unwrap() as u32);
    Ok(options)
}

#[test]
fn image_bitmaps_match_chromium() {
    let oracle = oracle();
    let document = Document::new(100, 100).unwrap();
    let alpha = scene(&document, "alpha");
    let opaque = scene(&document, "opaque");
    let data = pixels(false);
    let file = unhex(oracle["file"].as_str().unwrap());
    let mut failures = Vec::new();
    let mut gaps = Vec::new();
    let entries = oracle["bitmaps"].as_array().unwrap();
    for entry in entries {
        let source: ImageBitmapSource<'_> = match entry["source"].as_str().unwrap() {
            "alpha" => (&alpha).into(),
            "opaque" => (&opaque).into(),
            "imageData" => (&data).into(),
            "file" => file.as_slice().into(),
            other => panic!("source {other}"),
        };
        let crop: Vec<i32> = entry["crop"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_i64().unwrap() as i32)
            .collect();
        let result = options(&entry["options"]).and_then(|options| match crop[..] {
            [] => ImageBitmap::create(source, &options),
            [sx, sy, sw, sh] => ImageBitmap::create_cropped(source, (sx, sy, sw, sh), &options),
            _ => panic!("crop {crop:?}"),
        });
        let got = match result {
            Ok(bitmap) => read_bitmap(&document, &bitmap),
            Err(error) => thrown(error),
        };
        if got != entry["result"] {
            let differing = match (got["rgba"].as_str(), entry["result"]["rgba"].as_str()) {
                (Some(a), Some(b)) if a.len() == b.len() => {
                    let diffs: Vec<_> = (0..a.len() / 2)
                        .filter(|i| a[i * 2..i * 2 + 2] != b[i * 2..i * 2 + 2])
                        .collect();
                    let shown: Vec<_> = diffs
                        .iter()
                        .take(6)
                        .map(|&i| {
                            format!("{}:{}/{}", i, &a[i * 2..i * 2 + 2], &b[i * 2..i * 2 + 2])
                        })
                        .collect();
                    format!("{} [{}]", diffs.len(), shown.join(" "))
                }
                _ => format!("{} vs {}", got, entry["result"])
                    .chars()
                    .take(200)
                    .collect(),
            };
            let failure = format!(
                "{} {:?} {}: {differing} bytes differ",
                entry["source"], crop, entry["options"]
            );
            // Named gaps, measured (bytes of RGBA that differ):
            // - an `ImageData` resized with `resizeQuality` "medium" or
            //   "high": 47 to 1927 bytes in each of the six cases. Div
            //   filters the unpremultiplied pixels as for "low", which
            //   matches; Chromium's medium and high filtering of them is
            //   not reproduced.
            // - a crop reaching outside the source, then resized and
            //   flipped: 76 bytes, all next to the source's edge, where
            //   Chromium's pixels are stronger (0x12 where Div has 0x00).
            //   Div places the source on transparent black, crops, then
            //   scales, as the HTML steps read.
            let quality = entry["options"]["resizeQuality"].as_str();
            let known = (entry["source"] == "imageData"
                && matches!(quality, Some("medium" | "high")))
                || (crop == [-5, -4, 20, 10] && entry["options"]["resizeWidth"] == 30);
            if known {
                gaps.push(failure);
            } else {
                failures.push(failure);
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} differ:\n{}",
        failures.len(),
        entries.len(),
        failures.join("\n")
    );
    assert_eq!(
        gaps.len(),
        7,
        "the named gaps changed:\n{}",
        gaps.join("\n")
    );
}

#[test]
fn a_closed_bitmap_and_unusable_sources_throw_as_in_chromium() {
    let oracle = oracle();
    let closing = &oracle["closing"];
    let document = Document::new(100, 100).unwrap();
    let source = scene(&document, "alpha");
    let closed = ImageBitmap::create(&source, &Default::default()).unwrap();
    assert_eq!((closed.width(), closed.height()), (W, H));
    closed.close();
    assert_eq!(
        serde_json::json!([closed.width(), closed.height()]),
        closing["size"]
    );
    let target = HtmlCanvasElement::create(&document).unwrap();
    let context = target.get_context_2d(settings(true)).unwrap().unwrap();
    assert_eq!(
        thrown(context.draw_image(&closed, 0.0, 0.0).unwrap_err()),
        closing["draw"]
    );
    assert_eq!(
        thrown(context.create_pattern(&closed, "repeat").unwrap_err()),
        closing["pattern"]
    );
    assert_eq!(
        thrown(ImageBitmap::create(&closed, &Default::default()).unwrap_err()),
        closing["again"]
    );
    let empty = HtmlCanvasElement::create(&document).unwrap();
    empty.set_width(0).unwrap();
    assert_eq!(
        thrown(ImageBitmap::create(&empty, &Default::default()).unwrap_err()),
        closing["empty"]
    );
    assert_eq!(
        thrown(ImageBitmap::create(&[1u8, 2, 3][..], &Default::default()).unwrap_err()),
        oracle["broken"]
    );
    // A clone is a handle to the same bitmap.
    let bitmap = ImageBitmap::create(&source, &Default::default()).unwrap();
    bitmap.clone().close();
    assert_eq!(bitmap.width(), 0);
}

#[test]
fn an_image_and_an_img_element_are_bitmap_sources() {
    let oracle = oracle();
    let document = Document::new(100, 100).unwrap();
    let file = unhex(oracle["file"].as_str().unwrap());
    let decoded = CanvasImage::decode(&file).unwrap();
    let expected = &oracle["bitmaps"][0]["result"];
    let bitmap = ImageBitmap::create(&decoded, &Default::default()).unwrap();
    assert_eq!(&read_bitmap(&document, &bitmap), expected);
    // An `<img>` with no picture is an `InvalidStateError`, any other
    // element a `TypeError`.
    let img = Element::create(&document, "img").unwrap();
    assert_eq!(
        ImageBitmap::create(&img, &Default::default()).unwrap_err(),
        DomException::INVALID_STATE
    );
    assert_eq!(
        ImageBitmap::create(&document.body(), &Default::default()).unwrap_err(),
        DomException::TYPE
    );
}

#[test]
fn offscreen_canvas_matches_chromium() {
    let oracle = oracle();
    let expected = &oracle["offscreen"];
    let document = Document::new(100, 100).unwrap();

    assert_eq!(
        thrown(
            OffscreenCanvas::new(3, 3)
                .transfer_to_image_bitmap()
                .unwrap_err()
        ),
        expected["noContext"]
    );
    let offscreen = OffscreenCanvas::new(12, 8);
    let context = offscreen.get_context_2d(settings(true));
    assert_eq!(context.canvas().width(), 12);
    context.set_fill_style("#26a");
    context.translate(2.0, 1.0);
    context.fill_rect(0.0, 0.0, 6.0, 4.0);
    let bitmap = offscreen.transfer_to_image_bitmap().unwrap();
    assert_eq!(read_bitmap(&document, &bitmap), expected["bitmap"]);
    let rgba = |context: &div::canvas::Context2d, w: i32, h: i32| {
        hex(context.get_image_data(0, 0, w, h).unwrap().data())
    };
    assert_eq!(rgba(&context, 12, 8), expected["afterTransfer"]);
    context.fill_rect(0.0, 0.0, 2.0, 2.0);
    assert_eq!(rgba(&context, 12, 8), expected["keptState"]);

    let mut webp = 0;
    for blob in expected["blobs"].as_array().unwrap() {
        let options = &blob["options"];
        let mime = options["type"].as_str().unwrap_or("image/png");
        let ours = offscreen.encode(mime, options["quality"].as_f64()).unwrap();
        if blob["type"] == "image/webp" {
            // Named gap, as for toBlob.
            assert_eq!(ours.mime_type(), "image/png");
            webp += 1;
            continue;
        }
        assert_eq!(ours.mime_type(), blob["type"], "{options}");
        if let Some(bytes) = blob["bytes"].as_str() {
            assert_eq!(hex(ours.bytes()), bytes, "{options}");
        }
    }
    assert_eq!(webp, 1);

    let resized = OffscreenCanvas::new(4, 4);
    let resized_context = resized.get_context_2d(settings(true));
    resized_context.set_fill_style("red");
    resized_context.fill_rect(0.0, 0.0, 4.0, 4.0);
    resized.set_width(6);
    let resize = &expected["resize"];
    assert_eq!(
        serde_json::json!([resized.width(), resized.height()]),
        resize["size"]
    );
    assert_eq!(
        resized_context.fill_style(),
        CanvasStyleValue::Color(resize["fillStyle"].as_str().unwrap().to_owned())
    );
    assert_eq!(rgba(&resized_context, 6, 4), resize["rgba"]);

    let zero = OffscreenCanvas::new(0, 5);
    zero.get_context_2d(settings(true));
    assert_eq!(
        thrown(zero.encode("image/png", None).unwrap_err()),
        expected["zeroBlob"]
    );
    assert_eq!(
        thrown(zero.transfer_to_image_bitmap().unwrap_err()),
        expected["zeroTransfer"]
    );
    assert_eq!(
        thrown(
            OffscreenCanvas::new(3, 3)
                .encode("image/png", None)
                .unwrap_err()
        ),
        expected["noContextBlob"]
    );

    let canvas = HtmlCanvasElement::create(&document).unwrap();
    canvas.set_width(14).unwrap();
    canvas.set_height(10).unwrap();
    let target = canvas.get_context_2d(settings(true)).unwrap().unwrap();
    target.draw_image(&offscreen, 1.0, 1.0).unwrap();
    assert_eq!(rgba(&target, 14, 10), expected["drawOffscreen"]);
}

#[cfg(feature = "testing")]
#[test]
fn the_async_forms_call_back_in_a_later_task() {
    use div::testing::TestApp;
    use std::cell::RefCell;
    use std::rc::Rc;

    let oracle = oracle();
    let app = TestApp::new(LogicalSize::new(100.0, 100.0)).mount(|| view! { <div></div> });
    let canvas = scene(app.document(), "opaque");
    let blob: Rc<RefCell<Option<Option<div::canvas::Blob>>>> = Rc::default();
    let bitmap: Rc<RefCell<Option<Result<ImageBitmap, DomException>>>> = Rc::default();
    let converted: Rc<RefCell<Option<Result<div::canvas::Blob, DomException>>>> = Rc::default();
    let sink = blob.clone();
    canvas
        .to_blob(
            move |b| *sink.borrow_mut() = Some(b),
            "image/jpeg",
            Some(0.5),
        )
        .unwrap();
    let sink = bitmap.clone();
    div::canvas::create_image_bitmap(
        &canvas,
        Some((5, 4, 20, 10)),
        &Default::default(),
        move |b| *sink.borrow_mut() = Some(b),
    );
    let offscreen = OffscreenCanvas::new(3, 3);
    let sink = converted.clone();
    offscreen.convert_to_blob("image/png", None, move |b| *sink.borrow_mut() = Some(b));
    assert!(blob.borrow().is_none() && bitmap.borrow().is_none() && converted.borrow().is_none());

    let mut app = app;
    app.advance_frame(16.0);
    let entry = oracle["urls"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["scene"] == "opaque" && e["type"] == "image/jpeg" && e["quality"] == 0.5)
        .unwrap();
    let blob = blob.borrow_mut().take().unwrap().unwrap();
    assert_eq!(blob.mime_type(), "image/jpeg");
    assert_eq!(
        blob.bytes(),
        &data_url_bytes(entry["url"].as_str().unwrap())[..]
    );
    let bitmap = bitmap.borrow_mut().take().unwrap().unwrap();
    assert_eq!((bitmap.width(), bitmap.height()), (20, 10));
    assert_eq!(
        thrown(converted.borrow_mut().take().unwrap().unwrap_err()),
        oracle["offscreen"]["noContextBlob"]
    );
}
