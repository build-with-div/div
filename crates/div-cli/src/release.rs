//! `div build`: a release binary, its assets and the notices of its
//! third-party code in a `dist/` folder. On macOS the binary and its assets are
//! in an `.app` folder there.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use crate::app_bundle;
use crate::args::BuildOptions;
use crate::cargo::{self, Build};
use crate::skia_route::{self, Plan, Skia};
use crate::Result;

pub fn run(options: &BuildOptions) -> Result<()> {
    let app = cargo::app(options.manifest_path.as_deref())?;
    let arguments = cargo::resolve_arguments(options.locked, options.features.as_deref());
    // Before the long build: `notices` has no text for ICU.
    let skia = skia_route::used_by(&app.manifest_path, &arguments)?;
    if skia.kind == Skia::WithIcu {
        return Err(
            "this app builds Skia with ICU, as older versions of Div do, and this `div` has no licence text for ICU; \
             use a matching older CLI or update the app to a release without ICU"
                .into(),
        );
    }
    let route = skia_route::prepare(&Plan::new(&app, !options.debug), || Ok(skia.clone()))?;
    skia_route::report(&route);
    let bin = app.bin(options.bin.as_deref())?;
    if let Some(name) = &options.folder {
        check_folder_name(name)?;
    }
    let built = cargo::build(&Build {
        app: &app,
        bin: &bin,
        release: !options.debug,
        locked: options.locked,
        features: options.features.as_deref(),
    })?;

    let out = options
        .out
        .clone()
        .unwrap_or_else(|| app.directory().join("dist"));
    let folder = out.join(options.folder.clone().unwrap_or_else(|| {
        dist_name(
            &app.name,
            &app.version,
            std::env::consts::OS,
            crate::host::architecture(),
        )
    }));
    let file_name = built
        .executable
        .file_name()
        .ok_or_else(|| format!("{} has no file name", built.executable.display()))?;
    // Where the program is in the folder.
    let program = if cfg!(target_os = "macos") {
        app_bundle::program(Path::new(&app_bundle::folder_name(&app)), file_name)
    } else {
        file_name.into()
    };
    if options.folder.is_some() && !replaceable(&folder, &program)? {
        return Err(format!(
            "{} has files in it and is not an earlier `div build` of this app, so it is not \
             replaced; choose another --folder or empty it yourself",
            folder.display()
        ));
    }
    remove_old(&folder, &program)?;
    let packaged = folder.join(&program);
    let place = packaged.parent().unwrap_or(&folder);
    fs::create_dir_all(place)
        .map_err(|error| format!("cannot create {}: {error}", place.display()))?;
    // The notices go first: with them and the program, `replaceable` knows the
    // folder again, also when a later step fails.
    let missing = crate::notices::write(&app, &built, &arguments, &folder)?;
    copy_file(&built.executable, &packaged)?;
    let file = crate::notices::FILE;
    if cfg!(target_os = "macos") {
        let bundle = folder.join(app_bundle::folder_name(&app));
        app_bundle::finish(&app, &bundle, &packaged, &folder.join(file))?;
        eprintln!("div: note: {}", app_bundle::SIGNING_NOTE);
    } else {
        crate::icon::apply(&app, &folder, &packaged)?;
        let assets = app.directory().join(&app.assets);
        if assets.is_dir() {
            copy_tree(&assets, &folder.join(&app.assets))?;
        }
    }
    if !missing.is_empty() {
        let names = missing.join(", ");
        if !options.allow_incomplete_notices {
            return Err(format!(
                "{file} lacks the licence text of {names}; build where their sources are, or pass --allow-incomplete-notices and add the texts before you ship"
            ));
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
fn remove_old(folder: &Path, program: &Path) -> Result<()> {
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

/// The value of `--folder` is the name of one folder, so that it cannot lead
/// out of the output directory or name the directory itself.
fn check_folder_name(name: &str) -> Result<()> {
    let valid = name.starts_with(|first: char| first.is_ascii_alphanumeric())
        && !name.ends_with('.')
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'));
    if valid {
        Ok(())
    } else {
        Err(format!(
            "`{name}` is not a folder name for --folder: use ASCII letters, digits, `-`, `_` and `.`, \
             starting with a letter or digit; --out chooses where the folder is"
        ))
    }
}

/// Whether `folder`, which the author named, can be deleted and made again:
/// it is missing or empty, or an earlier build made it and so put `program`
/// and the notices into it. The program alone does not say that: Cargo's own
/// output folder and a folder of installed programs have it too.
fn replaceable(folder: &Path, program: &Path) -> Result<bool> {
    let has = |name: &Path| folder.join(name).is_file();
    if !folder.exists() || (has(program) && has(Path::new(crate::notices::FILE))) {
        return Ok(true);
    }
    let mut entries = fs::read_dir(folder)
        .map_err(|error| format!("cannot read {}: {error}", folder.display()))?;
    Ok(entries.next().is_none())
}

pub(crate) fn copy_file(from: &Path, to: &Path) -> Result<()> {
    fs::copy(from, to).map(drop).map_err(|error| {
        format!(
            "cannot copy {} to {}: {error}",
            from.display(),
            to.display()
        )
    })
}

pub(crate) fn copy_tree(from: &Path, to: &Path) -> Result<()> {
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
        let name = Path::new("notes.exe");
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
    fn a_folder_option_is_one_name() {
        for name in ["app", "notes-beta_2", "1.0"] {
            assert!(check_folder_name(name).is_ok(), "{name}");
        }
        for name in [
            "", ".", "..", "app.", "../app", "a/b", "a\\b", "/app", "C:", "my app",
        ] {
            assert!(check_folder_name(name).is_err(), "{name}");
        }
    }

    #[test]
    fn only_a_folder_of_an_earlier_build_is_replaced() {
        let root = std::env::temp_dir().join(format!("div-folder-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (program, folder) = (Path::new("notes.exe"), root.join("app"));
        assert!(replaceable(&folder, program).unwrap());
        fs::create_dir_all(&folder).unwrap();
        assert!(replaceable(&folder, program).unwrap());
        // Neither file alone says that `div build` made the folder.
        fs::write(folder.join(program), "program").unwrap();
        assert!(!replaceable(&folder, program).unwrap());
        fs::write(folder.join(crate::notices::FILE), "notices").unwrap();
        assert!(replaceable(&folder, program).unwrap());
        fs::remove_file(folder.join(program)).unwrap();
        assert!(!replaceable(&folder, program).unwrap());
        fs::remove_dir_all(&root).unwrap();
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
