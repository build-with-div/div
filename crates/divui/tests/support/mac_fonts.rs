//! Which fonts a Mac has: some come with macOS, some are downloaded.

use std::path::Path;

/// Whether the PingFang of this Mac is the one in the recordings of Chrome,
/// `PingFang.ttc` 21.0d1e1. macOS downloads it. A Mac without it, as a new
/// virtual one, has `PingFangUI.ttc` 21.4d1e1 under the same name, whose
/// characters have other widths.
pub fn has_recorded_ping_fang() -> bool {
    let inside = |folder: &Path| -> Vec<_> {
        let entries = std::fs::read_dir(folder).into_iter().flatten();
        entries.flatten().map(|entry| entry.path()).collect()
    };
    (inside(Path::new("/System/Library/AssetsV2")).iter())
        .filter(|folder| {
            let name = folder.file_name().unwrap().to_string_lossy();
            name.starts_with("com_apple_MobileAsset_Font")
        })
        .flat_map(|folder| inside(folder))
        .any(|asset| asset.join("AssetData/PingFang.ttc").is_file())
}
