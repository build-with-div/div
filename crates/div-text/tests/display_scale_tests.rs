//! Shaping of text laid out in the device pixels of a scaled display.

use std::sync::Arc;

use div_geometry::RasterConfiguration;
use div_style::{FontFamily, FontFamilyList};
use div_text::font::{Font, FontCollection, FontDescription, FontFaceDescriptor};
use div_text::shaping::{TextDirection, TextShaper};

const DEJAVU: &[u8] = include_bytes!("../fonts/DejaVuSans.ttf");

/// A `trak` table that adds nothing at size 16 and 1000 font units per glyph
/// at size 32.
fn tracking_table() -> Vec<u8> {
    let mut table = Vec::new();
    table.extend(0x0001_0000_u32.to_be_bytes()); // version
    for value in [0_u16, 12, 0, 0] {
        table.extend(value.to_be_bytes()); // format, horizontal, vertical, reserved
    }
    table.extend(1_u16.to_be_bytes()); // tracks
    table.extend(2_u16.to_be_bytes()); // sizes
    table.extend(28_u32.to_be_bytes()); // size table
    table.extend(0_u32.to_be_bytes()); // normal track
    table.extend(256_u16.to_be_bytes()); // name
    table.extend(36_u16.to_be_bytes()); // values
    for size in [16_u32, 32] {
        table.extend((size << 16).to_be_bytes());
    }
    for value in [0_i16, 1000] {
        table.extend(value.to_be_bytes());
    }
    table
}

/// A `STAT` table without axes. HarfBuzz applies `trak` only to a font that
/// has a `STAT` table.
fn style_attributes_table() -> Vec<u8> {
    // Version 1.1, the size of an axis record, no axes at offset 0, no axis
    // values at offset 0, and the name of the regular style.
    [1_u16, 1, 8, 0, 0, 0, 0, 0, 0, 2]
        .into_iter()
        .flat_map(u16::to_be_bytes)
        .collect()
}

/// `font` with one more table.
fn with_table(font: &[u8], tag: &[u8; 4], table: &[u8]) -> Vec<u8> {
    let read = |at: usize| u32::from_be_bytes(font[at..at + 4].try_into().unwrap());
    let count = usize::from(u16::from_be_bytes([font[4], font[5]]));
    let mut data = font[12 + 16 * count..].to_vec();
    data.resize(data.len().next_multiple_of(4), 0);
    let added = 12 + 16 * (count + 1) + data.len();
    data.extend(table);
    data.resize(data.len().next_multiple_of(4), 0);
    let checksum = table.chunks(4).fold(0_u32, |sum, chunk| {
        let mut word = [0; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum.wrapping_add(u32::from_be_bytes(word))
    });
    let mut records: Vec<([u8; 4], u32, u32, u32)> = (0..count)
        .map(|index| {
            let at = 12 + 16 * index;
            let tag = font[at..at + 4].try_into().unwrap();
            (tag, read(at + 4), read(at + 8) + 16, read(at + 12))
        })
        .collect();
    records.push((*tag, checksum, added as u32, table.len() as u32));
    records.sort();
    let mut result = font[..4].to_vec();
    let count = records.len() as u16;
    let selector = count.ilog2() as u16;
    let range = 16 << selector;
    for value in [count, range, selector, count * 16 - range] {
        result.extend(value.to_be_bytes());
    }
    for (tag, checksum, offset, length) in records {
        result.extend(tag);
        for value in [checksum, offset, length] {
            result.extend(value.to_be_bytes());
        }
    }
    result.extend(data);
    result
}

fn width(bytes: &[u8], device_size: f32, display_scale: f64) -> f32 {
    let collection = FontCollection::system();
    collection
        .register(Arc::from(bytes), FontFaceDescriptor::new("Tracked"))
        .expect("register the font");
    let mut description = FontDescription::with_family_and_size(
        FontFamilyList::new([FontFamily::Named("Tracked".to_owned())]).unwrap(),
        device_size,
    );
    description.raster_configuration =
        RasterConfiguration::chromium_linux_lcd().at_display_scale(display_scale);
    let font = Font::new_in_collection(description, collection);
    TextShaper::new()
        .shape("tracking", &font, TextDirection::Ltr)
        .width()
}

/// A font's `trak` table gives tracking by the text's size, which is its CSS
/// size: `font-size: 16px` keeps the tracking of size 16 on every display.
#[test]
fn size_dependent_tracking_uses_the_css_size_on_a_scaled_display() {
    let bytes = with_table(DEJAVU, b"STAT", &style_attributes_table());
    let bytes = with_table(&bytes, b"trak", &tracking_table());
    let plain = |size, scale| width(DEJAVU, size, scale);
    let tracked = |size, scale| width(&bytes, size, scale);
    // The table is applied: 32px text is wider by 1000 of 2048 units a glyph.
    let added = tracked(32.0, 1.0) - plain(32.0, 1.0);
    assert!(
        (added - 8.0 * 32.0 * 1000.0 / 2048.0).abs() < 1.0,
        "{added}"
    );
    assert_eq!(tracked(16.0, 1.0), plain(16.0, 1.0));
    // 16px text at 200% has size 32 in device pixels, and still no tracking.
    assert_eq!(tracked(32.0, 2.0), plain(32.0, 2.0));
    // 32px text at 200% has the tracking of size 32, in device pixels.
    let added = tracked(64.0, 2.0) - plain(64.0, 2.0);
    assert!(
        (added - 8.0 * 64.0 * 1000.0 / 2048.0).abs() < 1.0,
        "{added}"
    );
}
