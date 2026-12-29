//! The shaping face asks for tables of one already selected typeface.

use skia_safe::Typeface;

const FVAR: u32 = u32::from_be_bytes(*b"fvar");

/// The low bits of a face index select a member of a collection. There
/// is no collection to select from in the table callback, even for the
/// second face of a TTC. Its typeface already selects the member. Only
/// variable fonts can also encode a named instance in the high bits.
/// Preserve the stream index for those when the stream is readable.
pub(super) fn instance_index(face: &Typeface) -> Option<u32> {
    face.get_table_size(FVAR)?;
    #[cfg(feature = "startup-timing")]
    let start = std::time::Instant::now();
    let index = face.to_font_data().map(|(bytes, index)| {
        #[cfg(feature = "startup-timing")]
        crate::startup::copied(bytes.len());
        drop(bytes);
        index as u32
    });
    #[cfg(feature = "startup-timing")]
    crate::startup::read(start.elapsed());
    index
}

#[cfg(test)]
mod tests {
    use super::super::{create_parent_font, hb_font_destroy, HbBlob, HbFace, HbFont};
    use super::*;
    use std::ffi::{c_char, c_uint};

    unsafe extern "C" {
        fn hb_font_get_face(font: *mut HbFont) -> *mut HbFace;
        fn hb_face_reference_table(face: *mut HbFace, tag: u32) -> *mut HbBlob;
        fn hb_blob_get_data(blob: *mut HbBlob, length: *mut c_uint) -> *const c_char;
        fn hb_blob_destroy(blob: *mut HbBlob);
    }

    fn name_table(face: &Typeface) -> Vec<u8> {
        // SAFETY: The parent owns its face, and the table reference keeps
        // the bytes alive through the copy. Release both owned references.
        unsafe {
            let parent = create_parent_font(face);
            let blob =
                hb_face_reference_table(hb_font_get_face(parent), u32::from_be_bytes(*b"name"));
            let mut len = 0;
            let data = hb_blob_get_data(blob, &mut len);
            assert!(!data.is_null() && len > 0);
            let bytes = std::slice::from_raw_parts(data.cast::<u8>(), len as usize).to_vec();
            hb_blob_destroy(blob);
            hb_font_destroy(parent);
            bytes
        }
    }

    #[test]
    fn static_collection_members_keep_distinct_tables_without_a_stream_index() {
        crate::initialize_skia();
        let manager = skia_safe::FontMgr::default();
        let data = include_bytes!("../../fonts/certification/fixture.ttc");
        let names = [0, 1].map(|member| {
            let face = crate::font::sfnt_member::load(&manager, data, member).unwrap();
            assert_eq!(
                face.to_font_data().unwrap().1 as usize,
                if cfg!(target_os = "macos") { 0 } else { member }
            );
            assert_eq!(instance_index(&face), None);
            let actual = name_table(&face);
            let selected = face.copy_table_data(u32::from_be_bytes(*b"name")).unwrap();
            assert_eq!(actual, selected.as_bytes());
            actual
        });
        assert_ne!(names[0], names[1]);
    }

    #[test]
    fn variable_fonts_still_use_the_stream_index() {
        crate::initialize_skia();
        let data = include_bytes!("../../tests/data/variabletest_box.ttf");
        let face = skia_safe::FontMgr::default()
            .new_from_data(data, None)
            .unwrap();
        assert!(face.get_table_size(FVAR).is_some());
        assert_eq!(
            instance_index(&face),
            Some(face.to_font_data().unwrap().1 as u32)
        );
    }
}
