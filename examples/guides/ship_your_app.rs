//! Ship your app: find files that the app reads while it runs, wherever it
//! was installed.

use std::path::{Path, PathBuf};

/// Where the `assets` folder can be. `program` is the running program and
/// `app_dir` the folder an AppImage is mounted at.
fn asset_folders(program: &Path, app_dir: Option<&Path>) -> Vec<PathBuf> {
    let installed = Path::new("usr/lib/notes/assets");
    let mut folders = Vec::new();
    // What `div build` makes, and the Windows installers: beside the program.
    folders.extend(program.parent().map(|folder| folder.join("assets")));
    // The AppImage and the deb package. Not on Windows, where `/usr` would be
    // a folder on the current drive that any user of the PC can make.
    if !cfg!(windows) {
        folders.extend(app_dir.map(|folder| folder.join(installed)));
        folders.push(Path::new("/").join(installed));
    }
    // `div dev` and `cargo run`: the project's own folder.
    if cfg!(debug_assertions) {
        folders.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("assets"));
    }
    folders
}

/// The app's `assets` folder, or `None` if it was not installed.
pub fn assets() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    let app_dir = std::env::var_os("APPDIR").map(PathBuf::from);
    asset_folders(&program, app_dir.as_deref())
        .into_iter()
        .find(|folder| folder.is_dir())
}

#[test]
fn files_beside_the_program_come_first() {
    let folders = asset_folders(Path::new("/opt/notes/notes"), None);
    assert_eq!(folders[0], Path::new("/opt/notes/assets"));
    let system = folders.iter().position(|folder| folder.starts_with("/usr"));
    assert_eq!(system, if cfg!(windows) { None } else { Some(1) });
}

#[cfg(not(windows))]
#[test]
fn an_appimage_reads_its_own_files_before_the_systems() {
    let mounted = Path::new("/tmp/.mount_notes");
    let folders = asset_folders(&mounted.join("usr/bin/notes"), Some(mounted));
    assert_eq!(folders[1], mounted.join("usr/lib/notes/assets"));
    assert_eq!(folders[2], Path::new("/usr/lib/notes/assets"));
}
