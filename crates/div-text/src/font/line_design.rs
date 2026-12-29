//! CoreText can quantize the ascent and descent separately. On a static
//! application face use the same design-unit pair for the baseline and
//! line height. A small discrepancy can cost a whole LayoutUnit at floor.
use skia_safe::Typeface;

pub(super) fn vertical_pair(face: &Typeface, size: f32) -> Option<(f32, f32)> {
    if face.get_table_size(u32::from_be_bytes(*b"fvar")).is_some() {
        return None;
    }
    let units = face.units_per_em()? as f32;
    if units <= 0.0 {
        return None;
    }
    let os2 = face.copy_table_data(u32::from_be_bytes(*b"OS/2"))?;
    let (data, at) = if os2.as_bytes().get(63)? & 0x80 != 0 {
        (os2, 68)
    } else {
        (face.copy_table_data(u32::from_be_bytes(*b"hhea"))?, 4)
    };
    let pair = data.as_bytes().get(at..at + 4)?;
    let ascent = i16::from_be_bytes([pair[0], pair[1]]) as f32;
    let descent = -f32::from(i16::from_be_bytes([pair[2], pair[3]]));
    (ascent > 0.0 && descent >= 0.0).then_some((ascent * size / units, descent * size / units))
}

#[test]
fn line_pair_uses_the_unrounded_em() {
    crate::initialize_skia();
    let face = skia_safe::FontMgr::default()
        .new_from_data(include_bytes!("../../fonts/Ahem.ttf"), None)
        .unwrap();
    for (em, pair) in [(20., (16., 4.)), (12., (9.6, 2.4)), (12.5, (10., 2.5))] {
        assert_eq!(vertical_pair(&face, em), Some(pair));
    }
}
