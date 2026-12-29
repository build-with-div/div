//! CoreText can report no position at all for a static typeface.
//! A variable font must still supply the actual selected position.
use skia_safe::{font_arguments::variation_position::Coordinate, Typeface};

pub(super) fn position(face: &Typeface) -> Option<Vec<Coordinate>> {
    face.variation_design_position().or_else(|| {
        face.get_table_size(u32::from_be_bytes(*b"fvar"))
            .is_none()
            .then(Vec::new)
    })
}
