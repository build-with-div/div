//! Files an app gives Div: images and fonts.

use crate::input::utf8;
use div::{Document, Element, FontFaceDescriptor, Image};

/// Show an image file. Bytes that do not start like a file are the content
/// of an `svg` element.
pub fn svg_files(data: &[u8]) {
    let wrapped;
    let bytes = match utf8(data) {
        Some(text) if !text.trim_start().starts_with("<?xml") && !text.contains("<svg") => {
            wrapped = format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" \
                 xmlns:xlink=\"http://www.w3.org/1999/xlink\" viewBox=\"0 0 32 32\">{text}</svg>"
            );
            wrapped.as_bytes()
        }
        _ => data,
    };
    let Ok(image) = Image::from_bytes(bytes.to_vec()) else {
        return;
    };
    if let Some((width, height)) = image.size() {
        assert!(
            width.is_finite() && height.is_finite() && width >= 0.0 && height >= 0.0,
            "a size of {width} by {height}"
        );
    }
    let document = Document::new(48, 48).unwrap();
    let element = Element::create(&document, "img").unwrap();
    element
        .set_attribute("style", "width: 40px; height: 30px")
        .unwrap();
    document.body().append_child(&element).unwrap();
    if element.set_image(&image).is_ok() {
        document.begin_frame(16.0).unwrap();
        let _ = document.render_to_bitmap();
        document.begin_frame(120.0).unwrap();
        let _ = document.render_to_bitmap();
    }
}

/// The most pixels of an image that the target shows. Div shows larger ones,
/// but one input could then take seconds and gigabytes.
const PIXELS: f32 = 262_144.0;

/// Show a raster image file, still or animated, as an element's picture and
/// as a background, at several times.
pub fn image_files(data: &[u8]) {
    let Ok(image) = Image::from_bytes(data.to_vec()) else {
        return;
    };
    let Some((width, height)) = image.size() else {
        return;
    };
    assert!(
        width >= 1.0 && height >= 1.0,
        "a size of {width} by {height}"
    );
    if width * height > PIXELS {
        return;
    }
    let document = Document::new(64, 48).unwrap();
    let picture = Element::create(&document, "img").unwrap();
    picture
        .set_attribute("style", "width: 30px; height: 20px; object-fit: cover")
        .unwrap();
    let tiled = Element::create(&document, "div").unwrap();
    let url = image.url();
    let style =
        format!("height: 20px; background: url('{url}') 3px 1px / 7px auto; border-radius: 4px");
    tiled.set_attribute("style", &style).unwrap();
    for element in [&picture, &tiled] {
        document.body().append_child(element).unwrap();
    }
    picture.set_image(&image).unwrap();
    for time in [0.0, 16.0, 130.0, 1_000.0, 500_000.0] {
        document.begin_frame(time).unwrap();
        // A damaged file may fail to paint.
        let Ok(kept) = document.render_to_bitmap() else {
            continue;
        };
        let fresh = document.render_fresh_to_bitmap().unwrap();
        assert!(kept == fresh, "a kept frame differs from a fresh one");
    }
}

/// Register a font file, set text in it, and take it away.
pub fn font_files(data: &[u8]) {
    let document = Document::new(120, 48).unwrap();
    let text = Element::create(&document, "p").unwrap();
    text.set_attribute(
        "style",
        "margin: 0; font: 16px fuzzed; font-feature-settings: 'liga', 'smcp'; \
         font-variation-settings: 'wght' 650, 'wdth' 80",
    )
    .unwrap();
    text.append_text_node("Xp\u{c9} fi 12 \u{5d0} \u{65e5}")
        .unwrap();
    document.body().append_child(&text).unwrap();
    let Ok(face) = document.register_font_face(data, FontFaceDescriptor::new("fuzzed")) else {
        return;
    };
    document.font_face_info(face).unwrap();
    document.begin_frame(16.0).unwrap();
    let _ = text.bounding_rect();
    let _ = document.render_to_bitmap();
    text.set_attribute(
        "style",
        "font: italic bold 40px fuzzed; writing-mode: vertical-rl",
    )
    .unwrap();
    document.begin_frame(32.0).unwrap();
    let _ = document.render_to_bitmap();
    document.unregister_font_face(face).unwrap();
    document.begin_frame(48.0).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seeds::listed;

    /// A seed that is cut off or refused reaches nothing behind the loader.
    #[test]
    fn every_font_seed_loads_at_the_length_the_target_reads() {
        let target = listed()
            .into_iter()
            .find(|target| target.name == "font_files")
            .unwrap();
        let mut kinds = Vec::new();
        for seed in target.seeds() {
            let kind = seed.extension().unwrap().to_str().unwrap().to_owned();
            // The folders also hold what describes the fonts.
            if matches!(kind.as_str(), "json" | "md" | "txt") {
                continue;
            }
            let bytes = std::fs::read(&seed).unwrap();
            assert!(bytes.len() <= target.longest, "{} is cut", seed.display());
            let document = Document::new(8, 8).unwrap();
            document
                .register_font_face(bytes, FontFaceDescriptor::new("seed"))
                .unwrap_or_else(|error| panic!("{}: {error}", seed.display()));
            kinds.push(kind);
        }
        kinds.sort();
        kinds.dedup();
        assert_eq!(kinds, ["otc", "otf", "ttc", "ttf", "woff", "woff2"]);
    }
}
