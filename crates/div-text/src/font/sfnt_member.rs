//! CoreText's data loader needs a standalone sfnt for a collection member.
//! In a TTC the table offsets are absolute and two members can share data.
//! Copy only this directory and its tables, preserving their checksums.
use skia_safe::{FontMgr, Typeface};

pub(crate) fn load(manager: &FontMgr, data: &[u8], index: usize) -> Option<Typeface> {
    if cfg!(target_os = "macos") && data.starts_with(b"ttcf") {
        let bytes = extract(data, index)?;
        manager.new_from_data(&bytes, Some(0))
    } else {
        manager.new_from_data(data, Some(index))
    }
}

fn word(data: &[u8], offset: usize) -> Option<usize> {
    Some(u32::from_be_bytes(data.get(offset..)?.get(..4)?.try_into().ok()?) as usize)
}

fn extract(data: &[u8], index: usize) -> Option<Vec<u8>> {
    if !data.starts_with(b"ttcf") || index >= word(data, 8)? {
        return None;
    }
    let offset = word(data, index.checked_mul(4)?.checked_add(12)?)?;
    let directory = data.get(offset..)?;
    let count = u16::from_be_bytes(directory.get(4..6)?.try_into().ok()?) as usize;
    let end = 12 + count * 16;
    let mut font = directory.get(..end)?.to_vec();
    let mut adjustment = None;
    for record in (12..end).step_by(16) {
        let start = word(directory, record + 8)?;
        let size = word(directory, record + 12)?;
        let table = data.get(start..)?.get(..size)?;
        let next = font.len();
        let padded = next.checked_add(size)?.checked_add(3)? & !3;
        if padded as u64 > super::MAX_DECODED_FACE_BYTES {
            return None;
        }
        if &directory[record..record + 4] == b"head" {
            if size < 12 || adjustment.is_some() {
                return None;
            }
            adjustment = Some(next + 8);
        }
        font[record + 8..record + 12].copy_from_slice(&(next as u32).to_be_bytes());
        font.extend_from_slice(table);
        font.resize(padded, 0);
    }
    let at = adjustment?;
    font[at..at + 4].fill(0);
    let sum = font.chunks_exact(4).fold(0u32, |sum, bytes| {
        sum.wrapping_add(u32::from_be_bytes(bytes.try_into().unwrap()))
    });
    font[at..at + 4].copy_from_slice(&0xB1B0_AFBAu32.wrapping_sub(sum).to_be_bytes());
    Some(font)
}

#[test]
fn standalone_members_keep_their_own_tables() {
    crate::initialize_skia();
    let manager = FontMgr::default();
    let collection = include_bytes!("../../fonts/certification/fixture.ttc");
    let names = [0, 1].map(|index| {
        let bytes = extract(collection, index).unwrap();
        let face = manager.new_from_data(&bytes, None).unwrap();
        let name = u32::from_be_bytes(*b"name");
        let table = face.copy_table_data(name).unwrap();
        if !cfg!(target_os = "macos") {
            let original = manager.new_from_data(collection, Some(index)).unwrap();
            assert_eq!(
                table.as_bytes(),
                original.copy_table_data(name).unwrap().as_bytes()
            );
        }
        table.as_bytes().to_vec()
    });
    assert_ne!(names[0], names[1]);
    assert!(extract(collection, 2).is_none());
    assert!(extract(&collection[..128], 0).is_none());
    assert!(extract(include_bytes!("../../fonts/certification/fixture.otc"), 0).is_some());
}
