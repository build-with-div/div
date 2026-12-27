//! Find the files of the `assets` folder while the app runs.

use std::path::{Path, PathBuf};

/// `div build` puts the folder beside the program. Under `div dev` the program
/// is in Cargo's target folder, and the app runs in the project's folder.
fn assets_beside(program: &Path) -> PathBuf {
    let shipped = program.with_file_name("assets");
    if shipped.is_dir() {
        shipped
    } else {
        PathBuf::from("assets")
    }
}

/// The path of one shipped file, such as `asset("logo.png")`.
pub fn asset(name: &str) -> std::io::Result<PathBuf> {
    Ok(assets_beside(&std::env::current_exe()?).join(name))
}

#[test]
fn a_shipped_folder_wins_over_the_project() {
    let folder = std::env::temp_dir().join(format!("div-assets-{}", std::process::id()));
    let program = folder.join("notes.exe");
    assert_eq!(assets_beside(&program), Path::new("assets"));
    std::fs::create_dir_all(folder.join("assets")).unwrap();
    assert_eq!(assets_beside(&program), folder.join("assets"));
    std::fs::remove_dir_all(&folder).unwrap();
}
