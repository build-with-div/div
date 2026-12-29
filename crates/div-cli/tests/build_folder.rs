//! `div build --folder` as a packager uses it: the same folder for every
//! version, with all of the app and nothing of an older one. The app here has
//! no window and no dependencies.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const MANIFEST: &str = r#"[package]
name = "notes"
version = "VERSION"
edition = "2021"
publish = false

[workspace]

[package.metadata.div]
icon = "assets/icon.png"
id = "dev.example.notes"
name = "Notes"
"#;

const ICON: &[u8] = include_bytes!("../../../brand/icon/icon-64.png");

struct Project(PathBuf);

impl Project {
    fn new() -> Self {
        let folder = std::env::temp_dir().join(format!("div-build-folder-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("src")).unwrap();
        fs::create_dir_all(folder.join("assets/texts")).unwrap();
        fs::write(folder.join("assets/icon.png"), ICON).unwrap();
        fs::write(folder.join("assets/texts/hello.txt"), "hello").unwrap();
        let project = Self(folder);
        project.release("0.1.0");
        project
    }

    /// Make the source that of `version`.
    fn release(&self, version: &str) {
        let manifest = MANIFEST.replace("VERSION", version);
        fs::write(self.0.join("Cargo.toml"), manifest).unwrap();
        fs::write(
            self.0.join("src/main.rs"),
            format!("fn main() {{\n    println!(\"notes {version}\");\n}}\n"),
        )
        .unwrap();
    }

    fn build(&self, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_div"))
            .args(["build", "--debug", "--allow-incomplete-notices"])
            .args(arguments)
            .current_dir(&self.0)
            .env("CARGO_TARGET_DIR", self.0.join("target"))
            .output()
            .unwrap()
    }

    fn program(&self) -> PathBuf {
        let name = format!("notes{}", std::env::consts::EXE_SUFFIX);
        self.0.join("dist/app").join(name)
    }

    /// What the packaged program prints.
    fn says(&self) -> String {
        let output = Command::new(self.program()).output().unwrap();
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn succeeded(output: &Output) {
    let log = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{log}");
}

/// The files below `folder`, with `/` between the parts of a path.
fn files(folder: &Path) -> BTreeSet<String> {
    let mut files = BTreeSet::new();
    for entry in fs::read_dir(folder).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().into_string().unwrap();
        if entry.file_type().unwrap().is_dir() {
            files.extend(
                self::files(&entry.path())
                    .iter()
                    .map(|file| format!("{name}/{file}")),
            );
        } else {
            files.insert(name);
        }
    }
    files
}

#[test]
fn a_packager_finds_each_release_in_the_same_folder() {
    let project = Project::new();
    let folder = project.0.join("dist/app");
    let build = project.build(&["--folder", "app"]);
    succeeded(&build);
    let printed = String::from_utf8(build.stdout).unwrap();
    assert!(Path::new(printed.trim()).ends_with("dist/app"), "{printed}");
    let mut expected = vec![
        "THIRD-PARTY-NOTICES.txt",
        "assets/icon.png",
        "assets/texts/hello.txt",
    ];
    expected.extend(match cfg!(windows) {
        true => ["notes.exe", "dev.example.notes.ico"].as_slice(),
        false if cfg!(target_os = "macos") => &["notes"],
        false => &[
            "notes",
            "dev.example.notes.desktop",
            "dev.example.notes.png",
        ],
    });
    let expected: BTreeSet<_> = expected.into_iter().map(str::to_owned).collect();
    assert_eq!(files(&folder), expected);
    assert_eq!(project.says(), "notes 0.1.0");

    // The next release. Cargo.lock has the version too, so a locked build
    // stops, and leaves the old folder as it is.
    fs::write(folder.join("assets/old.txt"), "from 0.1.0").unwrap();
    project.release("0.2.0");
    assert!(!project
        .build(&["--locked", "--folder", "app"])
        .status
        .success());
    assert_eq!(project.says(), "notes 0.1.0");
    assert!(folder.join("assets/old.txt").exists());

    // The guide's command settles that, and nothing old stays.
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let update = Command::new(cargo)
        .args(["update", "--workspace", "--offline"])
        .current_dir(&project.0)
        .output()
        .unwrap();
    succeeded(&update);
    succeeded(&project.build(&["--locked", "--folder", "app"]));
    assert_eq!(files(&folder), expected);
    assert_eq!(project.says(), "notes 0.2.0");

    // A folder of other files is not the build's to replace.
    let other = project.0.join("dist/other");
    fs::create_dir_all(&other).unwrap();
    fs::write(other.join("mine.txt"), "keep").unwrap();
    let refused = project.build(&["--folder", "other"]);
    assert!(!refused.status.success());
    let message = String::from_utf8_lossy(&refused.stderr);
    assert!(message.contains("choose another --folder"), "{message}");
    assert_eq!(files(&other), BTreeSet::from(["mine.txt".to_owned()]));

    // Neither is one that merely has the program too, such as Cargo's own.
    let compiled = project.0.join("target/debug");
    let before = files(&compiled);
    let refused = project.build(&["--out", "target", "--folder", "debug"]);
    assert!(!refused.status.success());
    let message = String::from_utf8_lossy(&refused.stderr);
    assert!(message.contains("choose another --folder"), "{message}");
    assert_eq!(files(&compiled), before);
}
