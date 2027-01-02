//! Windows icon encoding shared by the CLI and the demo builds.

use crate::Result;

/// Straight-alpha RGBA rows of a square picture.
pub(crate) struct Square {
    pub(crate) size: u32,
    pub(crate) pixels: Vec<u8>,
}

/// One picture in a Windows icon resource or an installer icon file.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) struct IconImage {
    /// 1 to 256.
    pub(crate) size: (u32, u32),
    pub(crate) bytes: Vec<u8>,
}

/// The sizes Explorer and the task bar show at 100 % to 250 %.
const SIZES: [u32; 9] = [16, 20, 24, 32, 40, 48, 64, 128, 256];

pub(crate) fn is_ico(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0, 0, 1, 0])
}

/// The pictures of an `.ico` file as they are, or a PNG file's picture at
/// each size it covers.
pub(crate) fn images(bytes: &[u8]) -> Result<Vec<IconImage>> {
    if is_ico(bytes) {
        return ico_images(bytes);
    }
    let picture = decode(bytes)?;
    let mut sizes: Vec<u32> = SIZES
        .into_iter()
        .filter(|size| *size <= picture.size)
        .collect();
    if sizes.is_empty() {
        sizes.push(picture.size);
    }
    sizes
        .into_iter()
        .map(|size| {
            let scaled = shrink(&picture, size);
            Ok(IconImage {
                size: (size, size),
                // Windows reads a PNG file only at 256 pixels everywhere.
                bytes: if size == 256 {
                    encode(&scaled)?
                } else {
                    bitmap(&scaled)
                },
            })
        })
        .collect()
}

pub(crate) fn decode(bytes: &[u8]) -> Result<Square> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(
        png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
    );
    let failed = |error: png::DecodingError| format!("not a PNG or ICO file Div can read: {error}");
    let mut reader = decoder.read_info().map_err(failed)?;
    let length = reader
        .output_buffer_size()
        .ok_or("the picture is too large")?;
    let mut pixels = vec![0; length];
    let info = reader.next_frame(&mut pixels).map_err(failed)?;
    pixels.truncate(info.buffer_size());
    if info.width != info.height {
        return Err(format!(
            "an icon is square, not {} by {} pixels",
            info.width, info.height
        ));
    }
    if info.color_type == png::ColorType::GrayscaleAlpha {
        pixels = pixels
            .chunks_exact(2)
            .flat_map(|pixel| [pixel[0], pixel[0], pixel[0], pixel[1]])
            .collect();
    }
    Ok(Square {
        size: info.width,
        pixels,
    })
}

pub(crate) fn encode(picture: &Square) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, picture.size, picture.size);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&picture.pixels))
        .map_err(|error| error.to_string())?;
    Ok(bytes)
}

/// The picture at `size` pixels: each new pixel is the mean of the area it
/// covers, weighted by alpha.
pub(crate) fn shrink(picture: &Square, size: u32) -> Square {
    if size == picture.size {
        return Square {
            size,
            pixels: picture.pixels.clone(),
        };
    }
    let scale = f64::from(picture.size) / f64::from(size);
    // The source pixels each new one covers along an axis, with their shares.
    let spans: Vec<Vec<(usize, f64)>> = (0..size)
        .map(|index| {
            let (start, end) = (f64::from(index) * scale, f64::from(index + 1) * scale);
            (start as u32..(end.ceil() as u32).min(picture.size))
                .map(|source| {
                    let covered = end.min(f64::from(source + 1)) - start.max(f64::from(source));
                    (source as usize, covered)
                })
                .collect()
        })
        .collect();
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
    for rows in &spans {
        for columns in &spans {
            let (mut sums, mut area) = ([0.0; 4], 0.0);
            for (row, height) in rows {
                for (column, width) in columns {
                    let at = (row * picture.size as usize + column) * 4;
                    let pixel = &picture.pixels[at..at + 4];
                    let share = width * height;
                    let alpha = f64::from(pixel[3]) * share;
                    for (sum, value) in sums.iter_mut().zip(&pixel[..3]) {
                        *sum += f64::from(*value) * alpha;
                    }
                    sums[3] += alpha;
                    area += share;
                }
            }
            for sum in &sums[..3] {
                let value = if sums[3] > 0.0 { sum / sums[3] } else { 0.0 };
                pixels.push(value.round() as u8);
            }
            pixels.push((sums[3] / area).round() as u8);
        }
    }
    Square { size, pixels }
}

/// A 32-bit bitmap as an icon has it: a `BITMAPINFOHEADER` with twice the
/// height, the BGRA rows from the bottom, then the 1-bit mask of what is
/// clear, in rows of whole 32-bit words.
fn bitmap(picture: &Square) -> Vec<u8> {
    let size = picture.size as usize;
    let mask_row = size.div_ceil(32) * 4;
    let mut bytes = Vec::with_capacity(40 + size * size * 4 + mask_row * size);
    bytes.extend(40_u32.to_le_bytes());
    bytes.extend(picture.size.to_le_bytes());
    bytes.extend((picture.size * 2).to_le_bytes());
    bytes.extend(1_u16.to_le_bytes());
    bytes.extend(32_u16.to_le_bytes());
    bytes.extend([0; 24]);
    let rows = || picture.pixels.chunks_exact(size * 4).rev();
    for row in rows() {
        for pixel in row.chunks_exact(4) {
            bytes.extend([pixel[2], pixel[1], pixel[0], pixel[3]]);
        }
    }
    for row in rows() {
        let mut mask = vec![0_u8; mask_row];
        for (column, pixel) in row.chunks_exact(4).enumerate() {
            if pixel[3] == 0 {
                mask[column / 8] |= 0x80 >> (column % 8);
            }
        }
        bytes.extend(mask);
    }
    bytes
}

/// The pictures in an `.ico` file: `ICONDIR`, then an `ICONDIRENTRY` of 16
/// bytes for each.
fn ico_images(bytes: &[u8]) -> Result<Vec<IconImage>> {
    let short = |at: usize| {
        bytes
            .get(at..at + 2)
            .map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
    };
    let long = |at: usize| Some(u32::from(short(at)?) | (u32::from(short(at + 2)?) << 16));
    let side = |value: u8| if value == 0 { 256 } else { u32::from(value) };
    let read = |index: usize| {
        let entry = 6 + index * 16;
        let start = long(entry + 12)? as usize;
        let end = start.checked_add(long(entry + 8)? as usize)?;
        Some(IconImage {
            size: (side(bytes[entry]), side(bytes[entry + 1])),
            bytes: bytes.get(start..end)?.to_vec(),
        })
    };
    let count = usize::from(short(4).unwrap_or(0));
    let images: Option<Vec<_>> = (0..count).map(read).collect();
    images
        .filter(|images| !images.is_empty())
        .ok_or_else(|| "the ICO file is damaged".to_owned())
}

/// The `RT_GROUP_ICON` resource that lists the `RT_ICON` resources numbered
/// from 1.
pub(crate) fn group(images: &[IconImage]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for value in [0, 1, images.len() as u16] {
        bytes.extend(value.to_le_bytes());
    }
    for (index, image) in images.iter().enumerate() {
        // 256 is written as 0.
        bytes.extend([image.size.0 as u8, image.size.1 as u8, 0, 0]);
        bytes.extend(1_u16.to_le_bytes());
        bytes.extend(32_u16.to_le_bytes());
        bytes.extend((image.bytes.len() as u32).to_le_bytes());
        bytes.extend((index as u16 + 1).to_le_bytes());
    }
    bytes
}
