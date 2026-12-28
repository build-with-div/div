//! `div build`: a release binary, its assets and the notices of its
//! third-party code in a `dist/` folder.

use std::ffi::OsStr;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::args::BuildOptions;
use crate::cargo::{self, Build};
use crate::skia::{self, Skia};
use crate::Result;

pub fn run(options: &BuildOptions) -> Result<()> {
    let app = cargo::app(options.manifest_path.as_deref())?;
    // Before the long build: `notices` has no text for ICU.
    let skia = skia::used_by(&app.manifest_path, options.locked)?;
    if skia == Skia::WithIcu {
        return Err(
            "this app builds Skia with ICU, as older versions of Div do, and this `div` has no licence text for ICU; \
             move the app to a newer Div, or package it with the `div` of its own version: \
             `cargo install --locked --git https://github.com/build-with-div/div --rev <the rev in its Cargo.toml> div-cli`"
                .into(),
        );
    }
    skia::adapt_config(app.directory(), std::env::consts::OS, || Ok(skia))?;
    let bin = app.bin(options.bin.as_deref())?;
    let built = cargo::build(&Build {
        app: &app,
        bin: &bin,
        release: !options.debug,
        locked: options.locked,
    })?;

    let out = options
        .out
        .clone()
        .unwrap_or_else(|| app.directory().join("dist"));
    let folder = out.join(dist_name(
        &app.name,
        &app.version,
        std::env::consts::OS,
        std::env::consts::ARCH,
    ));
    let file_name = built
        .executable
        .file_name()
        .ok_or_else(|| format!("{} has no file name", built.executable.display()))?;
    remove_old(&folder, file_name)?;
    fs::create_dir_all(&folder)
        .map_err(|error| format!("cannot create {}: {error}", folder.display()))?;
    let packaged = folder.join(file_name);
    copy_file(&built.executable, &packaged)?;
    crate::icon::apply(&app, &folder, &packaged)?;
    let assets = app.directory().join(&app.assets);
    if assets.is_dir() {
        copy_tree(&assets, &folder.join(&app.assets))?;
    }
    let file = crate::notices::FILE;
    let missing = crate::notices::write(&app, &built, options.locked, &folder)?;
    if !missing.is_empty() {
        let names = missing.join(", ");
        if !options.allow_incomplete_notices {
            return Err(format!(
                "{file} lacks the licence text of {names}; build where their sources are, or pass --allow-incomplete-notices and add the texts before you ship"
            )
            .into());
        }
        eprintln!("div: warning: {file} lacks the licence text of {names}; add it before you ship");
    }
    if let Some(note) = crate::runtime::note(&packaged)? {
        eprintln!("div: note: {note}");
    }
    println!("{}", folder.display());
    Ok(())
}

/// Remove what an earlier build left. The program goes first: Windows does
/// not delete the file of a running program, and then the files that program
/// uses have to stay as well.
fn remove_old(folder: &Path, program: &OsStr) -> Result<()> {
    let program = folder.join(program);
    match fs::remove_file(&program) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            return Err(format!(
                "cannot replace {}: {error}; close the app if it is still running",
                program.display()
            ))
        }
        _ => {}
    }
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            Err(format!("cannot replace {}: {error}", folder.display()))
        }
        _ => Ok(()),
    }
}

fn dist_name(name: &str, version: &str, os: &str, arch: &str) -> String {
    format!("{name}-{version}-{os}-{arch}")
}

fn copy_file(from: &Path, to: &Path) -> Result<()> {
    fs::copy(from, to).map(drop).map_err(|error| {
        format!(
            "cannot copy {} to {}: {error}",
            from.display(),
            to.display()
        )
    })
}

fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to).map_err(|error| format!("cannot create {}: {error}", to.display()))?;
    let entries =
        fs::read_dir(from).map_err(|error| format!("cannot read {}: {error}", from.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot read {}: {error}", from.display()))?;
        let source: PathBuf = entry.path();
        let target = to.join(entry.file_name());
        if source.is_dir() {
            copy_tree(&source, &target)?;
        } else {
            copy_file(&source, &target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dist_folders_name_the_package_version_and_platform() {
        assert_eq!(
            dist_name("notes", "0.1.0", "windows", "x86_64"),
            "notes-0.1.0-windows-x86_64"
        );
    }

    /// On Windows a running program refuses to go and its files stay; once it
    /// has exited, the folder goes. Other systems have no such lock, so there
    /// the test only checks that the folder goes. Starting a file this process
    /// has just written can fail on Linux while another test starts a program.
    #[test]
    fn a_running_program_keeps_its_folder_whole() {
        use std::process::{Command, Stdio};
        let folder = std::env::temp_dir().join(format!("div-old-dist-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("assets")).unwrap();
        fs::write(folder.join("assets/logo.svg"), "<svg/>").unwrap();
        let name = OsStr::new("notes.exe");
        if cfg!(windows) {
            // `sort` waits for its stdin to close.
            fs::copy(r"C:\Windows\System32\sort.exe", folder.join(name)).unwrap();
            let mut program = Command::new(folder.join(name))
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .spawn()
                .unwrap();
            let removed = remove_old(&folder, name);
            let whole = folder.join("assets/logo.svg").exists() && folder.join(name).exists();
            drop(program.stdin.take());
            program.wait().unwrap();
            assert!(removed.unwrap_err().contains("still running"));
            assert!(whole);
        } else {
            fs::write(folder.join(name), "").unwrap();
        }
        remove_old(&folder, name).unwrap();
        assert!(!folder.exists());
        remove_old(&folder, name).unwrap();
    }

    #[test]
    fn asset_trees_are_copied_recursively() {
        let root = std::env::temp_dir().join(format!("div-dist-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("assets/fonts")).unwrap();
        fs::write(root.join("assets/logo.svg"), "<svg/>").unwrap();
        fs::write(root.join("assets/fonts/a.ttf"), [0_u8, 1, 2]).unwrap();
        copy_tree(&root.join("assets"), &root.join("dist/assets")).unwrap();
        assert_eq!(
            fs::read(root.join("dist/assets/logo.svg")).unwrap(),
            b"<svg/>"
        );
        assert_eq!(
            fs::read(root.join("dist/assets/fonts/a.ttf")).unwrap(),
            [0, 1, 2]
        );
        fs::remove_dir_all(&root).unwrap();
    }
}
