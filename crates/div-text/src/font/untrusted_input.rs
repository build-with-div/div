//! Checks on font files, family names and languages that an app did not write
//! itself.

use skia_safe::{FontMgr, FontStyleSet};

use super::FontCollectionError;

/// The most bytes a WOFF file may decode to, which is also what the WOFF 2
/// decoder allows.
pub(super) const MAX_DECODED_FACE_BYTES: u64 = 128 * 1024 * 1024;

/// How many bytes the tables of a WOFF 1.0 file decode to, by its table
/// directory (WOFF File Format 1.0, sections 3 and 4). Several entries can
/// name the same compressed bytes, so the size of the file is no limit.
pub(super) fn decoded_woff_size(bytes: &[u8]) -> Result<u64, FontCollectionError> {
    const HEADER: usize = 44;
    const ENTRY: usize = 20;
    let number = |entry: &[u8], at: usize| {
        u64::from(u32::from_be_bytes([
            entry[at],
            entry[at + 1],
            entry[at + 2],
            entry[at + 3],
        ]))
    };
    let directory = bytes
        .get(HEADER..)
        .ok_or(FontCollectionError::MalformedFont)?;
    let tables = usize::from(u16::from_be_bytes([bytes[12], bytes[13]]));
    let directory = directory
        .get(..tables * ENTRY)
        .ok_or(FontCollectionError::MalformedFont)?;
    // The sfnt header and its directory, then each table, padded. A table
    // that is not compressed is copied with the length it has in the file.
    let header = 12 + 16 * tables as u64;
    Ok(directory.chunks_exact(ENTRY).fold(header, |size, entry| {
        let (stored, original) = (number(entry, 8), number(entry, 12));
        size + stored.max(original).next_multiple_of(4)
    }))
}

/// The installed styles of a family. No family has a name with a NUL, which
/// the system's font functions cannot be asked for.
pub(super) fn installed_family(fonts: &FontMgr, name: &str) -> Option<FontStyleSet> {
    (!name.contains('\0')).then(|| fonts.match_family(name))
}

/// Whether the system's font functions can be given this language.
pub(super) fn usable_locale(locale: &str) -> bool {
    !locale.is_empty() && !locale.contains('\0')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font::{FontCollection, FontDescription, FontFaceDescriptor};
    use div_style::FontFamilyList;
    use std::sync::Arc;

    const WOFF: &[u8] = include_bytes!("../../fonts/certification/fixture.woff");

    /// A WOFF file whose tables all name the same few bytes. Each table is
    /// its stored and its original length.
    fn woff(tables: &[(u32, u32)]) -> Vec<u8> {
        let mut file = Vec::new();
        file.extend(b"wOFF\0\x01\0\0");
        file.extend([0; 4]);
        file.extend((tables.len() as u16).to_be_bytes());
        file.resize(44, 0);
        let data = 44 + 20 * tables.len() as u32;
        for (index, (stored, original)) in tables.iter().enumerate() {
            file.extend([b't', b'a', b'b', b'a' + index as u8]);
            file.extend(data.to_be_bytes());
            file.extend(stored.to_be_bytes());
            file.extend(original.to_be_bytes());
            file.extend([0; 4]);
        }
        file.extend([0; 16]);
        file
    }

    #[test]
    fn the_directory_of_a_woff_file_says_how_large_it_becomes() {
        let decoded = wuff::decompress_woff1(WOFF).unwrap();
        assert_eq!(decoded_woff_size(WOFF), Ok(decoded.len() as u64));
        assert_eq!(
            decoded_woff_size(&woff(&[(8, 9), (8, 5)])),
            Ok(12 + 32 + 12 + 8)
        );
        for cut in [12, 43, 50] {
            assert_eq!(
                decoded_woff_size(&WOFF[..cut]),
                Err(FontCollectionError::MalformedFont)
            );
        }
    }

    #[test]
    fn a_woff_file_that_becomes_too_large_is_refused_before_it_is_decoded() {
        let register = |file: Vec<u8>| {
            FontCollection::system().register(Arc::from(file), FontFaceDescriptor::new("Large"))
        };
        // What the header, the directory and a table of 16 bytes leave.
        let largest = MAX_DECODED_FACE_BYTES as u32 - 12 - 2 * 16 - 16;
        // Not too large, but the bytes are no font.
        assert_eq!(
            register(woff(&[(8, 16), (8, largest)])),
            Err(FontCollectionError::MalformedFont)
        );
        for tables in [
            [(8, 16), (8, largest + 1)],
            [(8, u32::MAX), (8, u32::MAX)],
            [(u32::MAX, 8), (8, 8)],
        ] {
            assert_eq!(
                register(woff(&tables)),
                Err(FontCollectionError::InputTooLarge),
                "{tables:?}"
            );
        }
        FontCollection::system()
            .register(Arc::from(WOFF), FontFaceDescriptor::new("Small"))
            .unwrap();
    }

    #[test]
    fn a_family_name_with_a_nul_is_not_installed() {
        let fonts = FontCollection::system();
        let description = FontDescription {
            family: FontFamilyList::single("My\0Font"),
            ..FontDescription::default()
        };
        assert!(fonts.resolve_family("My\0Font", &description).is_none());
        assert!(fonts.resolve_family("\0", &description).is_none());
        let descriptor = FontFaceDescriptor::new("Copy");
        assert!(fonts
            .register_local_sheet_face("My\0Font", descriptor, Default::default())
            .is_none());

        // A face with a range makes every family of the list count.
        let mut ranged = FontFaceDescriptor::new("Ranged");
        ranged.unicode_ranges = vec![crate::font::FontUnicodeRange {
            start: 0x41,
            end: 0x5a,
        }];
        let ahem: &[u8] = include_bytes!("../../fonts/Ahem.ttf");
        fonts.register(Arc::from(ahem), ranged).unwrap();
        let family = FontFamilyList::single("My\0Font").push_named("Ranged");
        let description = FontDescription {
            family,
            ..FontDescription::default()
        };
        assert_eq!(fonts.unicode_range_segments("AB", &description).len(), 1);
    }

    #[test]
    fn a_language_with_a_nul_is_no_language() {
        assert!(usable_locale("ja"));
        assert!(!usable_locale(""));
        assert!(!usable_locale("en\0"));
        let fallback = |locale: Option<&str>| {
            let description = FontDescription {
                locale: locale.map(str::to_owned),
                ..FontDescription::default()
            };
            FontCollection::system()
                .fallback_for_text("\u{4e2d}", &description)
                .map(|data| data.typeface().family_name())
        };
        assert_eq!(fallback(Some("en\0")), fallback(None));
    }
}
