//! How two pictures of a page differ, for the message of a failed test: a
//! picture that differs once in thousands of runs has to tell all it can the
//! one time it is seen.

use std::fmt::Write;

/// How many differing pixels a message lists.
const LISTED: usize = 6;

struct Picture {
    width: usize,
    height: usize,
    rgba: Vec<[u8; 4]>,
}

fn decode(png: &[u8]) -> Picture {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png));
    decoder.set_transformations(
        png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().expect("a PNG");
    let mut bytes = vec![0; reader.output_buffer_size().expect("a small picture")];
    let info = reader.next_frame(&mut bytes).expect("a whole PNG");
    let samples = info.color_type.samples();
    let rgba = bytes[..info.buffer_size()]
        .chunks_exact(samples)
        .map(|pixel| match *pixel {
            [gray, alpha] => [gray, gray, gray, alpha],
            [red, green, blue, alpha] => [red, green, blue, alpha],
            _ => unreachable!("the ALPHA transformation leaves 2 or 4 samples"),
        })
        .collect();
    Picture {
        width: info.width as usize,
        height: info.height as usize,
        rgba,
    }
}

/// How the PNG `actual` differs from the PNG `expected`: how many pixels, in
/// which box, how many of them are as in the PNG `old`, and the first ones.
/// `None` if the files are equal, byte for byte.
pub fn difference(expected: &[u8], actual: &[u8], old: &[u8]) -> Option<String> {
    if expected == actual {
        return None;
    }
    let [want, got, old] = [expected, actual, old].map(decode);
    let size = |picture: &Picture| (picture.width, picture.height);
    if size(&want) != size(&got) || size(&want) != size(&old) {
        let sizes = [&want, &got, &old].map(size);
        return Some(format!("the sizes (expected, actual, old) are {sizes:?}"));
    }
    let differing: Vec<usize> = (0..want.rgba.len())
        .filter(|&at| want.rgba[at] != got.rgba[at])
        .collect();
    if differing.is_empty() {
        let lengths = (expected.len(), actual.len());
        return Some(format!(
            "every pixel is equal, only the files differ: {lengths:?} bytes"
        ));
    }
    let columns = differing.iter().map(|at| at % want.width);
    let rows = differing.iter().map(|at| at / want.width);
    let (left, right) = (columns.clone().min(), columns.max());
    let (top, bottom) = (rows.clone().min(), rows.max());
    let still = differing.iter().filter(|&&at| got.rgba[at] == old.rgba[at]);
    let mut text = format!(
        "{} pixels differ, x {} to {}, y {} to {}; {} of them are as before the change",
        differing.len(),
        left.unwrap_or_default(),
        right.unwrap_or_default(),
        top.unwrap_or_default(),
        bottom.unwrap_or_default(),
        still.count(),
    );
    for &at in differing.iter().take(LISTED) {
        let (x, y) = (at % want.width, at / want.width);
        let _ = write!(
            text,
            "; ({x}, {y}) is {:?} instead of {:?}, before {:?}",
            got.rgba[at], want.rgba[at], old.rgba[at]
        );
    }
    Some(text)
}
